// Copyright (c) 2026 Ouranix Contributors
// SPDX-License-Identifier: AGPL-3.0-or-later
// Additional Permissions under GNU AGPL v3 Section 7 (User-Created Outputs Exception):
// See the "Additional Permissions" addendum at the end of the root LICENSE file.

//! Core domain primitives shared across Ouranix crates:
//! - `lock_order`: strict ascending `Library(10) -> Mods(20) -> World(30)` rank guard & disk-IO assertion
//! - `mc_version`: Minecraft Java Edition 1.20.1 / 1.21.1 / 1.21.11 / 26.3 protocol & block compatibility
//! - `audit_log`: structured, bounded, secret-redacting JSONL audit logger & 50-entry diagnostic ring

pub mod audit_log;
pub mod lock_order;
pub mod mc_version;
