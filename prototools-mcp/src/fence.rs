// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! What a call may read (spec 0543 S3, 0547 S1, 0554): paths under the
//! operator's roots, blobs up to `--max-blob`. Shared by both engine
//! threads (spec 0555 D3).

use std::path::{Path, PathBuf};

use base64::Engine as _;
use prototools_complete::catalog;
use prototools_complete::range::{self, RangedPath};
use serde_json::{json, Value};

use crate::args::BlobArg;

/// The roots, canonical, and the largest blob read.
#[derive(Clone, Debug)]
pub struct Fence {
    pub roots: Vec<PathBuf>,
    pub max_blob: u64,
}

impl Fence {
    /// Each root made canonical; one that can't be is an error naming it.
    pub fn new(roots: &[PathBuf], max_blob: u64) -> Result<Fence, String> {
        let roots = roots
            .iter()
            .map(|r| {
                r.canonicalize().map_err(|e| {
                    format!("--root {} ({}): {e}", r.display(), catalog::display_dir(r))
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Fence { roots, max_blob })
    }

    /// A path given in a call: relative to the first root (spec 0547 S1).
    pub fn resolve(&self, path: &Path) -> PathBuf {
        match self.roots.first() {
            Some(root) if path.is_relative() => root.join(path),
            _ => path.to_path_buf(),
        }
    }

    /// The path as given, and what it was taken relative to (spec 0547
    /// S2), for an error.
    pub fn given(&self, path: &Path) -> String {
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
    pub fn rooted(&self, path: &Path) -> Result<PathBuf, String> {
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

    pub fn blob(&self, arg: &BlobArg) -> Result<Blob, String> {
        let given = [arg.path.is_some(), arg.base64.is_some(), arg.hex.is_some()];
        if given.iter().filter(|&&g| g).count() != 1 {
            return Err("a blob is exactly one of path, base64 or hex".to_string());
        }
        let too_big = |len: u64| {
            format!(
                "the blob is {len} bytes, over the server's --max-blob of {} bytes",
                self.max_blob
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
                if len > self.max_blob {
                    return Err(too_big(len));
                }
            }
            let bytes = range::read_unnamed(&place).map_err(|e| format!("{text}: {e}"))?;
            if bytes.len() as u64 > self.max_blob {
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
        if bytes.len() as u64 > self.max_blob {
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
}

/// The bytes of one call, and where they came from.
pub struct Blob {
    pub bytes: Vec<u8>,
    /// For a file: what of it was read, its members and range (0548 S8).
    pub file: Option<RangedPath>,
    pub source: String,
}

impl Blob {
    /// `FILE@ORIGIN` of `at`, relative to the blob, for a file: inside the
    /// same members (0548 S11), so that it feeds back.
    pub fn place(&self, at: &std::ops::Range<usize>) -> Option<String> {
        self.file
            .as_ref()
            .map(|f| f.sub(at.start as u64, at.end as u64).to_string())
    }

    pub fn describe(&self) -> Value {
        let mut out = json!({"source": self.source, "len": self.bytes.len()});
        if let Some(r) = self.place(&(0..self.bytes.len())) {
            out["range"] = Value::String(r);
        }
        out
    }
}

pub fn hex_decode(text: &str) -> Result<Vec<u8>, String> {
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
