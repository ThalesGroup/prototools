// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! A consumer's crate linking ours (spec 0526, test plan 2 and 3).

pub use fdp_scan_lib;
pub use prototext;
pub use prototext_core;
pub use prototext_upb;

/// What the binary prints.
pub const NAME: &str = "consumer-fixture-app";
