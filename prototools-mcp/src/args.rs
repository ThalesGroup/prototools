// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The tools' arguments. Their input schemas are derived from these types
//! (spec 0543 G5), and their doc comments are the schemas' descriptions.

use rmcp::schemars;
use serde::Deserialize;

/// Bytes to read: exactly one of `path`, `base64` or `hex`.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct BlobArg {
    /// A file under the server's roots, or a byte range of one,
    /// FILE@START..END (END exclusive; decimal, or hexadecimal with 0x), or
    /// any origin `protoscan --origin` prints, inside a member:
    /// FILE@gzip@16!0..12 (zip, gzip, zstd, brotli, snappy, class layers).
    /// A relative path is relative to the server's first root.
    pub path: Option<String>,
    /// The bytes in base64.
    pub base64: Option<String>,
    /// The bytes in hexadecimal; spaces are ignored.
    pub hex: Option<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct GuessType {
    pub blob: BlobArg,
    /// How many candidates to list, best first.
    #[schemars(extend("default" = 5))]
    pub top: Option<usize>,
    /// Rank only types whose full name matches one of these globs
    /// (`foo.bar.*`; `*` any run of characters, `?` one): a verdict is then
    /// one among them only.
    pub candidates: Option<Vec<String>>,
    /// Rank only types defined in a file matching one of these globs
    /// (`foo/bar/*.proto`); with `candidates`, a type matching either is
    /// one.
    pub candidate_files: Option<Vec<String>>,
    /// The database for this call instead of the session's: a catalog
    /// entry's name, or a descriptor set or a directory as `protoback
    /// --db-out` writes it (a relative path is relative to the server's
    /// first root).
    #[serde(alias = "descriptor_set")]
    pub db: Option<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct Decode {
    pub blob: BlobArg,
    /// The message type, fully qualified; guessed when absent.
    pub r#type: Option<String>,
    /// Rank only types whose full name matches one of these globs
    /// (`foo.bar.*`; `*` any run of characters, `?` one): a verdict is then
    /// one among them only.
    pub candidates: Option<Vec<String>>,
    /// Rank only types defined in a file matching one of these globs
    /// (`foo/bar/*.proto`); with `candidates`, a type matching either is
    /// one.
    pub candidate_files: Option<Vec<String>>,
    /// Decode only this field: field numbers, `3[2]/1` for the third
    /// occurrence of field 3, then its field 1 (`3` is `3[0]`).
    pub field: Option<String>,
    /// Levels decoded below the root; deeper messages are listed with
    /// `cut`.
    #[schemars(extend("default" = 4))]
    pub max_depth: Option<usize>,
    /// Fields per result; `cursor` continues.
    #[schemars(extend("default" = 200))]
    pub max_fields: Option<usize>,
    /// The `cursor` of a previous result, with the same arguments.
    pub cursor: Option<String>,
    /// The database for this call instead of the session's: a catalog
    /// entry's name, or a descriptor set or a directory as `protoback
    /// --db-out` writes it (a relative path is relative to the server's
    /// first root).
    #[serde(alias = "descriptor_set")]
    pub db: Option<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct ShowType {
    /// A type's full name, or a short name.
    #[serde(alias = "name")]
    pub r#type: String,
    /// Levels of referenced types to describe too: the first in full, the
    /// others by name and field count.
    #[schemars(extend("default" = 1))]
    pub depth: Option<usize>,
    /// The database for this call instead of the session's: a catalog
    /// entry's name, or a descriptor set or a directory as `protoback
    /// --db-out` writes it (a relative path is relative to the server's
    /// first root).
    #[serde(alias = "descriptor_set")]
    pub db: Option<String>,
}

/// Spec 0554 S6.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct UseDb {
    /// A catalog entry's name, or a descriptor set or a directory as
    /// `protoback --db-out` writes it (a relative path is relative to the
    /// server's first root).
    pub db: String,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct AddressRange {
    /// An ELF executable or library under the server's roots; a relative
    /// path is relative to the server's first root.
    pub path: String,
    /// The virtual address: a number, or a string in decimal or 0x hex.
    /// With `len`; or give `ranges` instead.
    pub vaddr: Option<Number>,
    /// How many bytes: a number, or a string in decimal or 0x hex.
    pub len: Option<Number>,
    /// Many addresses at once (at most 4096), instead of `vaddr` and
    /// `len`: one result per entry, in order, a failing entry reported
    /// in its place.
    pub ranges: Option<Vec<Address>>,
}

/// One address of `ranges`.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct Address {
    pub vaddr: Number,
    pub len: Number,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct Findings {
    pub blob: BlobArg,
    /// The message type, fully qualified; guessed when absent.
    pub r#type: Option<String>,
    /// Rank only types whose full name matches one of these globs
    /// (`foo.bar.*`; `*` any run of characters, `?` one): a verdict is then
    /// one among them only.
    pub candidates: Option<Vec<String>>,
    /// Rank only types defined in a file matching one of these globs
    /// (`foo/bar/*.proto`); with `candidates`, a type matching either is
    /// one.
    pub candidate_files: Option<Vec<String>>,
    /// Sweep only this field and what is under it (field numbers, as in
    /// decode).
    pub field: Option<String>,
    /// Nodes swept per result, outermost first; `cursor` continues.
    #[schemars(extend("default" = 200))]
    pub max_nodes: Option<usize>,
    /// Sweep only nodes of at least this many bytes (their payload): how
    /// to spend `max_nodes` on the large nodes rather than on small ones.
    pub min_len: Option<usize>,
    /// Sweep only nodes of at most this many bytes.
    pub max_len: Option<usize>,
    /// List only this kind of finding, `mismatch` or `tie`. Every node
    /// is still scored: this shortens the answer, not the work.
    pub kind: Option<String>,
    /// Sweep the nodes under a node with no type too; by default they are
    /// left out and its finding counts them as `collapsed` (`field` on it
    /// expands it one level).
    #[schemars(extend("default" = false))]
    pub expand_unknown: Option<bool>,
    /// The `cursor` of a previous result, with the same arguments.
    pub cursor: Option<String>,
    /// The database for this call instead of the session's: a catalog
    /// entry's name, or a descriptor set or a directory as `protoback
    /// --db-out` writes it (a relative path is relative to the server's
    /// first root).
    #[serde(alias = "descriptor_set")]
    pub db: Option<String>,
}

/// An integer given as a number or as a string, decimal or `0x`
/// hexadecimal.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub enum Number {
    Int(u64),
    Text(String),
}

impl Number {
    pub fn value(&self) -> Result<u64, String> {
        match self {
            Number::Int(v) => Ok(*v),
            Number::Text(t) => {
                let t = t.trim();
                match t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
                    Some(h) => u64::from_str_radix(h, 16),
                    None => t.parse(),
                }
                .map_err(|_| format!("not a number: {t:?}"))
            }
        }
    }
}

/// The candidate patterns of a call (spec 0548 S3).
pub fn candidate_patterns(
    types: &Option<Vec<String>>,
    files: &Option<Vec<String>>,
) -> prototext_graph::score::Candidates {
    prototext_graph::score::Candidates {
        types: types.clone().unwrap_or_default(),
        files: files.clone().unwrap_or_default(),
    }
}
