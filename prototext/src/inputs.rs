// SPDX-FileCopyrightText: 2025-2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
// SPDX-FileCopyrightText: 2025-2026 THALES CLOUD SECURISE SAS
//
// SPDX-License-Identifier: MIT

use std::path::{Path, PathBuf};

use globset::{Glob, GlobSetBuilder};
use prototools_complete::range::{self, RangedPath};
use walkdir::WalkDir;

// ── Types ─────────────────────────────────────────────────────────────────────

/// A resolved input file together with its relative path used to compute the
/// output path in batch mode.
pub struct InputFile {
    /// Absolute path to the input file.
    pub abs: PathBuf,
    /// Path relative to `--input-root` (or cwd), used to build the output path.
    /// With a range, it ends in `@ORIGIN` (spec 0542 S4, 0548 S8).
    pub rel: PathBuf,
    /// What to read of it, from `FILE@ORIGIN`: a range, members, or both
    /// (spec 0542, 0548 S8); `None` for the whole file.
    pub range: Option<RangedPath>,
}

impl InputFile {
    /// The file's bytes, or its range's only.
    pub fn read(&self) -> Result<Vec<u8>, String> {
        match &self.range {
            Some(r) => range::read_unnamed(r),
            None => std::fs::read(&self.abs).map_err(|e| e.to_string()),
        }
    }

    /// The input as messages name it: its path, then `@ORIGIN` if ranged.
    pub fn label(&self) -> String {
        match &self.range {
            Some(r) => r.to_string(),
            None => self.abs.display().to_string(),
        }
    }
}

/// Spec 0542 S4: refuses ranges where they have no meaning. `why` is the
/// reason, given after the input's name.
pub fn refuse_ranges(files: &[InputFile], why: &str) -> Result<(), String> {
    match files.iter().find(|f| f.range.is_some()) {
        Some(f) => Err(format!("{}: {why}", f.label())),
        None => Ok(()),
    }
}

// ── Public entry point ────────────────────────────────────────────────────────

/// Expand a single positional PATH (file, glob, or directory) into one or more
/// [`InputFile`]s.  `base` is the `--input-root` directory (or cwd when absent).
///
/// `FILE@START..END` names a range of one file (spec 0542 S2, S4).
pub fn expand_path(raw: &str, base: &Path) -> Result<Vec<InputFile>, String> {
    let resolve = |p: &Path| {
        if p.is_absolute() {
            p.to_path_buf()
        } else {
            base.join(p)
        }
    };
    let split = range::split(raw, |p| resolve(p).exists())?;
    if split.range.is_some() || !split.origin.layers.is_empty() {
        let abs = resolve(&split.path);
        if !abs.exists() && !split.path.to_string_lossy().contains(['*', '?', '[', '{']) {
            return Err(format!("input not found: {}", abs.display()));
        }
        if !abs.is_file() {
            return Err(format!("{raw}: a range applies to one file"));
        }
        let rel = if split.path.is_absolute() {
            split
                .path
                .file_name()
                .map(PathBuf::from)
                .unwrap_or_default()
        } else {
            split.path.clone()
        };
        let place = RangedPath {
            path: abs.clone(),
            ..split
        };
        let mut rel = rel.into_os_string();
        rel.push(place.suffix());
        return Ok(vec![InputFile {
            abs,
            rel: PathBuf::from(rel),
            range: Some(place),
        }]);
    }
    let raw_path = Path::new(raw);

    if raw_path.is_absolute() {
        // Absolute paths are accepted only when --input-root is absent (the
        // caller enforces the restriction before calling this function).
        if raw_path.is_dir() {
            return expand_dir(raw_path, raw_path.parent().unwrap_or(raw_path));
        }
        if raw_path.exists() {
            return Ok(vec![InputFile {
                rel: raw_path
                    .file_name()
                    .map(PathBuf::from)
                    .unwrap_or_else(|| raw_path.to_path_buf()),
                abs: raw_path.to_path_buf(),
                range: None,
            }]);
        }
        return Err(format!("input not found: {}", raw_path.display()));
    }

    let candidate = base.join(raw_path);

    // Directory → recurse.
    if candidate.is_dir() {
        return expand_dir(&candidate, base);
    }

    // Existing file → single entry.
    if candidate.is_file() {
        return Ok(vec![InputFile {
            rel: raw_path.to_path_buf(),
            abs: candidate,
            range: None,
        }]);
    }

    // Fall through to glob expansion.
    expand_glob(raw, base)
}

// ── Internal helpers ──────────────────────────────────────────────────────────

/// Walk `root`, yielding one [`InputFile`] per regular file.  `base` is the
/// anchor used to compute relative paths (typically `--input-root` or cwd).
fn walk_files<'a>(root: &'a Path, base: &'a Path) -> impl Iterator<Item = InputFile> + use<'a> {
    WalkDir::new(root)
        .follow_links(false)
        .into_iter()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_type().is_file())
        .map(move |entry| {
            let abs = entry.path().to_path_buf();
            let rel = abs
                .strip_prefix(base)
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|_| {
                    abs.file_name()
                        .map(PathBuf::from)
                        .unwrap_or_else(|| abs.clone())
                });
            InputFile {
                abs,
                rel,
                range: None,
            }
        })
}

fn expand_dir(dir: &Path, base: &Path) -> Result<Vec<InputFile>, String> {
    let files: Vec<InputFile> = walk_files(dir, base).collect();
    if files.is_empty() {
        Err(format!("directory is empty: {}", dir.display()))
    } else {
        Ok(files)
    }
}

fn expand_glob(pattern: &str, base: &Path) -> Result<Vec<InputFile>, String> {
    let glob =
        Glob::new(pattern).map_err(|e| format!("invalid glob pattern '{}': {}", pattern, e))?;
    let mut builder = GlobSetBuilder::new();
    builder.add(glob);
    let set = builder
        .build()
        .map_err(|e| format!("glob build error: {}", e))?;

    let files: Vec<InputFile> = walk_files(base, base)
        .filter(|f| set.is_match(&f.rel))
        .collect();

    if files.is_empty() {
        Err(format!("glob '{}' matched no files", pattern))
    } else {
        Ok(files)
    }
}
