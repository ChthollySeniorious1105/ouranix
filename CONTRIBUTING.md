# Contributing to Ouranix

Thank you for your interest in contributing to **Ouranix**!

## License & Distribution Model

Ouranix is released under the **Ouranix Source-Available No-Sale License** (`LICENSE`):
- Free to view, modify, build from source, use in personal/studio/server/commission workflows (you own your generated **Output**), and **redistribute strictly Free of Charge** (source or compiled binaries) with notices intact.
- **Paid distribution / resale** (selling copies, paid mirrors/bundles, paid membership download gates) and **Competing Products or Services** are prohibited without a separate commercial license.
- Third-party assets (including Minecraft-derived textures) are excluded from the license grant; users must comply with the Minecraft EULA and Mojang guidelines.
- By opening a pull request, you grant the copyright holder the perpetual, sublicensable rights specified in Section 8 (Contributions) of `LICENSE`.

## Development Prerequisites

- **Rust** (stable toolchain, Edition 2024)
- **Python 3.9+** (for `scripts/ouranix_tcp.py` and verification utilities)
- Windows 10/11 (DX12) or macOS (Metal) for hardware GPU rendering; software CPU fallback works everywhere.

## Build, Test & Lint

```bash
# Fast compile check (binary + unit tests)
cargo check --tests

# Run full unit & integration test suite
cargo test --bin ouranix

# Correctness lints
cargo clippy --bin ouranix --tests -- -A clippy::all -W clippy::correctness

# Optimized release binary
cargo build --release --bin ouranix

# Verify Python Pure-TCP SDK syntax
python -m py_compile scripts/ouranix_tcp.py
```

## Engineering Invariants (Please Respect)

1. **Tool Surface Discipline**: Full Flagship MCP maintains its curated **49-tool surface**; Weak Mode maintains its lean **13-tool MCP / Pure-TCP** surface. Do not fragment existing multi-kind architectural builders into dozens of single-purpose tools.
2. **Zero-Build Ouranix Studio Frontend**: `web/index.html` and `web/manual.html` are intentionally self-contained zero-build HTML files requiring no Node.js / Vite / npm toolchain.
3. **Locking Order (Prevent ABBA Deadlocks)**: Never hold `world` lock while acquiring `library` lock (or perform disk I/O under `world` lock). Always follow: acquire `library` before `world`, or snapshot world data and drop `world` lock completely before touching `library`.
4. **Security & Bounds**: Validate coordinate ranges and volumes on new voxel mutators, and keep local-only defaults strict unless `--allow-remote` is explicitly enabled.
5. **No Silent Failures**: Reject unknown `kind` / `action` inputs with clear error messages and actionable hints instead of silently returning `ok: true`.
