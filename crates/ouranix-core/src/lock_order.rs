//! Debug/test runtime lock-hierarchy guard and `parking_lot` deadlock detection (`src/lock_order.rs`).
//!
//! Enforces Engineering Invariant #3 from `docs/CONTRIBUTING.md`:
//!   1. Strict ascending lock order: `Library (10)` -> `Mods (20)` -> `World (30)`.
//!      Acquiring a lower-ranked lock while already holding a higher-ranked lock
//!      (e.g. holding `World` while acquiring `Library` or `Mods`) panics immediately
//!      in debug/test builds, catching potential ABBA deadlocks deterministically.
//!   2. Zero disk I/O while holding a `World` lock (`assert_no_world_lock_for_io`).
//!   3. Zero overhead in `--release` builds (`RankedRwLock` compiles to a direct
//!      passthrough to `parking_lot::RwLock`).

use parking_lot::{RwLock, RwLockReadGuard, RwLockWriteGuard};
use std::ops::{Deref, DerefMut};

pub const RANK_LIBRARY: u8 = 10;
pub const RANK_MODS: u8 = 20;
pub const RANK_WORLD: u8 = 30;

pub type LibraryRwLock<T> = RankedRwLock<T, RANK_LIBRARY>;
pub type ModsRwLock<T> = RankedRwLock<T, RANK_MODS>;
pub type WorldRwLock<T> = RankedRwLock<T, RANK_WORLD>;

#[cfg(debug_assertions)]
fn rank_name(rank: u8) -> &'static str {
    match rank {
        RANK_LIBRARY => "Library",
        RANK_MODS => "Mods",
        RANK_WORLD => "World",
        _ => "Unknown",
    }
}

#[cfg(debug_assertions)]
std::thread_local! {
    static HELD_LOCK_RANKS: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(debug_assertions)]
struct RankGuardToken {
    rank: u8,
}

#[cfg(debug_assertions)]
impl RankGuardToken {
    fn enter(rank: u8) -> Self {
        HELD_LOCK_RANKS.with(|cell| {
            let mut stack = cell.borrow_mut();
            if let Some(&highest) = stack.iter().max()
                && highest > rank
            {
                panic!(
                    "Ouranix LOCK ORDER VIOLATION (CONTRIBUTING.md #3): attempted to acquire {} (rank {}) while holding {} (rank {}). Drop higher-rank locks before acquiring lower-rank locks!",
                    rank_name(rank),
                    rank,
                    rank_name(highest),
                    highest
                );
            }
            stack.push(rank);
        });
        Self { rank }
    }
}

#[cfg(debug_assertions)]
impl Drop for RankGuardToken {
    fn drop(&mut self) {
        HELD_LOCK_RANKS.with(|cell| {
            let mut stack = cell.borrow_mut();
            if let Some(pos) = stack.iter().rposition(|&r| r == self.rank) {
                stack.remove(pos);
            }
        });
    }
}

/// Assert (in debug/test builds) that the current thread does NOT hold any `World` lock while
/// executing blocking disk I/O (`CONTRIBUTING.md` invariant #3). Zero-cost no-op in release builds.
#[inline]
pub fn assert_no_world_lock_for_io(op: &str) {
    #[cfg(debug_assertions)]
    {
        HELD_LOCK_RANKS.with(|cell| {
            let stack = cell.borrow();
            if stack.contains(&RANK_WORLD) {
                panic!(
                    "Ouranix DISK-IO-UNDER-WORLD-LOCK VIOLATION (CONTRIBUTING.md #3): attempted '{}' while holding World lock (rank {}). Snapshot data and drop the World lock before performing disk I/O!",
                    op, RANK_WORLD
                );
            }
        });
    }
    #[cfg(not(debug_assertions))]
    {
        let _ = op;
    }
}

/// Query `parking_lot`'s built-in deadlock detector (active in tests and `--features lock-debug`).
/// Returns the number of deadlocked thread cycles detected.
pub fn check_parking_lot_deadlocks() -> usize {
    #[cfg(any(test, feature = "lock-debug"))]
    {
        let deadlocks = parking_lot::deadlock::check_deadlock();
        if !deadlocks.is_empty() {
            eprintln!(
                "[Ouranix DEADLOCK DETECTOR] Detected {} deadlocked thread cycle(s)!",
                deadlocks.len()
            );
            for (i, threads) in deadlocks.iter().enumerate() {
                eprintln!("  Cycle #{}: {} thread(s)", i + 1, threads.len());
                for t in threads {
                    eprintln!("    Thread {:?}:\n{:?}", t.thread_id(), t.backtrace());
                }
            }
        }
        deadlocks.len()
    }
    #[cfg(not(any(test, feature = "lock-debug")))]
    {
        0
    }
}

/// Thin rank-checked wrapper over `parking_lot::RwLock<T>`.
/// Enforces strict ascending lock hierarchy in debug/test builds and compiles to zero overhead in release.
#[derive(Debug, Default)]
pub struct RankedRwLock<T, const RANK: u8> {
    inner: RwLock<T>,
}

impl<T, const RANK: u8> RankedRwLock<T, RANK> {
    #[inline]
    pub const fn new(value: T) -> Self {
        Self {
            inner: RwLock::new(value),
        }
    }

    #[inline]
    pub fn read(&self) -> RankedRwLockReadGuard<'_, T, RANK> {
        #[cfg(debug_assertions)]
        let _token = RankGuardToken::enter(RANK);
        let guard = self.inner.read();
        RankedRwLockReadGuard {
            guard,
            #[cfg(debug_assertions)]
            _token,
        }
    }

    #[inline]
    pub fn write(&self) -> RankedRwLockWriteGuard<'_, T, RANK> {
        #[cfg(debug_assertions)]
        let _token = RankGuardToken::enter(RANK);
        let guard = self.inner.write();
        RankedRwLockWriteGuard {
            guard,
            #[cfg(debug_assertions)]
            _token,
        }
    }
}

pub struct RankedRwLockReadGuard<'a, T, const RANK: u8> {
    guard: RwLockReadGuard<'a, T>,
    #[cfg(debug_assertions)]
    _token: RankGuardToken,
}

impl<T, const RANK: u8> Deref for RankedRwLockReadGuard<'_, T, RANK> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        &self.guard
    }
}

pub struct RankedRwLockWriteGuard<'a, T, const RANK: u8> {
    guard: RwLockWriteGuard<'a, T>,
    #[cfg(debug_assertions)]
    _token: RankGuardToken,
}

impl<T, const RANK: u8> Deref for RankedRwLockWriteGuard<'_, T, RANK> {
    type Target = T;
    #[inline]
    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T, const RANK: u8> DerefMut for RankedRwLockWriteGuard<'_, T, RANK> {
    #[inline]
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_valid_ascending_lock_order_and_deadlock_check_succeed() {
        let lib = LibraryRwLock::new(1u32);
        let mods = ModsRwLock::new(2u32);
        let world = WorldRwLock::new(3u32);

        {
            let _l = lib.read();
            let _m = mods.read();
            let _w = world.write();
            assert_eq!(*_l + *_m + *_w, 6);
        }
        // After dropping world lock, disk I/O assertion passes
        assert_no_world_lock_for_io("test_write_after_drop");
        assert_eq!(check_parking_lot_deadlocks(), 0);
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "LOCK ORDER VIOLATION")]
    fn test_world_to_library_inversion_panics_in_debug() {
        let lib = LibraryRwLock::new(1u32);
        let world = WorldRwLock::new(2u32);
        let _w = world.read();
        let _l = lib.read();
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "LOCK ORDER VIOLATION")]
    fn test_world_to_mods_inversion_panics_in_debug() {
        let mods = ModsRwLock::new(1u32);
        let world = WorldRwLock::new(2u32);
        let _w = world.write();
        let _m = mods.read();
    }

    #[test]
    #[cfg(debug_assertions)]
    #[should_panic(expected = "DISK-IO-UNDER-WORLD-LOCK VIOLATION")]
    fn test_disk_io_under_world_lock_panics_in_debug() {
        let world = WorldRwLock::new(1u32);
        let _w = world.read();
        assert_no_world_lock_for_io("write_file_atomic");
    }
}
