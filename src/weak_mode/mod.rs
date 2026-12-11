//! Deterministic heuristic craft auditor (`audit_craft`), MCP profile config (`progressive` / `full`),
//! and Pure-TCP (`:7861`) craft-gate / 6-stage ledger.
//!
//! - **Is / Is not**: Provides `audit_craft` structural/physical checks and Pure-TCP (`:7861`) export
//!   gating for scripted/benchmark weak-model runs; NOT an objective aesthetic truth oracle. The former
//!   public `?profile=weak` HTTP/SSE/CLI profile is retired (`HTTP 410 Gone`; its 14-tool schema is
//!   archived in `bench/fixtures/weak_profile/weak_tools_manifest.json` for eval reproducibility only).
//! - **Must / Must not**: MUST NOT hardcode architectural styles, presets, or block palettes into defaults.
//!   MUST isolate built architecture from surrounding mountain/wilderness terrain via `world.arch_edit_bounds`
//!   and separate blocking structural defects from non-blocking stylistic advisories.
//!   `liveliness_score` MUST penalize isolated high-entropy stair/slab spam (3x3 micro-fragment penalty)
//!   and reward material continuity so weak models cannot game the score with noisy block piles.
//! - **Boundaries & caveats**: Export gating applies ONLY under the internal Pure-TCP transport
//!   (`McpProfile::Weak` via `src/tcp_weak/` / `export(..., check=True)`). Heuristic weights catch
//!   structural failures, flat boxes, and glaring defects deterministically, but visual inspection via
//!   `capture_camera` remains authoritative.

use crate::enclosure::run_enclosure_audit;
use crate::ops_geom::op_inspect_region;
use crate::palette::BlockShape;
use crate::world::World;
use parking_lot::Mutex;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU8, AtomicU64, Ordering};

/// Migration guidance returned on HTTP `410 Gone` and CLI errors when the retired `weak` profile is requested.
pub const RETIRED_WEAK_PROFILE_MIGRATION: &str = "The public `?profile=weak` / `--profile weak` MCP profile has been retired (HTTP 410 Gone). Migrate to the default `/mcp` (`progressive`, 14 core tools + `ouranix_discover_tools`) paired with `skills/ouranix_weak/SKILL.md`, or use Pure-TCP (`127.0.0.1:7861` via `scripts/ouranix_tcp.py` / `ouranix tcp`) for scripted & benchmark runs. The legacy 14-tool schema is archived in `bench/fixtures/weak_profile/weak_tools_manifest.json`.";

/// Canonical set of export tools gated by Pure-TCP Craft Gate (`McpProfile::Weak`).
pub fn is_gated_export_tool(tool: &str) -> bool {
    matches!(
        tool,
        "ouranix_export_world"
            | "ouranix_export_litematic"
            | "ouranix_export_schem"
            | "ouranix_export_schematic"
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum McpProfile {
    Full,
    /// Internal-only execution mode used by the Pure-TCP (`:7861`) craft-gated transport.
    /// Public HTTP/SSE/CLI `?profile=weak` is retired (`410 Gone`).
    Weak,
    Progressive,
}

pub(super) static DEFAULT_PROFILE: AtomicU8 = AtomicU8::new(2); // 0 = Full, 2 = Progressive (default)

pub fn set_default_profile(p: McpProfile) {
    let code = match p {
        McpProfile::Full => 0,
        McpProfile::Progressive | McpProfile::Weak => 2,
    };
    DEFAULT_PROFILE.store(code, Ordering::Relaxed);
}

pub fn default_profile() -> McpProfile {
    match DEFAULT_PROFILE.load(Ordering::Relaxed) {
        0 => McpProfile::Full,
        _ => McpProfile::Progressive,
    }
}

impl McpProfile {
    /// Returns `true` when the raw `?profile=` / `--profile` value targets the retired public `weak` profile
    /// (or any of its historical aliases), so HTTP/SSE endpoints return `410 Gone` and CLI fails fast with migration guidance.
    pub fn is_retired_weak_query(raw: Option<&str>) -> bool {
        let Some(s) = raw.map(|v| v.trim().to_ascii_lowercase()) else {
            return false;
        };
        matches!(
            s.as_str(),
            "weak" | "flash" | "lite" | "guided" | "coach" | "weak_ver"
        )
    }

    /// Parses public MCP profile names (`progressive` | `full`). Retired `weak` aliases return `None`
    /// and MUST be intercepted via `is_retired_weak_query` before calling `parse`.
    pub fn parse(raw: Option<&str>) -> Option<Self> {
        let s = raw?.trim().to_ascii_lowercase();
        match s.as_str() {
            "" => None,
            "progressive" | "prog" | "discover" | "compact" | "default" => Some(Self::Progressive),
            "full" | "pro" | "flagship" => Some(Self::Full),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Weak => "weak",
            Self::Progressive => "progressive",
        }
    }
}

pub fn progressive_server_instructions() -> &'static str {
    concat!(
        "Ouranix v",
        env!("CARGO_PKG_VERSION"),
        " Progressive Discovery Mode (default `/mcp`, ~16 KB vs ~100 KB full): exposes 14 core tools + `ouranix_discover_tools(domain|query)` to keep initial schema context lean. ",
        "Default collaborative workflow (unless the user asks for autonomous one-shot completion): at key architectural trade-offs (roof silhouette, massing, facade palette), call `ouranix_design_choice(action='draft')` -> `ask` -> `await` (degrade to chat options + `answer` if `ws_clients == 0`); number of rounds follows user preference. ",
        "Call `ouranix_discover_tools(domain='mods'|'terrain'|'paint'|'audit'|'camera'|'export'|'template'|'display'|'collab'|'world'|'build')` on demand to expand full inputSchemas; all 51 tools are directly callable at any time (or connect to `/mcp?profile=full` for the complete upfront manifest). ",
        "Pass `compact: true` to any write/query/audit tool to receive minimal compact JSON receipts."
    )
}

/// Apply strictly style-neutral geometric quality defaults ONLY on the internal Pure-TCP craft-gated path (`McpProfile::Weak`).
/// NEVER injects hardcoded styles, block names, or battlements — respects 100% of the model's creative choices!
pub fn augment_weak_args(tool: &str, args: &Value) -> Value {
    let mut out = args.clone();
    let Some(obj) = out.as_object_mut() else {
        return out;
    };
    match tool {
        "ouranix_build_structure" => {
            let kind = obj
                .get("kind")
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .trim()
                .to_ascii_lowercase();
            if matches!(
                kind.as_str(),
                "hall_box" | "cyl_tower" | "courtyard_wall" | "roof_spire"
            ) {
                obj.entry("detail_level").or_insert_with(|| json!("high"));
            }
            if kind == "interior_structure" {
                obj.entry("furnish").or_insert_with(|| json!(true));
            }
            if kind == "east_asian_roof" || kind == "cruciform_xieshan" {
                obj.entry("watertight").or_insert_with(|| json!(true));
            }
        }
        "ouranix_inspect_region" => {
            obj.entry("mode").or_insert_with(|| json!("audit_craft"));
        }
        "ouranix_resolve_world" => {
            obj.entry("auto_seal_roof").or_insert_with(|| json!(true));
            obj.entry("auto_seal_seams").or_insert_with(|| json!(true));
            obj.entry("persist_leaves").or_insert_with(|| json!(true));
        }
        _ => {}
    }
    out
}

mod audit;
mod heuristics;
mod ledger;
#[cfg(test)]
mod tests;

pub use audit::{run_craft_audit, run_craft_audit_for_bench, run_craft_audit_with_options};
pub use heuristics::benchmark_scoring_enabled;
pub use ledger::WeakLedger;
