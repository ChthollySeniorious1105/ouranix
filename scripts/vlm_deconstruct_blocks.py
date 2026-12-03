#!/usr/bin/env python3
"""
Ouranos Offline VLM Batch Block Deconstruction Tool (`scripts/vlm_deconstruct_blocks.py`, v1.0.7 Hardened).

Uses Ouranos's own `ouranos_list_mod_blocks` + `ouranos_capture_camera(preset='render_block_states')`
to export crisp 256x256 3D renders + per-face atlas strips for visually unique vanilla & modded blocks,
then optionally calls ANY OpenAI-compatible Vision-Language Model (Gemini / OpenAI / OpenRouter /
Ollama / vLLM) to generate scale-aware visual affordances & single-face reuse metaphors into:
    `<ouranos_root>/library/custom_affordances.json`

v1.0.7 Reliability & Validation Features:
- `--resume`: loads existing `--out` JSON (per-entry tolerant!) and skips already-processed block IDs.
- Incremental atomic flush every 10 entries (`.tmp` -> `os.replace`) + graceful Ctrl-C save so zero work is lost.
- Exponential backoff retry (`--max-retries`, default 4) with jitter on HTTP 429 / 5xx / timeout / parse failures.
- Strict `tree_path` legal-node validation (auto-snaps valid tail shorthands & drops hallucinated paths).

Usage:
  # 1. Export visual cards + manifest only (dry-run, zero API cost):
  python scripts/vlm_deconstruct_blocks.py --port 7860 --scope vanilla --limit 60 --export-only

  # 2. Run full resumable VLM deconstruction with any OpenAI-compatible Vision endpoint:
  set OPENAI_BASE_URL=https://api.openai.com/v1
  set OPENAI_API_KEY=sk-...
  set VLM_MODEL=gpt-4o-mini
  python scripts/vlm_deconstruct_blocks.py --port 7860 --scope all --non-full-only --resume --out library/custom_affordances.json
"""

from __future__ import annotations

import argparse
import base64
import json
import os
import pathlib
import random
import sys
import time
import urllib.error
import urllib.request
from typing import Any


# Canonical Level-1 taxonomy paths mirroring `src/affordance.rs::taxonomy_label`
VALID_TREE_PATHS: set[str] = {
    "by_role/structural/column_base",
    "by_role/structural/column_shaft",
    "by_role/structural/corbel_bracket",
    "by_role/structural/arch_trim",
    "by_role/structural/railing_grille",
    "by_role/structural/roof_finial",
    "by_role/structural/chimney_cap",
    "by_role/surface_face/empty_shelf",
    "by_role/surface_face/wood_panel",
    "by_role/surface_face/metal_plate_vent",
    "by_role/surface_face/parquet_tile",
    "by_role/surface_face/woven_mat",
    "by_role/surface_face/carved_relief",
    "by_role/lighting_heat/hanging_lamp",
    "by_role/lighting_heat/standing_lamp",
    "by_role/lighting_heat/hearth_glow",
    "by_role/furniture_prop/seat_surface",
    "by_role/furniture_prop/table_top",
    "by_role/furniture_prop/container_basin",
    "by_role/furniture_prop/reading_desk",
    "by_role/mechanical_industrial/wheel_pulley",
    "by_role/mechanical_industrial/pipe_rod",
    "by_role/mechanical_industrial/valve_switch",
    "by_role/mechanical_industrial/gauge_panel",
    "by_role/nature_organic/foliage_moss",
    "by_role/nature_organic/crystal_spike",
    "by_shape/full_cube/uniform",
    "by_shape/full_cube/layered",
    "by_shape/full_cube/directional",
    "by_shape/full_cube/pillar_axis",
    "by_shape/partial_solid/half_slab",
    "by_shape/partial_solid/stair_step",
    "by_shape/partial_solid/thin_panel",
    "by_shape/partial_solid/thin_mat",
    "by_shape/slender_linear/wall_post",
    "by_shape/slender_linear/thin_rod",
    "by_shape/slender_linear/grate_pane",
    "by_shape/sculpted_object/waisted_pedestal",
    "by_shape/sculpted_object/wheel_bracket",
    "by_shape/sculpted_object/hollow_basin",
    "by_shape/sculpted_object/hanging_body",
    "by_shape/sculpted_object/stand_cluster",
    "by_face/empty_shelf",
    "by_face/wood_panel",
    "by_face/metal_vent",
    "by_face/parquet_tile",
    "by_face/woven_mat",
    "by_face/carved_relief",
    "by_face/distinct_top_bottom",
    "by_color/warm_wood/light",
    "by_color/warm_wood/mid",
    "by_color/warm_wood/dark",
    "by_color/stone_neutral/white",
    "by_color/stone_neutral/light_gray",
    "by_color/stone_neutral/dark_slate",
    "by_color/stone_neutral/black",
    "by_color/copper_metal/gold_brass",
    "by_color/copper_metal/copper_orange",
    "by_color/copper_metal/oxidized_teal",
    "by_color/terracotta_brick",
    "by_color/foliage_green",
    "by_color/accent_vivid",
    "by_scale/micro",
    "by_scale/standard",
    "by_scale/grand",
}

_TAIL_TO_VALID: dict[str, str] = {}
for _p in sorted(VALID_TREE_PATHS):
    _tail = _p.rsplit("/", 1)[-1]
    # Prefer `by_role/` when a tail appears under multiple dimensions
    if _tail not in _TAIL_TO_VALID or _p.startswith("by_role/"):
        _TAIL_TO_VALID[_tail] = _p


VLM_SYSTEM_PROMPT = """You are a Master Minecraft Architectural Deconstructor.
Given a crisp 3D render of a Minecraft block (and its top/side/bottom face colors/patterns),
strip away its literal game-mechanics name and analyze its PURE VISUAL & GEOMETRIC AFFORDANCES
for architectural detailing across 3 building scales:
- micro (1:1 interior/cottage, 1-2 blocks)
- standard (1.5:1 townhouse/courtyard, 2-4 blocks)
- grand (3:1+ cathedral/palace, monumental texture)

Return STRICT JSON (no markdown fences) matching:
{
  "id": "minecraft:...",
  "name_zh": "...",
  "shape_archetype": "wheel_bracket|waisted_pedestal|thin_rod|wall_post|thin_panel|hollow_basin|hanging_body|stair_step|half_slab|grate_pane|thin_mat|pillar_axis|full_cube_directional|full_cube_layered|full_cube_uniform|stand_cluster",
  "exposed_face_tips": [
    {"face": "top|bottom|side|back|front", "state": "example_blockstate", "metaphor_zh": "...", "metaphor_en": "...", "fits_scale": "micro|standard|grand"}
  ],
  "metaphors": [
    {"role": "corbel_bracket|column_base|column_shaft|arch_trim|railing_grille|roof_finial|chimney_cap|empty_shelf|wood_panel|metal_plate_vent|parquet_tile|woven_mat|carved_relief|hanging_lamp|standing_lamp|hearth_glow|seat_surface|table_top|container_basin|reading_desk|wheel_pulley|pipe_rod|valve_switch|gauge_panel|foliage_moss|crystal_spike",
     "label_zh": "...", "label_en": "...", "scale": "micro|standard", "fits_span": "1x1..2x2"}
  ],
  "tree_paths": ["by_role/..."],
  "tags": ["..."]
}"""


def validate_and_sanitize_tree_paths(raw_paths: Any) -> tuple[list[str], list[str]]:
    """Validate VLM-returned `tree_paths` against Ouranos's canonical taxonomy.
    Returns `(cleaned_valid_paths, dropped_invalid_paths)`.
    """
    if not isinstance(raw_paths, list):
        return [], []
    cleaned: list[str] = []
    dropped: list[str] = []
    seen: set[str] = set()
    for item in raw_paths:
        if not isinstance(item, str):
            continue
        norm = item.strip().strip("/").lower()
        if not norm:
            continue
        if norm in VALID_TREE_PATHS:
            resolved = norm
        else:
            tail = norm.rsplit("/", 1)[-1]
            resolved = _TAIL_TO_VALID.get(tail, "")
        if resolved:
            if resolved not in seen:
                seen.add(resolved)
                cleaned.append(resolved)
        else:
            dropped.append(item)
    return cleaned, dropped


def sanitize_patch(patch: Any, block_id: str) -> tuple[dict[str, Any], list[str]]:
    """Normalize & validate a VLM affordance JSON patch before persistence."""
    if not isinstance(patch, dict):
        raise ValueError("VLM response is not a JSON object")
    clean_paths, dropped_paths = validate_and_sanitize_tree_paths(patch.get("tree_paths", []))
    out: dict[str, Any] = {
        "id": block_id,
        "name_zh": patch.get("name_zh") if isinstance(patch.get("name_zh"), str) else None,
        "shape_archetype": patch.get("shape_archetype") if isinstance(patch.get("shape_archetype"), str) else None,
        "exposed_face_tips": [],
        "metaphors": [],
        "tree_paths": clean_paths,
        "tags": [str(t).strip().lower() for t in patch.get("tags", []) if isinstance(t, str) and t.strip()]
        if isinstance(patch.get("tags"), list)
        else [],
    }
    if isinstance(patch.get("exposed_face_tips"), list):
        for tip in patch["exposed_face_tips"]:
            if isinstance(tip, dict) and all(isinstance(tip.get(k), str) for k in ("face", "state", "metaphor_zh", "metaphor_en")):
                out["exposed_face_tips"].append({
                    "face": tip["face"].strip().lower(),
                    "state": tip["state"].strip(),
                    "metaphor_zh": tip["metaphor_zh"].strip(),
                    "metaphor_en": tip["metaphor_en"].strip(),
                    "fits_scale": str(tip.get("fits_scale") or "micro|standard").strip().lower(),
                })
    if isinstance(patch.get("metaphors"), list):
        for m in patch["metaphors"]:
            if isinstance(m, dict) and all(isinstance(m.get(k), str) for k in ("role", "label_zh", "label_en")):
                out["metaphors"].append({
                    "role": m["role"].strip().lower(),
                    "label_zh": m["label_zh"].strip(),
                    "label_en": m["label_en"].strip(),
                    "scale": str(m.get("scale") or "micro|standard").strip().lower(),
                    "fits_span": str(m.get("fits_span") or "1x1").strip(),
                })
    return out, dropped_paths


def load_existing_tolerant(out_path: pathlib.Path) -> dict[str, dict[str, Any]]:
    """Load existing output JSON per-entry tolerantly so one bad record never breaks `--resume`."""
    existing: dict[str, dict[str, Any]] = {}
    if not out_path.is_file():
        return existing
    try:
        raw = json.loads(out_path.read_text(encoding="utf-8"))
    except Exception as exc:
        print(f"[WARN] Could not parse existing {out_path}: {exc}; starting fresh.", file=sys.stderr)
        return existing
    items = raw.get("entries", []) if isinstance(raw, dict) else (raw if isinstance(raw, list) else [])
    for i, item in enumerate(items):
        if isinstance(item, dict) and isinstance(item.get("id"), str) and item["id"].strip():
            existing[item["id"].strip().lower()] = item
        else:
            print(f"[WARN] Skipping malformed existing entry #{i} in {out_path}", file=sys.stderr)
    return existing


def flush_atomic(out_path: pathlib.Path, existing: dict[str, dict[str, Any]]) -> None:
    """Atomically write checkpoint JSON via `.tmp` + `os.replace`."""
    out_path.parent.mkdir(parents=True, exist_ok=True)
    tmp_path = out_path.with_suffix(out_path.suffix + ".tmp")
    payload = json.dumps({"entries": list(existing.values())}, ensure_ascii=False, indent=2)
    tmp_path.write_text(payload, encoding="utf-8")
    os.replace(tmp_path, out_path)


def mcp_call(base_url: str, tool: str, arguments: dict[str, Any], rid: int = 1) -> list[dict[str, Any]]:
    payload = json.dumps({
        "jsonrpc": "2.0",
        "id": rid,
        "method": "tools/call",
        "params": {"name": tool, "arguments": arguments},
    }).encode("utf-8")
    req = urllib.request.Request(
        f"{base_url.rstrip('/')}/mcp",
        data=payload,
        headers={"Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=60) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    if "error" in data:
        raise RuntimeError(f"MCP error for {tool}: {data['error']}")
    return data["result"]["content"]


def call_vlm_with_retry(
    api_base: str,
    api_key: str,
    model: str,
    block_meta: dict[str, Any],
    png_b64: str,
    max_retries: int = 4,
    base_delay: float = 1.0,
) -> dict[str, Any]:
    """Call OpenAI-compatible VLM endpoint with exponential backoff + jitter."""
    user_text = (
        f"Block ID: {block_meta['id']}\n"
        f"Current visual summary: {block_meta.get('visual', '')}\n"
        f"Faces: {json.dumps(block_meta.get('faces', {}), ensure_ascii=False)}\n"
        "Deconstruct its scale-tagged real-world architectural metaphors & any hidden single-face uses."
    )
    body = json.dumps({
        "model": model,
        "temperature": 0.2,
        "response_format": {"type": "json_object"},
        "messages": [
            {"role": "system", "content": VLM_SYSTEM_PROMPT},
            {
                "role": "user",
                "content": [
                    {"type": "text", "text": user_text},
                    {"type": "image_url", "image_url": {"url": f"data:image/png;base64,{png_b64}"}},
                ],
            },
        ],
    }).encode("utf-8")

    last_exc: Exception | None = None
    attempts = max(1, max_retries + 1)
    for attempt in range(attempts):
        req = urllib.request.Request(
            f"{api_base.rstrip('/')}/chat/completions",
            data=body,
            headers={
                "Content-Type": "application/json",
                "Authorization": f"Bearer {api_key}",
            },
        )
        try:
            with urllib.request.urlopen(req, timeout=90) as resp:
                out = json.loads(resp.read().decode("utf-8"))
            txt = out["choices"][0]["message"]["content"].strip()
            if txt.startswith("```"):
                txt = txt.strip("`").split("\n", 1)[-1]
            return json.loads(txt)
        except urllib.error.HTTPError as exc:
            last_exc = exc
            # Do not waste retries on non-transient 4xx auth/bad-request errors (except 429 rate-limit!)
            if 400 <= exc.code < 500 and exc.code != 429:
                raise
        except Exception as exc:
            last_exc = exc

        if attempt + 1 < attempts:
            delay = base_delay * (2 ** attempt) + random.uniform(0.0, 0.4 * base_delay)
            print(
                f"    [RETRY {attempt + 1}/{max_retries}] {block_meta['id']} failed ({last_exc}); sleeping {delay:.1f}s...",
                file=sys.stderr,
            )
            time.sleep(delay)

    assert last_exc is not None
    raise last_exc


def main() -> int:
    ap = argparse.ArgumentParser(description="Resumable batch VLM block visual affordance deconstructor for Ouranos")
    ap.add_argument("--port", type=int, default=7860, help="Running Ouranos MCP server port")
    ap.add_argument("--scope", choices=["vanilla", "mod", "all"], default="all")
    ap.add_argument("--tree-path", default="", help="Optional Level-1 tree_path subset")
    ap.add_argument("--non-full-only", action="store_true", help="Only process sculpted/slender non-full blocks")
    ap.add_argument("--limit", type=int, default=120, help="Max blocks to process")
    ap.add_argument("--export-dir", default="exports/vlm_cards", help="Directory to save rendered PNG cards")
    ap.add_argument("--out", default="library/custom_affordances.json", help="Output JSON hot-loaded by Ouranos")
    ap.add_argument("--export-only", action="store_true", help="Only export renders + manifest without calling VLM")
    ap.add_argument("--resume", action="store_true", help="Skip block IDs already present in --out JSON")
    ap.add_argument("--flush-every", type=int, default=10, help="Atomic checkpoint flush interval (default: 10)")
    ap.add_argument("--max-retries", type=int, default=4, help="Max exponential backoff retries per VLM call (default: 4)")
    args = ap.parse_args()

    out_path = pathlib.Path(args.out)
    existing = load_existing_tolerant(out_path)
    if args.resume and existing:
        print(f"[RESUME] Loaded {len(existing)} already-completed entries from {out_path}")

    base_url = f"http://127.0.0.1:{args.port}"
    query_args: dict[str, Any] = {
        "scope": args.scope,
        "non_full_only": args.non_full_only,
        "limit": args.limit,
        "offset": 0,
    }
    if args.tree_path:
        query_args["tree_path"] = args.tree_path

    res_txt = mcp_call(base_url, "ouranos_list_mod_blocks", query_args, 1)[0]["text"]
    catalog = json.loads(res_txt)
    blocks = catalog.get("blocks", [])
    print(f"[INFO] Retrieved {len(blocks)} candidate blocks (total matched={catalog.get('total_matched')})")
    if not blocks:
        return 0

    if args.resume and existing:
        pending = [b for b in blocks if b["id"].strip().lower() not in existing]
        skipped = len(blocks) - len(pending)
        if skipped:
            print(f"[RESUME] Skipping {skipped} already-deconstructed blocks; {len(pending)} remaining.")
        blocks = pending
        if not blocks:
            print("[DONE] All requested blocks are already present in output file.")
            return 0

    export_dir = pathlib.Path(args.export_dir)
    export_dir.mkdir(parents=True, exist_ok=True)

    # Render in batches of 16 via Ouranos GPU 2x RGSS transparent block renderer
    rendered_b64: dict[str, str] = {}
    for i in range(0, len(blocks), 16):
        batch = blocks[i : i + 16]
        states = [b["id"] for b in batch]
        content = mcp_call(
            base_url,
            "ouranos_capture_camera",
            {"preset": "render_block_states", "states": states, "tile_size": 256},
            rid=10 + i,
        )
        imgs = [c["data"] for c in content if c.get("type") == "image"]
        if imgs:
            sheet_path = export_dir / f"sheet_{i:04d}.png"
            sheet_path.write_bytes(base64.b64decode(imgs[0]))
            for idx_b, b in enumerate(batch):
                if not args.export_only:
                    one = mcp_call(
                        base_url,
                        "ouranos_capture_camera",
                        {"preset": "render_block_states", "states": [b["id"]], "tile_size": 256},
                        rid=1000 + i + idx_b,
                    )
                    one_imgs = [c["data"] for c in one if c.get("type") == "image"]
                    if one_imgs:
                        rendered_b64[b["id"]] = one_imgs[0]
                        safe_fn = b["id"].replace(":", "__") + ".png"
                        (export_dir / safe_fn).write_bytes(base64.b64decode(one_imgs[0]))
    print(f"[INFO] Exported visual cards to {export_dir}")

    if args.export_only:
        manifest_path = export_dir / "blocks_manifest.json"
        manifest_path.write_text(json.dumps(blocks, ensure_ascii=False, indent=2), encoding="utf-8")
        print(f"[DONE] Export-only mode finished. Manifest saved to {manifest_path}")
        return 0

    api_base = os.environ.get("OPENAI_BASE_URL", "https://api.openai.com/v1")
    api_key = os.environ.get("OPENAI_API_KEY", "")
    model = os.environ.get("VLM_MODEL", "gpt-4o-mini")
    if not api_key:
        print("[ERROR] Set OPENAI_API_KEY (and optional OPENAI_BASE_URL / VLM_MODEL) or pass --export-only.", file=sys.stderr)
        return 2

    flush_interval = max(1, args.flush_every)
    newly_written = 0
    try:
        for b in blocks:
            bid = b["id"].strip().lower()
            b64 = rendered_b64.get(b["id"])
            if not b64:
                continue
            try:
                raw_patch = call_vlm_with_retry(
                    api_base, api_key, model, b, b64, max_retries=args.max_retries
                )
                clean_patch, dropped_paths = sanitize_patch(raw_patch, bid)
                if dropped_paths:
                    print(f"  [SANITIZE] {bid}: dropped invalid tree_paths={dropped_paths}", file=sys.stderr)
                existing[bid] = clean_patch
                newly_written += 1
                print(
                    f"  [OK] {bid} -> {len(clean_patch['metaphors'])} metaphors, "
                    f"{len(clean_patch['exposed_face_tips'])} face_tips, {len(clean_patch['tree_paths'])} tree_paths"
                )
                if newly_written % flush_interval == 0:
                    flush_atomic(out_path, existing)
                    print(f"  [CHECKPOINT] Flushed {len(existing)} entries -> {out_path}")
            except Exception as exc:
                print(f"  [WARN] {bid} failed after retries: {exc}", file=sys.stderr)
    except KeyboardInterrupt:
        print("\n[INTERRUPT] Saving partial progress before exit...", file=sys.stderr)
        flush_atomic(out_path, existing)
        return 130

    flush_atomic(out_path, existing)
    print(f"[DONE] Wrote {len(existing)} VLM-enriched block affordances (+{newly_written} new) -> {out_path}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
