# Ouranix Fuzz Targets (`cargo-fuzz`)

Three libFuzzer targets covering Ouranix's untrusted binary/text input boundaries (`crates/ouranix-io/src/io_guard.rs` + bounded NBT/schematic/ZIP parsers):

- `fuzz_nbt`: bounded gzip/zlib decompression + depth/bounds-checked NBT compound/list/array parser (`MAX_NBT_DEPTH = 64`).
- `fuzz_schem`: schematic container decompression + bounded image header decoding (`image::Limits`) + `.mcfunction`/SNBT/HTML/filename sanitization invariants.
- `fuzz_zip`: `ZipArchive` parsing + per-entry & cumulative archive decompression budget + Windows/POSIX filename validation.

## Quick Verification (Stable Rust)

```bash
cargo test --manifest-path fuzz/Cargo.toml --lib
```

## Continuous Fuzzing (Nightly + `cargo-fuzz`)

```bash
cargo install cargo-fuzz
cargo +nightly fuzz run fuzz_nbt --features libfuzzer
cargo +nightly fuzz run fuzz_schem --features libfuzzer
cargo +nightly fuzz run fuzz_zip --features libfuzzer
```
