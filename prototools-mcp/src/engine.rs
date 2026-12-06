// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The tools' work (spec 0543 S2-S9, S15), on one thread that owns the
//! databases: the server's async side hands it one call at a time.
//!
//! Everything here calls the libraries: prototext's for the databases and
//! the verdict, prototools-findings for the decoded tree and the sweep,
//! fdp-scan for ELF files, prototools-complete for byte ranges. No
//! command-line tool is run.

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use base64::Engine as _;
use prototext::run::{judge_ranking, rank_types, DescriptorContext, InferOutcome};
use prototext_core::helpers::{
    parse_varint, parse_wiretag, WT_I32, WT_I64, WT_LEN, WT_START_GROUP, WT_VARINT,
};
use prototext_core::schema::{Cardinality, Enum, Kind, Message};
use prototext_core::serialize::render_text::{FqdnTable, NodeKind, NodeSpan, NO_PACKED_RECORD};
use prototext_graph::score::{MinScore, ScoringOpts};
use prototools_complete::range::{self, ByteRange, RangedPath};
use prototools_findings::Tree;
use serde_json::{json, Value};

use crate::args::*;

/// Databases kept loaded, least recently used out (S2).
const LOADED_DATABASES: usize = 4;
/// Bytes of a `bytes` value shown in hex (S5).
const BYTES_SHOWN: usize = 64;
/// Names listed for a short name with several matches (S6).
const MATCHES_LISTED: usize = 20;

/// The server's limits and defaults, from its command line.
pub struct Config {
    pub descriptor_set: Option<PathBuf>,
    pub roots: Vec<PathBuf>,
    pub max_blob: u64,
    pub max_result: usize,
    pub deadline: Duration,
    pub threads: usize,
}

struct Database {
    /// `None`: the built-in well-known types.
    path: Option<PathBuf>,
    ctx: DescriptorContext,
    files: usize,
    types: usize,
}

impl Database {
    fn load(path: Option<&Path>) -> Result<Database, String> {
        let ctx = DescriptorContext::load(path)?;
        let (files, types) = match &ctx.lazy {
            Some(lazy) => (lazy.file_count(), lazy.all_type_fqdns().len()),
            None => {
                let pool = ctx.pool();
                (
                    pool.files().len(),
                    pool.all_messages().len() + pool.all_enums().len(),
                )
            }
        };
        Ok(Database {
            path: path.map(Path::to_path_buf),
            ctx,
            files,
            types,
        })
    }

    fn describe(&self) -> Value {
        json!({
            "path": self.path.as_ref().map_or("(built-in well-known types)".to_string(), |p| p.display().to_string()),
            "files": self.files,
            "types": self.types,
        })
    }

    /// A message type by full name, loaded on demand.
    fn message(&mut self, name: &str) -> Option<Message> {
        let name = name.trim_start_matches('.');
        if let Some(lazy) = self.ctx.lazy.as_mut() {
            let _ = lazy.get_message(name);
        }
        self.ctx.pool().get_message_by_name(name)
    }

    fn enumeration(&mut self, name: &str) -> Option<Enum> {
        let name = name.trim_start_matches('.');
        if let Some(lazy) = self.ctx.lazy.as_mut() {
            let _ = lazy.get_enum(name);
        }
        self.ctx.pool().get_enum_by_name(name)
    }

    /// Every type name, messages and enums.
    fn type_names(&self) -> Vec<String> {
        match &self.ctx.lazy {
            Some(lazy) => lazy.all_type_fqdns(),
            None => {
                let pool = self.ctx.pool();
                let mut names: Vec<String> = pool
                    .all_messages()
                    .iter()
                    .map(|m| m.full_name().to_string())
                    .chain(pool.all_enums().iter().map(|e| e.full_name().to_string()))
                    .collect();
                names.sort_unstable();
                names
            }
        }
    }

    fn graph(&self) -> Result<&prototext_graph::score::load::LoadedGraph, String> {
        self.ctx.graph.as_ref().ok_or_else(|| match &self.path {
            Some(p) => format!(
                "the database {} has no scoring graph: no {}",
                p.display(),
                prototext::run::graph_path(p).display()
            ),
            None => "the built-in database has no scoring graph".to_string(),
        })
    }
}

/// The bytes of one call, and where they came from.
struct Blob {
    bytes: Vec<u8>,
    /// For a file: the file, and where the bytes start in it.
    file: Option<(PathBuf, u64)>,
    source: String,
}

impl Blob {
    /// `FILE@START..END` of `at`, relative to the blob, for a file.
    fn place(&self, at: &std::ops::Range<usize>) -> Option<String> {
        self.file.as_ref().map(|(path, base)| {
            RangedPath {
                path: path.clone(),
                range: Some(ByteRange {
                    start: base + at.start as u64,
                    end: base + at.end as u64,
                }),
            }
            .to_string()
        })
    }

    fn describe(&self) -> Value {
        let mut out = json!({"source": self.source, "len": self.bytes.len()});
        if let Some((path, base)) = &self.file {
            out["range"] = Value::String(
                RangedPath {
                    path: path.clone(),
                    range: Some(ByteRange {
                        start: *base,
                        end: base + self.bytes.len() as u64,
                    }),
                }
                .to_string(),
            );
        }
        out
    }
}

pub struct Engine {
    config: Config,
    roots: Vec<PathBuf>,
    /// Most recently used last.
    databases: Vec<Database>,
}

impl Engine {
    pub fn new(config: Config) -> Result<Engine, String> {
        let roots = config
            .roots
            .iter()
            .map(|r| {
                r.canonicalize()
                    .map_err(|e| format!("--root {}: {e}", r.display()))
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut engine = Engine {
            config,
            roots,
            databases: Vec::new(),
        };
        // The default database, loaded now so that a wrong path fails at
        // start rather than at the first call.
        let default = engine.config.descriptor_set.clone();
        let db = engine.database(default.as_deref())?;
        eprintln!(
            "prototools-mcp: database {} ({} files, {} types)",
            db.describe()["path"].as_str().unwrap_or_default(),
            db.files,
            db.types
        );
        Ok(engine)
    }

    /// The database at `path`, or the default one, loaded once.
    fn database(&mut self, path: Option<&Path>) -> Result<&mut Database, String> {
        let wanted = match path.or(self.config.descriptor_set.as_deref()) {
            Some(p) => Some(
                p.canonicalize()
                    .map_err(|e| format!("descriptor set {}: {e}", p.display()))?,
            ),
            None => None,
        };
        let at = match self.databases.iter().position(|d| d.path == wanted) {
            Some(at) => at,
            None => {
                let db = Database::load(wanted.as_deref())?;
                if self.databases.len() == LOADED_DATABASES {
                    self.databases.remove(0);
                }
                self.databases.push(db);
                self.databases.len() - 1
            }
        };
        let db = self.databases.remove(at);
        self.databases.push(db);
        Ok(self.databases.last_mut().expect("just pushed"))
    }

    /// A call's `descriptor_set`, under the roots like any file it names
    /// (S2), or the default one.
    fn call_database(&mut self, given: Option<&str>) -> Result<&mut Database, String> {
        match given {
            Some(p) => {
                let path = self.rooted(Path::new(p))?;
                self.database(Some(&path))
            }
            None => self.database(None),
        }
    }

    /// A path given in a call: relative to the first root (spec 0547 S1).
    fn resolve(&self, path: &Path) -> PathBuf {
        match self.roots.first() {
            Some(root) if path.is_relative() => root.join(path),
            _ => path.to_path_buf(),
        }
    }

    /// The path as given, and what it was taken relative to (spec 0547
    /// S2), for an error.
    fn given(&self, path: &Path) -> String {
        match self.roots.first() {
            Some(root) if path.is_relative() => {
                format!(
                    "{} (relative to the root {})",
                    path.display(),
                    root.display()
                )
            }
            _ => path.display().to_string(),
        }
    }

    /// A path given in a call, under the roots, canonical (0543 S3, 0547
    /// S1).
    fn rooted(&self, path: &Path) -> Result<PathBuf, String> {
        let canonical = self
            .resolve(path)
            .canonicalize()
            .map_err(|e| format!("{}: {e}", self.given(path)))?;
        if self.roots.iter().any(|r| canonical.starts_with(r)) {
            Ok(canonical)
        } else {
            Err(format!(
                "{} is outside the server's roots ({})",
                path.display(),
                self.roots
                    .iter()
                    .map(|r| r.display().to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            ))
        }
    }

    fn blob(&self, arg: &BlobArg) -> Result<Blob, String> {
        let given = [arg.path.is_some(), arg.base64.is_some(), arg.hex.is_some()];
        if given.iter().filter(|&&g| g).count() != 1 {
            return Err("a blob is exactly one of path, base64 or hex".to_string());
        }
        let too_big = |len: u64| {
            format!(
                "the blob is {len} bytes, over the server's --max-blob of {} bytes",
                self.config.max_blob
            )
        };
        if let Some(text) = &arg.path {
            let split =
                range::split(text, |p| self.resolve(p).exists()).map_err(|e| e.to_string())?;
            let path = self.rooted(&split.path)?;
            let size = std::fs::metadata(&path)
                .map_err(|e| format!("{}: {e}", path.display()))?
                .len();
            let (start, len) = match split.range {
                Some(r) => {
                    r.check(size).map_err(|e| format!("{text}: {e}"))?;
                    (r.start, r.end - r.start)
                }
                None => (0, size),
            };
            if len > self.config.max_blob {
                return Err(too_big(len));
            }
            let bytes = range::read(&RangedPath {
                path: path.clone(),
                range: split.range,
            })
            .map_err(|e| format!("{text}: {e}"))?;
            return Ok(Blob {
                bytes,
                file: Some((path, start)),
                source: text.clone(),
            });
        }
        let bytes = if let Some(b) = &arg.base64 {
            base64::engine::general_purpose::STANDARD
                .decode(b.trim())
                .map_err(|e| format!("base64: {e}"))?
        } else {
            let h: String = arg
                .hex
                .as_deref()
                .unwrap_or_default()
                .split_whitespace()
                .collect();
            hex_decode(&h)?
        };
        if bytes.len() as u64 > self.config.max_blob {
            return Err(too_big(bytes.len() as u64));
        }
        Ok(Blob {
            bytes,
            file: None,
            source: if arg.base64.is_some() {
                "base64"
            } else {
                "hex"
            }
            .to_string(),
        })
    }

    // ── guess_type (S4) ─────────────────────────────────────────────────

    pub fn guess_type(&mut self, a: GuessType) -> Result<Value, String> {
        let blob = self.blob(&a.blob)?;
        let db = self.call_database(a.descriptor_set.as_deref())?;
        let (guess, _) = guess(db, &blob, a.top.unwrap_or(5))?;
        let mut out = guess;
        out["database"] = db.describe();
        out["blob"] = blob.describe();
        Ok(out)
    }

    // ── decode (S5) ─────────────────────────────────────────────────────

    pub fn decode(&mut self, a: Decode) -> Result<Value, String> {
        let blob = self.blob(&a.blob)?;
        let max_depth = a.max_depth.unwrap_or(4);
        let max_fields = a.max_fields.unwrap_or(200).max(1);
        let max_result = self.config.max_result;
        let key = call_key(&(
            "decode",
            &blob.source,
            &a.r#type,
            &a.field,
            max_depth,
            &a.descriptor_set,
        ));
        let start = match &a.cursor {
            Some(c) => read_cursor(c, key)?,
            None => 0,
        };
        let db = self.call_database(a.descriptor_set.as_deref())?;
        let (root, verdict) = match &a.r#type {
            Some(t) => (Some(named_message(db, t)?), None),
            None => {
                let (guess, winner) = guess(db, &blob, 5)?;
                match winner {
                    Some(w) => (Some(named_message(db, &w)?), Some(guess["verdict"].clone())),
                    None => {
                        let mut out = guess;
                        out["database"] = db.describe();
                        out["blob"] = blob.describe();
                        out["decoded"] = Value::Bool(false);
                        return Ok(out);
                    }
                }
            }
        };
        let type_name = root.as_ref().map(|m| m.full_name().to_string());
        let (rendered, fqdns) = render(db, &blob.bytes, root.as_ref())?;
        let spans = &rendered.spans;
        let top = prototools_findings::tree(spans);
        let walker = Walk {
            spans,
            fqdns: &fqdns,
            max_depth,
        };
        let mut walk = Vec::new();
        match a.field.as_deref() {
            // The whole message: its fields in document order, every one
            // once with its path, so that a cursor is an index into them.
            None => walker.flatten(&top, "", type_name.clone(), 0, &mut walk),
            // One field, and what is under it.
            Some(field) => {
                let (node, owner) = select(&top, spans, &fqdns, field, type_name.clone())?;
                let cut = max_depth <= 1 && !node.children.is_empty();
                walk.push(Item {
                    span: node.span,
                    path: field.to_string(),
                    depth: 0,
                    owner,
                    children: node.children.len(),
                    cut,
                });
                if !cut {
                    let inner = fqdns.get(spans[node.span].type_fqdn).map(str::to_string);
                    walker.flatten(&node.children, field, inner, 1, &mut walk);
                }
            }
        }

        let mut fields = Vec::new();
        let mut size = 0;
        let mut next = None;
        for (k, item) in walk.iter().enumerate().skip(start) {
            if fields.len() == max_fields {
                next = Some(k);
                break;
            }
            let field = describe_field(db, &blob, spans, &fqdns, item);
            let len = field.to_string().len() + 1;
            if size + len > max_result.saturating_sub(1024) && !fields.is_empty() {
                next = Some(k);
                break;
            }
            size += len;
            fields.push(field);
        }
        let mut out = json!({
            "database": db.describe(),
            "type": type_name,
            "blob": blob.describe(),
            "fields": fields,
            "truncated": next.is_some(),
        });
        if let Some(v) = verdict {
            out["verdict"] = v;
        }
        if let Some(k) = next {
            out["cursor"] = Value::String(write_cursor(k, key));
            out["remaining"] = json!(walk.len() - k);
        }
        Ok(out)
    }

    // ── show_type (S6) ──────────────────────────────────────────────────

    pub fn show_type(&mut self, a: ShowType) -> Result<Value, String> {
        let depth = a.depth.unwrap_or(1);
        let db = self.call_database(a.descriptor_set.as_deref())?;
        let wanted = a.name.trim_start_matches('.');
        let names = db.type_names();
        let full = if names.binary_search_by(|n| n.as_str().cmp(wanted)).is_ok() {
            wanted.to_string()
        } else {
            let suffix = format!(".{wanted}");
            let matches: Vec<&String> = names.iter().filter(|n| n.ends_with(&suffix)).collect();
            match matches.len() {
                0 => {
                    return Err(format!(
                        "no type named {wanted} in {}",
                        db.describe()["path"]
                    ))
                }
                1 => matches[0].clone(),
                n => {
                    return Ok(json!({
                        "database": db.describe(),
                        "matches": matches.iter().take(MATCHES_LISTED).collect::<Vec<_>>(),
                        "count": n,
                    }))
                }
            }
        };
        let mut seen = std::collections::HashSet::new();
        seen.insert(full.clone());
        let mut out = describe_type(db, &full)?;
        let mut references = Vec::new();
        let mut frontier = type_references(&out);
        for _ in 0..depth {
            let mut next = Vec::new();
            for name in frontier {
                if seen.insert(name.clone()) {
                    if let Ok(t) = describe_type(db, &name) {
                        next.extend(type_references(&t));
                        references.push(t);
                    }
                }
            }
            frontier = next;
        }
        out["references"] = Value::Array(references);
        out["database"] = db.describe();
        Ok(out)
    }

    // ── address_range (S8) ──────────────────────────────────────────────

    pub fn address_range(&mut self, a: AddressRange) -> Result<Value, String> {
        let single = match (&a.vaddr, &a.len, &a.ranges) {
            (Some(vaddr), Some(len), None) => Some((vaddr, len)),
            (None, None, Some(ranges)) => {
                if ranges.len() > MAX_ADDRESSES {
                    return Err(format!(
                        "{} ranges, over the {MAX_ADDRESSES} a call takes",
                        ranges.len()
                    ));
                }
                None
            }
            _ => return Err("give vaddr and len, or ranges".to_string()),
        };
        let path = self.rooted(Path::new(&a.path))?;
        let mut file =
            std::fs::File::open(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        let elf = fdp_scan::elf::Elf::read(&mut file)
            .map_err(|e| format!("{}: {e}", path.display()))?
            .ok_or_else(|| format!("{}: not an ELF file", path.display()))?;
        if let Some((vaddr, len)) = single {
            let mut out = map_address(&elf, &path, vaddr, len)?;
            out["note"] = Value::String(ON_DISK.to_string());
            return Ok(out);
        }
        let ranges: Vec<Value> = a
            .ranges
            .iter()
            .flatten()
            .map(|r| {
                map_address(&elf, &path, &r.vaddr, &r.len).unwrap_or_else(|e| {
                    json!({"vaddr": number_text(&r.vaddr), "len": number_text(&r.len), "error": e})
                })
            })
            .collect();
        Ok(json!({"ranges": ranges, "note": ON_DISK}))
    }

    // ── findings (S15) ──────────────────────────────────────────────────

    pub fn findings(&mut self, a: Findings) -> Result<Value, String> {
        let started = Instant::now();
        let blob = self.blob(&a.blob)?;
        let threads = self.config.threads;
        // Leave time to answer: the sweep stops a little before the
        // deadline, and says where to resume.
        let deadline = started + self.config.deadline.mul_f32(0.8);
        let key = call_key(&(
            "findings",
            &blob.source,
            &a.r#type,
            &a.field,
            &a.descriptor_set,
            (a.min_len, a.max_len),
        ));
        let kind = a
            .kind
            .as_deref()
            .map(prototools_findings::FindingKind::parse)
            .transpose()?;
        let only = a
            .field
            .as_deref()
            .map(prototools_findings::parse_path)
            .transpose()?;
        let start = match &a.cursor {
            Some(c) => read_cursor(c, key)?,
            None => 0,
        };
        let db = self.call_database(a.descriptor_set.as_deref())?;
        let (root, verdict) = match &a.r#type {
            Some(t) => (Some(named_message(db, t)?), None),
            None => {
                let (guess, winner) = guess(db, &blob, 5)?;
                match winner {
                    Some(w) => (Some(named_message(db, &w)?), Some(guess["verdict"].clone())),
                    None => {
                        let mut out = guess;
                        out["database"] = db.describe();
                        out["blob"] = blob.describe();
                        out["swept"] = json!(0);
                        return Ok(out);
                    }
                }
            }
        };
        let type_name = root.as_ref().map(|m| m.full_name().to_string());
        let (rendered, fqdns) = render(db, &blob.bytes, root.as_ref())?;
        let mut nodes = prototools_findings::nodes(&rendered.spans, &fqdns, &blob.bytes);
        prototools_findings::select(
            &mut nodes,
            only.as_deref(),
            a.min_len.unwrap_or(0)..=a.max_len.unwrap_or(usize::MAX),
        )
        .map_err(|e| format!("field {}: {e}", a.field.as_deref().unwrap_or_default()))?;
        let graph = db.graph()?;
        let mut swept = prototools_findings::sweep(
            &blob.bytes,
            &nodes,
            start,
            graph.graph(),
            &ScoringOpts::default(),
            prototools_findings::Budget {
                max_nodes: a.max_nodes.unwrap_or(200).max(1),
                deadline: Some(deadline),
                threads,
            },
        );
        prototools_findings::keep_kind(&mut swept.findings, kind);
        let findings: Vec<Value> = swept
            .findings
            .iter()
            .map(|f| {
                let mut v = f.json();
                if let Some(r) = blob.place(&f.at) {
                    v["range"] = Value::String(r);
                }
                v
            })
            .collect();
        let mut out = json!({
            "database": db.describe(),
            "type": type_name,
            "blob": blob.describe(),
            "swept": swept.swept,
            "findings": findings,
        });
        if let Some(v) = verdict {
            out["verdict"] = v;
        }
        if let Some(i) = swept.resume_at {
            out["cursor"] = Value::String(write_cursor(i, key));
            out["omitted"] = json!(nodes[i..].iter().filter(|n| n.swept).count());
        }
        Ok(out)
    }
}

// ── Shared pieces ───────────────────────────────────────────────────────

/// address_range's note on what it reads (0543 S8).
const ON_DISK: &str = "the bytes as they are in the file, not as loaded and relocated";

/// The most entries of address_range's `ranges` (spec 0547 S8).
const MAX_ADDRESSES: usize = 4096;

/// One address of address_range: its file range, segment and section.
fn map_address(
    elf: &fdp_scan::elf::Elf,
    path: &Path,
    vaddr: &Number,
    len: &Number,
) -> Result<Value, String> {
    let vaddr = vaddr.value().map_err(|e| format!("vaddr: {e}"))?;
    let len = len.value().map_err(|e| format!("len: {e}"))?;
    let range = elf.file_range(vaddr, len).map_err(|e| e.to_string())?;
    let segment = elf.segment_at(vaddr).expect("file_range found it");
    let section = elf.place(range.clone()).section.map(str::to_string);
    Ok(json!({
        "range": RangedPath { path: path.to_path_buf(), range: Some(ByteRange { start: range.start, end: range.end }) }.to_string(),
        "segment": {
            "vaddr": format!("{:#x}", segment.vaddr),
            "offset": segment.offset,
            "file_size": segment.file_size,
        },
        "section": section,
    }))
}

/// A number argument as it was given, for an error entry.
fn number_text(n: &Number) -> Value {
    match n {
        Number::Int(v) => Value::from(*v),
        Number::Text(t) => Value::String(t.clone()),
    }
}

/// S4's result, and the winner when the verdict is `clear`.
fn guess(db: &Database, blob: &Blob, top: usize) -> Result<(Value, Option<String>), String> {
    let graph = db.graph()?;
    let ranking = rank_types(&blob.bytes, graph, &ScoringOpts::default());
    let alive: Vec<_> = ranking.iter().filter(|r| !r.vetoed).collect();
    let outcome = judge_ranking(&ranking, MinScore::default());
    let (verdict, winner) = match &outcome {
        Ok(InferOutcome::Unique(w)) => ("clear", Some(w.fqdn.clone())),
        Ok(InferOutcome::Ambiguous(_)) => ("ambiguous", None),
        Ok(InferOutcome::BelowThreshold { .. }) => ("none", None),
        Err(_) if !ranking.is_empty() => ("none", None),
        Err(e) => return Err(e.clone()),
    };
    let best = alive.first().map(|r| r.score());
    let tied = best.map_or(0, |b| alive.iter().filter(|r| r.score() == b).count());
    let margin = best.and_then(|b| {
        alive
            .iter()
            .map(|r| r.score())
            .find(|&s| s < b)
            .map(|s| b - s)
    });
    let candidates: Vec<Value> = alive
        .iter()
        .take(top)
        .map(|r| {
            json!({
                "type": r.fqdn,
                "score": r.score(),
                "matched": r.matches,
                "unknown": r.unknowns,
                "out_of_range": r.out_of_range,
                "non_canonical": r.non_canonical,
                "mismatches": r.mismatches,
                "truncated": r.truncated,
                "packing": r.packing,
            })
        })
        .collect();
    Ok((
        json!({
            "verdict": verdict,
            "margin": margin,
            "tied": tied,
            "candidates": candidates,
            "omitted": alive.len().saturating_sub(top),
            "vetoed": ranking.len() - alive.len(),
        }),
        winner,
    ))
}

fn named_message(db: &mut Database, name: &str) -> Result<Message, String> {
    db.message(name)
        .ok_or_else(|| format!("no message type named {name} in {}", db.describe()["path"]))
}

fn render(
    db: &mut Database,
    bytes: &[u8],
    root: Option<&Message>,
) -> Result<
    (
        prototext_core::serialize::render_text::IndexedRender,
        FqdnTable,
    ),
    String,
> {
    let _ext = prototext::run::install_loaders(&mut db.ctx);
    let rendered = prototools_findings::render(bytes, root).map_err(|e| e.to_string());
    prototext_core::clear_any_loader();
    rendered
}

/// The node `field` names, and the type it is a field of.
fn select<'t>(
    top: &'t [Tree],
    spans: &[NodeSpan],
    fqdns: &FqdnTable,
    field: &str,
    root_type: Option<String>,
) -> Result<(&'t Tree, Option<String>), String> {
    let mut forest = top;
    let mut owner = root_type;
    let mut found: Option<&Tree> = None;
    for (number, occurrence) in prototools_findings::parse_path(field)? {
        if let Some(node) = found {
            owner = fqdns.get(spans[node.span].type_fqdn).map(str::to_string);
            forest = &node.children;
        }
        found = Some(
            forest
                .iter()
                .filter(|t| {
                    spans[t.span].field_number == number
                        && spans[t.span].packed_record_start == NO_PACKED_RECORD
                })
                .nth(occurrence as usize)
                .ok_or_else(|| format!("field {field}: no field {number}[{occurrence}] here"))?,
        );
    }
    found
        .map(|node| (node, owner))
        .ok_or_else(|| "field: an empty path".to_string())
}

/// One field of the walk.
struct Item {
    span: usize,
    path: String,
    depth: usize,
    /// The message type it is a field of.
    owner: Option<String>,
    children: usize,
    cut: bool,
}

/// The walk's fixed inputs.
struct Walk<'a> {
    spans: &'a [NodeSpan],
    fqdns: &'a FqdnTable,
    max_depth: usize,
}

impl Walk<'_> {
    /// `forest`'s fields in document order, each followed by its own
    /// unless the depth budget cuts it.
    fn flatten(
        &self,
        forest: &[Tree],
        path: &str,
        owner: Option<String>,
        depth: usize,
        out: &mut Vec<Item>,
    ) {
        let spans = self.spans;
        let mut counts = std::collections::HashMap::<u32, u32>::new();
        for t in forest {
            *counts.entry(spans[t.span].field_number).or_default() += 1;
        }
        let mut seen = std::collections::HashMap::<u32, u32>::new();
        for t in forest {
            let span = &spans[t.span];
            let number = span.field_number;
            let k = seen.entry(number).or_default();
            let step = if counts[&number] > 1 {
                format!("{number}[{k}]")
            } else {
                number.to_string()
            };
            *k += 1;
            let path = if path.is_empty() {
                step
            } else {
                format!("{path}/{step}")
            };
            let cut = depth + 1 >= self.max_depth && !t.children.is_empty();
            out.push(Item {
                span: t.span,
                path: path.clone(),
                depth,
                owner: owner.clone(),
                children: t.children.len(),
                cut,
            });
            if !cut {
                let inner = self.fqdns.get(span.type_fqdn).map(str::to_string);
                self.flatten(&t.children, &path, inner, depth + 1, out);
            }
        }
    }
}

fn describe_field(
    db: &mut Database,
    blob: &Blob,
    spans: &[NodeSpan],
    fqdns: &FqdnTable,
    item: &Item,
) -> Value {
    let span = &spans[item.span];
    let raw = span.raw_range.start as usize..span.raw_range.end as usize;
    let declared = item
        .owner
        .as_deref()
        .and_then(|o| db.message(o))
        .and_then(|m| {
            m.get_field(span.field_number)
                .or_else(|| m.get_extension(span.field_number))
        });
    let wire = u32::from(span.wire_type());
    let mut out = json!({
        "path": item.path,
        "depth": item.depth,
        "number": span.field_number,
        "wire_type": wire_name(wire),
        "at": [raw.start, raw.end],
    });
    if let Some(f) = &declared {
        out["name"] = Value::String(if f.is_extension() {
            format!("[{}]", f.full_name())
        } else {
            f.name().to_string()
        });
        out["type"] = Value::String(kind_name(&f.kind()));
    } else if let Some(t) = fqdns.get(span.type_fqdn) {
        out["type"] = Value::String(t.to_string());
    }
    let packed = span.packed_record_start != NO_PACKED_RECORD;
    if packed {
        out["packed"] = Value::Bool(true);
    }
    if span.kind == NodeKind::Message {
        if let Some(t) = fqdns.get(span.type_fqdn) {
            out["type"] = Value::String(t.to_string());
        }
        out["fields"] = json!(item.children);
        if item.cut {
            out["cut"] = Value::Bool(true);
        }
        let payload = prototools_findings::payload_range(&blob.bytes, raw.clone());
        if let Some(r) = blob.place(&payload) {
            out["payload"] = Value::String(r);
        }
        return out;
    }
    // The value's bytes: after the tag, unless an element of a packed run,
    // whose range is the value alone.
    let value_at = if packed {
        raw.start
    } else {
        parse_wiretag(&blob.bytes, raw.start).next_pos
    };
    let kind = declared.as_ref().map(|f| f.kind());
    match wire {
        WT_VARINT => {
            let v = parse_varint(&blob.bytes, value_at).varint.unwrap_or(0);
            out["value"] = varint_value(v, kind.as_ref());
        }
        WT_I64 if value_at + 8 <= raw.end => {
            let b: [u8; 8] = blob.bytes[value_at..value_at + 8]
                .try_into()
                .expect("8 bytes");
            out["value"] = match kind {
                Some(Kind::Double) => json!(f64::from_le_bytes(b)),
                Some(Kind::Sfixed64) => int(i64::from_le_bytes(b) as i128),
                _ => int(u64::from_le_bytes(b) as i128),
            };
        }
        WT_I32 if value_at + 4 <= raw.end => {
            let b: [u8; 4] = blob.bytes[value_at..value_at + 4]
                .try_into()
                .expect("4 bytes");
            out["value"] = match kind {
                Some(Kind::Float) => json!(f32::from_le_bytes(b)),
                Some(Kind::Sfixed32) => json!(i32::from_le_bytes(b)),
                _ => json!(u32::from_le_bytes(b)),
            };
        }
        WT_LEN | WT_START_GROUP => {
            let payload = prototools_findings::payload_range(&blob.bytes, raw.clone());
            let bytes = &blob.bytes[payload.clone()];
            let text = !matches!(kind, Some(Kind::Bytes)) && span.kind == NodeKind::String;
            match std::str::from_utf8(bytes) {
                Ok(s) if text || matches!(kind, Some(Kind::String)) => {
                    out["value"] = Value::String(s.to_string());
                }
                _ => {
                    out["hex"] = Value::String(hex(&bytes[..bytes.len().min(BYTES_SHOWN)]));
                    out["len"] = json!(bytes.len());
                    if let Some(r) = blob.place(&payload) {
                        out["payload"] = Value::String(r);
                    }
                }
            }
        }
        _ => {
            out["malformed"] = Value::Bool(true);
        }
    }
    out
}

/// A JSON number when it is exact in a double, a string otherwise (S5).
fn int(v: i128) -> Value {
    if v.unsigned_abs() < (1u128 << 53) {
        json!(v as i64)
    } else {
        Value::String(v.to_string())
    }
}

fn varint_value(v: u64, kind: Option<&Kind>) -> Value {
    match kind {
        Some(Kind::Bool) => Value::Bool(v != 0),
        Some(Kind::Int64) => int(v as i64 as i128),
        Some(Kind::Int32) => json!(v as i32),
        Some(Kind::Uint32) => json!(v as u32),
        Some(Kind::Sint32 | Kind::Sint64) => int(((v >> 1) as i64 ^ -((v & 1) as i64)) as i128),
        Some(Kind::Enum(e)) => {
            let number = v as i32;
            match e.values().find(|x| x.number() == number) {
                Some(x) => json!({"number": number, "name": x.name()}),
                None => json!({"number": number}),
            }
        }
        _ => int(v as i128),
    }
}

fn wire_name(wire: u32) -> &'static str {
    match wire {
        WT_VARINT => "varint",
        WT_I64 => "i64",
        WT_LEN => "len",
        WT_START_GROUP => "group",
        WT_I32 => "i32",
        _ => "malformed",
    }
}

fn kind_name(kind: &Kind) -> String {
    match kind {
        Kind::Double => "double",
        Kind::Float => "float",
        Kind::Int64 => "int64",
        Kind::Uint64 => "uint64",
        Kind::Int32 => "int32",
        Kind::Fixed64 => "fixed64",
        Kind::Fixed32 => "fixed32",
        Kind::Bool => "bool",
        Kind::String => "string",
        Kind::Bytes => "bytes",
        Kind::Uint32 => "uint32",
        Kind::Sfixed32 => "sfixed32",
        Kind::Sfixed64 => "sfixed64",
        Kind::Sint32 => "sint32",
        Kind::Sint64 => "sint64",
        Kind::Message(m) => return m.full_name().to_string(),
        Kind::Enum(e) => return e.full_name().to_string(),
    }
    .to_string()
}

fn label(c: Cardinality) -> &'static str {
    match c {
        Cardinality::Optional => "optional",
        Cardinality::Required => "required",
        Cardinality::Repeated => "repeated",
    }
}

/// S6's description of one type.
fn describe_type(db: &mut Database, name: &str) -> Result<Value, String> {
    if let Some(m) = db.message(name) {
        if let Some(lazy) = db.ctx.lazy.as_mut() {
            let _ = lazy.load_extensions_of(name);
        }
        let file = m.parent_file();
        let fields: Vec<Value> = m
            .fields()
            .map(|f| json!({"number": f.number(), "name": f.name(), "label": label(f.cardinality()), "type": kind_name(&f.kind())}))
            .collect();
        let nested: Vec<String> = m
            .child_messages()
            .map(|c| c.full_name().to_string())
            .chain(m.child_enums().map(|e| e.full_name().to_string()))
            .collect();
        let extensions: Vec<Value> = m
            .all_extensions()
            .iter()
            .map(|f| json!({"number": f.number(), "name": f.full_name(), "type": kind_name(&f.kind()), "file": f.parent_file().name()}))
            .collect();
        return Ok(json!({
            "type": m.full_name(),
            "kind": "message",
            "file": file.name(),
            "package": file.package_name(),
            "fields": fields,
            "nested": nested,
            "extensions": extensions,
        }));
    }
    if let Some(e) = db.enumeration(name) {
        let file = e.parent_file();
        let values: Vec<Value> = e
            .values()
            .map(|v| json!({"number": v.number(), "name": v.name()}))
            .collect();
        return Ok(json!({
            "type": e.full_name(),
            "kind": "enum",
            "file": file.name(),
            "package": file.package_name(),
            "values": values,
        }));
    }
    Err(format!("no type named {name}"))
}

/// The message and enum types a description's fields use.
fn type_references(t: &Value) -> Vec<String> {
    t["fields"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f["type"].as_str())
        .filter(|ty| ty.contains('.'))
        .map(str::to_string)
        .collect()
}

// ── Cursors (S5) ────────────────────────────────────────────────────────

/// A hash of the arguments a cursor belongs to.
fn call_key(args: &impl Hash) -> u64 {
    let mut h = DefaultHasher::new();
    args.hash(&mut h);
    h.finish()
}

fn write_cursor(at: usize, key: u64) -> String {
    format!("{at}.{key:016x}")
}

fn read_cursor(cursor: &str, key: u64) -> Result<usize, String> {
    let bad = || "not a cursor this server gave".to_string();
    let (at, k) = cursor.split_once('.').ok_or_else(bad)?;
    let k = u64::from_str_radix(k, 16).map_err(|_| bad())?;
    if k != key {
        return Err(
            "the cursor belongs to a call with other arguments: repeat them, or drop the cursor"
                .to_string(),
        );
    }
    at.parse().map_err(|_| bad())
}

// ── Bytes ───────────────────────────────────────────────────────────────

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hex_decode(text: &str) -> Result<Vec<u8>, String> {
    if !text.len().is_multiple_of(2) {
        return Err("hex: an odd number of digits".to_string());
    }
    (0..text.len())
        .step_by(2)
        .map(|i| {
            u8::from_str_radix(&text[i..i + 2], 16)
                .map_err(|_| format!("hex: not a byte: {:?}", &text[i..i + 2]))
        })
        .collect()
}
