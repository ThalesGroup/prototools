// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! protoscan: find the protobuf descriptors embedded in a binary (spec 0407).
//!
//! The scanning is the `fdp-scan` crate's; this binary is its command line:
//! print the name of each `FileDescriptorProto` found and, with
//! `--out-dir DIR`, write each to `DIR/<name>` with `.proto` replaced by
//! `.pb`, and an index of where each came from (spec 0553 C5). With
//! `--inflate`, also those inside members, and with `--origin`, where each
//! was found (spec 0480 S7).

mod man;

use std::collections::HashMap;
use std::ffi::OsStr;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use std::io::Read;

use clap::{CommandFactory, Parser};
use clap_complete::CompleteEnv;
use fdp_scan::{InflateLimits, MemberKind, Origin, ScanOptions, SkipReason, Visit};
use prototext_upb::descriptor::{Encode, FileDescriptorProto};
use prototools_complete::deprecated::either;
use prototools_complete::stdout::Stdout;

/// Find the protobuf descriptors embedded in a binary.
///
/// Prints the file name of each FileDescriptorProto found in FILE, in order.
/// With --out-dir, also writes each one to DIR/<name>, its .proto suffix
/// replaced by .pb, creating directories as needed, and an index of where
/// each came from (--origins-out). With --inflate, also looks into zip,
/// gzip and zstd members and Java class files, nested up to 3 deep.
///
/// Exit status: 0 when the scan ran, whatever it found; 1 when FILE can't
/// be read, a descriptor can't be written, or one would overwrite the
/// index; 2 for a usage error.
///
/// On stderr, two line forms are stable until 1.0, for scripts: `skipped
/// PLACE: REASON`, one per member not read, and `protoscan: members read:
/// ...`, with --inflate. Any other line may change.
#[derive(Parser)]
#[command(name = "protoscan", version, about, long_about)]
struct Cli {
    /// The binary to scan; `-` reads standard input.
    #[arg(value_name = "FILE")]
    file: PathBuf,

    /// Write each descriptor found under DIR, as <name>.pb, and the index
    /// (--origins-out).
    #[arg(short = 'O', long = "out-dir", value_name = "DIR")]
    out_dir: Option<PathBuf>,

    /// Former spelling of --out-dir.
    #[arg(long = "proto-out", value_name = "DIR", hide = true)]
    proto_out_old: Option<PathBuf>,

    /// Former spelling of --out-dir.
    #[arg(long = "proto_out", value_name = "DIR", hide = true)]
    proto_out_older: Option<PathBuf>,

    /// With --out-dir, write the index to FILE (by default DIR/origins.tsv):
    /// one line per descriptor found, in scan order, with no header, its
    /// name, its origin and the file it is in under DIR, tab-separated; a
    /// tab, a newline or a backslash in a name or an origin written `\t`,
    /// `\n`, `\\`. Given, it also stops the listing on stdout, which
    /// --out-dir drops at 1.0.
    #[arg(long, value_name = "FILE", requires = "out_dir")]
    origins_out: Option<PathBuf>,

    /// Look into zip, gzip and zstd members and Java class files too,
    /// nested up to 3 deep.
    ///
    /// Members skipped (encrypted, another compression method, a limit
    /// reached) are reported on standard error.
    #[arg(long)]
    inflate: bool,

    /// With --inflate, the most one member may inflate to, in MiB: a larger
    /// one is skipped (`member-limit`). Memory follows it.
    #[arg(long, value_name = "MIB", requires = "inflate",
          default_value_t = InflateLimits::default().max_member >> 20)]
    max_member: usize,

    /// With --inflate, the most the input may inflate to in all, in MiB:
    /// past it, members are skipped (`input-limit`). Time follows it.
    #[arg(long, value_name = "MIB", requires = "inflate",
          default_value_t = InflateLimits::default().max_total >> 20)]
    max_total: usize,

    /// Print where each descriptor was found: NAME, a tab, its origin.
    ///
    /// The origin is its byte range, `START..END`, preceded with --inflate
    /// by the members it was found in, such as `gzip@2203648!0..1536` or
    /// `zip@7340032!assets/api.binpb!88..4210`.
    #[arg(long)]
    origin: bool,

    /// Say less on stderr: no members skipped, no members line. Errors and
    /// deprecation lines are always printed.
    #[arg(short = 'q', long)]
    quiet: bool,
}

fn main() -> ExitCode {
    // When PROTOSCAN_COMPLETE=<shell> is set, print the completion script
    // and exit. Bash completes from the raw command line (spec 0406).
    CompleteEnv::with_factory(Cli::command)
        .var("PROTOSCAN_COMPLETE")
        .shells(prototools_complete::shells())
        .complete();
    // Before parsing, so FILE need not be given to write the man page.
    man::generate_and_exit_if_requested(Cli::command());

    let mut cli = Cli::parse();
    let (old, old_name) = match (cli.proto_out_old.take(), cli.proto_out_older.take()) {
        (Some(_), Some(_)) => {
            eprintln!("error: --proto-out and --proto_out both given: give -O, --out-dir only");
            std::process::exit(2);
        }
        (Some(dir), None) => (Some(dir), "--proto-out"),
        (None, Some(dir)) => (Some(dir), "--proto_out"),
        (None, None) => (None, "--proto-out"),
    };
    cli.out_dir = either(
        "protoscan",
        cli.out_dir.take(),
        "-O, --out-dir",
        old,
        old_name,
    );

    // `-` reads standard input, whole, as a file is read (spec 0553 C3).
    let read = if prototools_complete::stdout::is_stdout(&cli.file) {
        let mut data = Vec::new();
        std::io::stdin().read_to_end(&mut data).map(|_| data)
    } else {
        std::fs::read(&cli.file)
    };
    let data = match read {
        Ok(data) => data,
        // A file that can't be read is the input's failure, exit 1, not a
        // usage error (spec 0553 C4, F23).
        Err(e) => {
            eprintln!("error: cannot read {}: {e}", cli.file.display());
            return ExitCode::FAILURE;
        }
    };

    match scan(&data, &cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

/// Prints each descriptor's name and writes it as `--out-dir` asks.
fn scan(data: &[u8], cli: &Cli) -> Result<(), String> {
    let index = cli.out_dir.as_ref().map(|dir| {
        cli.origins_out
            .clone()
            .unwrap_or_else(|| dir.join("origins.tsv"))
    });
    // Until 1.0, files mode still lists names on stdout, and says that this
    // ends; naming the index opts in to 1.0's behavior (spec 0553 C5, F48).
    let list = cli.out_dir.is_none() || cli.origins_out.is_none();
    if cli.out_dir.is_some() && list {
        prototools_complete::deprecated::warn(
            "protoscan",
            "the listing on stdout with --out-dir",
            "the index, and --origins-out FILE to stop the listing now",
        );
    }
    let mut out = Out {
        stdout: Stdout::lock(),
        dir: cli.out_dir.as_deref(),
        index: index.clone(),
        list,
        origin: cli.origin,
        written: HashMap::new(),
        lines: Vec::new(),
        collided: None,
    };
    let result = scan_into(data, cli, &mut out);
    if let Some(index) = &index {
        out.write_index(index)?;
    }
    result?;
    match out.collided {
        Some(name) => Err(format!(
            "{name}: not written, its file would be the index {}",
            index.unwrap_or_default().display()
        )),
        None => Ok(()),
    }
}

fn scan_into(data: &[u8], cli: &Cli, out: &mut Out) -> Result<(), String> {
    if !cli.inflate {
        let top = Origin::default();
        for (start, end) in fdp_scan::scan(data) {
            out.descriptor(&top, data, start, end)?;
        }
        return Ok(());
    }
    let mut result = Ok(());
    let mut members = Members::default();
    fdp_scan::scan_inflating(
        data,
        &ScanOptions::default(),
        &InflateLimits {
            max_member: cli.max_member.saturating_mul(1 << 20),
            max_total: cli.max_total.saturating_mul(1 << 20),
            ..InflateLimits::default()
        },
        |visit| {
            if result.is_err() {
                return;
            }
            result = match visit {
                Visit::Scanned {
                    origin,
                    data,
                    explained,
                } => {
                    members.read(origin);
                    explained
                        .found
                        .iter()
                        .try_for_each(|&(start, end)| out.descriptor(origin, data, start, end))
                }
                Visit::Skipped { origin, reason } => {
                    members.skipped(&reason);
                    if !cli.quiet {
                        eprintln!("skipped {}: {}", reason.place(origin, None), reason.code());
                    }
                    Ok(())
                }
            };
        },
    );
    if result.is_ok() && !cli.quiet {
        eprintln!("protoscan: {members}");
    }
    result
}

/// What `--inflate` read and skipped, for its closing line (spec 0547
/// S11): so that finding nothing is told from finding no member.
#[derive(Default)]
struct Members {
    zip: usize,
    gzip: usize,
    class: usize,
    zstd: usize,
    skipped: usize,
}

impl Members {
    /// A buffer scanned: a member when it has a layer, the input when not.
    fn read(&mut self, origin: &Origin) {
        match origin.layers.last().map(|l| &l.kind) {
            Some(MemberKind::Zip { .. }) => self.zip += 1,
            Some(MemberKind::Gzip) => self.gzip += 1,
            Some(MemberKind::Class) => self.class += 1,
            Some(MemberKind::Zstd) => self.zstd += 1,
            // Never found by the walk: read only where an origin names them
            // (spec 0548 N4).
            Some(MemberKind::Brotli | MemberKind::Snappy) | None => {}
        }
    }

    /// A member not read; a descriptor not kept is no member.
    fn skipped(&mut self, reason: &SkipReason) {
        if !matches!(reason, SkipReason::Cut { .. }) {
            self.skipped += 1;
        }
    }
}

impl std::fmt::Display for Members {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.zip + self.gzip + self.class + self.zstd == 0 {
            write!(f, "members read: none")?;
        } else {
            write!(
                f,
                "members read: zip {}, gzip {}, zstd {}, class {}",
                self.zip, self.gzip, self.zstd, self.class
            )?;
        }
        write!(f, "; skipped: {}", self.skipped)
    }
}

/// Where descriptors go.
struct Out<'a> {
    stdout: Stdout,
    dir: Option<&'a Path>,
    /// The index's path, with `dir`.
    index: Option<PathBuf>,
    /// Whether names are listed on stdout.
    list: bool,
    origin: bool,
    /// Per path written under `dir`, the bytes of each variant, in order:
    /// the same bytes again are not written twice.
    written: HashMap<PathBuf, Vec<Vec<u8>>>,
    /// The index's lines, in scan order.
    lines: Vec<String>,
    /// The first descriptor not written because its file is the index.
    collided: Option<String>,
}

/// A name or an origin as the index writes it: a tab, a newline and a
/// backslash escaped, so that a line is one descriptor and its columns
/// are three.
fn escape(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
}

impl Out<'_> {
    fn descriptor(
        &mut self,
        origin: &Origin,
        data: &[u8],
        start: usize,
        end: usize,
    ) -> Result<(), String> {
        let blob = &data[start..end];
        let at = origin.text(None, start, end);
        // The scanner only returns records it has already scored as
        // FileDescriptorProtos (spec 0239 G4): decoding is how the name
        // is read, not a filter.
        let name = FileDescriptorProto::decode(blob)
            .map_err(|e| format!("descriptor at {at} does not decode: {e}"))?
            .name
            .unwrap_or_default();
        if self.list {
            if self.origin {
                writeln!(self.stdout, "{name}\t{at}")
            } else {
                writeln!(self.stdout, "{name}")
            }
            .map_err(|e| e.to_string())?;
        }
        let Some(dir) = self.dir else { return Ok(()) };
        let base = dir.join(&name);
        let mut path = base.clone();
        if path.extension() == Some(OsStr::new("proto")) {
            path.set_extension("pb");
        }
        let key = path.clone();
        let variants = self.written.entry(key).or_default();
        // A second variant of a name is `<name>~2.pb`, a third `~3`, as
        // git-seriate's store names them (spec 0480 S7); the same bytes
        // again are the file already written.
        let (n, new) = match variants.iter().position(|v| v == blob) {
            Some(i) => (i + 1, false),
            None => {
                variants.push(blob.to_vec());
                (variants.len(), true)
            }
        };
        if n > 1 {
            let stem = path.file_stem().unwrap_or_default().to_string_lossy();
            let ext = path
                .extension()
                .map(|e| format!(".{}", e.to_string_lossy()))
                .unwrap_or_default();
            path.set_file_name(format!("{stem}~{n}{ext}"));
        }
        let rel = path
            .strip_prefix(dir)
            .unwrap_or(&path)
            .to_string_lossy()
            .into_owned();
        self.lines.push(format!(
            "{}\t{}\t{}",
            escape(&name),
            escape(&at),
            escape(&rel)
        ));
        if !new {
            return Ok(());
        }
        // The index is not overwritten by a descriptor of its name: that
        // one is not written, and the run fails at its end (spec 0553 C5).
        if self.index.as_deref() == Some(path.as_path()) {
            self.collided.get_or_insert(name);
            return Ok(());
        }
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        std::fs::write(&path, blob).map_err(|e| format!("cannot write {}: {e}", path.display()))
    }

    /// The index, one line per descriptor found.
    fn write_index(&self, index: &Path) -> Result<(), String> {
        if let Some(parent) = index.parent().filter(|p| !p.as_os_str().is_empty()) {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("cannot create {}: {e}", parent.display()))?;
        }
        let mut text = self.lines.join("\n");
        if !text.is_empty() {
            text.push('\n');
        }
        std::fs::write(index, text).map_err(|e| format!("cannot write {}: {e}", index.display()))
    }
}

#[cfg(test)]
mod inventory {
    /// The command line against its committed inventory (spec 0552 S1).
    #[test]
    fn inventory() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/manual/inventory/protoscan.md");
        prototools_complete::inventory::check(
            <super::Cli as clap::CommandFactory>::command(),
            &path,
        );
    }

    /// The help keeps spec 0553 C6.
    #[test]
    fn help_lint() {
        prototools_complete::inventory::assert_lint_clean(
            <super::Cli as clap::CommandFactory>::command(),
        );
    }
}
