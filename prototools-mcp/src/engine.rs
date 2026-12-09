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
use prototext_core::schema::{Cardinality, Enum, Message};
use prototext_core::serialize::render_text::FqdnTable;
use prototext_graph::score::{Candidates, MinScore, ScoringOpts};
use prototools_complete::catalog::{self, Catalog, NameError, Named, Status};
use prototools_complete::db::Resolved;
use prototools_complete::range::{self, ByteRange, RangedPath};
use prototools_findings::fields::{self, FieldValue};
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
    /// The operator's database (spec 0554 S4 step 3).
    pub default: Option<Resolved>,
    pub catalog: Option<Catalog>,
    pub roots: Vec<PathBuf>,
    /// `--root`, or `working directory` when none was given.
    pub roots_source: &'static str,
    pub max_blob: u64,
    pub max_result: usize,
    pub deadline: Duration,
    pub threads: usize,
}

struct Database {
    /// `None`: the built-in well-known types.
    path: Option<PathBuf>,
    /// The catalog entry at this path, if any (0554 S10).
    catalog_name: Option<String>,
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
            catalog_name: None,
            ctx,
            files,
            types,
        })
    }

    /// Its path, or that it is the built-in types.
    fn name(&self) -> String {
        prototext_graph::score::database_name(self.path.as_deref())
    }

    fn describe(&self) -> Value {
        let mut d = json!({
            "path": self.name(),
            "files": self.files,
            "types": self.types,
            "graph": self.ctx.graph.is_some(),
        });
        if let Some(name) = &self.catalog_name {
            d["catalog_name"] = json!(name);
        }
        d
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
    /// For a file: what of it was read, its members and range (0548 S8).
    file: Option<RangedPath>,
    source: String,
}

impl Blob {
    /// `FILE@ORIGIN` of `at`, relative to the blob, for a file: inside the
    /// same members (0548 S11), so that it feeds back.
    fn place(&self, at: &std::ops::Range<usize>) -> Option<String> {
        self.file
            .as_ref()
            .map(|f| f.sub(at.start as u64, at.end as u64).to_string())
    }

    fn describe(&self) -> Value {
        let mut out = json!({"source": self.source, "len": self.bytes.len()});
        if let Some(r) = self.place(&(0..self.bytes.len())) {
            out["range"] = Value::String(r);
        }
        out
    }
}

pub struct Engine {
    config: Config,
    roots: Vec<PathBuf>,
    /// Most recently used last.
    databases: Vec<Database>,
    /// The database a call without `db` uses (0554 S4); `None`: there is
    /// none, and such a call fails listing the catalog.
    session: Option<Session>,
}

/// The session's default database, and where it came from.
#[derive(Clone)]
struct Session {
    /// Canonical; `None`: the built-in types.
    key: Option<PathBuf>,
    /// The value as chosen: a catalog name, a path, or `built-in`.
    chosen: String,
    /// `use_db`, `--db` (or its old spelling), `PROTOTOOLS_DB`,
    /// `PROTOTEXT_DESCRIPTOR_SET`, or `built-in`.
    source: String,
}

impl Session {
    fn describe(session: Option<&Session>) -> Value {
        match session {
            Some(s) => json!({"db": s.chosen, "source": s.source}),
            None => json!({"db": null, "source": "none"}),
        }
    }
}

impl Engine {
    pub fn new(config: Config) -> Result<Engine, String> {
        let roots = config
            .roots
            .iter()
            .map(|r| {
                r.canonicalize().map_err(|e| {
                    format!("--root {} ({}): {e}", r.display(), catalog::display_dir(r))
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut engine = Engine {
            config,
            roots,
            databases: Vec::new(),
            session: None,
        };
        if let Some(c) = &engine.config.catalog {
            for e in &c.entries {
                eprintln!(
                    "prototools-mcp: catalog {}: {}",
                    e.name,
                    e.status.describe()
                );
            }
        }
        // The operator's database, loaded now so that a wrong path fails
        // at start rather than at the first call (S5).
        let session = match engine.config.default.take() {
            Some(r) => {
                let key = Some(operator_path(&r)?);
                engine.database(key.clone())?;
                let chosen = r.entry.unwrap_or_else(|| r.path.display().to_string());
                Some(Session {
                    key,
                    chosen,
                    source: r.source,
                })
            }
            // With a catalog, the model chooses (S4 step 4).
            None if engine.config.catalog.is_some() => None,
            None => {
                engine.database(None)?;
                Some(Session {
                    key: None,
                    chosen: "built-in".to_string(),
                    source: "built-in".to_string(),
                })
            }
        };
        engine.session = session;
        match &engine.session {
            Some(s) => {
                let db = engine.database(s.key.clone())?;
                eprintln!(
                    "prototools-mcp: database {} ({} files, {} types{})",
                    db.describe()["path"].as_str().unwrap_or_default(),
                    db.files,
                    db.types,
                    if db.ctx.graph.is_some() {
                        ""
                    } else {
                        ", no scoring graph"
                    }
                )
            }
            None => eprintln!(
                "prototools-mcp: no default database: a call names one, or use_db chooses one"
            ),
        }
        Ok(engine)
    }

    /// The database at canonical `key` (`None`: the built-in types),
    /// loaded once.
    fn database(&mut self, key: Option<PathBuf>) -> Result<&mut Database, String> {
        let at = match self.databases.iter().position(|d| d.path == key) {
            Some(at) => at,
            None => {
                let mut db = Database::load(key.as_deref())?;
                db.catalog_name = self.config.catalog.as_ref().and_then(|c| {
                    c.entries
                        .iter()
                        .find(|e| e.path.canonicalize().ok() == key)
                        .map(|e| e.name.clone())
                });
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

    /// What a `db` value names (S3): a catalog entry, else a path under
    /// the roots, checked (S5); canonical.
    fn chosen(&self, value: &str) -> Result<PathBuf, String> {
        let named = catalog::name_or_path(self.config.catalog.as_ref(), value, |p| self.resolve(p));
        match named {
            Ok(Named::Entry { path, .. }) => path
                .canonicalize()
                .map_err(|e| format!("catalog entry {value}: {}: {e}", path.display())),
            Ok(Named::Path(p)) => {
                let path = self.rooted(&p)?;
                if let Status::Missing(why) = catalog::check(&path, value, Path::new("")) {
                    return Err(why);
                }
                Ok(path)
            }
            Err(NameError::Ambiguous(m) | NameError::Missing(m)) => Err(m),
        }
    }

    /// A call's `db`, or the session's (S4).
    fn call_database(&mut self, given: Option<&str>) -> Result<&mut Database, String> {
        let key = match given {
            Some(v) => Some(self.chosen(v)?),
            None => match &self.session {
                Some(s) => s.key.clone(),
                None => return Err(self.no_default()),
            },
        };
        self.database(key)
    }

    /// S4 step 4.
    fn no_default(&self) -> String {
        let (file, listing) = match &self.config.catalog {
            Some(c) => (c.file.display().to_string(), c.listing()),
            None => (String::new(), String::new()),
        };
        format!(
            "no database chosen: pass `db`, or call use_db with one of the catalog's entries ({file}):{listing}"
        )
    }

    /// Spec 0554 S6.
    pub fn use_db(&mut self, a: UseDb) -> Result<Value, String> {
        let key = self.chosen(&a.db)?;
        let db = self.database(Some(key.clone()))?;
        let described = db.describe();
        let replaced = Session::describe(self.session.as_ref());
        self.session = Some(Session {
            key: Some(key),
            chosen: a.db,
            source: "use_db".to_string(),
        });
        Ok(json!({"database": described, "replaced": replaced}))
    }

    /// Spec 0554 S7.
    pub fn about(&self) -> Value {
        let catalog = self.config.catalog.as_ref().map(|c| {
            json!({
                "file": c.file.display().to_string(),
                "entries": c.entries.iter().map(|e| {
                    let mut entry = json!({
                        "name": e.name,
                        "path": e.written,
                        "absolute": std::path::absolute(&e.path)
                            .unwrap_or_else(|_| e.path.clone())
                            .display()
                            .to_string(),
                        "description": e.description,
                    });
                    match &e.status {
                        Status::Available { graph, index } => {
                            entry["status"] = json!("available");
                            entry["graph"] = json!(graph);
                            entry["index"] = json!(index);
                        }
                        Status::Missing(why) => {
                            entry["status"] = json!("missing");
                            entry["reason"] = json!(why);
                        }
                    }
                    entry
                }).collect::<Vec<_>>(),
            })
        });
        json!({
            "version": env!("CARGO_PKG_VERSION"),
            "roots": self.roots.iter().map(|r| json!({
                "path": r.display().to_string(),
                "source": self.config.roots_source,
            })).collect::<Vec<_>>(),
            "catalog": catalog,
            "default": Session::describe(self.session.as_ref()),
            "loaded": self.databases.iter().rev().map(Database::name).collect::<Vec<_>>(),
        })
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
                    "{} ({}, relative to the root {})",
                    path.display(),
                    root.join(path).display(),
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
            let place = RangedPath { path, ..split };
            if place.origin.layers.is_empty() {
                let size = std::fs::metadata(&place.path)
                    .map_err(|e| format!("{}: {e}", place.path.display()))?
                    .len();
                let len = match place.range {
                    Some(r) => {
                        r.check(size).map_err(|e| format!("{text}: {e}"))?;
                        r.end - r.start
                    }
                    None => size,
                };
                if len > self.config.max_blob {
                    return Err(too_big(len));
                }
            }
            let bytes = range::read_unnamed(&place).map_err(|e| format!("{text}: {e}"))?;
            if bytes.len() as u64 > self.config.max_blob {
                return Err(too_big(bytes.len() as u64));
            }
            return Ok(Blob {
                bytes,
                file: Some(place),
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
        let db = self.call_database(a.db.as_deref())?;
        let only = restrict(db, &candidate_patterns(&a.candidates, &a.candidate_files))?;
        let (guess, _) = guess(db, &blob, a.top.unwrap_or(5), only.as_ref())?;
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
            &a.db,
        ));
        let start = match &a.cursor {
            Some(c) => read_cursor(c, key)?,
            None => 0,
        };
        let db = self.call_database(a.db.as_deref())?;
        let only = restrict(db, &candidate_patterns(&a.candidates, &a.candidate_files))?;
        let (root, verdict) = match &a.r#type {
            Some(t) => (Some(named_message(db, t)?), None),
            None => {
                let (guess, winner) = guess(db, &blob, 5, only.as_ref())?;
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
        let walk = fields::walk(
            spans,
            &fqdns,
            type_name.clone(),
            a.field.as_deref(),
            max_depth,
        )?;
        let mut fields = Vec::new();
        let mut size = 0;
        let mut next = None;
        for (k, item) in walk.iter().enumerate().skip(start) {
            if fields.len() == max_fields {
                next = Some(k);
                break;
            }
            let field = field_json(
                &fields::describe(item, spans, &fqdns, &blob.bytes, &mut |n| db.message(n)),
                &blob,
            );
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
        let db = self.call_database(a.db.as_deref())?;
        let wanted = a.r#type.trim_start_matches('.');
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
        for level in 0..depth {
            let mut next = Vec::new();
            for name in frontier {
                if seen.insert(name.clone()) {
                    if let Ok(t) = describe_type(db, &name) {
                        next.extend(type_references(&t));
                        // Spec 0551 S7: in full at the first level only.
                        references.push(if level == 0 { t } else { summary(&t) });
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
            &a.db,
            (a.min_len, a.max_len),
            (&a.candidates, &a.candidate_files),
            a.expand_unknown,
        ));
        let kind = a
            .kind
            .as_deref()
            .map(prototools_findings::FindingKind::parse)
            .transpose()?;
        let under = a
            .field
            .as_deref()
            .map(prototools_findings::parse_path)
            .transpose()?;
        let start = match &a.cursor {
            Some(c) => read_cursor(c, key)?,
            None => 0,
        };
        let db = self.call_database(a.db.as_deref())?;
        let only = restrict(db, &candidate_patterns(&a.candidates, &a.candidate_files))?;
        let (root, verdict) = match &a.r#type {
            Some(t) => (Some(named_message(db, t)?), None),
            None => {
                let (guess, winner) = guess(db, &blob, 5, only.as_ref())?;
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
            under.as_deref(),
            a.min_len.unwrap_or(0)..=a.max_len.unwrap_or(usize::MAX),
            !a.expand_unknown.unwrap_or(false),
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
            only.as_ref().map(|o| o.roots.as_slice()),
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
        if swept.collapsed > 0 {
            out["collapsed"] = json!(swept.collapsed);
        }
        if let Some(v) = verdict {
            out["verdict"] = v;
        }
        if let Some(only) = &only {
            out["restricted_to"] = only.describe();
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
        "range": RangedPath::file(path.to_path_buf(), Some(ByteRange { start: range.start, end: range.end })).to_string(),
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

/// A call's candidates (spec 0548 S2): the patterns, and the graph's roots
/// they select; `None` when unrestricted.
struct Restricted {
    candidates: Candidates,
    roots: Vec<u32>,
}

impl Restricted {
    /// What a result says of them (S4).
    fn describe(&self) -> Value {
        json!({"patterns": self.candidates.patterns(), "types": self.roots.len()})
    }
}

fn restrict(db: &Database, candidates: &Candidates) -> Result<Option<Restricted>, String> {
    if candidates.is_unrestricted() {
        return Ok(None);
    }
    db.graph()?;
    let roots = db.ctx.candidate_roots(candidates, &db.name())?;
    Ok(Some(Restricted {
        candidates: candidates.clone(),
        roots,
    }))
}

/// S4's result, and the winner when the verdict is `clear`.
fn guess(
    db: &Database,
    blob: &Blob,
    top: usize,
    only: Option<&Restricted>,
) -> Result<(Value, Option<String>), String> {
    let graph = db.graph()?;
    let ranking = rank_types(
        &blob.bytes,
        graph,
        &ScoringOpts::default(),
        only.map(|o| o.roots.as_slice()),
    );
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
    let mut out = json!({
        "verdict": verdict,
        "margin": margin,
        "tied": tied,
        "candidates": candidates,
        "omitted": alive.len().saturating_sub(top),
        "vetoed": ranking.len() - alive.len(),
    });
    if let Some(only) = only {
        out["restricted_to"] = only.describe();
    }
    Ok((out, winner))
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

/// A field as the server gives it (0543 S5): a bytes value's first bytes
/// in hex, and its payload's place for a file.
fn field_json(f: &fields::Field, blob: &Blob) -> Value {
    let mut out = json!({
        "path": f.path,
        "depth": f.depth,
        "number": f.number,
        "wire_type": fields::wire_name(f.wire_type),
        "at": [f.raw.start, f.raw.end],
    });
    if let Some(n) = &f.name {
        out["name"] = Value::String(n.clone());
    }
    if let Some(t) = &f.type_name {
        out["type"] = Value::String(t.clone());
    }
    if f.packed {
        out["packed"] = Value::Bool(true);
    }
    match &f.value {
        FieldValue::Message => {
            out["fields"] = json!(f.children);
            if f.cut {
                out["cut"] = Value::Bool(true);
            }
        }
        FieldValue::Bool(b) => out["value"] = Value::Bool(*b),
        FieldValue::Int(v) => out["value"] = int(*v),
        FieldValue::Float(v) => out["value"] = json!(v),
        FieldValue::Double(v) => out["value"] = json!(v),
        FieldValue::Enum { number, name } => {
            out["value"] = match name {
                Some(n) => json!({"number": number, "name": n}),
                None => json!({"number": number}),
            }
        }
        FieldValue::Str(s) => out["value"] = Value::String(s.clone()),
        FieldValue::Bytes(r) => {
            let bytes = &blob.bytes[r.clone()];
            out["hex"] = Value::String(hex(&bytes[..bytes.len().min(BYTES_SHOWN)]));
            out["len"] = json!(bytes.len());
        }
        FieldValue::Malformed => out["malformed"] = Value::Bool(true),
    }
    if let Some(r) = f.payload.as_ref().and_then(|p| blob.place(p)) {
        out["payload"] = Value::String(r);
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
            .map(|f| json!({"number": f.number(), "name": f.name(), "label": label(f.cardinality()), "type": fields::kind_name(&f.kind())}))
            .collect();
        let nested: Vec<String> = m
            .child_messages()
            .map(|c| c.full_name().to_string())
            .chain(m.child_enums().map(|e| e.full_name().to_string()))
            .collect();
        let extensions: Vec<Value> = m
            .all_extensions()
            .iter()
            .map(|f| json!({"number": f.number(), "name": f.full_name(), "type": fields::kind_name(&f.kind()), "file": f.parent_file().name()}))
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

/// A type's description, summarized (spec 0551 S7): its fields or values
/// counted, not listed.
fn summary(t: &Value) -> Value {
    let mut out = json!({"type": t["type"], "kind": t["kind"], "file": t["file"]});
    for list in ["fields", "values"] {
        if let Some(a) = t[list].as_array() {
            out[list] = json!(a.len());
        }
    }
    out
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

/// The operator's `--db`, canonical, or an error naming the value given,
/// the absolute path, and what it was resolved against (S5).
fn operator_path(r: &Resolved) -> Result<PathBuf, String> {
    let written = r.path.display().to_string();
    let what = match &r.entry {
        Some(name) => format!("{} {name} (catalog entry)", r.source),
        None => r.source.clone(),
    };
    if let Status::Missing(why) = catalog::check(&r.path, &written, Path::new("")) {
        return Err(format!("{what}: {why}"));
    }
    r.path.canonicalize().map_err(|e| format!("{what}: {e}"))
}
