## Summary / 变更摘要

<!-- Describe what this PR changes and why. / 简要说明本次 PR 的改动内容与动机。 -->

- Related Issue(s): <!-- e.g. Fixes #123 / Closes #456 -->

## Change Type / 变更类型

- [ ] Bug fix (`fix`)
- [ ] New feature (`feat`)
- [ ] Refactor / Performance (`refactor` / `perf`)
- [ ] Documentation / Skills (`docs`)
- [ ] Community Contribution (`showcase/` · `repro/` · `tasks/` · `skills/` · `bench/reports/` · `docs/VIDEOS.md`)
- [ ] Tests / CI / Packaging (`test` / `ci`)

## Verification & Quality Gates / 自测与质量门禁

- [ ] `cargo fmt --all -- --check`
- [ ] `cargo clippy --locked --all-targets -- -D warnings`
- [ ] `OURANIX_NO_AUTO_MC_JAR=1 cargo test --locked`
- [ ] `python scripts/check_docs_sync.py` & `python scripts/test_packaging.py -v` & `node scripts/test_web_studio.mjs`
- [ ] **Clean-room & Security**: No copyrighted Mojang assets tracked, no `unsafe` Rust code, and strict zero-`'unsafe-inline'` CSP / zero inline HTML `on*=` handlers preserved (if touching WebUI).

## Evidence (Optional) / 实测对比或截图（可选）

<!-- For geometry, fixer, Studio UI, or scoring changes, please attach before/after screenshots, `audit_craft` deltas, or test output. -->
