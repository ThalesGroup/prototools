// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! prototext-schema — on-demand descriptor loading shared by the binaries.
//!
//! The crate exists so that `prototext` and `protolens` can both use
//! [`LazyPool`] without either depending on the other, and without dragging
//! `prost-reflect` into `prototext-graph` (spec 0197 §S1).

pub mod lazy_pool;

pub use lazy_pool::LazyPool;

use prototext_core::schema::Pool;

/// The name of the file defining type `fqdn` (spec 0548 S2): from the lazy
/// pool's index when there is one, so that nothing is loaded; else from
/// the eagerly loaded `pool`.
pub fn file_of_type(lazy: Option<&LazyPool>, pool: &Pool, fqdn: &str) -> Option<String> {
    let fqdn = fqdn.trim_start_matches('.');
    match lazy {
        Some(lazy) => lazy.file_of_type(fqdn),
        None => pool
            .get_message_by_name(fqdn)
            .map(|m| m.parent_file().name().to_string())
            .or_else(|| {
                pool.get_enum_by_name(fqdn)
                    .map(|e| e.parent_file().name().to_string())
            }),
    }
}
