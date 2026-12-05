# Security Policy

## Default Threat Model (Local-Only by Default)

Ouranix runs a local HTTP/MCP server (`:7860`) and an optional Pure-TCP NDJSON server (`:7861`) that read and mutate voxel worlds, projects, and export files. Because local servers are common targets for browser-based **CSRF** and **DNS Rebinding** attacks, Ouranix enforces strict local-only access by default:

1. **Loopback Binding**: `ouranix serve` binds to `127.0.0.1` by default.
2. **Host Header Verification (Anti-DNS-Rebinding)**: Requests whose `Host` header is empty, malformed, or not an exact loopback address (`127.0.0.1`, `localhost`, or `::1` — subdomains such as `*.localhost` are rejected) are rejected with `403 Forbidden`.
3. **Origin Verification & Non-Wildcard CORS (Anti-CSRF)**: Ouranix never returns `Access-Control-Allow-Origin: *`. Browser requests from non-local origins are rejected with `403 Forbidden`. Even when `--allow-remote` is passed without `--auth-token`, Ouranix emits a loud startup warning and **still blocks arbitrary third-party cross-origin browser requests** (permitting only loopback or same-origin `Host` requests until `--auth-token` is configured).
4. **Browser Hardening Headers & Strict Offline CSP**: Every HTTP response sets `Content-Security-Policy` (locking scripts/styles/connections to `'self'` with `object-src 'none'`, `base-uri 'self'`, `frame-ancestors 'none'`), `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, and `Referrer-Policy: no-referrer`. Dynamic fields rendered in Ouranix Studio (`web/js/studio.js`) are HTML-escaped via `escHtml`.
5. **Operation, Upload & TCP Resource Limits**: Destructive or high-volume voxel operations (`fill_box`, `voxel_box`, `replace_blocks`, `voxel_ring`, OVOX binary voxel streams) validate coordinate overflow and cap maximum per-call volumes; heavy upload endpoints (`api_voxel_bin`, `api_import_schematic`, `api_inspect_schematic_header`, `api_import_mod`) enforce 256 MiB caps and parse payloads off-lock in `spawn_blocking`; Pure-TCP (`:7861`) enforces bounded `take(4 MiB)` line reading, `300s` idle / `30s` write timeouts, and a `Semaphore(64)` concurrent connection limit.
6. **Panic Isolation & Poison-Free Locks**: Release builds use `panic = "unwind"` with global panic-recovery boundaries on HTTP/MCP and Pure-TCP handlers, and all shared engine locks use `parking_lot::{RwLock, Mutex}` (non-poisoning). Panic details are logged only to server `stderr` — clients receive a generic error (`500` / `INTERNAL_PANIC_RECOVERED`) without leaking internal paths or panic payloads.

## Enabling Non-Local / Remote Access Safely

If you intentionally want to access Ouranix from another machine on your LAN, VPN, or remote host, start the server with **`--allow-remote`** and pair it with **`--auth-token`** (or `OURANIX_AUTH_TOKEN`):

```bash
ouranix serve --allow-remote --auth-token "your-strong-random-secret"
```

When `--allow-remote` is active:
- If `--host` is still the default `127.0.0.1`, it automatically upgrades to `0.0.0.0` (override explicitly with `--host <IP>` if binding to a single interface).
- If `--auth-token` is omitted, Ouranix prints a prominent `[SECURITY WARNING]` on `stderr` and continues blocking third-party cross-origin browser requests.
- When `--auth-token` is set, all `/mcp`, `/sse`, `/api/*`, `/ws`, and Pure-TCP `:7861` traffic requires authentication:
  - **HTTP / MCP clients**: `Authorization: Bearer <TOKEN>` or `X-Ouranix-Token: <TOKEN>`
  - **Ouranix Studio Browser UI**:
    - Recommended (zero URL exposure): `POST /api/auth/session` with JSON body `{"token":"<TOKEN>"}` to establish the `HttpOnly; SameSite=Lax` cookie;
    - Or visit `http://<HOST>:7860/?token=<TOKEN>` once — Ouranix immediately sets the `HttpOnly; SameSite=Lax` cookie and returns a `303 See Other` (`Cache-Control: no-store`) redirect to `/` so `?token=` never remains in the URL bar, history, or `Referer` header.
  - **Pure-TCP Weak Mode (`:7861`)**: Pass `token="..."` to `OuranixTCP(...)` or `--token "..."` to `ouranix tcp` (sends `{"op":"auth","token":"..."}`).

> **Recommendation**: Never expose `--allow-remote` directly to the public internet without TLS (e.g., via a reverse proxy or VPN such as WireGuard/Tailscale) and a strong `--auth-token`.

## Reporting a Vulnerability

If you discover a security vulnerability (path traversal, auth bypass, DoS/OOM vector, or unsafe deserialization), please report it privately to the repository maintainer via GitHub Security Advisories or direct issue contact before public disclosure.
