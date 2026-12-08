//! Structural enclosure/floating auditors, watertight roof/seam sealer, and East-Asian roof compiler.
//!
//! - **Is / Is not**: Provides read-only structural audits (`audit_enclosure`, `audit_floating`),
//!   targeted gap sealing (`seal_world_enclosure`), and curved roof geometry (`build_east_asian_roof`);
//!   not a full Minecraft physics/block-tick simulator.
//! - **Must / Must not**: `audit_floating` MUST evaluate `BlockAttachmentRule` (gravity support, hanging/wall
//!   attachment, water-surface support for `lily_pad`/`frogspawn`, submerged support for `kelp`/`seagrass`,
//!   vine support, and standing/wall signs & banners) before flagging disconnected components so `auto_repair`
//!   does not delete valid aquatic/foliage/sign blocks. Read-only audits MUST NOT mutate `World`.
//! - **Boundaries & caveats**: Diagonal-only eave ornaments have narrow exemption rules; custom/modded
//!   blocks without known attachment rules fall back to 6-neighbor BFS connectivity. Roof sealing operates
//!   strictly within the audited bounding region and may skip open courtyards without enclosing walls.

use serde_json::Value;

mod airtight;
mod attachments;
mod chinese_timber;
mod east_asian_roof;
#[cfg(test)]
mod tests;

pub use airtight::{run_enclosure_audit, seal_world_enclosure};
pub use attachments::{
    AttachmentAuditReport, AttachmentViolation, BlockAttachmentRule, audit_block_attachments,
    check_block_attachment, classify_attachment_rule, is_diagonal_botanical_canopy_exempt,
    is_diagonal_eave_ornament_exempt, is_water_or_ice_grounded_support,
};
pub use chinese_timber::{build_chinese_column_grid, run_chinese_audit};
pub use east_asian_roof::build_east_asian_roof;

pub(super) fn j_str<'a>(v: &'a Value, k: &str, d: &'a str) -> &'a str {
    v.get(k).and_then(|x| x.as_str()).unwrap_or(d)
}
pub(super) fn j_i32(v: &Value, k: &str, d: i32) -> i32 {
    v.get(k)
        .and_then(|x| x.as_i64())
        .map(|n| n as i32)
        .unwrap_or(d)
}
pub(super) fn j_f32(v: &Value, k: &str, d: f32) -> f32 {
    v.get(k)
        .and_then(|x| x.as_f64())
        .map(|n| n as f32)
        .unwrap_or(d)
}
pub(super) fn j_bool(v: &Value, k: &str, d: bool) -> bool {
    v.get(k).and_then(|x| x.as_bool()).unwrap_or(d)
}
