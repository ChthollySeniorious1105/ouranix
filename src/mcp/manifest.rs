use serde_json::Value;
use std::sync::OnceLock;

static CACHED_MANIFEST: OnceLock<Value> = OnceLock::new();

/// Compact 49-tool JSON Schema manifest (cached once from `manifest.json`).
pub fn tools_manifest() -> Value {
    CACHED_MANIFEST
        .get_or_init(|| {
            serde_json::from_str(include_str!("manifest.json"))
                .expect("embedded src/mcp/manifest.json must be valid JSON")
        })
        .clone()
}
