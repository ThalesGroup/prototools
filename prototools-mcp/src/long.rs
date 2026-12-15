// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The long tools (spec 0555 D3): `scan`, `hints` and the store tools, on
//! a thread of their own under `--long-deadline`, so that a scan of a
//! large executable or a `settle` dry run holds no `decode` behind it.
//!
//! These read whole executables, of any size (S9): `--max-blob` bounds
//! what a call decodes, not what it scans.

use std::path::{Path, PathBuf};

use base64::Engine as _;
use fdp_scan::{InflateLimits, Members, Origin, ScanOptions, Visit};
use prototext_upb::descriptor::{Encode, FileDescriptorProto};
use serde_json::{json, Value};

use crate::args::*;
use crate::engine::{call_key, read_cursor, write_cursor};
use crate::fence::{hex_decode, Fence};

pub struct LongEngine {
    pub fence: Fence,
}

/// One descriptor found.
struct Found {
    name: String,
    place: String,
}

impl LongEngine {
    /// A whole file under the roots, read at any size.
    pub fn read_file(&self, given: &str) -> Result<(PathBuf, Vec<u8>), String> {
        let path = self.fence.rooted(Path::new(given))?;
        if path.is_dir() {
            return Err(format!(
                "{}: a directory, not a file",
                self.fence.given(Path::new(given))
            ));
        }
        let bytes = std::fs::read(&path).map_err(|e| format!("{}: {e}", path.display()))?;
        Ok((path, bytes))
    }

    // ── scan (S1) ───────────────────────────────────────────────────────

    pub fn scan(&self, a: Scan) -> Result<Value, String> {
        let given = [a.path.is_some(), a.base64.is_some(), a.hex.is_some()];
        if given.iter().filter(|&&g| g).count() != 1 {
            return Err("give exactly one of path, base64 or hex".to_string());
        }
        let (bytes, prefix, source) = match (&a.path, &a.base64, &a.hex) {
            (Some(p), _, _) => (self.read_file(p)?.1, Some(p.as_str()), p.clone()),
            (_, Some(b), _) => (
                base64::engine::general_purpose::STANDARD
                    .decode(b.trim())
                    .map_err(|e| format!("base64: {e}"))?,
                None,
                "base64".to_string(),
            ),
            (_, _, Some(h)) => (
                hex_decode(&h.split_whitespace().collect::<String>())?,
                None,
                "hex".to_string(),
            ),
            _ => unreachable!("one was given"),
        };
        let inflate = a.inflate.unwrap_or(false);
        let defaults = InflateLimits::default();
        let limits = InflateLimits {
            max_member: a
                .max_member
                .map_or(defaults.max_member, |m| m.saturating_mul(1 << 20)),
            max_total: a
                .max_total
                .map_or(defaults.max_total, |m| m.saturating_mul(1 << 20)),
            ..defaults
        };
        let key = call_key(&(
            "scan",
            &source,
            inflate,
            limits.max_member,
            limits.max_total,
        ));
        let start = match &a.cursor {
            Some(c) => read_cursor(c, key)?,
            None => 0,
        };
        // A place as every tool takes it back: `FILE@ORIGIN` for a file,
        // the origin alone for bytes given in the call (0548 S8).
        let place = |origin: &Origin, s: usize, e: usize| match prefix {
            Some(p) => format!("{p}@{}", origin.text(None, s, e)),
            None => origin.text(None, s, e),
        };
        let mut found = Vec::new();
        let mut error = None;
        let mut take = |origin: &Origin, data: &[u8], s: usize, e: usize| {
            match FileDescriptorProto::decode(&data[s..e]) {
                Ok(fdp) => found.push(Found {
                    name: fdp.name.unwrap_or_default(),
                    place: place(origin, s, e),
                }),
                // The scanner keeps only records it scored as descriptors:
                // decoding reads the name, it filters nothing.
                Err(err) => {
                    error.get_or_insert(format!(
                        "the descriptor at {} does not decode: {err}",
                        place(origin, s, e)
                    ));
                }
            }
        };
        let mut members = Members::default();
        let mut skipped = Vec::new();
        if inflate {
            fdp_scan::scan_inflating(&bytes, &ScanOptions::default(), &limits, |visit| {
                members.count(&visit);
                match visit {
                    Visit::Scanned {
                        origin,
                        data,
                        explained,
                    } => {
                        for &(s, e) in &explained.found {
                            take(origin, data, s, e);
                        }
                    }
                    Visit::Skipped { origin, reason } => skipped.push(json!({
                        "place": reason.place(origin, prefix),
                        "reason": reason.code(),
                    })),
                }
            });
        } else {
            let top = Origin::default();
            for (s, e) in fdp_scan::scan(&bytes) {
                take(&top, &bytes, s, e);
            }
        }
        if let Some(e) = error {
            return Err(e);
        }
        let limit = a.limit.unwrap_or(500).max(1);
        let total = found.len();
        let page: Vec<Value> = found
            .iter()
            .skip(start)
            .take(limit)
            .map(|f| json!({"name": f.name, "place": f.place}))
            .collect();
        let next = start + page.len();
        let mut out = json!({
            "source": source,
            "len": bytes.len(),
            "found": total,
            "descriptors": page,
        });
        if next < total {
            out["cursor"] = Value::String(write_cursor(next, key));
        }
        if inflate {
            out["members"] = json!({
                "zip": members.zip,
                "gzip": members.gzip,
                "zstd": members.zstd,
                "class": members.class,
                "python": members.python,
                "skipped": members.skipped,
            });
            out["skipped"] = Value::Array(skipped);
        }
        Ok(out)
    }

    // ── hints (S4) ──────────────────────────────────────────────────────

    pub fn hints(&self, a: Hints) -> Result<Value, String> {
        if a.paths.is_empty() {
            return Err("give at least one path".to_string());
        }
        let mut files = Vec::new();
        for given in &a.paths {
            let (_, bytes) = self.read_file(given)?;
            let mut line = git_seriate_fdp::hints::hints(&bytes);
            line["file"] = Value::String(given.clone());
            files.push(line);
        }
        Ok(json!({"files": files}))
    }
}
