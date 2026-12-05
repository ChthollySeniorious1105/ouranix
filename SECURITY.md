# Security Policy

## Default Threat Model (Local-Only by Default)

Ouranix runs a local HTTP/MCP server (`:7860`) and an optional Pure-TCP NDJSON server (`:7861`) that read and mutate voxel worlds, projects, and export files. Because local servers are common targets for browser-based **CSRF** and **DNS Rebinding** attacks, Ouranix enforces strict local-only access by default:

1. **Loopback Binding**: `ouranix serve` binds to `127.0.0.1` by default.
2. **Host Header Verification (Anti-DNS-Rebinding)**: Requests whose `Host` header is empty, malformed, or not an exact loopback address (`127.0.0.1`, `localhost`, or `::1` — subdomains such as `*.localhost` are rejected) are rejected with `403 Forbidden`.
3. **Origin Verification & Non-Wildcard CORS (Anti-CSRF)**: Ouranix never returns `Access-Control-Allow-Origin: *`. Browser requests from non-local origins are rejected with `403 Forbidden`. Even when `--allow-remote` is passed without `--auth-token`, Ouranix emits a loud startup warning and **still blocks arbitrary third-party cross-origin browser requests** (permitting only loopback or same-origin `Host` requests until `--auth-token` is configured).
4. **Browser Hardening Headers & Strict Offline CSP**: Every HTTP response sets `Content-Security-Policy` (locking scripts/styles/connections to `'self'` with `object-src 'none'`, `base-uri 'self'`, `frame-ancestors 'none'`), `X-Content-Type-Options: nosniff`, `X-Frame-Options: DENY`, and `Referrer-Policy: no-referrer`. Dynamic fields rendered in Ouranix Studio (`web/js/studio.js`) are HTML-escaped via `escHtml`.
5. **Operation, Upload, Decompression & Image Limits (`src/io_guard.rs`)**: Destructive or high-volume voxel operations (`fill_box`, `voxel_box`, `replace_blocks`, `voxel_ring`, OVOX binary voxel streams) validate coordinate overflow and cap maximum per-call volumes; heavy upload endpoints (`api_voxel_bin`, `api_import_schematic`, `api_inspect_schematic_header`, `api_import_mod`) enforce 256 MiB caps and parse payloads off-lock in `spawn_blocking`; all gzip/zlib/ZIP decoders enforce hard per-entry and cumulative decompression byte caps (`take(limit + 1)`) plus `MAX_NBT_DEPTH = 64` and Rhai `set_max_operations`; all untrusted image decoders enforce `image::Limits` (`max_image_width`, `max_image_height`, `max_alloc`) before pixel buffer allocation; Pure-TCP (`:7861`) enforces bounded `take(4 MiB)` line reading, `300s` idle / `30s` write timeouts, and a `Semaphore(64)` concurrent connection limit.
6. **Windows & POSIX Path Confinement (`src/io_guard.rs`)**: All file-serving, download, library, and resource-pack endpoints reject path separators, `..`, NTFS Alternate Data Streams (`:`), trailing dots/spaces, Windows reserved device names (`CON`, `PRN`, `AUX`, `NUL`, `COM1..9`, `LPT1..9`), and symlinks (`symlink_metadata`), and verify `canonicalize()` containment after normalizing Windows `\\?\` prefixes. *Accepted risk (TOCTOU)*: a narrow time-of-check/time-of-use window exists between path validation and file open; exploiting it via symlink swapping requires local write permissions inside the server's own working directories and is explicitly accepted under Ouranix's local-desktop threat model.
7. **Transactional Save Write-Back & Panic Rollback**: Release builds use `panic = "unwind"` with global panic-recovery boundaries on HTTP/MCP and Pure-TCP handlers (`parking_lot` non-poisoning locks). Caught panics roll back any dangling uncommitted world transaction (`World::rollback_active_tx`) so partial mutations never leak or desync the undo stack, and clients receive a generic error without leaking internal paths or panic payloads. Atomic file saves (`write_file_atomic`) propagate `fsync` errors and maintain `.bak` backups on in-place `.mca` region writes; cross-version save write-backs and unreadable `level.dat` targets are refused (`InvalidInput`).
8. **Output & Export Injection Neutralization**: `.mcfunction` generators (`export_datapack.rs`, `variants.rs`) flatten newlines/control bytes, restrict block/item resource IDs, and escape SNBT/JSON text payloads; standalone Showcase and Blueprint HTML exports escape all titles and dynamic DOM fields via 5-character `escHtml`.
9. **Constant-Time Auth & Pure-TCP Transport Security**: `--auth-token` checks use constant-time comparison (`constant_time_eq`). **Important**: Pure-TCP `:7861` does **not** include built-in TLS — keep `:7861` on loopback (`127.0.0.1`), a trusted private LAN, or an encrypted VPN/SSH tunnel (e.g. WireGuard, Tailscale, or `ssh -L 7861:127.0.0.1:7861`) whenever using `--allow-remote`.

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

> **Recommendation**: Never expose `--allow-remote` directly to the public internet without TLS (e.g., via a reverse proxy or VPN such as WireGuard/Tailscale), a strong `--auth-token`, and a conservative reverse-proxy request-body limit (for example `client_max_body_size 64m;` or `256m;` in nginx) so remote callers cannot saturate host memory against large upload endpoints.

## Reporting a Vulnerability

If you discover a security vulnerability (path traversal, auth bypass, DoS/OOM vector, or unsafe deserialization), please report it privately to the repository maintainer via GitHub Security Advisories or direct issue contact before public disclosure.
