# Ouranix Cross-Checker Canonical Test Vectors (`bench/vectors/`)

> **License**: MIT ([`bench/LICENSE`](../LICENSE) / [`LICENSE-EXCEPTIONS.md`](../../LICENSE-EXCEPTIONS.md))  
> **Identity Rule**: **只有 hash 匹配的版本才叫 Ouranix Cross-Checker**（Only builds whose SHA-256 matches [`bench/SHA256SUMS.txt`](../SHA256SUMS.txt) / [`bench/CROSS_CHECKER_SHA256.json`](../CROSS_CHECKER_SHA256.json) may be called the Ouranix Cross-Checker）.

## Included Test Vectors

| Vector | File | Expected L0 Verdict | Purpose |
| --- | --- | :---: | --- |
| **Known-Good** | [`known_good.litematic`](known_good.litematic) | **PASS** (`0` defects across all 4 L0 gates) | Grounded `15×10×15` walkable brick/stone-brick room with open doorway and watertight roof. Proves the Cross-Checker does not false-fail clean geometry. |
| **Known-Bad** | [`known_bad.litematic`](known_bad.litematic) | **FAIL** (fails **all 4** L0 gates simultaneously) | Valid `25×10×15` Litematica v7 artifact deliberately combining: `1` floating masonry cluster, `2` unsupported gravity blocks (`sand` & `gravel` over air), `1` open roof sky hole in the west room, and `1` completely sealed east room (`interior_reachable: FAIL` even while the west room is reachable). Proves no gate has been silently weakened or disabled. |
| **Golden Expectations** | [`expected_verdicts.json`](expected_verdicts.json) | Machine-readable spec | Exact booleans and defect counts asserted by `bench/checksums.py --verify` and `bench/test_verify.py`. |

## One-Command Verification

```bash
# Verify official SHA-256 hashes AND run both known-good / known-bad vectors:
python bench/checksums.py --verify

# Or inspect each vector manually with bench/verify.py:
python bench/verify.py bench/vectors/known_good.litematic --strict   # exits 0 (L0 PASS)
python bench/verify.py bench/vectors/known_bad.litematic --strict    # exits 1 (L0 FAIL)
```

To verify file hashes on Unix / Git Bash directly:

```bash
sha256sum -c bench/SHA256SUMS.txt
```
