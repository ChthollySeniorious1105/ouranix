#!/usr/bin/env python3
"""
Ouranix Open-Source Building Corpus Ingestion & Neural Vector Embedding Builder
(`scripts/ingest_building_corpus.py`).

1. Batch-imports open-source Minecraft schematic repositories (`.litematic` / `.schem` /
   `.schematic` / `.nbt` — e.g. Hack337/Minecraft-Schematics, rom1504/minecraft-schematics-dataset,
   or local creator packs) directly into `<ouranix_root>/library/` via Ouranix MCP.
2. Optionally builds dense neural vector embeddings (via local Ollama `bge-m3` / `nomic-embed-text`
   or any OpenAI-compatible `/v1/embeddings` endpoint) for ALL Level-1 blocks, Level-2 micro-details,
   and imported `<root>/library/` assets into `<ouranix_root>/library/custom_embeddings.json`, which
   Ouranix automatically hot-loads alongside its built-in offline 336-dim bilingual hybrid vector engine!

Usage:
  # Import an open-source schematic folder into Ouranix library:
  python scripts/ingest_building_corpus.py --port 7860 --import-dir ./Minecraft-Schematics --category structure --tags medieval,open_source

  # Build neural embeddings using local Ollama (bge-m3 / nomic-embed-text) or OpenAI-compatible API:
  set EMBED_BASE_URL=http://127.0.0.1:11434/v1
  set EMBED_MODEL=bge-m3
  python scripts/ingest_building_corpus.py --port 7860 --build-embeddings --out library/custom_embeddings.json
"""

from __future__ import annotations

import argparse
import json
import os
import pathlib
import sys
import urllib.request
from typing import Any


def mcp_call(base_url: str, tool: str, arguments: dict[str, Any], rid: int = 1) -> dict[str, Any]:
    body = json.dumps({
        "jsonrpc": "2.0",
        "id": rid,
        "method": "tools/call",
        "params": {"name": tool, "arguments": arguments},
    }).encode("utf-8")
    req = urllib.request.Request(
        f"{base_url.rstrip('/')}/mcp",
        data=body,
        headers={"Content-Type": "application/json"},
    )
    with urllib.request.urlopen(req, timeout=120) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    if "error" in data:
        raise RuntimeError(f"MCP error: {data['error']}")
    txt = [c["text"] for c in data["result"]["content"] if c.get("type") == "text"][0]
    return json.loads(txt)


def fetch_embeddings(api_base: str, api_key: str, model: str, texts: list[str]) -> list[list[float]]:
    body = json.dumps({"model": model, "input": texts}).encode("utf-8")
    headers = {"Content-Type": "application/json"}
    if api_key:
        headers["Authorization"] = f"Bearer {api_key}"
    req = urllib.request.Request(f"{api_base.rstrip('/')}/embeddings", data=body, headers=headers)
    with urllib.request.urlopen(req, timeout=120) as resp:
        data = json.loads(resp.read().decode("utf-8"))
    return [row["embedding"] for row in sorted(data["data"], key=lambda x: x["index"])]


def main() -> int:
    ap = argparse.ArgumentParser(description="Ingest open-source MC schematic corpora & build neural embeddings for Ouranix")
    ap.add_argument("--port", type=int, default=7860)
    ap.add_argument("--import-dir", default="", help="Directory of .litematic/.schem/.schematic/.nbt files to import into library")
    ap.add_argument("--category", default="structure", help="Category for imported schematics")
    ap.add_argument("--tree-path", default="", help="Optional multi-level asset tree_path (e.g. buildings/east_asian/pagodas)")
    ap.add_argument("--tags", default="open_source", help="Comma-separated tags for imported schematics")
    ap.add_argument("--build-embeddings", action="store_true", help="Compute neural embeddings into custom_embeddings.json")
    ap.add_argument("--out", default="library/custom_embeddings.json")
    ap.add_argument("--batch-size", type=int, default=32)
    args = ap.parse_args()

    base_url = f"http://127.0.0.1:{args.port}"

    if args.import_dir:
        src = pathlib.Path(args.import_dir).resolve()
        if not src.exists():
            print(f"[ERROR] import-dir does not exist: {src}", file=sys.stderr)
            return 2
        imp_args: dict[str, Any] = {
            "action": "import_file",
            "path": str(src),
            "category": args.category,
            "tags": [t.strip() for t in args.tags.split(",") if t.strip()],
        }
        if args.tree_path.strip():
            imp_args["tree_path"] = args.tree_path.strip()
        res = mcp_call(base_url, "ouranix_template", imp_args, rid=1)
        print(f"[IMPORT] Imported {res.get('imported_count', 0)} open-source builds into Ouranix library.")

    if args.build_embeddings:
        api_base = os.environ.get("EMBED_BASE_URL", os.environ.get("OPENAI_BASE_URL", "http://127.0.0.1:11434/v1"))
        api_key = os.environ.get("EMBED_API_KEY", os.environ.get("OPENAI_API_KEY", ""))
        model = os.environ.get("EMBED_MODEL", "bge-m3")

        docs: list[tuple[str, str]] = []
        rid_seq = 2
        # 1. ALL Level-1 blocks (paginated via offset!)
        off = 0
        while True:
            l1 = mcp_call(base_url, "ouranix_list_mod_blocks", {"scope": "all", "limit": 200, "offset": off}, rid=rid_seq)
            rid_seq += 1
            batch_b = l1.get("blocks", [])
            if not batch_b:
                break
            for b in batch_b:
                txt = f"{b['id']} {b.get('name_zh','')} {b.get('name_en','')} {b.get('visual','')} {json.dumps(b.get('metaphors',[]), ensure_ascii=False)}"
                docs.append((b["id"], txt))
            off += len(batch_b)
            if off >= int(l1.get("total_matched", off)) or len(batch_b) < 200:
                break
        # 2. ALL Level-2 micro-details (paginated via offset!)
        off = 0
        while True:
            l2 = mcp_call(base_url, "ouranix_template", {"action": "search_details", "limit": 100, "offset": off}, rid=rid_seq)
            rid_seq += 1
            batch_d = l2.get("details", [])
            if not batch_d:
                break
            for d in batch_d:
                txt = f"{d['id']} {d['name_zh']} {d['name_en']} {d['tree_path']} {d['scale']} {d.get('mount','floor')} {' '.join(d.get('styles',[]))} {d.get('description_zh','')}"
                docs.append((f"detail:{d['id']}", txt))
            off += len(batch_d)
            if off >= int(l2.get("total_matched", off)) or len(batch_d) < 100:
                break
        # 3. ALL Persistent library assets (paginated via offset!)
        off = 0
        while True:
            lib = mcp_call(base_url, "ouranix_template", {"action": "search", "limit": 100, "offset": off}, rid=rid_seq)
            rid_seq += 1
            batch_a = lib.get("assets", [])
            if not batch_a:
                break
            for a in batch_a:
                txt = f"{a['id']} {a['name']} {a.get('tree_path', a['category'])} {a['category']} {' '.join(a.get('tags',[]))} {a.get('description','')} {' '.join(a.get('palette_summary',[]))}"
                docs.append((f"asset:{a['id']}", txt))
            off += len(batch_a)
            if off >= int(lib.get("total_library", off)) or len(batch_a) < 100:
                break

        print(f"[EMBED] Computing {model} neural embeddings for {len(docs)} documents via {api_base}...")
        vectors: dict[str, list[float]] = {}
        dim = 0
        for i in range(0, len(docs), args.batch_size):
            batch = docs[i : i + args.batch_size]
            embs = fetch_embeddings(api_base, api_key, model, [t for _, t in batch])
            for (k, _), vec in zip(batch, embs):
                if not dim:
                    dim = len(vec)
                vectors[k] = [round(float(x), 5) for x in vec]
        out_p = pathlib.Path(args.out)
        out_p.parent.mkdir(parents=True, exist_ok=True)
        out_p.write_text(json.dumps({"model": model, "dim": dim, "vectors": vectors}, ensure_ascii=False), encoding="utf-8")
        print(f"[DONE] Saved {len(vectors)} {dim}-dim neural embeddings -> {out_p}")

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
