// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later
// Additional Permissions under GNU AGPL v3 Section 7 (User-Created Outputs Exception):
// See the "Additional Permissions" addendum at the end of the root LICENSE file.

//! Authoritative MCP protocol contract crate for Ouranix:
//! - `errors`: machine-readable `{ code, message, fix, where, doc_url }` error classifier
//! - `structure_kinds`: canonical `ouranix_build_structure` kind/argument tables
//! - `manifest`: embedded `src/mcp/manifest.json` enriched from `registry`
//! - `registry`: single-source-of-truth tool annotations, `outputSchema`, sub-schemas (<= 2 KB),
//!   and `structuredContent` normalization

pub mod errors;
pub mod manifest;
pub mod registry;
pub mod structure_kinds;

/// Normalize incoming MCP tool names: silently accepts legacy `ouranos_*` aliases as `ouranix_*`.
pub fn canonical_tool_name(tool: &str) -> std::borrow::Cow<'_, str> {
    if let Some(rest) = tool.strip_prefix("ouranos_") {
        std::borrow::Cow::Owned(format!("ouranix_{}", rest))
    } else {
        std::borrow::Cow::Borrowed(tool)
    }
}
