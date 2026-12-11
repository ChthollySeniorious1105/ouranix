# Archived `?profile=weak` Fixtures (Eval-Only)

The public `?profile=weak` HTTP/SSE/CLI profile has been **retired** and now returns **HTTP `410 Gone`** with a migration payload.

## Migration

| Former `?profile=weak` usage | Current replacement |
| --- | --- |
| `http://127.0.0.1:7860/mcp?profile=weak` | Default `http://127.0.0.1:7860/mcp` (`progressive`, 14 core tools + `ouranix_discover_tools`) + [`skills/ouranix_weak/SKILL.md`](../../../skills/ouranix_weak/SKILL.md) |
| `start_ouranix_weak.*` | Removed (along with `start_ouranix.*` wrappers); launch `ouranix.exe` / `./ouranix` directly |
| Scripted / benchmark weak-model arm | Keep using **Pure-TCP** `127.0.0.1:7861` (`scripts/ouranix_tcp.py` / `ouranix tcp`) — transport kept intact for scripted and eval workflows |

## What lives here

- `weak_tools_manifest.json` — the archived 14-tool schema previously served by `weak_tools_manifest()` for historical benchmark comparison and schema regression checks.
- `weak_model_http_mcp.json` / `weak_model_sse_mcp.json` — archived legacy client config snippets moved out of `configs/`.
- `test_weak_profile_fixture.py` — benchmark fixture tests moved out of the main runtime test suite.
