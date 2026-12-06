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
    /// FILE@START..END (END exclusive; decimal, or hexadecimal with 0x).
    pub path: Option<String>,
    /// The bytes in base64.
    pub base64: Option<String>,
    /// The bytes in hexadecimal; spaces are ignored.
    pub hex: Option<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct GuessType {
    pub blob: BlobArg,
    /// How many candidates to list, best first (default 5).
    pub top: Option<usize>,
    /// A descriptor set to use instead of the server's.
    pub descriptor_set: Option<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct Decode {
    pub blob: BlobArg,
    /// The message type, fully qualified; guessed when absent.
    pub r#type: Option<String>,
    /// Decode only this field: field numbers, `3[2]/1` for the third
    /// occurrence of field 3, then its field 1 (`3` is `3[0]`).
    pub field: Option<String>,
    /// Levels decoded below the root (default 4); deeper messages are
    /// listed with `cut`.
    pub max_depth: Option<usize>,
    /// Fields per result (default 200); `cursor` continues.
    pub max_fields: Option<usize>,
    /// The `cursor` of a previous result, with the same arguments.
    pub cursor: Option<String>,
    /// A descriptor set to use instead of the server's.
    pub descriptor_set: Option<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct ShowType {
    /// A type's full name, or a short name.
    pub name: String,
    /// Levels of referenced types to describe too (default 1).
    pub depth: Option<usize>,
    /// A descriptor set to use instead of the server's.
    pub descriptor_set: Option<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct AddressRange {
    /// An ELF executable or library under the server's roots.
    pub path: String,
    /// The virtual address: a number, or a string in decimal or 0x hex.
    pub vaddr: Number,
    /// How many bytes: a number, or a string in decimal or 0x hex.
    pub len: Number,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct Findings {
    pub blob: BlobArg,
    /// The message type, fully qualified; guessed when absent.
    pub r#type: Option<String>,
    /// Sweep only this field and what is under it (field numbers, as in
    /// decode).
    pub field: Option<String>,
    /// Nodes swept per result (default 200), outermost first; `cursor`
    /// continues.
    pub max_nodes: Option<usize>,
    /// The `cursor` of a previous result, with the same arguments.
    pub cursor: Option<String>,
    /// A descriptor set to use instead of the server's.
    pub descriptor_set: Option<String>,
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
