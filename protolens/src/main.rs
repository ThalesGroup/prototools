// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

mod affinity;
mod annotation;
mod blob;
mod colorize;
mod complete;
mod decode;
mod export_descriptor;
mod extract;
mod fold_set;
mod man;
mod node_status;
mod override_pane;
mod provenance;
mod render_cache;
mod script;
mod sweep;
mod theme;
mod tui;

use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::sync::Arc;

use clap::{CommandFactory, Parser};
use clap_complete::engine::ArgValueCompleter;
use clap_complete::CompleteEnv;
use prototext_graph::score::MinScore;
use prototools_complete::range;

use crate::blob::Blob;

/// Interactive TUI to decode, navigate, and extract raw bytes from a binary
/// protobuf.
///
/// Enable shell completion:
///   bash:  source <(PROTOLENS_COMPLETE=bash protolens)
///   zsh:   source <(PROTOLENS_COMPLETE=zsh protolens)
///   fish:  PROTOLENS_COMPLETE=fish protolens | source
#[derive(Parser)]
#[command(name = "protolens", version, about)]
struct Cli {
    /// Batch action to perform and exit. If omitted, protolens launches
    /// the interactive TUI.
    #[command(subcommand)]
    command: Option<Command>,

    /// The database, for root-type determination and type resolution: a
    /// FileDescriptorSet (raw binary or `#@ prototext`), or a directory as
    /// `protoback --db-out` writes it. Else PROTOTOOLS_DB, then
    /// PROTOTEXT_DESCRIPTOR_SET, as the other tools read it.
    #[arg(
        global = true,
        short = 'd',
        long = "db",
        value_name = "FILE",
        env = prototools_complete::db::ENV,
        add = ArgValueCompleter::new(complete::complete_db),
    )]
    descriptor_set: Option<PathBuf>,

    /// Former spelling of --db.
    #[arg(
        global = true,
        long = "descriptor-set",
        hide = true,
        value_name = "FILE"
    )]
    descriptor_set_old: Option<PathBuf>,

    /// Root directory `.proto` source files are resolved against for `v`'s
    /// jump-to-definition. When neither this nor its environment variable
    /// is set, the database's `proto/` directory, if it exists. Optional:
    /// `v` reports a message rather than failing at startup when no root
    /// is found.
    #[arg(hide_short_help = true, global = true,
        long = "import-root",
        short = 'I',
        value_name = "DIR",
        env = "PROTOTEXT_PROTO_ROOT",
        add = ArgValueCompleter::new(complete::complete_dir_path),
    )]
    proto_root: Option<PathBuf>,

    /// Former spelling of --import-root.
    #[arg(global = true, long = "proto-root", hide = true, value_name = "DIR")]
    proto_root_old: Option<PathBuf>,

    /// Root message type. If omitted, inferred automatically from --db
    /// (requires its scoring graph); if inference is unavailable or
    /// inconclusive, the blob is rendered with no known type.
    #[arg(
        global = true,
        short = 't',
        long = "type",
        value_name = "NAME",
        conflicts_with = "raw",
        add = ArgValueCompleter::new(complete::complete_type_names),
    )]
    r#type: Option<String>,

    /// Skip root-type inference and open the blob with no type at all,
    /// as raw wire bytes. Inference is the one startup phase
    /// whose cost scales with the size of the schema *database* rather
    /// than the blob, so on a large descriptor set this is the fast way
    /// in; it is also the way to look at a blob whose inferred type is
    /// wrong. A type can still be chosen interactively afterwards, via
    /// the override pane.
    #[arg(global = true, long = "raw")]
    raw: bool,

    /// Infer the root type only among types whose full name matches GLOB
    /// (`foo.bar.*`; `*` any run of characters, `?` one), repeatable.
    /// `findings` judges its nodes against them too. The heat cues
    /// keep every type.
    #[arg(global = true, long = "candidates", value_name = "GLOB")]
    candidates: Vec<String>,

    /// Likewise, types defined in a file matching GLOB (`foo/*.proto`),
    /// repeatable; with --candidates, a type matching either is one.
    #[arg(
        hide_short_help = true,
        global = true,
        long = "candidate-files",
        value_name = "GLOB"
    )]
    candidate_files: Vec<String>,

    /// Number of spaces per nesting level in the rendered text.
    #[arg(
        hide_short_help = true,
        global = true,
        long = "indent",
        value_name = "N",
        default_value_t = 2
    )]
    indent: usize,

    /// The lowest score an inferred root type may have and still be used
    ///: an integer, negative allowed, or `any` for no floor.
    /// Below it, the blob opens with no type, as on a tie; the override
    /// pane still lists every candidate. A score is matches minus weighted
    /// penalties, so a negative one means the type contradicts the bytes
    /// more than it explains them. Ignored with --type and --raw. Shares
    /// its env var with `prototext`.
    #[arg(hide_short_help = true, global = true,
        long = "min-score",
        value_name = "N",
        default_value = "0",
        env = "PROTOTEXT_MIN_SCORE",
        allow_negative_numbers = true,
        value_parser = parse_min_score,
    )]
    min_score: MinScore,

    /// CPU budget for root-type inference. Inference is the
    /// one startup phase whose cost scales with the size of the schema
    /// database rather than the blob, and it divides cleanly: the
    /// candidate types are partitioned and swept in parallel.
    ///
    /// This is a ceiling for the whole session, not a target. It is
    /// clamped to the number of CPUs actually available to the process
    /// (which respects a cgroup quota and an affinity mask), and while
    /// the TUI is running one thread of it is left to the main loop.
    /// Defaults to every available CPU ("auto"); `1` restores the
    /// single-threaded sweep.
    #[arg(hide_short_help = true, global = true,
        long = "jobs",
        short = 'j',
        value_name = "N",
        value_parser = clap::value_parser!(u64).range(1..),
    )]
    jobs: Option<u64>,

    /// Say less on stderr: no startup progress, notes or warnings. Errors
    /// and deprecation lines are always printed.
    #[arg(global = true, short = 'q', long = "quiet")]
    quiet: bool,

    /// Syntax-highlighting color palette. `system` probes
    /// the terminal's actual background once at startup and resolves to
    /// `dark` or `light`.
    #[arg(
        hide_short_help = true,
        global = true,
        long = "theme",
        value_enum,
        default_value = "system"
    )]
    theme: theme::ThemeKind,

    /// Maximum number of interior bytes of a live-preview override
    /// candidate handed to the renderer — guards against a
    /// structurally mismatched candidate type making the
    /// recursive-descent decoder mis-parse arbitrary bytes into a
    /// pathologically large synthetic tree while the user is just
    /// browsing candidates. A truncated preview ends with a `...` line.
    /// A *confirmed* override is always rendered completely, regardless
    /// of this value.
    #[arg(hide_short_help = true, global = true,
        long = "override-preview-byte-budget",
        value_name = "BYTES",
        default_value_t = tui::App::OVERRIDE_PREVIEW_BYTE_BUDGET_DEFAULT,
    )]
    override_preview_byte_budget: usize,

    /// Previously-saved override collection (YAML, the same
    /// file `:save-overrides` writes) to apply when the TUI opens. A
    /// target-hash mismatch is a warning (to stderr), not a hard error.
    /// A missing file or malformed YAML is a hard error.
    ///
    /// Only applicable to the interactive TUI (no subcommand). For batch
    /// override loading, see `export --load-overrides`.
    #[arg(
        long = "load-overrides",
        value_name = "FILE",
        add = ArgValueCompleter::new(complete::complete_any_path),
    )]
    load_overrides: Option<PathBuf>,

    /// Take the blob for wire bytes without looking.
    ///
    /// A file whose first 13 bytes are `#@ prototext:` is normally
    /// decoded from the textual form instead. This says not to, for the
    /// rare binary blob that happens to begin with those bytes.
    #[arg(hide_short_help = true, global = true, long = "assume-binary")]
    assume_binary: bool,

    /// Read the blob into memory instead of mapping it.
    ///
    /// A large binary blob is mapped, which keeps its pages evictable
    /// rather than making them the process's own. The cost is that the
    /// file must not change underneath the session: truncating it, or
    /// losing the network filesystem it lives on, turns a read into a
    /// `SIGBUS` rather than an error at startup. Use this for a blob
    /// that cannot be trusted to hold still.
    ///
    /// Mapping is declined by itself for a small blob and for anything
    /// that is not a regular file, so this is only needed for the case
    /// the size test cannot see.
    #[arg(hide_short_help = true, global = true, long = "eager-read")]
    eager_read: bool,

    /// Guided walk through the blob to load. A missing or
    /// malformed file is a hard error.
    ///
    /// With no `--script`, the blob path with its extension replaced by
    /// `.script` is loaded if it exists.
    #[arg(hide_short_help = true, global = true,
        long = "script",
        value_name = "FILE",
        add = ArgValueCompleter::new(complete::complete_any_path),
    )]
    script: Option<PathBuf>,

    /// Do not look for a script beside the blob.
    #[arg(
        hide_short_help = true,
        global = true,
        long = "no-script",
        conflicts_with = "script"
    )]
    no_script: bool,

    /// Do not charge records whose packing contradicts the schema's
    /// declaration. By default such a record scores net zero,
    /// which is right when blobs and schemas come from the same build; turn
    /// it off for a corpus whose writers ignore the declaration.
    #[arg(hide_short_help = true, global = true, long = "no-packing-penalty")]
    no_packing_penalty: bool,

    /// Rows for the script pane, overriding its computed height: the
    /// script's tallest step, at most a third of the terminal.
    #[arg(hide_short_help = true, global = true, long = "script-height", value_name = "N", value_parser = clap::value_parser!(u16).range(1..))]
    script_height: Option<u16>,

    /// Binary protobuf to open in the interface, or a file's byte range,
    /// BLOB@START..END (END exclusive; decimal, or hexadecimal with 0x),
    /// or any origin protoscan --origin prints, inside a member:
    /// BLOB@gzip@16!0..12 (zip, gzip, zstd, brotli, snappy, class, py). A
    /// subcommand takes its BLOB after its name.
    #[arg(value_name = "BLOB", add = ArgValueCompleter::new(complete::complete_any_path))]
    blob_arg: Option<PathBuf>,

    /// The blob, the interface's or the subcommand's, once parsed.
    #[arg(skip)]
    blob: PathBuf,
}

/// The subcommands' names, for the shim reading the old order (spec 0553
/// C1, F1).
const SUBCOMMANDS: &[&str] = &["export", "script", "findings", "quit"];

/// Batch (non-interactive) subcommands.
#[derive(clap::Subcommand)]
enum Command {
    /// Export one node's rendering (or, for the two descriptor formats,
    /// its synthetic schema) and exit, without entering the interactive
    /// TUI.
    Export {
        /// The blob, as the interface takes it: a file, BLOB@START..END, an
        /// origin, or `-` for standard input.
        #[arg(value_name = "BLOB", add = ArgValueCompleter::new(complete::complete_any_path))]
        blob: PathBuf,

        /// Field path of the node to export, in positional-path
        /// notation (`/` = document root; `/1/2` = root's 1st child's
        /// 2nd child — same notation the TUI's status line displays per
        /// node).
        #[arg(required_unless_present = "field")]
        path: Option<String>,

        /// The node to export as a path of field numbers instead (`3[2]/1`;
        /// `3` is `3[0]`), as the server's decode and findings take it.
        #[arg(long = "field", value_name = "PATH", conflicts_with = "path")]
        field: Option<String>,

        /// Previously-saved override collection (YAML, the
        /// same file `:save-overrides` writes) to apply before
        /// exporting. A target-hash mismatch is a warning (to stderr),
        /// not a hard error — same policy as `:restore-overrides`.
        /// A missing file or malformed YAML, unlike the
        /// TUI, is a hard error. Required when `--format` is
        /// `descriptor-binary`/`descriptor-prototext`.
        #[arg(long = "load-overrides", value_name = "FILE")]
        load_overrides: Option<PathBuf>,

        /// Output format. Defaults to `prototext`.
        #[arg(long = "format", value_enum)]
        format: Option<ExtractFormatArg>,

        /// Write to FILE instead of stdout; `-` is stdout.
        #[arg(short = 'o', long = "output", value_name = "FILE")]
        output: Option<PathBuf>,
    },

    /// Run every startup phase and exit, without entering the
    /// interactive TUI — the startup-time benchmark target.
    ///
    /// Takes no options of its own: it is the root command's own
    /// arguments, run for their cost. Everything before the subcommand
    /// dispatch — descriptor load, root-type resolution, decode,
    /// `App::new` — already runs for every mode, so this variant stays
    /// a faithful measurement without listing the phases it covers.
    ///
    /// Named `quit` to match the TUI's own `:quit`. A
    /// benchmark target: hidden from the help (spec 0553 F42).
    #[command(hide = true)]
    Quit {
        /// The blob, as the interface takes it: a file, BLOB@START..END, an
        /// origin, or `-` for standard input.
        #[arg(value_name = "BLOB", add = ArgValueCompleter::new(complete::complete_any_path))]
        blob: PathBuf,
    },

    /// Apply every step of the loaded script and write what each one
    /// produced, without entering the interactive TUI.
    ///
    /// Which script is loaded is the root command's `--script` (or the
    /// one found beside the blob), so this subcommand has no script
    /// argument of its own.
    Script {
        /// The blob, as the interface takes it: a file, BLOB@START..END, an
        /// origin, or `-` for standard input.
        #[arg(value_name = "BLOB", add = ArgValueCompleter::new(complete::complete_any_path))]
        blob: PathBuf,

        /// Write to FILE instead of stdout; `-` is stdout.
        #[arg(short = 'o', long = "output", value_name = "FILE")]
        output: Option<PathBuf>,
    },

    /// The TUI's Findings view without a terminal: every
    /// node another type fits better (mismatch) or as well (tie), one JSON
    /// line each, then a summary line.
    ///
    /// The nodes are the length-delimited fields and groups the heat cues
    /// mark, each scored against every type of the database. A finding
    /// names its node by field numbers (`3[2]/1`, the second occurrence of
    /// field 3, then its field 1) and, for a file, gives its bytes as
    /// BLOB@START..END, for prototext or protolens to read. The root type
    /// is --type, or the one inferred.
    Findings {
        /// The blob, as the interface takes it: a file, BLOB@START..END, an
        /// origin, or `-` for standard input.
        #[arg(value_name = "BLOB", add = ArgValueCompleter::new(complete::complete_any_path))]
        blob: PathBuf,

        /// Sweep only this field and what is under it, a path of field
        /// numbers (`3[2]/1`; `3` is `3[0]`).
        #[arg(long = "field", value_name = "PATH")]
        field: Option<String>,

        /// Sweep at most N nodes, outermost first; the summary says how
        /// many were left.
        #[arg(long = "max-nodes", value_name = "N")]
        max_nodes: Option<usize>,

        /// Sweep only nodes of at least N bytes (their payload): how to
        /// spend --max-nodes on the large nodes.
        #[arg(long = "min-len", value_name = "N")]
        min_len: Option<usize>,

        /// Sweep only nodes of at most N bytes.
        #[arg(long = "max-len", value_name = "N")]
        max_len: Option<usize>,

        /// List only this kind of finding, mismatch or tie. Every node is
        /// still scored: this shortens the answer, not the work.
        #[arg(long = "kind", value_name = "KIND", value_parser = ["mismatch", "tie"])]
        kind: Option<String>,

        /// Sweep the nodes under a node with no type too: by default they
        /// are left out, and its finding counts them as `collapsed`.
        #[arg(long = "expand-unknown")]
        expand_unknown: bool,

        /// Write to FILE instead of stdout; `-` is stdout.
        #[arg(short = 'o', long = "output", value_name = "FILE")]
        output: Option<PathBuf>,
    },
}

/// Mirrors the TUI's `:export` flags (spec 0156 G2/G8) — a separate
/// type since `extract::ExtractFormat` has no `clap::ValueEnum` derive
/// and, unlike this type, has no variants for the two descriptor
/// formats (those route to `export_descriptor` instead).
#[derive(Clone, Copy, PartialEq, clap::ValueEnum)]
enum ExtractFormatArg {
    Binary,
    Prototext,
    DescriptorBinary,
    DescriptorPrototext,
    /// A length-delimited field's value or a group's contents, without
    /// tag, length or END_GROUP tag.
    Payload,
    /// That payload's place, `BLOB@START..END`, absolute in BLOB, for
    /// prototext or protolens to read back.
    Range,
}

impl ExtractFormatArg {
    /// The `extract::ExtractFormat` this argument names, or `None` for
    /// the two descriptor formats, which that enum has no variants for.
    ///
    /// A total function rather than a `From` impl: the conversion is
    /// only defined on half the domain, and a `From` that panics on the
    /// other half is a trap for whoever writes the next `.into()` — the
    /// two descriptor formats route to `export_descriptor`, which the
    /// sole caller has already branched away to before asking.
    fn extract_format(self) -> Option<extract::ExtractFormat> {
        match self {
            Self::Prototext => Some(extract::ExtractFormat::Text),
            Self::Binary => Some(extract::ExtractFormat::Binary),
            Self::DescriptorBinary | Self::DescriptorPrototext | Self::Payload | Self::Range => {
                None
            }
        }
    }

    /// Whether this format exports a *schema* (`export_descriptor`)
    /// rather than a view of the document's own bytes.
    fn is_descriptor(self) -> bool {
        matches!(self, Self::DescriptorBinary | Self::DescriptorPrototext)
    }
}

/// Default `proto_root` from `<descriptor_set-stub>/proto/` when the
/// caller didn't set one explicitly (spec 0155 G2) — `None` (no
/// fallback applied) whenever `cli_proto_root` is already `Some`, or
/// whenever the candidate directory doesn't exist.
/// `--min-score`'s value: an integer, negative allowed, or `any` (spec 0389).
fn parse_min_score(s: &str) -> Result<MinScore, String> {
    s.parse()
}

fn resolve_proto_root(
    cli_proto_root: Option<PathBuf>,
    descriptor_set: Option<&Path>,
) -> Option<PathBuf> {
    cli_proto_root.or_else(|| {
        let candidate = prototools_complete::db::layout(descriptor_set?)
            .dir
            .join("proto");
        candidate.is_dir().then_some(candidate)
    })
}

/// What the document render is allowed to emit before it starts folding
/// (spec 0257 S1/S2), or `None` for a whole render.
///
/// Bounded whenever something will drain the stops — the TUI, and `quit`
/// (S4), whose whole purpose is to time what a session pays. `export` is
/// never bounded: nothing there would ever bake, so a budget would write
/// a truncated file (S4, and spec 0256 S3 before it).
///
/// The height comes from `crossterm::terminal::size()`, which is an
/// `ioctl` rather than an escape-sequence probe — so unlike the theme
/// and RGB detection `main` skips for `quit`, asking costs no timeout
/// and can be done on every bounded path.
///
/// Two chrome rows come off it, the same two the first frame will spend:
/// the global command/message row and the main pane's own statusline
/// (spec 0147 G1). Deliberately not `App::document_pane_height()` —
/// `main_area` is written by `render_main_pane` and is
/// `Rect::default()` until the first frame, so asking `App` would return
/// zero.
///
/// And then one row is added back, which is what G2 costs. The budget
/// counts lines *emitted*, and a stop's own header is one of them: the
/// renderer stops at a node when `line_count >= budget` with that node's
/// header already written, so the first stop's header lands on document
/// line `budget` exactly. A pane `budget` rows tall would draw it, and a
/// stop is a row that pops open a moment later. Every later stop is
/// pushed further down than folding pulls it up — a stop contributes two
/// rendered lines and one drawn row — so `budget = pane + 1` puts all of
/// them off the bottom of the first frame, not just the first.
///
/// `FALLBACK_ROWS` when there is no terminal to ask. This is the one
/// place S2 and S4 pull in opposite directions: S2 reasons that a failed
/// `size()` means no interactive session, but `quit` under a benchmark
/// harness has no tty and is exactly the case S4 wants bounded. So the
/// fallback keeps the bound rather than dropping it, and the Background
/// table is what makes the number safe to pick — startup is flat across
/// budgets from 50 to 5000, so this is not a tuning knob.
///
/// Getting it wrong is cheap in both directions: too small and the
/// visible stops are expanded by the first frame itself, through spec
/// 0249 S8's `note_visible_stops`, before the user can act on them; too
/// large and it costs nothing measurable.
fn startup_row_budget(command: &Option<Command>) -> Option<usize> {
    /// A screenful when nobody can tell us what a screen is.
    const FALLBACK_ROWS: usize = 50;
    /// The command/message row and the main pane's statusline.
    const CHROME_ROWS: usize = 2;
    match command {
        None | Some(Command::Quit { .. }) => {
            let rows = crossterm::terminal::size()
                .map(|(_, rows)| rows as usize)
                .unwrap_or(FALLBACK_ROWS);
            let pane = rows.saturating_sub(CHROME_ROWS);
            Some((pane + 1).max(tui::App::MIN_EXPAND_ROWS))
        }
        // Both walk the document rather than a screenful, and neither
        // is a startup measurement, so neither pays for a budget it
        // would only have to bake back.
        Some(Command::Export { .. } | Command::Script { .. } | Command::Findings { .. }) => None,
    }
}

/// `" (N MB)"` for a startup progress message, or `""`.
///
/// The unit is chosen to fit, because the number is the whole point:
/// this suffix exists to say what the wait the message announces is
/// proportional to, and a fixed MB unit truncated everything under a
/// mebibyte to a flat `0 MB` — which reads as either an empty file or a
/// bug, and tells the user nothing either way.
///
/// Best effort (spec 0151 G7): a metadata read failure simply omits the
/// size suffix rather than aborting or erroring, since this is pure UX
/// decoration, not load-bearing for correctness.
fn size_suffix(p: &Path) -> String {
    let Ok(meta) = std::fs::metadata(p) else {
        return String::new();
    };
    bytes_suffix(meta.len())
}

/// [`size_suffix`] of a known size: a range's (spec 0542 S6).
fn bytes_suffix(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!(" ({} MB)", bytes / (1024 * 1024))
    } else if bytes >= 1024 {
        format!(" ({} KB)", bytes / 1024)
    } else {
        format!(" ({bytes} bytes)")
    }
}

/// Write a batch export to stdout, flushed.
///
/// The flush is the point: Rust's runtime flushes stdout at exit but
/// discards the error, so without this an export into a full disk writes
/// a truncated stream and still exits `0` — and the exit code is the only
/// signal a script piping protolens into a build receives. A reader gone
/// (`… | head`) ends the process quietly, exit 0 (spec 0540 S4).
fn write_stdout(bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut out = prototools_complete::stdout::Stdout::lock();
    out.write_all(bytes)?;
    out.flush()
}

/// The command line, parsed (spec 0553 C1, C7):
/// - the old order, the blob before the subcommand, still read, with a
///   deprecation line: when the new grammar refuses the arguments and the
///   subcommand's name moved first makes them parse;
/// - the old spellings folded into the new, each warned;
/// - the blob taken from the subcommand, or the interface's; `-` read from
///   standard input into a file of its own, for a subcommand only.
///
/// `None` after a usage error was printed: exit 2.
fn parse() -> Option<Cli> {
    use clap::FromArgMatches;
    use prototools_complete::deprecated::{either, warn};
    let args: Vec<std::ffi::OsString> = std::env::args_os().collect();
    let matches = match Cli::command().try_get_matches_from(&args) {
        Ok(m) => m,
        Err(e) => {
            let moved = args
                .iter()
                .skip(2)
                .position(|a| a.to_str().is_some_and(|a| SUBCOMMANDS.contains(&a)));
            let retry = moved.and_then(|i| {
                let mut moved = args.clone();
                let sub = moved.remove(i + 2);
                moved.insert(1, sub);
                Cli::command().try_get_matches_from(&moved).ok()
            });
            match retry {
                Some(m) => {
                    warn(
                        "protolens",
                        "BLOB before the subcommand",
                        "protolens SUBCOMMAND BLOB",
                    );
                    m
                }
                None => e.exit(),
            }
        }
    };
    let mut cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    cli.descriptor_set = prototools_complete::db::resolve(
        "protolens",
        &matches,
        "descriptor_set",
        &[("descriptor_set_old", "--descriptor-set")],
    );
    cli.proto_root = either(
        "protolens",
        cli.proto_root.take(),
        "-I, --import-root",
        cli.proto_root_old.take(),
        "--proto-root",
    );
    let sub_blob = match &cli.command {
        Some(
            Command::Export { blob, .. }
            | Command::Script { blob, .. }
            | Command::Findings { blob, .. }
            | Command::Quit { blob },
        ) => Some(blob.clone()),
        None => None,
    };
    cli.blob = match (sub_blob, cli.blob_arg.take()) {
        (Some(_), Some(_)) => {
            eprintln!("error: BLOB given twice: give it after the subcommand only");
            return None;
        }
        (Some(b), None) | (None, Some(b)) => b,
        (None, None) => {
            eprintln!("error: no BLOB: protolens BLOB, or protolens SUBCOMMAND BLOB");
            return None;
        }
    };
    if prototools_complete::stdout::is_stdout(&cli.blob) {
        // The interface reads the terminal: no blob on stdin (spec 0553 C3).
        if cli.command.is_none() {
            eprintln!("error: `-`: the interface reads the terminal; give a file");
            return None;
        }
        let path = std::env::temp_dir().join(format!("protolens-stdin-{}.bin", std::process::id()));
        let mut data = Vec::new();
        if let Err(e) = std::io::Read::read_to_end(&mut std::io::stdin(), &mut data)
            .and_then(|_| std::fs::write(&path, &data))
        {
            eprintln!("error: reading standard input: {e}");
            std::process::exit(1);
        }
        cli.blob = path;
        cli.eager_read = true;
    }
    Some(cli)
}

fn main() -> ExitCode {
    // Dynamic shell completion — same model as Cargo/prototext. When
    // PROTOLENS_COMPLETE=<shell> is set, print the completion script and
    // exit.
    // Bash completes from the raw command line (spec 0406).
    CompleteEnv::with_factory(Cli::command)
        .var("PROTOLENS_COMPLETE")
        .shells(prototools_complete::shells())
        .complete();

    // Man page generation — same model, and before parsing for the same
    // reason: `blob` is a required positional (spec 0228 S10).
    man::generate_and_exit_if_requested(Cli::command());

    let Some(mut cli) = parse() else {
        return ExitCode::from(2);
    };
    // Spec 0371 S10: before anything is scored, so every score agrees.
    override_pane::set_packing_penalty(!cli.no_packing_penalty);

    // Spec 0264: on a machine whose kernel says which CPUs are the fast
    // ones, the thread that draws every frame runs on them. Here rather
    // than at the top of the interactive path so that startup — the
    // longest wait protolens imposes — is covered too. Silent, and a
    // no-op wherever the kernel does not say.
    affinity::apply();

    let descriptor_set = cli.descriptor_set.as_deref();
    if descriptor_set.is_none() && cli.r#type.is_some() {
        eprintln!("error: --type requires --db");
        return ExitCode::FAILURE;
    }
    // Here rather than in the `Export` arm below, which is where this
    // check used to live: nothing about it depends on the blob, the
    // descriptor set or the tree, and everything between here and there
    // — the descriptor load, the wrap, the inference sweep — takes
    // seconds on a large set. A flag combination that was never going to
    // be accepted should be refused before the user waits for it.
    if let Some(Command::Export {
        format,
        load_overrides,
        ..
    }) = &cli.command
    {
        if format.is_some_and(ExtractFormatArg::is_descriptor) && load_overrides.is_none() {
            eprintln!(
                "error: --format=descriptor-binary/descriptor-prototext requires \
                 --load-overrides (batch mode has no interactive type-inference loop)"
            );
            return ExitCode::FAILURE;
        }
    }

    // Spec 0271 S1. Loaded here, before the descriptor set: a script
    // that does not parse is a typo in a file the user just wrote, and
    // they should not wait through startup to hear about it. The
    // implicit script is as hard an error as the explicit one — a
    // malformed file that is silently ignored is indistinguishable from
    // one that was never found.
    // Spec 0542 S2, S6, 0548 S8: `BLOB@ORIGIN` reads one range of BLOB,
    // or of a member inside it. From here on `cli.blob` is the file, and
    // `blob_place` what is read of it.
    let blob_place = match cli.blob.to_str() {
        Some(arg) => match range::split(arg, Path::exists) {
            Ok(split) => {
                cli.blob = split.path.clone();
                split
            }
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        },
        None => range::RangedPath::file(cli.blob.clone(), None),
    };
    let blob_suffix = blob_place.suffix();
    let blob_arg = blob_place.to_string();
    let blob_size = match blob_place.range {
        Some(r) => bytes_suffix(r.end - r.start),
        None if blob_place.origin.layers.is_empty() => size_suffix(&cli.blob),
        None => String::new(),
    };
    let script_path = match (&cli.script, cli.no_script) {
        (Some(p), _) => Some(p.clone()),
        (None, true) => None,
        (None, false) => script::Script::beside(&cli.blob, &blob_suffix),
    };
    let script = match script_path {
        Some(path) => match script::Script::load(&path) {
            Ok(s) => Some(s),
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        },
        None => None,
    };
    if script.is_none() {
        if let Some(Command::Script { .. }) = &cli.command {
            eprintln!("error: the `script` subcommand needs a script — none was given or found");
            return ExitCode::FAILURE;
        }
    }

    // Spec 0216 S28/S29: the blob is read (or mapped) and wrapped in the
    // virtual encompassing message here, once, and every byte range the
    // session ever shows is a view of it. A `#@ prototext` text blob is
    // accepted transparently, by encoding it into that same buffer rather
    // than converting it and copying the result in.
    let blob = match Blob::load_place(&blob_place, cli.assume_binary, cli.eager_read) {
        Ok(b) => Arc::new(b),
        Err(e) => {
            eprintln!("error: cannot read '{blob_arg}': {e}");
            return ExitCode::FAILURE;
        }
    };
    // Standard input's copy, read into memory (`parse`): not kept.
    if cli.blob.starts_with(std::env::temp_dir())
        && cli
            .blob
            .file_name()
            .is_some_and(|n| n.to_string_lossy().starts_with("protolens-stdin-"))
    {
        let _ = std::fs::remove_file(&cli.blob);
    }

    if cli.command.is_none() {
        match descriptor_set {
            Some(descriptor_set) => {
                let name = descriptor_set
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .unwrap_or_else(|| descriptor_set.display().to_string());
                // The sibling `hopcroft.rkyv` scoring graph, if present,
                // is loaded in the same phase but is not named here: it
                // runs about a fifth of the descriptor set's size (4.6 MB
                // against 24.5 MB for googleapis; 209 KB against 1.0 MB
                // for a protoc descriptor pool), so the descriptor size
                // alone already tells the reader what this wait is
                // proportional to. Whether a graph was found shows up in
                // the next two messages anyway — no graph means no
                // inference phase and a raw root.
                eprintln!(
                    "protolens: loading descriptor set '{name}'{}...",
                    size_suffix(descriptor_set)
                );
            }
            None => {
                eprintln!("protolens: no --descriptor-set — decoding without a schema...");
            }
        }
    }

    let ctx_result = match descriptor_set {
        Some(path) => decode::DescriptorContext::load(path),
        None => Ok(decode::DescriptorContext::schemaless()),
    };
    let mut ctx = match ctx_result {
        Ok(ctx) => ctx,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };

    // Spec 0197 §S3: the on-demand path was declined, so the user is about
    // to wait seconds that a `reproto` re-run would remove. Printed
    // between the "loading descriptor set" line and the wait it explains,
    // so it is on screen *while* they wait rather than after. The splash
    // pane and the status line carry the same text for a launch nobody was
    // watching stderr for.
    //
    // Batch mode stays silent, like every other progress line above: its
    // stderr is a machine-readable "did anything go wrong" channel, and a
    // performance note is not something going wrong.
    if cli.command.is_none() {
        if let Some(fallback) = &ctx.fallback {
            eprintln!("protolens: warning: {}", fallback.message);
        }
    }
    // Spec 0417 S3: a schema file that could not be loaded is reported in
    // batch mode too. Unlike the note above, it is something going wrong:
    // its types are missing from the session.
    for (file, why) in &ctx.skipped {
        eprintln!("protolens: warning: {file}: skipped ({why})");
    }

    let candidates = match ctx.candidate_roots(
        &prototext_graph::score::Candidates {
            types: cli.candidates.clone(),
            files: cli.candidate_files.clone(),
        },
        &prototext_graph::score::database_name(cli.descriptor_set.as_deref()),
    ) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let root_type = match (cli.raw, cli.r#type.as_deref(), candidates.as_deref()) {
        (true, _, _) => decode::RootType::Raw,
        (false, Some(fqdn), _) => decode::RootType::Named(fqdn),
        (false, None, Some(roots)) => decode::RootType::InferAmong(roots),
        (false, None, None) => decode::RootType::Infer,
    };

    // Spec 0168 G1/G4: root-type inference runs here, synchronously, for
    // the TUI as well as the batch paths, and is announced on stderr
    // alongside the messages the phases before it print — the alternate
    // screen is not entered until `tui::run`, so there is no frame to
    // draw into and none is needed.
    //
    // Announced separately from the render below, rather than as one
    // "inferring and decoding" line, because both are multi-second on a
    // large blob and they are wildly unequal: on a 24 MB blob the sweep is
    // a few seconds of a half-minute wait. A single message spanning both
    // makes whichever phase is actually running look like a hang in the
    // other. This is also why `decode` is split into
    // `resolve_root_type_and_arena` + `render_resolved` here instead of
    // being called whole.
    //
    // `--type` is an O(1) pool lookup and `--raw` skips the sweep
    // outright, so neither gets this line (G6).
    // Spec 0198 S2: spelled as a positive list rather than as
    // `!matches!(.., Export)`, so a future subcommand is silent by
    // default and has to opt in — `tests/batch_export.rs` asserts a
    // successful `export` writes nothing at all to stderr, and that is
    // the contract every batch subcommand but `exit` should inherit.
    // `exit` opts in because the phase lines *are* its output.
    // `-q` hides the startup progress too (spec 0553 C2).
    let announce = !cli.quiet && matches!(cli.command, None | Some(Command::Quit { .. }));
    let startup_row_budget = startup_row_budget(&cli.command);
    // Spec 0217 S4: the whole session's budget, clamped once here so that
    // `--help`'s promise ("up to N") and what actually runs agree, and so
    // the number stored on `App` is already the honest one.
    let jobs = sweep::effective_jobs(cli.jobs.map_or_else(sweep::available_cpus, |j| j as usize));
    // Spec 0270: the count is the sweep's to report, not this line's to
    // guess. `--jobs` is a ceiling, and since spec 0269 the seating can
    // lower it and the calling thread can join — so `jobs` was the one
    // number here guaranteed *not* to be the answer. `0` is "no sweep
    // ran", which subsumes the `Infer`-and-a-graph test this used to
    // make for itself.
    let announce_sweep = |threads: usize| {
        if announce && threads > 0 {
            eprintln!(
                "protolens: inferring root type{} on {threads} thread{}...",
                blob_size,
                if threads == 1 { "" } else { "s" },
            );
        }
    };
    let decoded = decode::resolve_root_type_and_arena(
        &blob,
        &mut ctx,
        root_type,
        cli.min_score,
        jobs,
        announce_sweep,
    )
    .and_then(|(root_desc, root_candidates, arena)| {
        if announce {
            // Spec 0389 S4: say why a clear winner was not used.
            if let Some((fqdn, score)) = decode::rejected_for_score(&root_candidates, cli.min_score)
            {
                eprintln!(
                    "protolens: best candidate {fqdn} scored {score}, below \
                             --min-score {}: rendering with no type",
                    cli.min_score
                );
            }
            eprintln!(
                "protolens: rendering root node as {}{}...",
                root_desc
                    .as_ref()
                    .map(|d| d.full_name())
                    .unwrap_or("(no type)"),
                blob_size
            );
        }
        decode::render_resolved(
            Arc::clone(&blob),
            &mut ctx,
            root_desc,
            root_candidates,
            arena,
            cli.indent,
            startup_row_budget,
        )
    });
    let decoded = match decoded {
        Ok(d) => d,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    if let Some(Command::Findings {
        field,
        max_nodes,
        min_len,
        max_len,
        kind,
        expand_unknown,
        output,
        ..
    }) = &cli.command
    {
        return run_findings(
            &decoded,
            &mut ctx,
            &blob_place,
            &FindingsAsked {
                field: field.as_deref(),
                max_nodes: *max_nodes,
                len: min_len.unwrap_or(0)..=max_len.unwrap_or(usize::MAX),
                kind: kind.as_deref(),
                roots: candidates.as_deref(),
                collapse: !expand_unknown,
            },
            jobs,
            output.as_deref(),
        );
    }

    let blob_name = cli
        .blob
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| cli.blob.display().to_string());
    // Spec 0542 S6: the title names the range read.
    let blob_label = format!("{blob_name}{blob_suffix}");

    // Theme/color resolution is irrelevant to batch mode's plain stdout/
    // file output (spec 0123 Non-goals) — only resolved, and only probes
    // the terminal, when actually about to enter the TUI.
    //
    // `exit` skips both for a second reason (spec 0198 S3/G4): each
    // writes an escape sequence and waits for a reply under a timeout,
    // so under a benchmark harness with no terminal to answer, what they
    // contribute to a measurement is the timeout rather than any
    // protolens work. Excluding them costs nothing else — the theme is
    // stored by `App::new` and first read when a frame is drawn, and
    // `exit` draws none.
    let theme = match &cli.command {
        None => {
            // Resolved exactly once, before any rendering (spec 0116 §9)
            // — no live re-detection while running.
            let theme = match cli.theme {
                theme::ThemeKind::System => theme::resolve_system(),
                resolved => resolved,
            };
            // Primes the XTGETTCAP RGB probe now, before `tui::run` takes
            // over the terminal with its own crossterm event loop (see
            // `prime_supports_rgb` doc comment).
            eprintln!("protolens: detecting terminal capabilities...");
            theme::prime_supports_rgb();
            theme
        }
        Some(_) => theme::ThemeKind::Dark,
    };

    // The last unannounced startup phase: `App::new` seeds the override
    // collection, seeds the stops the render reported (spec 0257 S3), and
    // runs one `render_overrides` pass. The pass used to be the largest
    // phase of startup; measured on googleapis it is 94 ms, and under
    // spec 0257's budget it walks a screenful rather than the document.
    if announce {
        eprintln!("protolens: indexing {} lines...", decoded.total_lines);
    }

    let proto_root = resolve_proto_root(cli.proto_root.clone(), descriptor_set);
    let mut app = tui::App::new(
        decoded,
        &blob_label,
        cli.blob.clone(),
        cli.indent,
        ctx,
        theme,
        proto_root,
    );
    app.override_preview_byte_budget = cli.override_preview_byte_budget;
    app.sweep_jobs = jobs;
    app.script_height = cli.script_height;
    app.blob_suffix = blob_suffix;
    // Spec 0271 S8: the pane is on screen from the first frame, with
    // navigation on and step 1 already applied. `export` is left out —
    // its output is a view of the document, and a step folds.
    if let (Some(script), None | Some(Command::Script { .. })) = (script, &cli.command) {
        app.set_script(script);
    }

    match cli.command {
        // Spec 0198 S1: every startup phase has already run above; this
        // arm is the whole subcommand.
        Some(Command::Quit { .. }) => ExitCode::SUCCESS,
        // Run and returned from right after the decode, above.
        Some(Command::Findings { .. }) => unreachable!("findings returns before the App is built"),
        Some(Command::Script { output, .. }) => {
            write_output(app.script_transcript().as_bytes(), output.as_deref())
        }
        Some(Command::Export {
            path,
            field,
            load_overrides,
            format,
            output,
            ..
        }) => run_export(
            &mut app,
            &blob_place,
            &ExportNode {
                path: path.as_deref(),
                field: field.as_deref(),
            },
            load_overrides.as_deref(),
            format,
            output.as_deref(),
        ),
        None => {
            // Spec 0354 S3: `--load-overrides` at TUI startup. Applied
            // before the refusals check so that any refusals from the
            // loaded collection are included. A missing or unparseable
            // file is a hard error (same as batch mode); a hash mismatch
            // is a warning only.
            if let Some(overrides_path) = &cli.load_overrides {
                match app.load_overrides(&overrides_path.to_string_lossy()) {
                    Ok(load) => {
                        for w in &load.warnings {
                            eprintln!("warning: --load-overrides: {w}");
                        }
                    }
                    Err(e) => {
                        eprintln!(
                            "error: --load-overrides '{}': {e}",
                            overrides_path.display()
                        );
                        return ExitCode::FAILURE;
                    }
                }
            }
            // Spec 0221 S4: `App::new`'s own override pass may have
            // refused, and the status line it set for them is about to
            // be unreadable — `warm_up_heat_cues` overwrites it with a
            // progress string before the first frame, and every keypress
            // clears it thereafter (spec 0147 G5). stderr is still ours
            // here (`tui::run` below is what enters the alternate
            // screen) and, unlike the status line, it appends: the
            // phase lines above cannot overwrite these, and the user can
            // scroll back to them after quitting. Same placement as spec
            // 0197 §S3's fallback warning.
            for (_, refusal) in &app.refusals {
                eprintln!("protolens: error: {refusal}");
            }
            if !app.refusals.is_empty() {
                // Replaces the plain count `render_overrides` set, now
                // that there is somewhere to point at for the detail.
                app.message = format!(
                    "{} override(s) refused at startup — see stderr",
                    app.refusals.len()
                );
            }
            if let Err(e) = tui::run(&mut app) {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
            // Spec 0320 S1: do not take this apart. Dropping a baked
            // `App` for `googleapis.desc` is a second of glibc free-list
            // coalescing (91% of it in `malloc_consolidate`/`unlink_chunk`
            // under `Arc::drop_slow`), handing spec 0222's per-slot line
            // strings back to an allocator whose whole address space the
            // kernel is about to reclaim in one act. `tui::run` has
            // already restored the terminal — measured at 17 ms — so
            // every millisecond after it is the user watching a dead
            // process tidy up.
            //
            // Safe because nothing in this chain has anything left to do:
            // the heat worker was shut down inside `tui::run` (spec 0152)
            // and so cannot write to the restored terminal; `Blob`'s
            // mapping is a `munmap` the kernel performs anyway; and
            // `SegmentScan`'s abort-and-join exists to keep a superseded
            // sweep from outliving the data it borrows, of which there is
            // no next borrower. The two file-removing destructors in this
            // crate are `#[cfg(test)]` and never on this path — a leaked
            // temp file would be a real cost and was checked for.
            //
            // Recheck that list before giving `App` a field whose `Drop`
            // does anything observable. Only the success path: a failure
            // returns above and drops normally.
            std::mem::forget(app);
            ExitCode::SUCCESS
        }
    }
}

/// What `findings` was asked to sweep and list (spec 0543 S16, 0547 S7).
struct FindingsAsked<'a> {
    field: Option<&'a str>,
    max_nodes: Option<usize>,
    /// Bytes of payload of the nodes swept.
    len: std::ops::RangeInclusive<usize>,
    kind: Option<&'a str>,
    /// The candidate roots (spec 0548 S3), every root when `None`.
    roots: Option<&'a [u32]>,
    /// Whether untyped subtrees are collapsed (spec 0551 S1).
    collapse: bool,
}

/// The `findings` subcommand (spec 0543 S16): the Findings sweep without
/// a terminal, one JSON line per finding, then a summary line.
///
/// The document is rendered again here, whole, as the type it was
/// resolved to: the startup render is the TUI's, wrapped and budgeted,
/// and the findings library reads the spans of the message itself.
fn run_findings(
    decoded: &decode::Decoded,
    ctx: &mut decode::DescriptorContext,
    blob: &range::RangedPath,
    asked: &FindingsAsked,
    jobs: usize,
    output: Option<&Path>,
) -> ExitCode {
    let FindingsAsked {
        field,
        max_nodes,
        ref len,
        kind,
        roots,
        collapse,
    } = *asked;
    let kind = match kind
        .map(prototools_findings::FindingKind::parse)
        .transpose()
    {
        Ok(kind) => kind,
        Err(e) => {
            eprintln!("error: --kind: {e}");
            return ExitCode::FAILURE;
        }
    };
    let Some(graph) = ctx.graph.clone() else {
        eprintln!("error: findings needs a scoring graph: give --descriptor-set with one");
        return ExitCode::FAILURE;
    };
    let only = match field.map(prototools_findings::parse_path).transpose() {
        Ok(only) => only,
        Err(e) => {
            eprintln!("error: --field: {e}");
            return ExitCode::FAILURE;
        }
    };
    let root = match decoded.root_type.as_deref() {
        Some(name) => match ctx.pool().get_message_by_name(name) {
            Some(m) => Some(m),
            None => {
                eprintln!("error: type {name} is not in the descriptor set");
                return ExitCode::FAILURE;
            }
        },
        None => None,
    };
    let bytes = decoded.blob.payload();
    let rendered = {
        let _ext = ctx.install_ext_loader();
        prototools_findings::render(bytes, root.as_ref())
    };
    let (rendered, fqdns) = match rendered {
        Ok(r) => r,
        Err(e) => {
            eprintln!("error: {e}");
            return ExitCode::FAILURE;
        }
    };
    let mut nodes = prototools_findings::nodes(&rendered.spans, &fqdns, bytes);
    if let Err(e) = prototools_findings::select(&mut nodes, only.as_deref(), len.clone(), collapse)
    {
        eprintln!("error: --field {}: {e}", field.unwrap_or_default());
        return ExitCode::FAILURE;
    }
    let mut swept = prototools_findings::sweep(
        bytes,
        &nodes,
        0,
        graph.graph(),
        &override_pane::scoring_opts(),
        prototools_findings::Budget {
            max_nodes: max_nodes.unwrap_or(usize::MAX),
            deadline: None,
            threads: jobs,
        },
        roots,
    );
    // File offsets when the bytes are the file's or a member's: not for a
    // text blob, whose bytes are an encoding (spec 0542 S6).
    let as_bytes = !decoded.blob.is_from_text();
    prototools_findings::keep_kind(&mut swept.findings, kind);
    let mut out = String::new();
    for f in &swept.findings {
        let mut line = f.json();
        if as_bytes {
            line["range"] =
                serde_json::Value::String(blob.sub(f.at.start as u64, f.at.end as u64).to_string());
        }
        out.push_str(&line.to_string());
        out.push('\n');
    }
    let summary = serde_json::json!({
        "type": decoded.root_type,
        "swept": swept.swept,
        "collapsed": swept.collapsed,
        "findings": swept.findings.len(),
        "omitted": swept.resume_at.map(|i| nodes[i..].iter().filter(|n| n.swept).count()),
    });
    out.push_str(&summary.to_string());
    out.push('\n');
    write_output(out.as_bytes(), output)
}

/// The node `export` names: a positional path, or a path of field
/// numbers (spec 0551 S6).
struct ExportNode<'a> {
    path: Option<&'a str>,
    field: Option<&'a str>,
}

/// The `export` subcommand, from a fully built `App`.
///
/// Split out of `main` because it is the one part of it that is not
/// startup: everything above the `match` runs for every invocation and
/// has to run in that order, whereas this reads `app` and writes a file.
/// It is also where every one of `main`'s failure exits but two live, so
/// keeping it here is what lets them stay `return`s of an `ExitCode`
/// rather than a flag threaded through the startup sequence.
fn run_export(
    app: &mut tui::App,
    blob: &range::RangedPath,
    node: &ExportNode,
    load_overrides: Option<&Path>,
    format: Option<ExtractFormatArg>,
    output: Option<&Path>,
) -> ExitCode {
    let mut hash_mismatch = false;
    if let Some(overrides_path) = load_overrides {
        match app.load_overrides(&overrides_path.to_string_lossy()) {
            Ok(load) => {
                for w in &load.warnings {
                    eprintln!("warning: --load-overrides: {w}");
                }
                hash_mismatch = load.hash_mismatch;
            }
            Err(e) => {
                eprintln!(
                    "error: --load-overrides '{}': {e}",
                    overrides_path.display()
                );
                return ExitCode::FAILURE;
            }
        }
    }

    // Spec 0221 S3. Reported here, before anything is written: an
    // override that could not be applied means the export would not be
    // what was asked for, and for `--format=descriptor-binary` — which
    // *requires* `--load-overrides` — that is a wrong schema handed to
    // whatever consumes it. The exit code is the only signal a script
    // piping this into a build receives, so it is a failure and no output
    // file is produced. That is a change from the best-effort export this
    // used to be.
    //
    // Outside the block above because `--load-overrides` is not the only
    // source: `App::new`'s own pass over the overrides the document
    // carries can refuse too, and that refusal makes the export just as
    // wrong.
    //
    // Spec 0198 S2 is not violated: it binds a *successful* batch
    // subcommand to a silent stderr, and this one is not successful.
    if !app.refusals.is_empty() {
        let origin = match load_overrides {
            Some(p) => format!("--load-overrides '{}'", p.display()),
            None => "override".to_string(),
        };
        for (_, refusal) in &app.refusals {
            eprintln!("error: {origin}: {refusal}");
        }
        return ExitCode::FAILURE;
    }

    // `--load-overrides` is already known to be present when this is
    // true — that pairing is checked before startup.
    let is_descriptor = format.is_some_and(ExtractFormatArg::is_descriptor);

    // Spec 0354 S3: a hash mismatch is a warning on every path, including
    // the descriptor formats. Previously a hard error for descriptor
    // exports (a mismatched collection producing a schema for the wrong
    // blob/set); now only a warning, consistent with the TUI
    // `:restore-overrides` behaviour. The caller can still see the
    // mismatch on stderr and decide what to do.
    if is_descriptor && hash_mismatch {
        eprintln!(
            "warning: --load-overrides: the overrides file was written against a \
             different blob or descriptor set, and --format=descriptor-binary/\
             descriptor-prototext exports a schema built from it"
        );
    }

    let (path, idx) = match *node {
        ExportNode {
            field: Some(field), ..
        } => {
            let idx = prototools_findings::parse_path(field).and_then(|p| {
                app.resolve_field_path(&p)
                    .ok_or("no such field".to_string())
            });
            match idx {
                Ok(idx) => (field, Some(idx)),
                Err(e) => {
                    eprintln!("error: --field {field}: {e}");
                    return ExitCode::FAILURE;
                }
            }
        }
        ExportNode { path, .. } => {
            let path = path.expect("clap requires a path or --field");
            (path, app.resolve_path(path))
        }
    };
    let Some(idx) = idx else {
        eprintln!("error: export path '{path}' does not resolve");
        return ExitCode::FAILURE;
    };

    // Spec 0542 S7, S8.
    if let Some(format @ (ExtractFormatArg::Payload | ExtractFormatArg::Range)) = format {
        let payload = match app.payload_range(idx) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("error: export path '{path}': {e}");
                return ExitCode::FAILURE;
            }
        };
        if format == ExtractFormatArg::Range && app.blob_is_from_text() {
            eprintln!(
                "error: --format range: {blob} is a #@ prototext text, whose \
                 offsets are not the encoded payload's"
            );
            return ExitCode::FAILURE;
        }
        let bytes = if format == ExtractFormatArg::Payload {
            app.payload()[payload].to_vec()
        } else {
            let absolute = blob.sub(payload.start as u64, payload.end as u64);
            format!("{absolute}\n").into_bytes()
        };
        return write_output(&bytes, output);
    }

    let bytes = if is_descriptor {
        app.set_cursor(idx);
        let as_prototext = format == Some(ExtractFormatArg::DescriptorPrototext);
        match app.export_descriptor_bytes(as_prototext) {
            Ok(bytes) => bytes,
            Err(e) => {
                eprintln!("error: {e}");
                return ExitCode::FAILURE;
            }
        }
    } else {
        let format = format
            .and_then(ExtractFormatArg::extract_format)
            .unwrap_or(extract::ExtractFormat::Text);
        app.extract_bytes(idx, format)
    };

    write_output(&bytes, output)
}

/// `--output <path>` if given, stdout otherwise, `-` included (spec 0553
/// C3).
fn write_output(bytes: &[u8], output: Option<&Path>) -> ExitCode {
    let output = output.filter(|p| !prototools_complete::stdout::is_stdout(p));
    let written = match output {
        Some(out_path) => std::fs::write(out_path, bytes)
            .map_err(|e| format!("cannot write '{}': {e}", out_path.display())),
        None => write_stdout(bytes).map_err(|e| format!("writing to stdout: {e}")),
    };
    match written {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("error: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// clap's own consistency checks, which release-like builds skip: a
    /// global option clashing with a subcommand's (spec 0540 S5).
    #[test]
    fn the_command_line_is_consistent() {
        Cli::command().debug_assert();
    }

    #[test]
    fn resolve_proto_root_keeps_an_explicit_value_regardless_of_the_fallback_dir() {
        let dir = std::env::temp_dir().join("protolens-resolve-proto-root-explicit");
        let explicit = PathBuf::from("/explicit/root");
        assert_eq!(
            resolve_proto_root(Some(explicit.clone()), Some(&dir.join("schema.desc"))),
            Some(explicit)
        );
    }

    #[test]
    fn resolve_proto_root_falls_back_to_the_stub_proto_dir_when_it_exists() {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("protolens-resolve-proto-root-ok-{n}"));
        let proto_dir = base.join("schema").join("proto");
        std::fs::create_dir_all(&proto_dir).unwrap();

        let result = resolve_proto_root(None, Some(&base.join("schema.desc")));

        std::fs::remove_dir_all(&base).unwrap();
        assert_eq!(result, Some(proto_dir));
    }

    /// Every unit boundary, and the reason the function is not one
    /// division: the sizes below a mebibyte all used to print `0 MB`, and
    /// a descriptor set of a few hundred kilobytes is an ordinary one.
    #[test]
    fn size_suffix_picks_a_unit_the_number_survives() {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("protolens-size-suffix-{n}"));
        std::fs::create_dir_all(&dir).unwrap();

        for (len, want) in [
            (0usize, " (0 bytes)"),
            (1, " (1 bytes)"),
            (1023, " (1023 bytes)"),
            (1024, " (1 KB)"),
            (1024 * 1024 - 1, " (1023 KB)"),
            (1024 * 1024, " (1 MB)"),
            (3 * 1024 * 1024 + 512 * 1024, " (3 MB)"),
        ] {
            let path = dir.join(format!("{len}.bin"));
            std::fs::write(&path, vec![0u8; len]).unwrap();
            assert_eq!(size_suffix(&path), want, "for {len} bytes");
        }

        // A path that is not there is decoration that says nothing,
        // never a `(0 bytes)` claim about a file nobody could read.
        let absent = size_suffix(&dir.join("absent.bin"));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(absent, "");
    }

    #[test]
    fn resolve_proto_root_is_none_when_the_stub_proto_dir_is_missing() {
        let base = std::env::temp_dir().join("protolens-resolve-proto-root-missing");
        assert_eq!(
            resolve_proto_root(None, Some(&base.join("schema.desc"))),
            None
        );
    }

    #[test]
    fn resolve_proto_root_is_none_when_the_stub_proto_path_is_a_file() {
        static COUNTER: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let base = std::env::temp_dir().join(format!("protolens-resolve-proto-root-file-{n}"));
        let stub_dir = base.join("schema");
        std::fs::create_dir_all(&stub_dir).unwrap();
        std::fs::write(stub_dir.join("proto"), b"").unwrap();

        let result = resolve_proto_root(None, Some(&base.join("schema.desc")));

        std::fs::remove_dir_all(&base).unwrap();
        assert_eq!(result, None);
    }
}

#[cfg(test)]
mod inventory {

    /// The reference page against its committed copy, and the extras'
    /// examples against the parser (spec 0556 S7).
    #[test]
    fn reference() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/manual/reference/protolens.md");
        let page = prototools_complete::manual::markdown_page(
            <super::Cli as clap::CommandFactory>::command(),
            crate::man::EXTRAS,
        );
        prototools_complete::manual::check(&page, &path);
        prototools_complete::manual::check_examples(
            <super::Cli as clap::CommandFactory>::command(),
            crate::man::EXTRAS,
        );
    }
    /// The command line against its committed inventory (spec 0552 S1).
    #[test]
    fn inventory() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/manual/inventory/protolens.md");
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
