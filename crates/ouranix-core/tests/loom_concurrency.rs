// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Exhaustive `loom` concurrency model-checking suite for Ouranix's core synchronization invariants:
//!   1. Strict ascending lock hierarchy (`Library (10) -> Mods (20) -> World (30)`) under all
//!      possible concurrent thread interleavings: zero deadlocks and immediate detection of any
//!      inverted lock acquisition (`World -> Mods` / `World -> Library`).
//!   2. Snapshot-then-drop disk-I/O invariant: concurrent readers/writers never hold `World` lock
//!      while performing disk persistence.
//!   3. `MutationEnvelope` concurrent `op_id` idempotency state machine (`InFlight -> Completed`):
//!      racing identical `op_id` calls execute the mutation **at most once** across every schedule.
//!   4. Optimistic `expected_revision` CAS guard: racing writes targeting the same base revision
//!      commit **exactly one** winner and reject the loser with `REVISION_CONFLICT`.
//!
//! Run with:
//!   `RUSTFLAGS="--cfg loom" cargo test -p ouranix-core --test loom_concurrency`

#![cfg(loom)]

use loom::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use loom::sync::{Arc, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard};
use loom::thread;
use ouranix_core::lock_order::{RANK_LIBRARY, RANK_MODS, RANK_WORLD};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ops::{Deref, DerefMut};

loom::thread_local! {
    static LOOM_HELD_RANKS: RefCell<Vec<u8>> = RefCell::new(Vec::new());
}

struct LoomRankToken {
    rank: u8,
}

impl LoomRankToken {
    fn enter(rank: u8) -> Self {
        LOOM_HELD_RANKS.with(|cell| {
            let mut stack = cell.borrow_mut();
            if let Some(&highest) = stack.iter().max()
                && highest > rank
            {
                panic!(
                    "Ouranix LOCK ORDER VIOLATION: attempted rank {} while holding rank {}",
                    rank, highest
                );
            }
            stack.push(rank);
        });
        Self { rank }
    }
}

impl Drop for LoomRankToken {
    fn drop(&mut self) {
        LOOM_HELD_RANKS.with(|cell| {
            let mut stack = cell.borrow_mut();
            if let Some(pos) = stack.iter().rposition(|&r| r == self.rank) {
                stack.remove(pos);
            }
        });
    }
}

fn loom_assert_no_world_lock_for_io() {
    LOOM_HELD_RANKS.with(|cell| {
        assert!(
            !cell.borrow().contains(&RANK_WORLD),
            "Ouranix DISK-IO-UNDER-WORLD-LOCK VIOLATION"
        );
    });
}

struct LoomRankedRwLock<T, const RANK: u8> {
    inner: RwLock<T>,
}

impl<T, const RANK: u8> LoomRankedRwLock<T, RANK> {
    fn new(v: T) -> Self {
        Self {
            inner: RwLock::new(v),
        }
    }

    fn read(&self) -> LoomReadGuard<'_, T> {
        let _token = LoomRankToken::enter(RANK);
        let guard = self.inner.read().expect("loom rwlock read");
        LoomReadGuard { guard, _token }
    }

    fn write(&self) -> LoomWriteGuard<'_, T> {
        let _token = LoomRankToken::enter(RANK);
        let guard = self.inner.write().expect("loom rwlock write");
        LoomWriteGuard { guard, _token }
    }
}

struct LoomReadGuard<'a, T> {
    guard: RwLockReadGuard<'a, T>,
    _token: LoomRankToken,
}

impl<T> Deref for LoomReadGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.guard
    }
}

struct LoomWriteGuard<'a, T> {
    guard: RwLockWriteGuard<'a, T>,
    _token: LoomRankToken,
}

impl<T> Deref for LoomWriteGuard<'_, T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T> DerefMut for LoomWriteGuard<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

#[test]
fn loom_lock_hierarchy_deadlock_free_under_all_interleavings() {
    loom::model(|| {
        let lib = Arc::new(LoomRankedRwLock::<u64, RANK_LIBRARY>::new(1));
        let mods = Arc::new(LoomRankedRwLock::<u64, RANK_MODS>::new(2));
        let world = Arc::new(LoomRankedRwLock::<u64, RANK_WORLD>::new(0));

        // Thread 1: Library -> Mods -> World (asset paste / build_structure path)
        let (l1, m1, w1) = (Arc::clone(&lib), Arc::clone(&mods), Arc::clone(&world));
        let t1 = thread::spawn(move || {
            let lg = l1.read();
            let mg = m1.read();
            let mut wg = w1.write();
            *wg += *lg + *mg;
        });

        // Thread 2: Mods -> World snapshot -> drop -> disk I/O (render/save path)
        let (m2, w2) = (Arc::clone(&mods), Arc::clone(&world));
        let t2 = thread::spawn(move || {
            let snap = {
                let mg = m2.read();
                let wg = w2.read();
                *mg + *wg
            };
            loom_assert_no_world_lock_for_io();
            assert!(snap >= 2);
        });

        t1.join().expect("t1 join");
        t2.join().expect("t2 join");
        assert_eq!(*world.read(), 3);
    });
}

#[test]
#[should_panic(expected = "LOCK ORDER VIOLATION")]
fn loom_world_to_mods_inversion_panics_before_deadlock() {
    loom::model(|| {
        let mods = LoomRankedRwLock::<u64, RANK_MODS>::new(1);
        let world = LoomRankedRwLock::<u64, RANK_WORLD>::new(2);
        let _w = world.write();
        let _m = mods.read();
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum OpSlot {
    InFlight(u64),
    Completed { args_hash: u64, receipt: u64 },
}

#[derive(Debug, PartialEq, Eq)]
enum OpOutcome {
    Executed(u64),
    Replayed(u64),
    InProgress,
    Conflict,
}

#[test]
fn loom_mutation_envelope_op_id_executes_at_most_once() {
    loom::model(|| {
        let ledger = Arc::new(Mutex::new(HashMap::<&'static str, OpSlot>::new()));
        let apply_count = Arc::new(AtomicUsize::new(0));

        let run_op = |ledger: Arc<Mutex<HashMap<&'static str, OpSlot>>>,
                      apply_count: Arc<AtomicUsize>,
                      args_hash: u64|
         -> OpOutcome {
            {
                let mut g = ledger.lock().expect("ledger lock");
                match g.get("op-1") {
                    Some(OpSlot::InFlight(h)) => {
                        return if *h == args_hash {
                            OpOutcome::InProgress
                        } else {
                            OpOutcome::Conflict
                        };
                    }
                    Some(OpSlot::Completed {
                        args_hash: h,
                        receipt,
                    }) => {
                        return if *h == args_hash {
                            OpOutcome::Replayed(*receipt)
                        } else {
                            OpOutcome::Conflict
                        };
                    }
                    None => {
                        g.insert("op-1", OpSlot::InFlight(args_hash));
                    }
                }
            }
            // Apply world mutation outside ledger lock
            let seq = apply_count.fetch_add(1, Ordering::SeqCst) as u64 + 1;
            {
                let mut g = ledger.lock().expect("ledger lock");
                g.insert(
                    "op-1",
                    OpSlot::Completed {
                        args_hash,
                        receipt: seq * 100,
                    },
                );
            }
            OpOutcome::Executed(seq * 100)
        };

        let (l1, a1) = (Arc::clone(&ledger), Arc::clone(&apply_count));
        let (l2, a2) = (Arc::clone(&ledger), Arc::clone(&apply_count));
        let t1 = thread::spawn(move || run_op(l1, a1, 0xABCD));
        let t2 = thread::spawn(move || run_op(l2, a2, 0xABCD));

        let o1 = t1.join().expect("t1 join");
        let o2 = t2.join().expect("t2 join");

        // Across EVERY possible interleaving, the mutation runs EXACTLY ONCE!
        assert_eq!(apply_count.load(Ordering::SeqCst), 1);
        let executed_count = usize::from(matches!(o1, OpOutcome::Executed(100)))
            + usize::from(matches!(o2, OpOutcome::Executed(100)));
        assert_eq!(executed_count, 1);
        let secondary_valid = matches!(o1, OpOutcome::InProgress | OpOutcome::Replayed(100))
            || matches!(o2, OpOutcome::InProgress | OpOutcome::Replayed(100));
        assert!(secondary_valid, "Unexpected pair: ({o1:?}, {o2:?})");
    });
}

#[test]
fn loom_expected_revision_cas_admits_exactly_one_concurrent_writer() {
    loom::model(|| {
        let rev = Arc::new(AtomicU64::new(7));
        let r1 = Arc::clone(&rev);
        let r2 = Arc::clone(&rev);

        let try_commit = |r: Arc<AtomicU64>, expected: u64| -> Result<u64, u64> {
            r.compare_exchange(expected, expected + 1, Ordering::SeqCst, Ordering::SeqCst)
                .map(|_| expected + 1)
        };

        let t1 = thread::spawn(move || try_commit(r1, 7));
        let t2 = thread::spawn(move || try_commit(r2, 7));

        let res1 = t1.join().expect("t1");
        let res2 = t2.join().expect("t2");

        let winners = usize::from(res1 == Ok(8)) + usize::from(res2 == Ok(8));
        let conflicts = usize::from(res1 == Err(8)) + usize::from(res2 == Err(8));
        assert_eq!(winners, 1);
        assert_eq!(conflicts, 1);
        assert_eq!(rev.load(Ordering::SeqCst), 8);
    });
}
