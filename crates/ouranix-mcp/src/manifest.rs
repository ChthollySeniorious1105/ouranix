use serde_json::Value;
use std::sync::OnceLock;

static CACHED_MANIFEST: OnceLock<Value> = OnceLock::new();

/// Canonical tool count declared in `src/mcp/manifest.json` (verified by unit tests & CI sync guard).
pub const CANONICAL_TOOL_COUNT: usize = 51;

/// Compact JSON Schema manifest (cached once from `manifest.json` and enriched from `registry.rs`).
pub fn tools_manifest() -> Value {
    CACHED_MANIFEST
        .get_or_init(|| {
            let base: Value = serde_json::from_str(include_str!("../../../src/mcp/manifest.json"))
                .expect("embedded src/mcp/manifest.json must be valid JSON");
            crate::registry::synthesize_manifest(&base)
        })
        .clone()
}

/// Live canonical tool count derived directly from the parsed embedded manifest.
pub fn tools_manifest_count() -> usize {
    tools_manifest()
        .as_array()
        .map(|a| a.len())
        .unwrap_or(CANONICAL_TOOL_COUNT)
}
