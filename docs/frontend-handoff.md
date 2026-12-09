# Frontend verification handoff

The fork baseline is `5c07f49` (Ouranix 1.5.7). The TypeScript migration includes its design decision tray and split-view actions. `web/ts/` is the source; the compiled `web/js/` files are committed for offline Cargo builds.

Already verified: `pnpm install --frozen-lockfile`, `pnpm typecheck`, `pnpm build:web`, `pnpm check:web`, 11 dev-tool tests (`pnpm test:dev`) and 7 Chromium interaction tests (`pnpm test:web`). The cached debug binary contained byte-identical HTML, CSS and JS. Its build directory was cleaned; the final release build and live smoke test are not signed off.

## Remaining on the next machine

- [ ] Check the release baseline, then run `python3 scripts/check_docs_sync.py` and `python3 scripts/test_packaging.py -v`. The docs guard checks the newest tag in the whole clone: fetching upstream's `v1.6.0` made it report a mismatch, even though that release is not in the fork baseline. Check `git tag --merged HEAD --list 'v*' --sort=-v:refname` before deciding whether to validate 1.5.7 or upgrade separately. No tag or version was changed for this handoff.
- [ ] With sufficient disk space, run `pnpm install --frozen-lockfile`, `cargo fmt --all -- --check`, `OURANIX_NO_AUTO_MC_JAR=1 cargo test --locked`, and `pnpm build`. The last command builds the release binary after compiling the frontend.
- [ ] Test that release binary with `python3 scripts/ci_e2e_smoke.py --bin target/release/ouranix --expected-version 1.5.7` (use `ouranix.exe` on Windows). Check the fork's CI results for the pushed commit.
