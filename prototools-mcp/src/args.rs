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
    /// FILE@gzip@16!0..12 (zip, gzip, zstd, brotli, snappy, class, py layers).
    /// A relative path is relative to the server's first root.
    pub path: Option<String>,
    /// The bytes in base64.
    pub base64: Option<String>,
    /// The bytes in hexadecimal; spaces are ignored.
    pub hex: Option<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct GuessType {
    /// The bytes: a file under the roots, a range or member of one, or the
    /// bytes themselves.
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
    /// The bytes: a file under the roots, a range or member of one, or the
    /// bytes themselves.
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
    /// The virtual address: a number, or a string in decimal or 0x hex.
    pub vaddr: Number,
    /// How many bytes: a number, or a string in decimal or 0x hex.
    pub len: Number,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct Findings {
    /// The bytes: a file under the roots, a range or member of one, or the
    /// bytes themselves.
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

/// Spec 0555 S2.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct ScoreType {
    /// The bytes: a file under the roots, a range or member of one, or the
    /// bytes themselves.
    pub blob: BlobArg,
    /// The message type to score the blob against, fully qualified.
    pub r#type: String,
    /// Expand `google.protobuf.Any` payloads by their type URL.
    #[schemars(extend("default" = true))]
    pub expand_any: Option<bool>,
    /// Count records whose encoding contradicts their declared packing.
    #[schemars(extend("default" = true))]
    pub packing_penalty: Option<bool>,
    /// The database for this call instead of the session's: a catalog
    /// entry's name, or a descriptor set or a directory as `protoback
    /// --db-out` writes it (a relative path is relative to the server's
    /// first root).
    #[serde(alias = "descriptor_set")]
    pub db: Option<String>,
}

/// Spec 0555 S3.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct IsCanonical {
    /// The bytes: a file under the roots, a range or member of one, or the
    /// bytes themselves.
    pub blob: BlobArg,
    /// The message type, fully qualified; guessed when absent and the
    /// database has a scoring graph, else the blob is read without one.
    pub r#type: Option<String>,
    /// The database for this call instead of the session's: a catalog
    /// entry's name, or a descriptor set or a directory as `protoback
    /// --db-out` writes it (a relative path is relative to the server's
    /// first root).
    #[serde(alias = "descriptor_set")]
    pub db: Option<String>,
}

/// Spec 0555 S1.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct Scan {
    /// A whole file under the server's roots, of any size; a relative
    /// path is relative to the server's first root. Or give `base64` or
    /// `hex`.
    pub path: Option<String>,
    /// The bytes in base64.
    pub base64: Option<String>,
    /// The bytes in hexadecimal; spaces are ignored.
    pub hex: Option<String>,
    /// Look into zip, gzip and zstd members, Java class files and Python
    /// modules too, nested up to 3 deep.
    #[schemars(extend("default" = false))]
    pub inflate: Option<bool>,
    /// With `inflate`, the most one member may inflate to, in MiB.
    #[schemars(extend("default" = 256))]
    pub max_member: Option<usize>,
    /// With `inflate`, the most the input may inflate to in all, in MiB.
    #[schemars(extend("default" = 1024))]
    pub max_total: Option<usize>,
    /// Descriptors per result; `cursor` continues.
    #[schemars(extend("default" = 500))]
    pub limit: Option<usize>,
    /// The `cursor` of a previous result, with the same arguments.
    pub cursor: Option<String>,
}

/// Spec 0555 S4.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct Hints {
    /// Executables under the server's roots, of any size; a relative path
    /// is relative to the server's first root.
    pub paths: Vec<String>,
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

// ── The store tools (spec 0555 S5-S8) ───────────────────────────────────
//
// Each takes its command's arguments by the dictionary's names (0553 C8),
// less those that write a file and settle's research options (N6); a
// dry run has no `dry_run`: every call is one (S7).

/// A store tool's `store`: the description the model reads for it. A
/// `///` comment on a type alias doesn't reach the schema (schemars sees
/// only `String`), so each field names this constant instead.
const STORE: &str = "A seriation store: a repository under the server's \
    roots, as `git seriate-fdp` writes it; a relative path is relative to \
    the server's first root.";

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreList {
    #[schemars(description = STORE)]
    pub store: String,
    /// The record-only snapshots instead: those whose items were dropped.
    #[schemars(extend("default" = false))]
    pub record_only: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreLineageList {
    #[schemars(description = STORE)]
    pub store: String,
    /// Only this lineage's statements.
    pub lineage: Option<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreScore {
    #[schemars(description = STORE)]
    pub store: String,
    /// The history; the current branch's when absent.
    pub into: Option<String>,
    /// Only this lineage of the history.
    pub lineage: Option<String>,
    /// These snapshots, in this order, instead of the history's lineages.
    pub identities: Option<Vec<String>>,
    /// The comparator, by name; the front end's default when absent.
    pub comparator: Option<String>,
    /// The window, in days, or `none` for every pair.
    #[schemars(extend("default" = "30"))]
    pub window: Option<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreRetention {
    #[schemars(description = STORE)]
    pub store: String,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreAdvise {
    #[schemars(description = STORE)]
    pub store: String,
    /// The history, or one of its lineages as HISTORY/LINEAGE; the current
    /// branch's when absent.
    pub into: Option<String>,
    /// Over a history, the lineages combined, in order; `default` alone
    /// when absent.
    pub lineages: Option<Vec<String>>,
    /// A directory under the roots holding a fixups.yaml and STATUS.md
    /// written earlier: say whether they are stale.
    pub check_dir: Option<String>,
    /// A protoback build report under the roots, read back: what the
    /// build found that the analysis didn't foresee.
    pub report: Option<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreRoots {
    #[schemars(description = STORE)]
    pub store: String,
    /// The history; the current branch's when absent.
    pub into: Option<String>,
    /// The lineages to combine, in order; `default` alone when absent.
    pub lineages: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreSettle {
    #[schemars(description = STORE)]
    pub store: String,
    /// The history branch; the current one when absent.
    pub into: Option<String>,
    /// The cutoff, a date (YYYY-MM-DD), or `none` for no cutoff; chosen
    /// from the history when absent.
    pub cutoff: Option<String>,
    /// The settling window, in days.
    #[schemars(extend("default" = 60))]
    pub settling_days: Option<u32>,
    /// Canonicalize every item, trusting no history commit, and list each
    /// one a commit claims canonical that isn't.
    #[schemars(extend("default" = false))]
    pub verify_canon: Option<bool>,
    /// Add the sort's statistics, as `settle --stats` prints them.
    #[schemars(extend("default" = false))]
    pub stats: Option<bool>,
    /// The comparator, by name; the front end's default when absent.
    pub comparator: Option<String>,
    /// The window, in days, or `none` for every pair.
    #[schemars(extend("default" = "30"))]
    pub window: Option<String>,
    /// The snapshots to settle; every one not yet in the history when
    /// absent.
    pub identities: Option<Vec<String>>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreForget {
    #[schemars(description = STORE)]
    pub store: String,
    /// The snapshots to forget, by identity or glob.
    pub identities: Vec<String>,
    /// Why, as the record would keep it.
    pub reason: String,
    /// The history; the current branch's when absent.
    pub into: Option<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StorePrune {
    #[schemars(description = STORE)]
    pub store: String,
    /// The snapshots whose identity matches this glob; or give `all`.
    pub glob: Option<String>,
    /// Every snapshot.
    #[schemars(extend("default" = false))]
    pub all: Option<bool>,
    /// Only the record-only snapshots.
    #[schemars(extend("default" = false))]
    pub record_only: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreAccept {
    #[schemars(description = STORE)]
    pub store: String,
    /// The undecided snapshots to accept, by identity or glob.
    pub identities: Vec<String>,
    /// Why, as the record would keep it.
    pub reason: String,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreCompact {
    #[schemars(description = STORE)]
    pub store: String,
    /// The cutoff date (YYYY-MM-DD): commits older are compacted.
    pub cutoff: String,
    /// The history; the current branch's when absent.
    pub into: Option<String>,
    /// How much to compact, 1 or more.
    #[schemars(extend("default" = 1))]
    pub level: Option<u8>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreLineageSet {
    #[schemars(description = STORE)]
    pub store: String,
    /// The lineage to state the snapshots in.
    pub lineage: String,
    /// The snapshots' identities.
    pub identities: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreLineageUnset {
    #[schemars(description = STORE)]
    pub store: String,
    /// The snapshots' identities.
    pub identities: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct StoreMigrate {
    #[schemars(description = STORE)]
    pub store: String,
    /// A history of the former layout to migrate too.
    pub history: Option<String>,
    /// With `history`, the new history's name.
    pub into: Option<String>,
}

/// Spec 0562 S3.
#[derive(Clone, Debug, Deserialize, schemars::JsonSchema)]
pub struct Guide {
    /// A page's name, as the list (a call with no argument) gives it; or a
    /// link as the pages write it, `guide:PAGE#SECTION`. Absent: the list
    /// of pages and their sections.
    pub page: Option<String>,
    /// A section's anchor, as the list gives it: that section and its
    /// subsections only.
    pub section: Option<String>,
    /// The `cursor` of a previous result, with the same `page` and
    /// `section`.
    pub cursor: Option<String>,
}
