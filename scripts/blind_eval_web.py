#!/usr/bin/env python3
"""
Ouranix L3 Public / Offline 20-Task Blind Pairwise Evaluation Web Server (Default Port: 7861).

One-command deployment (zero external pip dependencies, pure Python 3.11+ stdlib):
  python scripts/blind_eval_web.py --host 0.0.0.0 --port 7861

Key guarantees:
  1. True Blindness:
     - Loads all 20 frozen `suite_v1` tasks + multi-arm renders (`examples/eval_runs/*/renders_blind/T*.{webp,png}`, fallback `renders/T*.{webp,png}`).
     - Randomizes both task order (1..20) and Left/Right (A/B) placement per browser via HMAC-SHA256.
     - Serves images solely via opaque 32-hex session tokens (`/api/img/<token>`); model names,
       folder paths, and filenames NEVER appear in HTML, JS, `/api/ballot`, or HTTP headers.
  2. Anti-Abuse Triad ("一浏览器一票 + IP hash + 限流"):
     - One vote per browser per task via `HttpOnly; SameSite=Lax` voter cookie (`ouranix_voter_id`).
       Duplicate votes on the same task return HTTP 409 `ALREADY_VOTED`.
     - Salted SHA-256 IP hash (`SHA256(salt | client_ip)[:24]`); raw IPs are NEVER stored or exported.
       Enforces `--max-ballots-per-ip` (default 2 distinct browsers per IP hash per 24h) to deter
       cookie-clearing ballot stuffing (`HTTP 429 IP_BALLOT_LIMIT`).
     - Sliding-window per-IP rate limiter (`--rate-limit-votes-per-min`, `--rate-limit-req-per-min`)
       returning `HTTP 429` with `Retry-After`.
     - `--trust-proxy` is OFF by default so `X-Forwarded-For` cannot be spoofed when directly exposed.
  3. Direct `bench/eval_agents.py --pairwise` Compatibility:
     - Appends valid votes atomically to `<data_dir>/votes.jsonl`.
     - Computes live Wilson 95% CI & Bradley-Terry ratings via `bench/eval_agents.py`.
     - Exports privacy-scrubbed `votes.jsonl` at `GET /api/export/votes.jsonl` (strips `ip_hash`).
"""

from __future__ import annotations

import argparse
import collections
import hashlib
import hmac
import http.cookies
import json
import math
import os
import secrets
import sys
import threading
import time
import urllib.parse
from datetime import datetime, timezone
from http import HTTPStatus
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from typing import Any

def _detect_root() -> Path:
    """Resolve data root cleanly in both repo (`scripts/blind_eval_web.py`) and standalone folder layouts."""
    here = Path(__file__).resolve().parent
    for cand in (here, here.parent, Path.cwd()):
        if (cand / "examples" / "tasks" / "suite_v1").is_dir():
            return cand
    return here.parent if here.name == "scripts" else here


ROOT = _detect_root()
for _bench_cand in (ROOT / "bench", Path(__file__).resolve().parent):
    if (_bench_cand / "eval_agents.py").is_file() and str(_bench_cand) not in sys.path:
        sys.path.insert(0, str(_bench_cand))
        break
try:
    import eval_agents as _eval_agents  # type: ignore[import-not-found]
except ModuleNotFoundError:
    _eval_agents = None


def _wilson_ci_95(wins: int, total: int) -> tuple[float, float]:
    """Exact Wilson score 95% confidence interval (mirrors bench/eval_agents.py)."""
    if total <= 0:
        return (0.0, 0.0)
    z = 1.959963984540054
    p = wins / total
    z2 = z * z
    denom = 1.0 + z2 / total
    center = (p + z2 / (2.0 * total)) / denom
    half = (z / denom) * math.sqrt((p * (1.0 - p) + z2 / (4.0 * total)) / total)
    return (round(max(0.0, center - half), 4), round(min(1.0, center + half), 4))


def _fit_bradley_terry(comparisons: list[tuple[str, str]], max_iter: int = 200) -> dict[str, float]:
    """Minorization-maximization Bradley-Terry ratings centered at 1000 (mirrors bench/eval_agents.py)."""
    players = sorted({a for a, _ in comparisons} | {b for _, b in comparisons})
    if len(players) < 2:
        return {p: 1000.0 for p in players}
    wins: collections.Counter[str] = collections.Counter()
    pair_totals: collections.Counter[tuple[str, str]] = collections.Counter()
    for w, l in comparisons:
        if w == l:
            continue
        wins[w] += 1
        a, b = (w, l) if w < l else (l, w)
        pair_totals[(a, b)] += 1

    prior = 0.25
    strength = {p: 1.0 for p in players}
    for _ in range(max_iter):
        next_s: dict[str, float] = {}
        max_delta = 0.0
        for p in players:
            denom = 0.0
            eff_wins = float(wins[p])
            for q in players:
                if p == q:
                    continue
                key = (p, q) if p < q else (q, p)
                n_pq = pair_totals.get(key, 0)
                if n_pq == 0:
                    continue
                eff_wins += prior
                denom += (n_pq + 2.0 * prior) / (strength[p] + strength[q])
            val = eff_wins / denom if denom > 0 else 1.0
            next_s[p] = max(1e-6, val)
        geo = math.exp(sum(math.log(v) for v in next_s.values()) / len(next_s))
        for p in players:
            next_s[p] /= geo
            max_delta = max(max_delta, abs(next_s[p] - strength[p]))
        strength = next_s
        if max_delta < 1e-8:
            break

    return {p: round(1000.0 + 400.0 * math.log10(strength[p]), 1) for p in players}


def _analyze_blind_pairwise_builtin(pairwise_paths: list[Path]) -> dict[str, Any]:
    """Standalone zero-dependency pairwise analyzer identical to bench/eval_agents.py."""
    comparisons: list[tuple[str, str]] = []
    matchups: dict[tuple[str, str], list[int]] = collections.defaultdict(lambda: [0, 0])
    raters: set[str] = set()
    tasks: set[str] = set()

    for pp in pairwise_paths:
        if not pp.is_file():
            continue
        for raw_line in pp.read_text(encoding="utf-8").splitlines():
            line = raw_line.strip()
            if not line:
                continue
            try:
                obj = json.loads(line)
            except json.JSONDecodeError:
                continue
            w = str(obj.get("winner", "")).strip()
            l = str(obj.get("loser", "")).strip()
            if not w or not l or w == l:
                continue
            comparisons.append((w, l))
            a, b = (w, l) if w < l else (l, w)
            if w == a:
                matchups[(a, b)][0] += 1
            else:
                matchups[(a, b)][1] += 1
            if obj.get("rater_id"):
                raters.add(str(obj["rater_id"]))
            if obj.get("task_id"):
                tasks.add(str(obj["task_id"]))

    bt = _fit_bradley_terry(comparisons)
    matrix = []
    for a, b in sorted(matchups):
        wa, wb = matchups[(a, b)]
        tot = wa + wb
        ci_a = _wilson_ci_95(wa, tot)
        matrix.append({
            "arm_a": a,
            "arm_b": b,
            "arm_a_wins": wa,
            "arm_b_wins": wb,
            "total": tot,
            "arm_a_win_rate": round(wa / tot, 4) if tot else 0.0,
            "arm_a_ci95": list(ci_a),
        })

    return {
        "total_comparisons": len(comparisons),
        "unique_raters": len(raters),
        "unique_tasks": len(tasks),
        "bradley_terry_elo": bt,
        "matchups": matrix,
    }


def analyze_blind_pairwise(pairwise_paths: list[Path]) -> dict[str, Any]:
    if _eval_agents is not None:
        return _eval_agents.analyze_blind_pairwise(pairwise_paths)
    return _analyze_blind_pairwise_builtin(pairwise_paths)

MAX_BODY_BYTES = 4096
MAX_REASON_CHARS = 240
COOKIE_NAME = "ouranix_voter_id"
BALLOT_WINDOW_SEC = 24 * 3600


def utc_now_iso() -> str:
    return datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def load_or_create_secret(path: Path) -> bytes:
    path.parent.mkdir(parents=True, exist_ok=True)
    if path.is_file():
        raw = path.read_text(encoding="utf-8").strip()
        if len(raw) >= 32:
            return raw.encode("utf-8")
    token = secrets.token_hex(32)
    path.write_text(token + "\n", encoding="utf-8")
    try:
        if os.name != "nt":
            os.chmod(path, 0o600)
    except OSError:
        pass
    return token.encode("utf-8")


def discover_suite_and_arms(
    suite_dir: Path,
    runs_dir: Path,
) -> tuple[list[dict[str, Any]], list[dict[str, Any]]]:
    """Load the 20 frozen tasks and every complete arm having renders_blind (fallback renders) images."""
    index_path = suite_dir / "index.json"
    if not index_path.is_file():
        raise FileNotFoundError(f"Suite index not found: {index_path}")
    idx = json.loads(index_path.read_text(encoding="utf-8"))
    raw_entries = idx.get("tasks", [])
    tasks: list[dict[str, Any]] = []
    for entry in raw_entries:
        rel = entry.get("file") if isinstance(entry, dict) else str(entry)
        tf = (suite_dir / rel).resolve() if rel else None
        if not tf or not tf.is_file():
            continue
        t = json.loads(tf.read_text(encoding="utf-8"))
        tasks.append({
            "task_id": str(t["task_id"]),
            "title": str(t.get("title", t["task_id"])),
            "category": str(t.get("category", "")),
            "difficulty": str(t.get("difficulty", "")),
            "prompt": str(t.get("prompt", "")),
        })
    if not tasks:
        raise RuntimeError(f"No valid task rubrics found in {suite_dir}")
    task_ids = [t["task_id"] for t in tasks]

    # Prefer manifest-declared agent names so arm IDs match bench/eval_agents.py exactly.
    arms: list[dict[str, Any]] = []
    for sub in sorted(runs_dir.iterdir()):
        if not sub.is_dir():
            continue
        rdir = sub / "renders_blind"
        if not rdir.is_dir():
            rdir = sub / "renders"
        if not rdir.is_dir():
            continue
        renders: dict[str, Path] = {}
        ok = True
        for tid in task_ids:
            img = None
            for ext in (".webp", ".png"):
                cand = rdir / f"{tid}{ext}"
                if cand.is_file():
                    img = cand
                    break
            if img is None:
                ok = False
                break
            renders[tid] = img
        if not ok:
            continue
        arm_name = sub.name
        mpath = sub / "manifest.json"
        if mpath.is_file():
            try:
                m = json.loads(mpath.read_text(encoding="utf-8"))
                agents = m.get("agents")
                if isinstance(agents, list) and len(agents) == 1 and str(agents[0]).strip():
                    arm_name = str(agents[0]).strip()
                elif m.get("runs") and isinstance(m["runs"], list):
                    first_agent = str(m["runs"][0].get("agent_id", "")).strip()
                    if first_agent:
                        arm_name = first_agent
            except Exception:
                pass
        arms.append({
            "arm_id": arm_name,
            "slug": sub.name,
            "renders": renders,
        })

    if len(arms) < 2:
        raise RuntimeError(
            f"Need at least 2 complete arms with renders_blind (fallback renders) images under {runs_dir}; found {len(arms)}"
        )
    arms.sort(key=lambda a: a["arm_id"])
    return tasks, arms


class BlindEvalStore:
    """Thread-safe ballot allocator, vote store, IP-hash tracker, and sliding-window rate limiter."""

    def __init__(
        self,
        suite_dir: Path,
        runs_dir: Path,
        data_dir: Path,
        *,
        max_ballots_per_ip: int = 2,
        rate_limit_votes_per_min: int = 30,
        rate_limit_req_per_min: int = 240,
        trust_proxy: bool = False,
        secure_cookie: bool = False,
    ) -> None:
        self.suite_dir = suite_dir
        self.runs_dir = runs_dir
        self.data_dir = data_dir
        self.data_dir.mkdir(parents=True, exist_ok=True)
        self.votes_path = self.data_dir / "votes.jsonl"
        self.ip_salt = load_or_create_secret(self.data_dir / ".ip_salt")
        self.token_secret = load_or_create_secret(self.data_dir / ".token_secret")

        self.max_ballots_per_ip = max(1, int(max_ballots_per_ip))
        self.rate_limit_votes_per_min = max(1, int(rate_limit_votes_per_min))
        self.rate_limit_req_per_min = max(10, int(rate_limit_req_per_min))
        self.trust_proxy = bool(trust_proxy)
        self.secure_cookie = bool(secure_cookie)

        self.tasks, self.arms = discover_suite_and_arms(suite_dir, runs_dir)
        self.tasks_by_id = {t["task_id"]: t for t in self.tasks}
        self.arms_by_id = {a["arm_id"]: a for a in self.arms}

        self._lock = threading.RLock()
        # Opaque image token -> Path (strictly in-memory, never leaks arm/filename)
        self._img_tokens: dict[str, Path] = {}
        # Persistent vote state loaded from votes.jsonl
        self._votes: list[dict[str, Any]] = []
        # (voter_id, task_id) -> vote dict
        self._by_voter_task: dict[tuple[str, str], dict[str, Any]] = {}
        # ip_hash -> {voter_id: last_vote_epoch}
        self._ip_voters: dict[str, dict[str, float]] = collections.defaultdict(dict)
        # Sliding-window rate limiter buckets
        self._req_window: dict[str, collections.deque[float]] = collections.defaultdict(collections.deque)
        self._vote_window: dict[str, collections.deque[float]] = collections.defaultdict(collections.deque)

        self._load_existing_votes()

    def _load_existing_votes(self) -> None:
        if not self.votes_path.is_file():
            return
        for raw in self.votes_path.read_text(encoding="utf-8").splitlines():
            line = raw.strip()
            if not line:
                continue
            try:
                obj = json.loads(line)
            except json.JSONDecodeError:
                continue
            tid = str(obj.get("task_id", "")).strip()
            w = str(obj.get("winner", "")).strip()
            l = str(obj.get("loser", "")).strip()
            vid = str(obj.get("voter_id_hash") or obj.get("rater_id") or "").strip()
            iph = str(obj.get("ip_hash", "")).strip()
            ts = float(obj.get("epoch", 0.0) or 0.0)
            if not tid or not w or not l or w == l:
                continue
            self._votes.append(obj)
            if vid:
                self._by_voter_task[(vid, tid)] = obj
                if iph:
                    prev = self._ip_voters[iph].get(vid, 0.0)
                    self._ip_voters[iph][vid] = max(prev, ts)

    def hash_ip(self, raw_ip: str) -> str:
        digest = hmac.new(self.ip_salt, raw_ip.strip().encode("utf-8"), hashlib.sha256).hexdigest()
        return digest[:24]

    def hash_voter(self, voter_cookie: str) -> str:
        digest = hmac.new(self.token_secret, f"voter|{voter_cookie}".encode("utf-8"), hashlib.sha256).hexdigest()
        return f"browser:{digest[:16]}"

    def check_rate_limit(self, ip_hash: str, *, is_vote: bool) -> tuple[bool, int]:
        """Sliding 60s window limiter. Returns (allowed, retry_after_sec)."""
        now = time.monotonic()
        cutoff = now - 60.0
        with self._lock:
            q_req = self._req_window[ip_hash]
            while q_req and q_req[0] < cutoff:
                q_req.popleft()
            if len(q_req) >= self.rate_limit_req_per_min:
                retry = max(1, int(60.0 - (now - q_req[0])) + 1)
                return False, retry
            q_req.append(now)

            if is_vote:
                q_v = self._vote_window[ip_hash]
                while q_v and q_v[0] < cutoff:
                    q_v.popleft()
                if len(q_v) >= self.rate_limit_votes_per_min:
                    retry = max(1, int(60.0 - (now - q_v[0])) + 1)
                    return False, retry
                q_v.append(now)
        return True, 0

    def _pair_for_voter_task(self, voter_hash: str, task_id: str) -> tuple[str, str]:
        """Deterministic per-browser, per-task unbiased A/B matchup & coin flip."""
        h = hmac.new(self.token_secret, f"pair|{voter_hash}|{task_id}".encode("utf-8"), hashlib.sha256).digest()
        n = len(self.arms)
        if n == 2:
            a, b = self.arms[0]["arm_id"], self.arms[1]["arm_id"]
        else:
            # Build all unordered pairs and select uniformly via HMAC
            pairs = [(self.arms[i]["arm_id"], self.arms[j]["arm_id"]) for i in range(n) for j in range(i + 1, n)]
            idx = int.from_bytes(h[:4], "big") % len(pairs)
            a, b = pairs[idx]
        swap = (h[4] & 1) == 1
        return (b, a) if swap else (a, b)

    def _task_order_for_voter(self, voter_hash: str) -> list[dict[str, Any]]:
        """Deterministic per-browser shuffled order across all 20 tasks."""
        keyed = []
        for t in self.tasks:
            k = hmac.new(
                self.token_secret, f"order|{voter_hash}|{t['task_id']}".encode("utf-8"), hashlib.sha256
            ).hexdigest()
            keyed.append((k, t))
        keyed.sort(key=lambda pair: pair[0])
        return [t for _, t in keyed]

    def _opaque_img_token(self, voter_hash: str, task_id: str, side: str, arm_id: str) -> str:
        tok = hmac.new(
            self.token_secret,
            f"img|{voter_hash}|{task_id}|{side}|{arm_id}".encode("utf-8"),
            hashlib.sha256,
        ).hexdigest()[:32]
        img_path = self.arms_by_id[arm_id]["renders"][task_id]
        with self._lock:
            # Keep memory bounded if huge numbers of distinct browsers visit
            if len(self._img_tokens) > 200_000:
                self._img_tokens.clear()
            self._img_tokens[tok] = img_path
        return tok

    def resolve_image(self, token: str) -> Path | None:
        if not token or len(token) != 32:
            return None
        with self._lock:
            return self._img_tokens.get(token)

    def get_ballot(self, voter_cookie: str) -> dict[str, Any]:
        voter_hash = self.hash_voter(voter_cookie)
        ordered = self._task_order_for_voter(voter_hash)
        items: list[dict[str, Any]] = []
        voted_count = 0
        with self._lock:
            total_public_votes = len(self._votes)
            for idx, task in enumerate(ordered, 1):
                tid = task["task_id"]
                left_arm, right_arm = self._pair_for_voter_task(voter_hash, tid)
                tok_left = self._opaque_img_token(voter_hash, tid, "left", left_arm)
                tok_right = self._opaque_img_token(voter_hash, tid, "right", right_arm)
                existing = self._by_voter_task.get((voter_hash, tid))
                voted_side: str | None = None
                if existing is not None:
                    voted_count += 1
                    if existing.get("winner") == left_arm:
                        voted_side = "left"
                    elif existing.get("winner") == right_arm:
                        voted_side = "right"
                items.append({
                    "index": idx,
                    "task_id": tid,
                    "title": task["title"],
                    "category": task["category"],
                    "difficulty": task["difficulty"],
                    "prompt": task["prompt"],
                    "left_url": f"/api/img/{tok_left}",
                    "right_url": f"/api/img/{tok_right}",
                    "voted": existing is not None,
                    "voted_side": voted_side,
                })
        return {
            "ok": True,
            "suite_name": "Ouranix suite_v1 (20 Frozen Architectural Tasks)",
            "total_tasks": len(items),
            "voted_count": voted_count,
            "completed": voted_count >= len(items),
            "community_total_votes": total_public_votes,
            "arms_count": len(self.arms),
            "items": items,
        }

    def record_vote(
        self,
        voter_cookie: str,
        ip_hash: str,
        task_id: str,
        choice: str,
        reason: str = "",
    ) -> tuple[int, dict[str, Any]]:
        if task_id not in self.tasks_by_id:
            return HTTPStatus.BAD_REQUEST, {"ok": False, "code": "UNKNOWN_TASK", "error": f"Unknown task_id: {task_id}"}
        if choice not in ("left", "right"):
            return HTTPStatus.BAD_REQUEST, {"ok": False, "code": "INVALID_CHOICE", "error": "choice must be 'left' or 'right'"}
        clean_reason = " ".join(reason.strip().split())[:MAX_REASON_CHARS]
        voter_hash = self.hash_voter(voter_cookie)
        left_arm, right_arm = self._pair_for_voter_task(voter_hash, task_id)
        winner = left_arm if choice == "left" else right_arm
        loser = right_arm if choice == "left" else left_arm
        now_epoch = time.time()

        with self._lock:
            # 1. Strict one-vote-per-browser-per-task enforcement
            if (voter_hash, task_id) in self._by_voter_task:
                return HTTPStatus.CONFLICT, {
                    "ok": False,
                    "code": "ALREADY_VOTED",
                    "error": "This browser already voted on this task (一浏览器一票).",
                }

            # 2. Per-IP-hash distinct browser ballot cap (24h window) to deter cookie clearing
            active_for_ip = {
                vh: ts
                for vh, ts in self._ip_voters[ip_hash].items()
                if (now_epoch - ts) <= BALLOT_WINDOW_SEC
            }
            self._ip_voters[ip_hash] = active_for_ip
            if voter_hash not in active_for_ip and len(active_for_ip) >= self.max_ballots_per_ip:
                return HTTPStatus.TOO_MANY_REQUESTS, {
                    "ok": False,
                    "code": "IP_BALLOT_LIMIT",
                    "error": f"IP ballot cap reached ({self.max_ballots_per_ip} distinct browser sessions per 24h).",
                }

            rec = {
                "schema": "ouranix.blind_pairwise_vote.v1",
                "task_id": task_id,
                "winner": winner,
                "loser": loser,
                "rater_id": voter_hash,
                "voter_id_hash": voter_hash,
                "ip_hash": ip_hash,
                "display_left": left_arm,
                "display_right": right_arm,
                "choice_side": choice,
                "reason": clean_reason,
                "timestamp_utc": utc_now_iso(),
                "epoch": round(now_epoch, 3),
            }
            line = json.dumps(rec, ensure_ascii=False) + "\n"
            with self.votes_path.open("a", encoding="utf-8") as fh:
                fh.write(line)
                fh.flush()
                try:
                    os.fsync(fh.fileno())
                except OSError:
                    pass
            self._votes.append(rec)
            self._by_voter_task[(voter_hash, task_id)] = rec
            self._ip_voters[ip_hash][voter_hash] = now_epoch
            voted_count = sum(1 for (vh, _) in self._by_voter_task if vh == voter_hash)
            total_public = len(self._votes)

        return HTTPStatus.OK, {
            "ok": True,
            "task_id": task_id,
            "choice_side": choice,
            "voted_count": voted_count,
            "total_tasks": len(self.tasks),
            "completed": voted_count >= len(self.tasks),
            "community_total_votes": total_public,
        }

    def compute_results(self) -> dict[str, Any]:
        with self._lock:
            votes_copy = list(self._votes)
            unique_ips = len({v.get("ip_hash", "") for v in votes_copy if v.get("ip_hash")})

        # Compute exact Wilson 95% CI & Bradley-Terry (uses bench/eval_agents.py when present, else standalone builtin)
        pairwise = analyze_blind_pairwise([self.votes_path]) if self.votes_path.is_file() else {
            "total_comparisons": 0,
            "unique_raters": 0,
            "unique_tasks": 0,
            "bradley_terry_elo": {},
            "matchups": [],
        }

        per_task: list[dict[str, Any]] = []
        counts_by_task: dict[str, dict[str, int]] = {
            t["task_id"]: {a["arm_id"]: 0 for a in self.arms} for t in self.tasks
        }
        for v in votes_copy:
            tid = v.get("task_id", "")
            w = v.get("winner", "")
            if tid in counts_by_task and w in counts_by_task[tid]:
                counts_by_task[tid][w] += 1

        for t in self.tasks:
            tid = t["task_id"]
            arm_wins = counts_by_task[tid]
            tot = sum(arm_wins.values())
            per_task.append({
                "task_id": tid,
                "title": t["title"],
                "category": t["category"],
                "total_votes": tot,
                "wins_by_arm": arm_wins,
            })

        return {
            "ok": True,
            "arms": [a["arm_id"] for a in self.arms],
            "total_votes": pairwise["total_comparisons"],
            "unique_browsers": pairwise["unique_raters"],
            "unique_ip_hashes": unique_ips,
            "unique_tasks_voted": pairwise["unique_tasks"],
            "bradley_terry_elo": pairwise["bradley_terry_elo"],
            "matchups": pairwise["matchups"],
            "per_task": per_task,
        }

    def export_public_jsonl(self) -> str:
        """Return anonymized votes.jsonl compatible with `bench/eval_agents.py --pairwise` (ip_hash stripped)."""
        with self._lock:
            lines: list[str] = []
            for v in self._votes:
                pub = {
                    "schema": v.get("schema", "ouranix.blind_pairwise_vote.v1"),
                    "task_id": v["task_id"],
                    "winner": v["winner"],
                    "loser": v["loser"],
                    "rater_id": v.get("rater_id", ""),
                    "display_left": v.get("display_left", ""),
                    "display_right": v.get("display_right", ""),
                    "reason": v.get("reason", ""),
                    "timestamp_utc": v.get("timestamp_utc", ""),
                }
                lines.append(json.dumps(pub, ensure_ascii=False))
            return ("\n".join(lines) + "\n") if lines else ""


INDEX_HTML = """<!doctype html>
<html lang="zh-CN">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Ouranix L3 20-Task Blind Architecture Eval</title>
<style>
  :root {
    --bg: #0c1017;
    --panel: #151c27;
    --panel-2: #1c2635;
    --border: #2a374b;
    --text: #e6edf7;
    --muted: #93a4bc;
    --accent: #38bdf8;
    --accent-2: #22c55e;
    --warn: #f59e0b;
    --danger: #ef4444;
  }
  * { box-sizing: border-box; }
  body {
    margin: 0;
    font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, "PingFang SC", "Microsoft YaHei", sans-serif;
    background: var(--bg);
    color: var(--text);
    line-height: 1.5;
  }
  header {
    position: sticky;
    top: 0;
    z-index: 20;
    background: rgba(12, 16, 23, 0.94);
    backdrop-filter: blur(8px);
    border-bottom: 1px solid var(--border);
    padding: 12px 20px;
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    align-items: center;
    justify-content: space-between;
  }
  .brand { font-weight: 700; font-size: 16px; display: flex; align-items: center; gap: 10px; }
  .pill {
    font-size: 12px;
    padding: 2px 8px;
    border-radius: 999px;
    background: var(--panel-2);
    border: 1px solid var(--border);
    color: var(--muted);
  }
  .nav-actions { display: flex; gap: 8px; align-items: center; flex-wrap: wrap; }
  button, .btn-link {
    background: var(--panel-2);
    color: var(--text);
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 7px 13px;
    font-size: 13px;
    font-weight: 600;
    cursor: pointer;
    text-decoration: none;
    transition: border-color 0.15s, background 0.15s, transform 0.08s;
  }
  button:hover, .btn-link:hover { border-color: var(--accent); background: #223045; }
  button:active { transform: translateY(1px); }
  button.primary { background: #0284c7; border-color: #38bdf8; color: #fff; }
  button.primary:hover { background: #0369a1; }
  button.voted { background: #14532d; border-color: #22c55e; color: #dcfce7; }
  button:disabled { opacity: 0.5; cursor: not-allowed; }
  main { max-width: 1380px; margin: 0 auto; padding: 18px 18px 48px; }
  .progress-wrap {
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 12px 16px;
    margin-bottom: 16px;
    display: flex;
    flex-wrap: wrap;
    gap: 12px;
    align-items: center;
    justify-content: space-between;
  }
  .bar-bg {
    flex: 1 1 220px;
    height: 8px;
    background: #0a0e14;
    border-radius: 999px;
    overflow: hidden;
    border: 1px solid var(--border);
  }
  .bar-fill { height: 100%; width: 0%; background: linear-gradient(90deg, var(--accent), var(--accent-2)); transition: width 0.25s; }
  .task-card {
    background: var(--panel);
    border: 1px solid var(--border);
    border-radius: 12px;
    padding: 16px 18px;
    margin-bottom: 16px;
  }
  .task-meta { display: flex; flex-wrap: wrap; gap: 8px; align-items: center; margin-bottom: 8px; }
  .task-title { font-size: 19px; font-weight: 700; margin: 0; }
  .task-prompt { color: #cbd5e1; font-size: 14px; margin: 6px 0 0; }
  .arena {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 16px;
    margin-top: 14px;
  }
  @media (max-width: 820px) { .arena { grid-template-columns: 1fr; } }
  .side-card {
    background: #0d121a;
    border: 2px solid var(--border);
    border-radius: 12px;
    overflow: hidden;
    display: flex;
    flex-direction: column;
    transition: border-color 0.15s;
  }
  .side-card.chosen { border-color: var(--accent-2); }
  .side-header {
    padding: 10px 14px;
    display: flex;
    justify-content: space-between;
    align-items: center;
    background: var(--panel-2);
    border-bottom: 1px solid var(--border);
    font-weight: 700;
    font-size: 14px;
  }
  .img-wrap {
    position: relative;
    background: #070a0f;
    aspect-ratio: 16 / 10;
    display: flex;
    align-items: center;
    justify-content: center;
    cursor: zoom-in;
  }
  .img-wrap img { width: 100%; height: 100%; object-fit: contain; display: block; }
  .side-footer { padding: 12px 14px; display: flex; justify-content: center; }
  .side-footer button { width: 100%; padding: 11px; font-size: 15px; }
  .controls-row {
    margin-top: 14px;
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
    justify-content: space-between;
  }
  input[type="text"] {
    flex: 1 1 280px;
    background: #0a0e14;
    border: 1px solid var(--border);
    color: var(--text);
    border-radius: 8px;
    padding: 9px 12px;
    font-size: 13px;
  }
  .notice {
    margin-top: 10px;
    padding: 10px 14px;
    border-radius: 8px;
    font-size: 13px;
    border: 1px solid var(--border);
    background: var(--panel-2);
    color: var(--muted);
  }
  .notice.ok { border-color: #166534; background: #0f291a; color: #bbf7d0; }
  .notice.err { border-color: #7f1d1d; background: #2c1215; color: #fecaca; }
  .notice.warn { border-color: #854d0e; background: #2b200d; color: #fde68a; }
  .hidden { display: none !important; }
  table { width: 100%; border-collapse: collapse; margin-top: 12px; font-size: 13px; }
  th, td { border-bottom: 1px solid var(--border); padding: 9px 10px; text-align: left; }
  th { color: var(--muted); font-weight: 600; background: var(--panel-2); }
  .lightbox {
    position: fixed;
    inset: 0;
    z-index: 100;
    background: rgba(5, 8, 13, 0.92);
    display: flex;
    flex-direction: column;
    align-items: center;
    justify-content: center;
    padding: 18px;
    cursor: zoom-out;
  }
  .lightbox img { max-width: 96vw; max-height: 88vh; border-radius: 8px; border: 1px solid var(--border); }
  .lightbox-cap { margin-top: 8px; color: var(--muted); font-size: 13px; }
  .dots { display: flex; flex-wrap: wrap; gap: 5px; margin-top: 10px; }
  .dot {
    width: 26px; height: 24px; border-radius: 6px;
    border: 1px solid var(--border); background: #0d121a;
    color: var(--muted); font-size: 11px; font-weight: 700;
    display: flex; align-items: center; justify-content: center;
    cursor: pointer;
  }
  .dot.active { border-color: var(--accent); color: #fff; background: #0c4a6e; }
  .dot.done { border-color: #15803d; color: #bbf7d0; background: #14532d; }
</style>
</head>
<body>
<header>
  <div class="brand">
    <span>Ouranix · L3 Blind Eval</span>
    <span class="pill" id="pill-rule">双盲 · 一浏览器一票 · IP Hash + 限流</span>
  </div>
  <div class="nav-actions">
    <span class="pill" id="pill-community">总票数: 0</span>
    <button id="btn-view-vote" class="primary">盲评投票</button>
    <button id="btn-view-results">实时榜单</button>
    <a class="btn-link" href="/api/export/votes.jsonl" download="ouranix_blind_votes.jsonl" id="btn-export">导出 votes.jsonl</a>
    <button id="btn-lang">EN</button>
  </div>
</header>

<main>
  <section id="view-vote">
    <div class="progress-wrap">
      <div id="progress-label">加载中...</div>
      <div class="bar-bg"><div class="bar-fill" id="progress-bar"></div></div>
      <div class="pill" id="hotkey-hint">快捷键: A/← 投左 · D/→ 投右 · 点图放大</div>
    </div>

    <div class="task-card">
      <div class="task-meta">
        <span class="pill" id="task-num">#1 / 20</span>
        <span class="pill" id="task-cat">category</span>
        <span class="pill" id="task-diff">difficulty</span>
      </div>
      <h2 class="task-title" id="task-title">Loading...</h2>
      <p class="task-prompt" id="task-prompt"></p>

      <div class="arena">
        <div class="side-card" id="card-left">
          <div class="side-header">
            <span id="label-left">方案 A（左）</span>
            <span class="pill" id="zoom-left">点击放大</span>
          </div>
          <div class="img-wrap" id="wrap-left"><img id="img-left" alt="Candidate A"></div>
          <div class="side-footer">
            <button id="btn-vote-left" class="primary">投票给左图 A (A / ←)</button>
          </div>
        </div>
        <div class="side-card" id="card-right">
          <div class="side-header">
            <span id="label-right">方案 B（右）</span>
            <span class="pill" id="zoom-right">点击放大</span>
          </div>
          <div class="img-wrap" id="wrap-right"><img id="img-right" alt="Candidate B"></div>
          <div class="side-footer">
            <button id="btn-vote-right" class="primary">投票给右图 B (D / →)</button>
          </div>
        </div>
      </div>

      <div class="controls-row">
        <input type="text" id="input-reason" maxlength="240" placeholder="可选简评（如：屋顶轮廓更自然 / 入口比例更好，最多 240 字）">
        <div style="display:flex;gap:8px;">
          <button id="btn-prev">上一题</button>
          <button id="btn-next">下一题</button>
        </div>
      </div>
      <div id="status-box" class="notice hidden"></div>
      <div class="dots" id="task-dots"></div>
    </div>
    <div class="notice" id="scope-banner-vote" style="margin-top:12px;">
      评测口径说明：This is a product-configuration comparison (recommended stack per model tier), not a bare-model benchmark. For model capability, refer to external leaderboards.
    </div>
  </section>

  <section id="view-results" class="hidden">
    <div class="task-card">
      <div class="notice warn" id="spoiler-banner">
        剧透提醒：本页展示已揭盲的模型名称、Wilson 95% 置信区间胜率与 Bradley-Terry 评分。为保证盲评公正，请先完成 20 题投票再查看。
      </div>
      <div class="notice" id="scope-banner-results" style="margin-top:10px;">
        评测口径说明：This is a product-configuration comparison (recommended stack per model tier), not a bare-model benchmark. For model capability, refer to external leaderboards.
      </div>
      <div style="display:flex;justify-content:space-between;align-items:center;margin-top:12px;flex-wrap:wrap;gap:10px;">
        <h2 class="task-title" id="res-heading">L3 实时盲评统计（Wilson 95% CI + Bradley-Terry）</h2>
        <button id="btn-refresh-results">刷新数据</button>
      </div>
      <div id="res-summary" class="notice" style="margin-top:10px;">加载中...</div>
      <div id="res-matchups"></div>
      <div id="res-per-task" style="margin-top:18px;"></div>
    </div>
  </section>
</main>

<div id="lightbox" class="lightbox hidden">
  <img id="lightbox-img" alt="Zoomed preview">
  <div class="lightbox-cap" id="lightbox-cap">点击任意处或按 Esc 关闭</div>
</div>

<script src="/app.js"></script>
</body>
</html>
"""

APP_JS = r"""(function () {
  "use strict";

  const I18N = {
    zh: {
      rule: "双盲 · 一浏览器一票 · IP Hash + 限流",
      community: (n) => `总票数: ${n}`,
      tabVote: "盲评投票",
      tabResults: "实时榜单",
      exportBtn: "导出 votes.jsonl",
      langBtn: "EN",
      progress: (done, tot) => `当前浏览器进度：已完成 ${done} / ${tot} 题${done >= tot ? "（全部完成！可点击「实时榜单」揭盲）" : ""}`,
      hotkeys: "快捷键: A/← 投左 · D/→ 投右 · 点图放大",
      labelLeft: "方案 A（左）",
      labelRight: "方案 B（右）",
      zoom: "点击放大",
      voteLeft: "投票给左图 A (A / ←)",
      voteRight: "投票给右图 B (D / →)",
      votedLeft: "✓ 已投给左图 A（一浏览器一票）",
      votedRight: "✓ 已投给右图 B（一浏览器一票）",
      lockedOther: "该题已投票",
      reasonPlaceholder: "可选简评（如：屋顶轮廓更自然 / 入口比例更好，最多 240 字）",
      prev: "上一题",
      next: "下一题",
      spoiler: "剧透提醒：本页展示已揭盲的模型名称、Wilson 95% 置信区间胜率与 Bradley-Terry 评分。为保证盲评公正，请先完成 20 题投票再查看。",
      scopeNote: "评测口径说明：This is a product-configuration comparison (recommended stack per model tier), not a bare-model benchmark. For model capability, refer to external leaderboards.",
      resHeading: "L3 实时盲评统计（Wilson 95% CI + Bradley-Terry）",
      refresh: "刷新数据",
      zoomClose: "点击任意处或按 Esc 关闭",
      voteSaved: "已记录投票，自动跳转下一未投票题目。",
      allDoneMsg: "20 题全部投票完成！点击右上角「实时榜单」查看揭盲胜率与 Wilson 95% CI。",
      noVotesYet: "暂无投票记录。完成左侧 20 题盲评后此处自动更新。",
      summaryFmt: (r) => `累计有效盲评：${r.total_votes} 票 ｜ 独立浏览器：${r.unique_browsers} ｜ 独立 IP Hash：${r.unique_ip_hashes} ｜ 已覆盖题目：${r.unique_tasks_voted} / 20`,
      colMatchup: "对阵双方",
      colRecord: "胜负票数",
      colRate: "左侧模型胜率",
      colCi: "Wilson 95% CI",
      colTask: "题目",
      colCat: "分类",
      colTotal: "票数",
    },
    en: {
      rule: "Double-Blind · 1 Vote/Browser · IP Hash + Rate Limit",
      community: (n) => `Total Votes: ${n}`,
      tabVote: "Blind Vote",
      tabResults: "Live Results",
      exportBtn: "Export votes.jsonl",
      langBtn: "中文",
      progress: (done, tot) => `Browser Progress: ${done} / ${tot} tasks${done >= tot ? " (All done! Open Live Results to unblind)" : ""}`,
      hotkeys: "Keys: A/← Left · D/→ Right · Click image to zoom",
      labelLeft: "Candidate A (Left)",
      labelRight: "Candidate B (Right)",
      zoom: "Click to zoom",
      voteLeft: "Vote Left A (A / ←)",
      voteRight: "Vote Right B (D / →)",
      votedLeft: "✓ Voted Left A (1 vote/browser)",
      votedRight: "✓ Voted Right B (1 vote/browser)",
      lockedOther: "Already voted",
      reasonPlaceholder: "Optional brief note (e.g. cleaner roofline / better entrance, max 240 chars)",
      prev: "Previous",
      next: "Next",
      spoiler: "Spoiler note: This page reveals unblinded model names, Wilson 95% CI win rates, and Bradley-Terry ratings. Please finish all 20 tasks first to avoid bias.",
      scopeNote: "Scope: This is a product-configuration comparison (recommended stack per model tier), not a bare-model benchmark. For model capability, refer to external leaderboards.",
      resHeading: "L3 Live Blind Leaderboard (Wilson 95% CI + Bradley-Terry)",
      refresh: "Refresh",
      zoomClose: "Click anywhere or press Esc to close",
      voteSaved: "Vote saved. Advancing to next unvoted task.",
      allDoneMsg: "All 20 tasks completed! Click 'Live Results' to see unblinded scores and Wilson 95% CI.",
      noVotesYet: "No votes recorded yet. Cast votes in the Blind Vote tab to populate live stats.",
      summaryFmt: (r) => `Total valid votes: ${r.total_votes} | Unique browsers: ${r.unique_browsers} | Unique IP hashes: ${r.unique_ip_hashes} | Tasks covered: ${r.unique_tasks_voted} / 20`,
      colMatchup: "Matchup",
      colRecord: "Wins",
      colRate: "Arm A Win Rate",
      colCi: "Wilson 95% CI",
      colTask: "Task",
      colCat: "Category",
      colTotal: "Votes",
    },
  };

  let lang = "zh";
  let ballot = null;
  let currentIdx = 0;
  let busy = false;

  const $ = (id) => document.getElementById(id);

  function t() { return I18N[lang]; }

  function setStatus(msg, cls) {
    const box = $("status-box");
    if (!msg) {
      box.className = "notice hidden";
      box.textContent = "";
      return;
    }
    box.className = "notice " + (cls || "");
    box.textContent = msg;
  }

  function applyLang() {
    const tr = t();
    $("pill-rule").textContent = tr.rule;
    $("btn-view-vote").textContent = tr.tabVote;
    $("btn-view-results").textContent = tr.tabResults;
    $("btn-export").textContent = tr.exportBtn;
    $("btn-lang").textContent = tr.langBtn;
    $("hotkey-hint").textContent = tr.hotkeys;
    $("label-left").textContent = tr.labelLeft;
    $("label-right").textContent = tr.labelRight;
    $("zoom-left").textContent = tr.zoom;
    $("zoom-right").textContent = tr.zoom;
    $("input-reason").placeholder = tr.reasonPlaceholder;
    $("btn-prev").textContent = tr.prev;
    $("scope-banner-vote").textContent = tr.scopeNote;
    $("scope-banner-results").textContent = tr.scopeNote;
    $("btn-next").textContent = tr.next;
    $("spoiler-banner").textContent = tr.spoiler;
    $("res-heading").textContent = tr.resHeading;
    $("btn-refresh-results").textContent = tr.refresh;
    $("lightbox-cap").textContent = tr.zoomClose;
    renderCurrentTask();
  }

  function renderDots() {
    if (!ballot) return;
    const container = $("task-dots");
    container.innerHTML = "";
    ballot.items.forEach((it, idx) => {
      const d = document.createElement("button");
      d.type = "button";
      d.className = "dot" + (idx === currentIdx ? " active" : "") + (it.voted ? " done" : "");
      d.textContent = String(idx + 1);
      d.title = `${it.task_id}: ${it.title}`;
      d.addEventListener("click", () => {
        currentIdx = idx;
        setStatus("", "");
        renderCurrentTask();
      });
      container.appendChild(d);
    });
  }

  function renderCurrentTask() {
    if (!ballot || !ballot.items.length) return;
    const tr = t();
    const item = ballot.items[currentIdx];
    $("pill-community").textContent = tr.community(ballot.community_total_votes || 0);
    $("progress-label").textContent = tr.progress(ballot.voted_count, ballot.total_tasks);
    $("progress-bar").style.width = `${Math.round((ballot.voted_count / ballot.total_tasks) * 100)}%`;
    $("task-num").textContent = `#${currentIdx + 1} / ${ballot.total_tasks} · ${item.task_id}`;
    $("task-cat").textContent = item.category || "-";
    $("task-diff").textContent = item.difficulty || "-";
    $("task-title").textContent = item.title;
    $("task-prompt").textContent = item.prompt;
    $("img-left").src = item.left_url;
    $("img-right").src = item.right_url;

    const cardL = $("card-left");
    const cardR = $("card-right");
    const btnL = $("btn-vote-left");
    const btnR = $("btn-vote-right");

    cardL.className = "side-card" + (item.voted_side === "left" ? " chosen" : "");
    cardR.className = "side-card" + (item.voted_side === "right" ? " chosen" : "");

    if (item.voted) {
      btnL.disabled = true;
      btnR.disabled = true;
      btnL.className = item.voted_side === "left" ? "voted" : "";
      btnR.className = item.voted_side === "right" ? "voted" : "";
      btnL.textContent = item.voted_side === "left" ? tr.votedLeft : tr.lockedOther;
      btnR.textContent = item.voted_side === "right" ? tr.votedRight : tr.lockedOther;
    } else {
      btnL.disabled = busy;
      btnR.disabled = busy;
      btnL.className = "primary";
      btnR.className = "primary";
      btnL.textContent = tr.voteLeft;
      btnR.textContent = tr.voteRight;
    }
    $("btn-prev").disabled = currentIdx <= 0;
    $("btn-next").disabled = currentIdx >= ballot.items.length - 1;
    renderDots();
  }

  async function loadBallot() {
    const res = await fetch("/api/ballot", { credentials: "same-origin" });
    ballot = await res.json();
    const firstUnvoted = ballot.items.findIndex((it) => !it.voted);
    currentIdx = firstUnvoted >= 0 ? firstUnvoted : 0;
    renderCurrentTask();
  }

  async function submitVote(side) {
    if (busy || !ballot) return;
    const item = ballot.items[currentIdx];
    if (!item || item.voted) return;
    busy = true;
    renderCurrentTask();
    try {
      const reason = $("input-reason").value || "";
      const res = await fetch("/api/vote", {
        method: "POST",
        credentials: "same-origin",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ task_id: item.task_id, choice: side, reason }),
      });
      const data = await res.json();
      if (!res.ok || !data.ok) {
        setStatus(`${data.code || res.status}: ${data.error || "Vote rejected"}`, "err");
      } else {
        item.voted = true;
        item.voted_side = side;
        ballot.voted_count = data.voted_count;
        ballot.completed = data.completed;
        ballot.community_total_votes = data.community_total_votes;
        $("input-reason").value = "";
        const nextUnvoted = ballot.items.findIndex((it, i) => i > currentIdx && !it.voted);
        const anyUnvoted = ballot.items.findIndex((it) => !it.voted);
        if (nextUnvoted >= 0) {
          currentIdx = nextUnvoted;
          setStatus(t().voteSaved, "ok");
        } else if (anyUnvoted >= 0) {
          currentIdx = anyUnvoted;
          setStatus(t().voteSaved, "ok");
        } else {
          setStatus(t().allDoneMsg, "ok");
        }
      }
    } catch (e) {
      setStatus(`Network error: ${e}`, "err");
    } finally {
      busy = false;
      renderCurrentTask();
    }
  }

  function escapeHtml(s) {
    return String(s).replace(/[&<>"']/g, (ch) => ({
      "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;"
    }[ch]));
  }

  async function loadResults() {
    const tr = t();
    const res = await fetch("/api/results", { credentials: "same-origin" });
    const data = await res.json();
    $("pill-community").textContent = tr.community(data.total_votes || 0);
    if (!data.total_votes) {
      $("res-summary").textContent = tr.noVotesYet;
      $("res-matchups").innerHTML = "";
      $("res-per-task").innerHTML = "";
      return;
    }
    const btEntries = Object.entries(data.bradley_terry_elo || {})
      .sort((a, b) => b[1] - a[1])
      .map(([k, v]) => `${k}: ${Number(v).toFixed(1)} Elo`)
      .join(" ｜ ");
    $("res-summary").textContent = tr.summaryFmt(data) + (btEntries ? ` ｜ Bradley-Terry: ${btEntries}` : "");

    let mHtml = `<table><thead><tr><th>${tr.colMatchup}</th><th>${tr.colRecord}</th><th>${tr.colRate}</th><th>${tr.colCi}</th></tr></thead><tbody>`;
    for (const m of data.matchups || []) {
      const pct = (m.arm_a_win_rate * 100).toFixed(1) + "%";
      const ci = `[${(m.arm_a_ci95[0] * 100).toFixed(1)}%, ${(m.arm_a_ci95[1] * 100).toFixed(1)}%]`;
      mHtml += `<tr><td><strong>${escapeHtml(m.arm_a)}</strong> vs <strong>${escapeHtml(m.arm_b)}</strong></td>` +
        `<td>${m.arm_a_wins} : ${m.arm_b_wins} (${m.total})</td><td>${pct}</td><td>${ci}</td></tr>`;
    }
    mHtml += "</tbody></table>";
    $("res-matchups").innerHTML = mHtml;

    const arms = data.arms || [];
    let tHtml = `<table><thead><tr><th>${tr.colTask}</th><th>${tr.colCat}</th><th>${tr.colTotal}</th>`;
    for (const a of arms) tHtml += `<th>${escapeHtml(a)}</th>`;
    tHtml += "</tr></thead><tbody>";
    for (const row of data.per_task || []) {
      tHtml += `<tr><td><code>${escapeHtml(row.task_id)}</code> · ${escapeHtml(row.title)}</td><td>${escapeHtml(row.category)}</td><td>${row.total_votes}</td>`;
      for (const a of arms) {
        tHtml += `<td>${(row.wins_by_arm && row.wins_by_arm[a]) || 0}</td>`;
      }
      tHtml += "</tr>";
    }
    tHtml += "</tbody></table>";
    $("res-per-task").innerHTML = tHtml;
  }

  function showTab(tab) {
    if (tab === "results") {
      $("view-vote").classList.add("hidden");
      $("view-results").classList.remove("hidden");
      $("btn-view-vote").className = "";
      $("btn-view-results").className = "primary";
      loadResults();
    } else {
      $("view-results").classList.add("hidden");
      $("view-vote").classList.remove("hidden");
      $("btn-view-vote").className = "primary";
      $("btn-view-results").className = "";
    }
  }

  function openZoom(url, label) {
    $("lightbox-img").src = url;
    $("lightbox-cap").textContent = `${label} · ${t().zoomClose}`;
    $("lightbox").classList.remove("hidden");
  }

  $("btn-vote-left").addEventListener("click", () => submitVote("left"));
  $("btn-vote-right").addEventListener("click", () => submitVote("right"));
  $("wrap-left").addEventListener("click", () => ballot && openZoom(ballot.items[currentIdx].left_url, t().labelLeft));
  $("wrap-right").addEventListener("click", () => ballot && openZoom(ballot.items[currentIdx].right_url, t().labelRight));
  $("lightbox").addEventListener("click", () => $("lightbox").classList.add("hidden"));
  $("btn-prev").addEventListener("click", () => { if (currentIdx > 0) { currentIdx--; setStatus("", ""); renderCurrentTask(); } });
  $("btn-next").addEventListener("click", () => { if (ballot && currentIdx < ballot.items.length - 1) { currentIdx++; setStatus("", ""); renderCurrentTask(); } });
  $("btn-view-vote").addEventListener("click", () => showTab("vote"));
  $("btn-view-results").addEventListener("click", () => showTab("results"));
  $("btn-refresh-results").addEventListener("click", () => loadResults());
  $("btn-lang").addEventListener("click", () => {
    lang = lang === "zh" ? "en" : "zh";
    applyLang();
    if (!$("view-results").classList.contains("hidden")) loadResults();
  });

  window.addEventListener("keydown", (ev) => {
    if (ev.key === "Escape") {
      $("lightbox").classList.add("hidden");
      return;
    }
    if (document.activeElement && document.activeElement.tagName === "INPUT") return;
    if ($("view-vote").classList.contains("hidden")) return;
    if (ev.key === "a" || ev.key === "A" || ev.key === "ArrowLeft") {
      ev.preventDefault();
      submitVote("left");
    } else if (ev.key === "d" || ev.key === "D" || ev.key === "ArrowRight") {
      ev.preventDefault();
      submitVote("right");
    }
  });

  applyLang();
  loadBallot();
})();
"""


def make_handler(store: BlindEvalStore) -> type[BaseHTTPRequestHandler]:
    class BlindEvalHandler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def log_message(self, fmt: str, *args: Any) -> None:
            # Suppress raw IP logging to stdout so privacy policy stays consistent
            sys.stderr.write(f"[blind-eval] {fmt % args}\n")

        def _client_ip_hash(self) -> str:
            ip = self.client_address[0] if self.client_address else "unknown"
            if store.trust_proxy:
                xff = self.headers.get("X-Forwarded-For", "").strip()
                if xff:
                    ip = xff.split(",", 1)[0].strip()
                else:
                    xri = self.headers.get("X-Real-IP", "").strip()
                    if xri:
                        ip = xri
            return store.hash_ip(ip)

        def _voter_cookie(self) -> tuple[str, bool]:
            raw_cookie = self.headers.get("Cookie", "")
            if raw_cookie:
                jar = http.cookies.SimpleCookie()
                try:
                    jar.load(raw_cookie)
                except Exception:
                    pass
                morsel = jar.get(COOKIE_NAME)
                if morsel and len(morsel.value) == 32 and all(c in "0123456789abcdef" for c in morsel.value):
                    return morsel.value, False
            return secrets.token_hex(16), True

        def _common_headers(self, content_type: str, length: int, *, set_cookie: str | None = None, extra: dict[str, str] | None = None) -> None:
            self.send_header("Content-Type", content_type)
            self.send_header("Content-Length", str(length))
            self.send_header("X-Content-Type-Options", "nosniff")
            self.send_header("X-Frame-Options", "DENY")
            self.send_header("Referrer-Policy", "no-referrer")
            self.send_header(
                "Content-Security-Policy",
                "default-src 'self'; img-src 'self' data:; style-src 'self' 'unsafe-inline'; script-src 'self'; frame-ancestors 'none'; base-uri 'self'",
            )
            if set_cookie:
                cookie_val = f"{COOKIE_NAME}={set_cookie}; Path=/; HttpOnly; SameSite=Lax; Max-Age=31536000"
                if store.secure_cookie:
                    cookie_val += "; Secure"
                self.send_header("Set-Cookie", cookie_val)
            if extra:
                for k, v in extra.items():
                    self.send_header(k, v)

        def _send_bytes(self, status: int, content_type: str, body: bytes, *, set_cookie: str | None = None, extra: dict[str, str] | None = None) -> None:
            self.send_response(status)
            self._common_headers(content_type, len(body), set_cookie=set_cookie, extra=extra)
            self.end_headers()
            self.wfile.write(body)

        def _send_json(self, status: int, obj: dict[str, Any], *, set_cookie: str | None = None, extra: dict[str, str] | None = None) -> None:
            body = json.dumps(obj, ensure_ascii=False).encode("utf-8")
            hdrs = {"Cache-Control": "no-store"}
            if extra:
                hdrs.update(extra)
            self._send_bytes(status, "application/json; charset=utf-8", body, set_cookie=set_cookie, extra=hdrs)

        def do_GET(self) -> None:
            ip_hash = self._client_ip_hash()
            allowed, retry = store.check_rate_limit(ip_hash, is_vote=False)
            if not allowed:
                self._send_json(
                    HTTPStatus.TOO_MANY_REQUESTS,
                    {"ok": False, "code": "RATE_LIMITED", "error": "Too many requests; please wait."},
                    extra={"Retry-After": str(retry)},
                )
                return

            parsed = urllib.parse.urlsplit(self.path)
            path = parsed.path

            if path in ("/", "/index.html"):
                voter_id, is_new = self._voter_cookie()
                self._send_bytes(
                    HTTPStatus.OK,
                    "text/html; charset=utf-8",
                    INDEX_HTML.encode("utf-8"),
                    set_cookie=voter_id if is_new else None,
                    extra={"Cache-Control": "no-store"},
                )
                return

            if path == "/app.js":
                self._send_bytes(
                    HTTPStatus.OK,
                    "application/javascript; charset=utf-8",
                    APP_JS.encode("utf-8"),
                    extra={"Cache-Control": "no-store"},
                )
                return

            if path == "/healthz":
                self._send_json(HTTPStatus.OK, {"ok": True, "tasks": len(store.tasks), "arms": len(store.arms)})
                return

            if path == "/api/ballot":
                voter_id, is_new = self._voter_cookie()
                ballot = store.get_ballot(voter_id)
                self._send_json(HTTPStatus.OK, ballot, set_cookie=voter_id if is_new else None)
                return

            if path == "/api/results":
                self._send_json(HTTPStatus.OK, store.compute_results())
                return

            if path == "/api/export/votes.jsonl":
                payload = store.export_public_jsonl().encode("utf-8")
                self._send_bytes(
                    HTTPStatus.OK,
                    "application/x-ndjson; charset=utf-8",
                    payload,
                    extra={
                        "Cache-Control": "no-store",
                        "Content-Disposition": 'attachment; filename="ouranix_blind_votes.jsonl"',
                    },
                )
                return

            if path.startswith("/api/img/"):
                raw_tok = path[len("/api/img/"):]
                for ext in (".webp", ".png"):
                    if raw_tok.endswith(ext):
                        raw_tok = raw_tok[:-len(ext)]
                        break
                img_path = store.resolve_image(raw_tok)
                if img_path is None or not img_path.is_file():
                    self._send_json(HTTPStatus.NOT_FOUND, {"ok": False, "code": "IMAGE_NOT_FOUND", "error": "Unknown image token"})
                    return
                ctype = "image/webp" if img_path.suffix.lower() == ".webp" else "image/png"
                self._send_bytes(
                    HTTPStatus.OK,
                    ctype,
                    img_path.read_bytes(),
                    extra={"Cache-Control": "private, max-age=3600"},
                )
                return

            self._send_json(HTTPStatus.NOT_FOUND, {"ok": False, "code": "NOT_FOUND", "error": "Not found"})

        def do_POST(self) -> None:
            ip_hash = self._client_ip_hash()
            parsed = urllib.parse.urlsplit(self.path)
            if parsed.path != "/api/vote":
                self._send_json(HTTPStatus.NOT_FOUND, {"ok": False, "code": "NOT_FOUND", "error": "Not found"})
                return

            try:
                content_len = int(self.headers.get("Content-Length", "0"))
            except ValueError:
                self._send_json(HTTPStatus.BAD_REQUEST, {"ok": False, "code": "BAD_LENGTH", "error": "Invalid Content-Length"})
                return
            if content_len <= 0 or content_len > MAX_BODY_BYTES:
                self._send_json(HTTPStatus.REQUEST_ENTITY_TOO_LARGE, {"ok": False, "code": "BODY_TOO_LARGE", "error": "Invalid body size"})
                return
            # Always drain bounded request body before replying (avoids TCP RST on Windows for 429 responses)
            raw = self.rfile.read(content_len)

            allowed, retry = store.check_rate_limit(ip_hash, is_vote=True)
            if not allowed:
                self._send_json(
                    HTTPStatus.TOO_MANY_REQUESTS,
                    {"ok": False, "code": "RATE_LIMITED", "error": "Too many votes from this IP; please wait."},
                    extra={"Retry-After": str(retry)},
                )
                return

            try:
                body = json.loads(raw.decode("utf-8"))
            except Exception:
                self._send_json(HTTPStatus.BAD_REQUEST, {"ok": False, "code": "BAD_JSON", "error": "Malformed JSON payload"})
                return
            if not isinstance(body, dict):
                self._send_json(HTTPStatus.BAD_REQUEST, {"ok": False, "code": "BAD_JSON", "error": "JSON object required"})
                return

            voter_id, is_new = self._voter_cookie()
            task_id = str(body.get("task_id", "")).strip()
            choice = str(body.get("choice", "")).strip().lower()
            reason = str(body.get("reason", "") or "")

            status, resp = store.record_vote(voter_id, ip_hash, task_id, choice, reason)
            extra = {"Retry-After": "3600"} if status == HTTPStatus.TOO_MANY_REQUESTS else None
            self._send_json(status, resp, set_cookie=voter_id if is_new else None, extra=extra)

    return BlindEvalHandler


def create_server(
    host: str,
    port: int,
    store: BlindEvalStore,
) -> ThreadingHTTPServer:
    handler_cls = make_handler(store)
    ThreadingHTTPServer.allow_reuse_address = True
    return ThreadingHTTPServer((host, port), handler_cls)


def main() -> int:
    ap = argparse.ArgumentParser(description="Ouranix L3 20-Task Blind Evaluation Web Server (Default Port 7861)")
    ap.add_argument("--host", default="0.0.0.0", help="Bind address (default: 0.0.0.0 for one-click LAN/VPS deploy)")
    ap.add_argument("--port", type=int, default=7861, help="Listening HTTP port (default: 7861)")
    ap.add_argument("--suite-dir", default=str(ROOT / "examples" / "tasks" / "suite_v1"), help="Path to 20-task suite_v1")
    ap.add_argument("--runs-dir", default=str(ROOT / "examples" / "eval_runs"), help="Directory containing arm render subfolders")
    ap.add_argument("--data-dir", default=str(ROOT / "blind_eval_data"), help="Directory storing votes.jsonl & IP salt")
    ap.add_argument("--max-ballots-per-ip", type=int, default=2, help="Max distinct browser sessions per IP hash / 24h (default: 2)")
    ap.add_argument("--rate-limit-votes-per-min", type=int, default=30, help="Max POST /api/vote per IP per minute (default: 30)")
    ap.add_argument("--rate-limit-req-per-min", type=int, default=240, help="Max total HTTP requests per IP per minute (default: 240)")
    ap.add_argument("--trust-proxy", action="store_true", help="Honor X-Forwarded-For / X-Real-IP when behind Nginx/Caddy/Cloudflare")
    ap.add_argument("--secure-cookie", action="store_true", help="Mark voter cookie as Secure (enable when serving over HTTPS)")
    args = ap.parse_args()

    store = BlindEvalStore(
        suite_dir=Path(args.suite_dir).resolve(),
        runs_dir=Path(args.runs_dir).resolve(),
        data_dir=Path(args.data_dir).resolve(),
        max_ballots_per_ip=args.max_ballots_per_ip,
        rate_limit_votes_per_min=args.rate_limit_votes_per_min,
        rate_limit_req_per_min=args.rate_limit_req_per_min,
        trust_proxy=args.trust_proxy,
        secure_cookie=args.secure_cookie,
    )
    try:
        server = create_server(args.host, args.port, store)
    except OSError as exc:
        sys.stderr.write(
            f"[ERROR] Failed to bind http://{args.host}:{args.port}/ ({exc}).\n"
            f"        If `ouranix serve` is currently using TCP port {args.port} on this machine, stop it or pass `--port <free-port>`.\n"
        )
        return 1
    shown_host = "127.0.0.1" if args.host in ("0.0.0.0", "::") else args.host
    print(f"[Ouranix L3 Blind Eval] Listening on http://{args.host}:{args.port}/ (local: http://{shown_host}:{args.port}/)")
    print(f"  Tasks loaded      : {len(store.tasks)} frozen tasks ({store.suite_dir})")
    print(f"  Blind arms loaded : {len(store.arms)} arms (names hidden from voters until unblind)")
    print(f"  Anti-abuse guard  : 1 vote/browser/task + salted IP hash (max {store.max_ballots_per_ip} browsers/IP/24h) + {store.rate_limit_votes_per_min} votes/min rate limit")
    print(f"  Vote persistence  : {store.votes_path}")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\n[Ouranix L3 Blind Eval] Shutting down cleanly.")
    finally:
        server.server_close()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
