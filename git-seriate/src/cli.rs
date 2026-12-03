// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The command line (spec 0452 S8), as a library entry point (spec 0453
//! S1): `git-seriate`'s binary runs it with the generic plugins, a front
//! end with its own and its own extra commands.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{CommandFactory, FromArgMatches, Parser, Subcommand};

use crate::format::Source;
use crate::history::{self, Cutoff, Options, Plugins};
use crate::plugins::{AsIs, Canonicalizer, LegacyReader, NoRules, Pattern, Renderer};
use crate::store::{self, Added, Item, NewSnapshot};
use crate::Error;

/// The plugins a binary runs the commands with (spec 0452 S2).
pub struct Kit {
    pub renderer: Box<dyn Renderer>,
    pub canonicalizer: Box<dyn Canonicalizer>,
    /// The default comparator.
    pub comparator: Box<dyn seriation::Comparator>,
    /// Others `--comparator NAME` can select, by their `name()` (spec 0512
    /// S6).
    pub comparators: Vec<Box<dyn seriation::Comparator>>,
    pub legacy: Option<Box<dyn LegacyReader>>,
    /// The highs phase's dominance sources (spec 0517 S13); `None` when the
    /// front end has none.
    pub dominance: Option<Box<dyn crate::plugins::Dominance>>,
    /// The item pattern when the repository sets no `seriate.itemPattern`;
    /// every path when `None`.
    pub item_pattern: Option<String>,
    /// `--verbose`: say more (each snapshot whose labels differ, spec 0500
    /// S1a). Set from the command line, whatever the front end gives.
    pub verbose: bool,
}

impl Kit {
    /// The generic plugins: items stored as they are, no rule set, the text
    /// comparator, no legacy reader.
    pub fn generic() -> Self {
        Kit {
            renderer: Box::new(AsIs),
            canonicalizer: Box::new(NoRules),
            comparator: Box::new(seriation::LinesChars),
            comparators: Vec::new(),
            legacy: None,
            dominance: None,
            item_pattern: None,
            verbose: false,
        }
    }
}

/// No extra command: the generic binary's.
#[derive(Subcommand, Debug, Clone, Copy)]
pub enum NoExtra {}

#[derive(Parser)]
#[command(version, about)]
struct Cli<E: Subcommand> {
    /// Run as if started in this directory.
    #[arg(short = 'C', global = true, value_name = "DIR")]
    directory: Option<PathBuf>,
    /// Say more: each snapshot whose labels differ, not only each key.
    #[arg(long, global = true)]
    verbose: bool,
    #[command(subcommand)]
    command: Command<E>,
}

#[derive(Subcommand)]
enum Command<E: Subcommand> {
    #[command(flatten)]
    Extra(E),
    /// Add the files under DIR as a snapshot.
    Add {
        /// Its identity, and so its ref, refs/seriate/snapshots/<ID>; DIR's
        /// name by default.
        #[arg(long)]
        id: Option<String>,
        /// Seconds since the epoch; the newest file's modification time by
        /// default.
        #[arg(long)]
        build_time: Option<i64>,
        /// A revision number that grows with time, when the source has
        /// one: recorded and shown, not used to sort.
        #[arg(long)]
        order_hint: Option<u64>,
        /// What to extract again to refresh this snapshot.
        #[arg(long)]
        group: Option<String>,
        /// KEY=VALUE, shown, never interpreted; repeatable.
        #[arg(long = "meta", value_name = "KEY=VALUE")]
        metadata: Vec<String>,
        /// The snapshot's build info: a YAML file holding a builds map, as
        /// a snapshot's block records it (origin: record), copied from the
        /// extraction (spec 0516 S11). None by default.
        #[arg(long, value_name = "FILE")]
        builds: Option<PathBuf>,
        /// Write the snapshot as an archive of a bare repository to FILE,
        /// or to standard output for -, instead of into a repository: none
        /// is needed (unpack with `mkdir r.git && tar xf FILE -C r.git`).
        #[arg(long, value_name = "FILE")]
        tar_out: Option<PathBuf>,
        /// The directory whose files, at any depth, are the snapshot.
        dir: PathBuf,
    },
    /// Rebuild the recent history in sorted order.
    Settle {
        /// The history branch; the current one by default.
        #[arg(long)]
        into: Option<String>,
        /// Re-sort from this date (YYYY-MM-DD, or seconds since the epoch);
        /// by default, the oldest new snapshot's less the settling window.
        #[arg(long, conflicts_with = "no_cutoff")]
        cutoff: Option<String>,
        /// Re-sort the whole history.
        #[arg(long)]
        no_cutoff: bool,
        #[arg(long, default_value_t = 60)]
        settling_days: u32,
        /// Show what would be done, and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Canonicalize every item, trusting no history commit, and report
        /// each one a commit claims canonical that isn't: exit 1 if any.
        /// With --dry-run, a check that writes nothing.
        #[arg(long)]
        verify_canon: bool,
        /// Print, on standard error, what each phase of the sort did, and
        /// every move of the greedy phases: which snapshot, from where to
        /// where (positions among the snapshots sorted, 0 the oldest).
        #[arg(long)]
        stats: bool,
        /// Run this phase of the sort; repeat it to list the phases, in
        /// the order they run, each as often as listed: build-time, hints,
        /// containment, interleaving, highs, or none alone for none. The
        /// legacy order (build-time, containment, interleaving) by default;
        /// highs (spec 0516) only when listed. highs is experimental: its
        /// name and its options may change.
        #[arg(
            long = "phase",
            value_name = "NAME",
            value_parser = ["build-time", "hints", "containment", "interleaving", "highs", "none"]
        )]
        phases: Vec<String>,
        /// The highs phase: the exact search's time per component with a
        /// cycle, in seconds, after which the greedy rule decides it. 120.
        /// Experimental, as the phase.
        #[arg(long, value_name = "SECONDS")]
        highs_limit: Option<f64>,
        /// The highs phase: the minimum sets enumerated per component, past
        /// which the greedy rule decides it. 64. Experimental, as the phase.
        #[arg(long, value_name = "N")]
        highs_cap: Option<usize>,
        /// The highs phase: no arrow between snapshots of different
        /// producers, the producer of a Go input read from its build info.
        /// main-major, the one to use: the main module path without a
        /// trailing /vN. For experiments: main, the main module path as
        /// recorded, which splits a project at each major version; path,
        /// the path line, which splits it at each command too. Off by
        /// default. Experimental, as the phase.
        #[arg(long, value_name = "DEFINITION", value_parser = ["main", "main-major", "path"])]
        separate_producers: Option<String>,
        /// The highs phase's sources of arrows, a comma list (spec 0517):
        /// containment (the files), deps (dominance over the dep lines of
        /// the build info), pins (dominance over the copies' pins). deps and
        /// pins need a front end that reads them (git seriate-fdp).
        /// containment by default. Experimental, as the phase.
        #[arg(long, value_name = "LIST")]
        highs_sources: Option<String>,
        /// The highs phase: write every arrow it built, each lineage's under
        /// a line "# lineage NAME", one per line, tab-separated: from, to
        /// (identities, a block's joined by +), source (containment,
        /// dominance, hint), support, status (kept, redundant, dropped at
        /// stage 1 or 2), and contradicted or not; - for standard output
        /// (spec 0517 S14). A contradiction marks two lines, one per source,
        /// where --stats counts it once per unit pair (S17). Experimental,
        /// as the phase: the columns may change.
        #[arg(long, value_name = "FILE")]
        highs_arrows_out: Option<PathBuf>,
        /// The highs phase: write the comparator's verdict on each file of
        /// each snapshot pair with files both ways, each lineage's under a
        /// line "# lineage NAME", one per line, tab-separated: the two
        /// identities in identity order (a, b), the file's path, and
        /// a-first, b-first or incomparable; - for standard output. Holds
        /// every comparison in memory until the phase ends, about 16 bytes
        /// each (spec 0518). Experimental, as the phase: the columns may
        /// change.
        #[arg(long, value_name = "FILE")]
        highs_verdicts_out: Option<PathBuf>,
        /// With --highs-verdicts-out: list the pairs a --highs-arrows-out
        /// file names instead, both ways or not, a block's members taken
        /// one by one; only theirs are held in memory (spec 0518 S4).
        /// Experimental, as the phase.
        #[arg(long, value_name = "FILE", requires = "highs_verdicts_out")]
        highs_verdicts_pairs: Option<PathBuf>,
        /// Start the sort from this order instead of the identities' byte
        /// order: the identities, oldest first, one per line; blank lines
        /// and lines beginning with # ignored. It must name every snapshot
        /// being sorted.
        #[arg(long, value_name = "FILE")]
        start: Option<PathBuf>,
        /// Write the order the sort returned, in --start's format, each
        /// lineage's under a line "# lineage NAME"; - for standard output.
        /// With --dry-run too.
        #[arg(long, value_name = "FILE")]
        order_out: Option<PathBuf>,
        /// The comparator phase 3 directs pairs with, by name: the front
        /// end's default (text for git seriate; elements for git
        /// seriate-fdp, spec 0513), or another it offers (text).
        #[arg(long, value_name = "NAME")]
        comparator: Option<String>,
        /// Phase 3 compares two instances of a file only within this many
        /// days of each other's build time; none for every pair. 30 by
        /// default.
        #[arg(long, value_name = "DAYS|none")]
        window: Option<String>,
        /// The snapshots to settle; every new one by default.
        branches: Vec<String>,
    },
    /// Score an order with the sort's own code, with no search, and write
    /// nothing: the snapshots named, in the order named, or each lineage's
    /// branch of a history (the current one by default) as it stands. One
    /// line per order: snapshots, edge_score, interleaving_score, tau,
    /// comparisons and signals, as key=value.
    Score {
        /// Each lineage's branch of this history.
        #[arg(long, conflicts_with_all = ["from", "identities"])]
        into: Option<String>,
        /// This lineage's branch alone.
        #[arg(long, conflicts_with_all = ["from", "identities"])]
        lineage: Option<String>,
        /// The snapshots' identities, oldest first, one per line; blank
        /// lines and lines beginning with # ignored.
        #[arg(long, value_name = "FILE", conflicts_with = "identities")]
        from: Option<PathBuf>,
        /// The snapshots' identities, oldest first.
        identities: Vec<String>,
        /// The comparator phase 3 directs pairs with, by name: the front
        /// end's default (text for git seriate; elements for git
        /// seriate-fdp, spec 0513), or another it offers (text).
        #[arg(long, value_name = "NAME")]
        comparator: Option<String>,
        /// Phase 3 compares two instances of a file only within this many
        /// days of each other's build time; none for every pair. 30 by
        /// default.
        #[arg(long, value_name = "DAYS|none")]
        window: Option<String>,
    },
    /// Garbage-collect the history before a cutoff.
    Compact {
        /// The history branch; the current one by default.
        #[arg(long)]
        into: Option<String>,
        /// Compact what was built before this date (YYYY-MM-DD, or seconds
        /// since the epoch).
        #[arg(long)]
        cutoff: String,
        /// 1 (lossless): drop manual commits that change nothing, and second
        /// copies of a snapshot. 2: also drop snapshot commits that change
        /// nothing, their sources' records with them, and the commits whose
        /// every change is made again later. 3: also remove from snapshot
        /// commits the items changed again later.
        #[arg(long, default_value_t = 1)]
        level: u8,
        /// List what would be dropped, and write nothing.
        #[arg(long)]
        dry_run: bool,
    },
    /// List the snapshots.
    List {
        /// The record-only ones instead.
        #[arg(long)]
        record_only: bool,
    },
    /// Forget snapshots: out of the history, which is rewritten from the
    /// oldest of them (every lineage's previous tip saved under
    /// refs/seriate/backups/), and out of the store; each kept, with the
    /// reason, under refs/seriate/forgotten/.
    Forget {
        /// The history branch; the current one by default.
        #[arg(long)]
        into: Option<String>,
        /// Why: kept with each forgotten snapshot.
        #[arg(long, required = true)]
        reason: String,
        /// Show what would be done, and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// The snapshots' identities, or globs of them.
        #[arg(required = true)]
        identities: Vec<String>,
    },
    /// Delete snapshots the history holds: it rebuilds one when it needs
    /// it. (Formerly `drop`.)
    Prune {
        /// Only the snapshots matching this glob.
        #[arg(long)]
        glob: Option<String>,
        /// The record-only ones instead.
        #[arg(long)]
        record_only: bool,
    },
    /// `prune`, under its former name: warns, then prunes.
    #[command(hide = true)]
    Drop {
        /// Only the snapshots matching this glob.
        #[arg(long)]
        glob: Option<String>,
        /// The record-only ones instead.
        #[arg(long)]
        record_only: bool,
    },
    /// Copy the snapshots of other repositories, of either layout.
    Import {
        /// The repositories to copy them from.
        #[arg(required = true)]
        repos: Vec<PathBuf>,
    },
    /// Take snapshots whose meeting with their history was undecided as
    /// the history's own (spec 0500 S3): recorded, with the reason, under
    /// refs/seriate/accepted.
    Accept {
        /// Why: kept with each decision.
        #[arg(long, required = true)]
        reason: String,
        /// The decisions, as a refusal lists them, `<identity> <commit>`
        /// per line (- for standard input).
        #[arg(long, value_name = "FILE", conflicts_with = "identities")]
        from: Option<PathBuf>,
        /// Show what would be accepted, and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// Identities of the store's undecided snapshots, or globs of them.
        identities: Vec<String>,
    },
    /// State which producer's lineage snapshots belong to, after extracting
    /// them; `settle` sorts each lineage on its own.
    Lineage {
        #[command(subcommand)]
        action: LineageAction,
    },
    /// Lay out the tips of a history's lineages for a builder, one root
    /// each, in the order given, and print the `-I` options in that order
    /// (spec 0504): a path several lineages hold comes from the first.
    Roots {
        /// The history; the current branch's by default.
        #[arg(long)]
        into: Option<String>,
        /// A lineage to combine, repeatable, in order; `default` alone if
        /// none is given. Each lineage left out is said.
        #[arg(long = "lineage", value_name = "NAME")]
        lineages: Vec<String>,
        /// A new or empty directory: DIR/<lineage>/ for each lineage named.
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
    },
    /// Move a repository of before spec 0499 to its layout: its snapshot
    /// branches under refs/seriate/snapshots/, then HISTORY, if given, to a
    /// history of lineages, HISTORY/default.
    Migrate {
        /// Write the history as NEW/default instead, leaving HISTORY as it
        /// is: for a branch that can't be deleted (protected on a server).
        #[arg(long, value_name = "NEW", requires = "history")]
        into: Option<String>,
        /// Show what would be moved, and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// A history of before spec 0499, a branch.
        history: Option<String>,
    },
}

#[derive(Subcommand)]
enum LineageAction {
    /// Put snapshots in lineage NAME: `set NAME IDENTITY...`, or `set
    /// --from FILE`, one `<identity> <lineage>` per line (- for standard
    /// input).
    Set {
        /// The statements, one `<identity> <lineage>` per line.
        #[arg(long, value_name = "FILE", conflicts_with_all = ["name", "identities"])]
        from: Option<PathBuf>,
        /// Show what would change, and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// The lineage.
        name: Option<String>,
        /// The snapshots' identities.
        identities: Vec<String>,
    },
    /// Put snapshots back in the default lineage.
    Unset {
        /// Show what would change, and write nothing.
        #[arg(long)]
        dry_run: bool,
        /// The snapshots' identities.
        #[arg(required = true)]
        identities: Vec<String>,
    },
    /// The statements in force, `<identity> <lineage>`, those of lineage
    /// NAME only when given.
    List {
        /// Only this lineage's.
        name: Option<String>,
    },
}

/// Parse the command line and run it, as `name` (`"git seriate"` for the
/// generic binary), with the plugins `kit` makes for the repository: a
/// front end may read its own settings from it. `extra` runs the front
/// end's own commands, `E`, given the repository and the kit.
pub fn run<E: Subcommand>(
    name: &'static str,
    kit: impl FnOnce(&gix::Repository) -> Result<Kit, Error>,
    extra: impl FnOnce(E, &gix::Repository, &Kit) -> Result<(), Error>,
) -> ExitCode {
    let command = || Cli::<E>::command().name(name).bin_name(name);
    // `<NAME>_COMPLETE=<shell>` prints a completion script and exits;
    // `<NAME>_GEN_MAN=<dir>` writes the man pages and exits, before any
    // argument is parsed (as protoscan does, spec 0407 S4).
    let env = env_prefix(name);
    // Completions register against the executable, `git-seriate`: the
    // name a shell sees, and the one `git seriate` runs.
    let exe = leak(name.replace(' ', "-"));
    clap_complete::CompleteEnv::with_factory(move || Cli::<E>::command().name(exe).bin_name(exe))
        .var(leak(format!("{env}_COMPLETE")))
        .shells(prototools_complete::shells())
        .complete();
    if let Some(dir) = std::env::var_os(format!("{env}_GEN_MAN")) {
        match write_man(command(), name, &PathBuf::from(dir)) {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                eprintln!("{name}: writing the man pages: {e}");
                std::process::exit(1);
            }
        }
    }
    let matches = command().get_matches();
    let cli = match Cli::<E>::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(e) => e.exit(),
    };
    // A command given `--tar-out` writes an archive: it needs no repository
    // (spec 0466 S3), the generic `add` as a front end's own.
    let tar_out = matches
        .subcommand()
        .and_then(|(_, m)| m.try_get_one::<PathBuf>("tar_out").ok().flatten())
        .is_some();
    match dispatch(cli, tar_out, kit, extra) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{name}: {e}");
            ExitCode::FAILURE
        }
    }
}

/// A name clap keeps for the process's life; made once per run.
fn leak(s: String) -> &'static str {
    Box::leak(s.into_boxed_str())
}

/// The backup set an operation took (spec 0505 S6), once, after the
/// per-lineage lines; with `dry_run`, the lineages it would hold too.
fn print_saved(saved: Option<&crate::backups::Saved>, dry_run: bool) {
    let Some(saved) = saved else { return };
    if dry_run {
        println!(
            "would save previous tips as {}/*: {}",
            saved.set,
            saved.lineages.join(", ")
        );
    } else {
        println!("previous tips saved as {}/*", saved.set);
    }
}

/// `settle --stats`: a line per phase of the sort, and one per move of the
/// greedy phases, its snapshot named with its group and its neighbors.
/// `--comparator NAME` (spec 0512 S6): the kit's default when none is
/// named, else the one of that name; refused, listing them, when none has
/// it.
fn choose_comparator<'k>(
    kit: &'k Kit,
    name: Option<&str>,
) -> Result<&'k dyn seriation::Comparator, Error> {
    let Some(name) = name else {
        return Ok(kit.comparator.as_ref());
    };
    let all: Vec<&dyn seriation::Comparator> = std::iter::once(kit.comparator.as_ref())
        .chain(kit.comparators.iter().map(|c| c.as_ref()))
        .collect();
    all.iter()
        .find(|c| c.name() == name)
        .copied()
        .ok_or_else(|| {
            let names: Vec<&str> = all.iter().map(|c| c.name()).collect();
            Error::Refused(format!(
                "--comparator {name}: no such comparator here; there are: {}",
                names.join(", ")
            ))
        })
}

/// `--window DAYS|none` (spec 0512 S5): phase 3's window; 30 days when not
/// given, every pair with `none`.
fn parse_window(arg: Option<&str>) -> Result<std::time::Duration, Error> {
    match arg {
        None => Ok(seriation::Settings::default().window),
        Some("none") => Ok(std::time::Duration::from_secs(u64::MAX)),
        Some(days) => match days.parse::<u64>() {
            Ok(d) if d > 0 => Ok(std::time::Duration::from_secs(d * 86_400)),
            _ => Err(Error::Refused(format!(
                "--window {days}: a number of days, at least 1, or none"
            ))),
        },
    }
}

/// `--highs-sources`'s list (spec 0517 S10): each of containment, deps and
/// pins at most once, at least one.
fn parse_sources(list: &str) -> Result<seriation::Sources, Error> {
    let mut s = seriation::Sources {
        containment: false,
        deps: false,
        pins: false,
    };
    for name in list.split(',').map(str::trim) {
        let slot = match name {
            "containment" => &mut s.containment,
            "deps" => &mut s.deps,
            "pins" => &mut s.pins,
            other => {
                return Err(Error::Refused(format!(
                    "--highs-sources {list}: {other:?} is none of containment, deps, pins"
                )))
            }
        };
        if *slot {
            return Err(Error::Refused(format!(
                "--highs-sources {list}: {name} twice"
            )));
        }
        *slot = true;
    }
    Ok(s)
}

/// `add --builds`'s file (spec 0516 S11): a YAML map from each origin to
/// its build record, as a block's `builds` key holds it, checked as a block
/// read back is: a map, keyed by text.
fn read_builds(
    file: &Path,
) -> Result<std::collections::BTreeMap<String, serde_yaml::Value>, Error> {
    let refuse = |why: String| Error::Refused(format!("{}: {why}", file.display()));
    let text = std::fs::read_to_string(file).map_err(|e| refuse(e.to_string()))?;
    let value: serde_yaml::Value =
        serde_yaml::from_str(&text).map_err(|e| refuse(e.to_string()))?;
    let map = value
        .as_mapping()
        .ok_or_else(|| refuse("not a map of origins to build records".into()))?;
    map.iter()
        .map(|(k, v)| match k.as_str() {
            Some(origin) => Ok((origin.to_string(), v.clone())),
            None => Err(refuse(format!("{k:?}: an origin is text"))),
        })
        .collect()
}

/// An order file, as `score --from` and `settle --start` read it: the
/// identities, oldest first, one per line, blank lines and lines beginning
/// with `#` ignored; and the file's SHA-256, for the record (spec 0510 S7).
fn read_order(file: &Path) -> Result<(Vec<String>, String), Error> {
    use sha2::{Digest, Sha256};
    let bytes =
        std::fs::read(file).map_err(|e| Error::Refused(format!("{}: {e}", file.display())))?;
    let text = String::from_utf8(bytes.clone())
        .map_err(|e| Error::Refused(format!("{}: {e}", file.display())))?;
    let identities = text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(str::to_string)
        .collect();
    let sha256 = Sha256::digest(&bytes)
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    Ok((identities, sha256))
}

/// `settle --phase`'s list (spec 0510 S6): `None` when none is given, the
/// legacy order; `none`, alone, the empty list.
fn parse_phases(names: &[String]) -> Result<Option<Vec<seriation::Step>>, Error> {
    if names.is_empty() {
        return Ok(None);
    }
    if names.iter().any(|n| n == "none") {
        if names.len() > 1 {
            return Err(Error::Refused(
                "--phase none runs no phase: it can't be listed with another".into(),
            ));
        }
        return Ok(Some(Vec::new()));
    }
    names
        .iter()
        .map(|n| match n.as_str() {
            "build-time" => Ok(seriation::Step::BuildTime),
            "hints" => Ok(seriation::Step::Hints),
            "containment" => Ok(seriation::Step::Containment),
            "interleaving" => Ok(seriation::Step::Interleaving),
            "highs" => Ok(seriation::Step::Exact),
            other => Err(Error::Refused(format!("{other}: no such phase"))),
        })
        .collect::<Result<_, _>>()
        .map(Some)
}

/// `settle --order-out` (spec 0510 S6): each lineage's order, under a line
/// `# lineage NAME`, in `--start`'s format; `-` for standard output.
fn write_order(file: &Path, settled: &history::Settled) -> Result<(), Error> {
    let prefix = format!("{}/", settled.history);
    let mut text = String::new();
    for report in &settled.lineages {
        let lineage = report
            .branch
            .strip_prefix(&prefix)
            .unwrap_or(&report.branch);
        text.push_str(&format!("# lineage {lineage}\n"));
        // The highs phase's record per snapshot (spec 0516 S10), from its
        // last run: comment lines, which --start and score --from skip.
        let placed = report
            .phases
            .iter()
            .rev()
            .find_map(|p| p.exact.as_ref())
            .map(|x| &x.placed_by_arrow);
        for &i in &report.order {
            if let Some(placed) = placed {
                let by = if placed[i] { "arrow" } else { "tie" };
                text.push_str(&format!("# highs: by {by}\n"));
            }
            text.push_str(&report.sorted[i].0);
            text.push('\n');
        }
    }
    if file == Path::new("-") {
        print!("{text}");
        Ok(())
    } else {
        std::fs::write(file, text).map_err(|e| Error::Refused(format!("{}: {e}", file.display())))
    }
}

/// `settle --highs-arrows-out` (spec 0517 S14): the highs phase's arrows,
/// from its last run in each lineage, as its documentation says.
fn write_arrows(file: &Path, settled: &history::Settled) -> Result<(), Error> {
    use seriation::{ArrowSource, ArrowStatus};
    let prefix = format!("{}/", settled.history);
    let mut text = String::from("# from\tto\tsource\tsupport\tstatus\tcontradicted\n");
    for report in &settled.lineages {
        let lineage = report
            .branch
            .strip_prefix(&prefix)
            .unwrap_or(&report.branch);
        text.push_str(&format!("# lineage {lineage}\n"));
        let Some(x) = report.phases.iter().rev().find_map(|p| p.exact.as_ref()) else {
            continue;
        };
        let ids = |members: &[usize]| -> String {
            members
                .iter()
                .map(|&i| report.sorted[i].0.as_str())
                .collect::<Vec<_>>()
                .join("+")
        };
        for a in &x.arrow_list {
            let source = match a.source {
                ArrowSource::Containment => "containment",
                ArrowSource::Dominance => "dominance",
                ArrowSource::Hint => "hint",
            };
            let status = match a.status {
                ArrowStatus::Kept => "kept".to_string(),
                ArrowStatus::Redundant => "redundant".to_string(),
                ArrowStatus::Dropped(stage) => format!("dropped at stage {stage}"),
            };
            text.push_str(&format!(
                "{}\t{}\t{source}\t{}\t{status}\t{}\n",
                ids(&a.from),
                ids(&a.to),
                a.support,
                if a.contradicted { "contradicted" } else { "-" }
            ));
        }
    }
    if file == Path::new("-") {
        print!("{text}");
        Ok(())
    } else {
        std::fs::write(file, text).map_err(|e| Error::Refused(format!("{}: {e}", file.display())))
    }
}

/// `settle --highs-verdicts-pairs` (spec 0518 S4): the snapshot pairs an
/// arrows file names, each arrow's ends taken member by member, each pair
/// once, in identity order.
fn read_arrow_pairs(file: &Path) -> Result<Vec<(String, String)>, Error> {
    let text = std::fs::read_to_string(file)
        .map_err(|e| Error::Refused(format!("{}: {e}", file.display())))?;
    let mut pairs = BTreeSet::new();
    for (n, line) in text.lines().enumerate() {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let mut fields = line.split('\t');
        let (Some(from), Some(to)) = (fields.next(), fields.next()) else {
            return Err(Error::Refused(format!(
                "{}:{}: not an arrow line",
                file.display(),
                n + 1
            )));
        };
        for x in from.split('+') {
            for y in to.split('+') {
                if x != y {
                    let (a, b) = if x < y { (x, y) } else { (y, x) };
                    pairs.insert((a.to_string(), b.to_string()));
                }
            }
        }
    }
    Ok(pairs.into_iter().collect())
}

/// The pairs whose two snapshots no lineage sorted together.
fn pairs_not_sorted_together(pairs: &[(String, String)], settled: &history::Settled) -> usize {
    let lineage_of: HashMap<&str, usize> = settled
        .lineages
        .iter()
        .enumerate()
        .flat_map(|(l, r)| r.sorted.iter().map(move |(id, _)| (id.as_str(), l)))
        .collect();
    pairs
        .iter()
        .filter(|(a, b)| {
            let (la, lb) = (lineage_of.get(a.as_str()), lineage_of.get(b.as_str()));
            la.is_none() || la != lb
        })
        .count()
}

/// `settle --highs-verdicts-out` (spec 0518 S2, S3): the highs phase's
/// verdicts per file, from its last run in each lineage; pairs in identity
/// order, files in path order.
fn write_verdicts(file: &Path, settled: &history::Settled) -> Result<(), Error> {
    use seriation::FileVerdict;
    let prefix = format!("{}/", settled.history);
    let mut text = String::from("# a\tb\tpath\tverdict\n");
    for report in &settled.lineages {
        let lineage = report
            .branch
            .strip_prefix(&prefix)
            .unwrap_or(&report.branch);
        text.push_str(&format!("# lineage {lineage}\n"));
        let Some(x) = report.phases.iter().rev().find_map(|p| p.exact.as_ref()) else {
            continue;
        };
        let mut lines: Vec<(&str, &str, &str, &str)> = x
            .verdict_list
            .iter()
            .map(|v| {
                (
                    report.sorted[v.a].0.as_str(),
                    report.sorted[v.b].0.as_str(),
                    report.file_paths[v.file as usize].as_str(),
                    match v.verdict {
                        FileVerdict::AFirst => "a-first",
                        FileVerdict::BFirst => "b-first",
                        FileVerdict::Incomparable => "incomparable",
                    },
                )
            })
            .collect();
        lines.sort_unstable();
        for (a, b, path, verdict) in lines {
            text.push_str(&format!("{a}\t{b}\t{path}\t{verdict}\n"));
        }
    }
    if file == Path::new("-") {
        print!("{text}");
        Ok(())
    } else {
        std::fs::write(file, text).map_err(|e| Error::Refused(format!("{}: {e}", file.display())))
    }
}

fn sort_stats(report: &crate::history::Report) -> String {
    use seriation::Phase;
    use std::fmt::Write as _;
    let name = |i: usize| {
        let (id, group) = &report.sorted[i];
        match group {
            Some(g) => format!("{id} [{g}]"),
            None => id.clone(),
        }
    };
    let mut out = String::new();
    if report.phases.is_empty() {
        out.push_str("sort: nothing sorted\n");
        return out;
    }
    let _ = writeln!(out, "sort: {} snapshot(s)", report.sorted.len());
    // Counts only, never a recorded value (spec 0514 S6).
    if report.builds_recorded + report.builds_lacking > 0 {
        let _ = writeln!(
            out,
            "build info: recorded by {} snapshot(s); {} with Go copies record none \
             (extracted before spec 0514, or met: extract again to record it; a lower \
             bound; a member of an archive records none by design)",
            report.builds_recorded, report.builds_lacking
        );
    }
    if report
        .phases
        .iter()
        .any(|p| p.exact.as_ref().is_some_and(|x| x.dominance.is_some()))
    {
        let _ = writeln!(
            out,
            "dominance states: {} module(s) left out where a snapshot's inputs or copies \
             disagree (spec 0517 S1, S8)",
            report.states_left_out
        );
    }
    for p in &report.phases {
        let phase = match p.phase {
            // The starting order, when the run isn't the legacy one: a
            // given start, or a list of phases, whose start report carries
            // its scores (spec 0510 S5, S6).
            Phase::Load if p.given_start || p.interleaving_score.is_some() => {
                let from = if p.given_start { "given" } else { "load" };
                let mut line = format!("start: {from} order");
                if let Some(s) = p.edge_score {
                    let _ = write!(line, "; edge score {s}");
                }
                if let Some(s) = p.interleaving_score {
                    let _ = write!(line, "; interleaving score {s}");
                }
                let _ = writeln!(out, "{line}");
                continue;
            }
            Phase::Load => continue,
            Phase::BuildTime => "1 build time",
            Phase::OrderHints => "2 order hints",
            Phase::Containment => "3 containment",
            Phase::Interleaving => "4 interleaving",
            Phase::Exact => "highs",
        };
        if p.skipped {
            let _ = writeln!(out, "phase {phase}: skipped");
            continue;
        }
        let mut line = if p.phase == Phase::BuildTime {
            format!("phase {phase}: {} position(s) changed", p.moves)
        } else {
            format!("phase {phase}: {} move(s)", p.moves)
        };
        if p.phase == Phase::Containment {
            let _ = write!(
                line,
                ", {} comparison(s), {} ordered",
                p.comparisons, p.signals
            );
            if p.unreadable > 0 {
                let _ = write!(line, ", {} version(s) unreadable", p.unreadable);
            }
        }
        if let Some(s) = p.edge_score {
            let _ = write!(line, "; edge score {s}");
        }
        if let Some(s) = p.interleaving_score {
            let _ = write!(line, "; interleaving score {s}");
        }
        let _ = writeln!(out, "{line}");
        if let Some(x) = &p.exact {
            exact_stats(&mut out, p, x);
        }
        for m in &p.moved {
            let _ = write!(
                out,
                "  move {}: {} -> {}, +{}",
                name(m.snapshot),
                m.from,
                m.to,
                m.gain
            );
            let _ = match (m.after, m.before) {
                (Some(a), Some(b)) => writeln!(out, "; now between {} and {}", name(a), name(b)),
                (Some(a), None) => writeln!(out, "; now last, after {}", name(a)),
                (None, Some(b)) => writeln!(out, "; now first, before {}", name(b)),
                (None, None) => writeln!(out),
            };
        }
    }
    out
}

/// The highs phase's counts and its components (spec 0516 S7, S10): no
/// identity, path or producer, so the lines can be passed on as printed.
fn exact_stats(out: &mut String, p: &seriation::PhaseReport, x: &seriation::ExactReport) {
    use std::fmt::Write as _;
    let by_arrow = x.placed_by_arrow.iter().filter(|&&b| b).count();
    let _ = writeln!(
        out,
        "  arrows {}, fixed {}, dropped {}; components with a cycle: {} all, {} over the cap, \
         {} partial, {} out of time; exact search {:.1} s",
        x.arrows,
        x.fixed_arrows,
        x.dropped,
        x.all,
        x.over_cap,
        x.partial,
        x.out_of_time,
        x.exact_time.as_secs_f64()
    );
    let _ = writeln!(
        out,
        "  placed by an arrow {}, by the tie rule {}; unit pairs ordered by the arrows {} of {}; \
         pairs both ways: {} of snapshots, {} of units; verdicts against a block's order {}",
        by_arrow,
        x.placed_by_arrow.len() - by_arrow,
        x.unit_pairs_ordered,
        x.unit_pairs,
        x.pairs_both_ways,
        x.unit_pairs_both_ways,
        x.block_verdicts_against
    );
    // How lopsided the pairs both ways are, and the arrows and pairs against
    // the incoming order (spec 0517 S15).
    let lopsided = |l: &seriation::Lopsided| {
        format!(
            "under 5 %: {} ({} by one), 5 to 20 %: {} ({}), over 20 %: {} ({})",
            l.pairs[0], l.single[0], l.pairs[1], l.single[1], l.pairs[2], l.single[2]
        )
    };
    let _ = writeln!(
        out,
        "  containment files of different versions compared: {}; ordering the pair {}, \
         incomparable {}, the rest equal in content or kept apart by producers",
        p.comparisons, p.signals, x.incomparable
    );
    let _ = writeln!(
        out,
        "  containment pairs both ways by the smaller side's share: snapshots {}; units {}",
        lopsided(&x.lopsided),
        lopsided(&x.lopsided_units)
    );
    let _ = writeln!(
        out,
        "  against the incoming order: containment arrows {} built, {} kept; unit pairs ordered \
         by the arrows {} of {}; on a tie of build times (not against): arrows {} built, {} \
         kept, unit pairs {}",
        x.against.built,
        x.against.kept,
        x.unit_pairs_ordered_against,
        x.unit_pairs_ordered,
        x.against.on_tie_built,
        x.against.on_tie_kept,
        x.unit_pairs_ordered_on_tie
    );
    if let Some(d) = &x.dominance {
        let _ = writeln!(
            out,
            "  dominance pairs both ways by the smaller side's share: snapshots {}; units {}; \
             against the incoming order: arrows {} built, {} kept; on a tie: {} built, {} kept",
            lopsided(&d.lopsided),
            lopsided(&d.lopsided_units),
            d.against.built,
            d.against.kept,
            d.against.on_tie_built,
            d.against.on_tie_kept
        );
    }
    if x.exact_time_by_stage[0] > std::time::Duration::ZERO || x.dominance.is_some() {
        let _ = writeln!(
            out,
            "  exact search by stage: {:.1} s dominance, {:.1} s with containment",
            x.exact_time_by_stage[0].as_secs_f64(),
            x.exact_time_by_stage[1].as_secs_f64()
        );
    }
    if let Some(d) = &x.dominance {
        let _ = writeln!(
            out,
            "  dominance: arrows {} (support 1: {}, 2 to 4: {}, 5 and more: {}), dropped {} ({} against \
             the hint order); pairs both ways: {} of snapshots, {} of units",
            d.built,
            d.by_support[0],
            d.by_support[1],
            d.by_support[2],
            d.dropped,
            d.dropped_against_hints,
            d.pairs_both_ways,
            d.unit_pairs_both_ways
        );
        let _ = writeln!(
            out,
            "  dominance and containment: {} agree, {} contradict, {} dominance alone; \
             contradictions by support: 1: {} ({} files overruled), 2 to 4: {} ({}), 5 and more: {} ({})",
            d.agree,
            d.contradict,
            d.only_dominance,
            d.contradictions_by_support[0],
            d.files_overruled_by_support[0],
            d.contradictions_by_support[1],
            d.files_overruled_by_support[1],
            d.contradictions_by_support[2],
            d.files_overruled_by_support[2]
        );
        let _ = writeln!(
            out,
            "  dominance: {} verdict(s) not taken between different producers; {} snapshot(s) with no \
             module; {} module(s) left out where deps and pins disagree",
            d.between_producers, d.snapshots_without_modules, d.left_out_between_sources
        );
    }
    if let Some(p) = &x.producers {
        let _ = writeln!(
            out,
            "  producers: {} arrow(s) removed between different producers; {} snapshot(s) \
             with no producer kept theirs",
            p.arrows_removed, p.snapshots_without
        );
    }
    for (i, c) in x.components.iter().enumerate() {
        let _ = writeln!(
            out,
            "  component {i}, stage {}: {} snapshot(s), {} unit(s), {} arrow(s), {:?}, rule {:?}, {} dropped, {:.1} s",
            c.stage,
            c.snapshots,
            c.units,
            c.arrows,
            c.outcome,
            c.rule,
            c.dropped,
            c.time.as_secs_f64()
        );
    }
}

/// `GIT_SERIATE` for `git seriate`, `GIT_SERIATE_FDP` for `git seriate-fdp`.
fn env_prefix(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

/// `git-seriate.1`, and `git-seriate-<command>.1` for each command, in
/// `dir`: the names `git help seriate` and `man git-seriate-settle` look
/// for.
fn write_man(command: clap::Command, name: &str, dir: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(dir)?;
    let page = name.replace(' ', "-");
    let render = |cmd: clap::Command, file: &str, title: &str| -> std::io::Result<()> {
        let man = clap_mangen::Man::new(cmd)
            .title(title.to_uppercase())
            .section("1")
            .source(page.clone())
            .manual("User Commands");
        let mut buf = Vec::new();
        man.render(&mut buf)?;
        std::fs::write(dir.join(format!("{file}.1")), buf)
    };
    for sub in command.get_subcommands() {
        if sub.get_name() == "help" {
            continue;
        }
        let sub_page = format!("{page}-{}", sub.get_name());
        let sub = sub
            .clone()
            .name(leak(sub_page.clone()))
            .bin_name(format!("{name} {}", sub.get_name()));
        render(sub, &sub_page, &sub_page)?;
    }
    render(command, &page, &page)
}

fn dispatch<E: Subcommand>(
    cli: Cli<E>,
    tar_out: bool,
    kit: impl FnOnce(&gix::Repository) -> Result<Kit, Error>,
    extra: impl FnOnce(E, &gix::Repository, &Kit) -> Result<(), Error>,
) -> Result<(), Error> {
    let start = cli.directory.unwrap_or_else(|| PathBuf::from("."));
    // With `--tar-out` and no repository, an empty one stands in, for the
    // settings a front end reads (all defaults); in a repository, only its
    // configuration is read (spec 0466 S3).
    let (repo, _stand_in) = match gix::discover(&start) {
        Ok(repo) => (repo, None),
        Err(_) if tar_out => {
            let dir = tempfile::tempdir()?;
            let repo = gix::init_bare(dir.path()).map_err(Error::git)?;
            (repo, Some(dir))
        }
        Err(e) => return Err(Error::Git(e.to_string())),
    };
    let mut kit = kit(&repo)?;
    kit.verbose = cli.verbose;
    let kit = &kit;
    // Every command but `migrate` and `import` reads or writes the store as
    // laid out since spec 0499: a repository of before it is refused.
    let former_ok = matches!(
        cli.command,
        Command::Migrate { .. } | Command::Import { .. } | Command::Extra(_)
    ) || tar_out;
    if !former_ok {
        refuse_former_layout(&repo, kit)?;
    }
    match cli.command {
        Command::Extra(e) => extra(e, &repo, kit)?,
        Command::Add {
            id,
            build_time,
            order_hint,
            group,
            metadata,
            builds,
            tar_out,
            dir,
        } => {
            let builds = match &builds {
                Some(file) => read_builds(file)?,
                None => Default::default(),
            };
            let (items, newest) = read_dir(&dir)?;
            let identity = match id {
                Some(id) => id,
                None => dir
                    .canonicalize()?
                    .file_name()
                    .map(|n| n.to_string_lossy().into_owned())
                    .ok_or_else(|| Error::Refused(format!("{}: give --id", dir.display())))?,
            };
            let metadata = metadata
                .into_iter()
                .map(|kv| match kv.split_once('=') {
                    Some((k, v)) => Ok((k.to_string(), v.to_string())),
                    None => Err(Error::Refused(format!("--meta {kv:?}: expected KEY=VALUE"))),
                })
                .collect::<Result<_, _>>()?;
            let snapshot = NewSnapshot {
                source: Source {
                    identity,
                    build_time: build_time.unwrap_or(newest),
                    order_hint,
                    group,
                    metadata,
                },
                items,
                rejected: Vec::new(),
                record: Vec::new(),
                builds,
            };
            let mut archive = crate::archive::Archive::new();
            let meeter = meeter(&repo, kit)?;
            let added = match &tar_out {
                Some(_) => store::add_to(&mut store::Sink::Archive(&mut archive), snapshot, None)?,
                None => store::add_to(&mut store::Sink::Repo(&repo), snapshot, Some(&meeter))?,
            };
            if let Some(out) = &tar_out {
                archive.write_to_path(out)?;
            }
            // Standard output holds the archive with `--tar-out -`.
            let say = |line: String| {
                if tar_out.as_deref() == Some(Path::new("-")) {
                    eprintln!("{line}");
                } else {
                    println!("{line}");
                }
            };
            match added {
                Added::Written { identity, rejected } => {
                    for r in &rejected {
                        eprintln!("warning: {}: refused ({})", r.name, r.reason);
                    }
                    say(format!("added {identity}"));
                }
                Added::Unchanged { identity } => say(format!("unchanged {identity}")),
                Added::Replaced { identity } => say(format!(
                    "replaced {identity}: the original of the copy rebuilt from its history"
                )),
                Added::Refused { .. } => {}
                Added::Nothing => say(format!("nothing to add: {} holds no file", dir.display())),
            }
            met(&meeter, kit)?;
        }
        Command::Score {
            into,
            lineage,
            from,
            identities,
            comparator,
            window,
        } => {
            let comparator = choose_comparator(kit, comparator.as_deref())?;
            let window = parse_window(window.as_deref())?;
            let order = match from {
                Some(file) => read_order(&file)?.0,
                None => identities,
            };
            let what = if order.is_empty() {
                history::Scoring::History { into, lineage }
            } else {
                history::Scoring::Order(order)
            };
            let item_paths = item_paths(&repo, kit);
            let plugins = Plugins {
                renderer: kit.renderer.as_ref(),
                canonicalizer: kit.canonicalizer.as_ref(),
                item_paths: &item_paths,
                comparator,
                legacy: kit.legacy.as_deref(),
                dominance: kit.dominance.as_deref(),
            };
            let settings = seriation::Settings {
                window,
                ..seriation::Settings::default()
            };
            let scored = history::score(&repo, &what, &settings, &plugins)?;
            for s in &scored {
                for w in &s.warnings {
                    eprintln!("warning: {w}");
                }
                let c = &s.scores;
                let prefix = s.branch.as_ref().map_or(String::new(), |b| format!("{b} "));
                println!(
                    "{prefix}snapshots={} edge_score={} interleaving_score={} tau={} \
                     comparisons={} signals={}",
                    c.snapshots,
                    c.edge_score,
                    c.interleaving_score,
                    c.tau,
                    c.comparisons,
                    c.signals
                );
                if c.unreadable > 0 {
                    eprintln!(
                        "{prefix}{} version(s) the {} comparator couldn't read: incomparable",
                        c.unreadable,
                        comparator.name()
                    );
                }
            }
        }
        Command::Settle {
            into,
            cutoff,
            no_cutoff,
            settling_days,
            dry_run,
            verify_canon,
            stats,
            phases,
            highs_limit,
            highs_cap,
            separate_producers,
            highs_sources,
            highs_arrows_out,
            highs_verdicts_out,
            highs_verdicts_pairs,
            start,
            order_out,
            comparator,
            window,
            branches,
        } => {
            let comparator = choose_comparator(kit, comparator.as_deref())?;
            let window = parse_window(window.as_deref())?;
            let defaults = seriation::Settings::default();
            let exact_limit = match highs_limit {
                Some(s) if s.is_finite() && s > 0.0 => std::time::Duration::from_secs_f64(s),
                Some(s) => {
                    return Err(Error::Refused(format!(
                        "--highs-limit {s}: a positive number of seconds"
                    )))
                }
                None => defaults.exact_limit,
            };
            let producer = separate_producers.as_deref().map(history::Producer::parse);
            let sources = match highs_sources.as_deref() {
                None => defaults.sources,
                Some(list) => parse_sources(list)?,
            };
            if (sources.deps || sources.pins) && kit.dominance.is_none() {
                return Err(Error::Refused(
                    "--highs-sources deps or pins: this front end reads no build info or pins; \
                     git seriate-fdp does (spec 0517 S13)"
                        .into(),
                ));
            }
            let cutoff = match (cutoff, no_cutoff) {
                (_, true) => Cutoff::Off,
                (Some(date), _) => Cutoff::At(parse_date(&date)?),
                (None, false) => Cutoff::Auto,
            };
            let start = match start {
                Some(file) => {
                    let (identities, sha256) = read_order(&file)?;
                    let mut seen = HashSet::new();
                    if let Some(twice) = identities.iter().find(|id| !seen.insert(id.as_str())) {
                        return Err(Error::Refused(format!(
                            "{}: {twice} is named twice",
                            file.display()
                        )));
                    }
                    Some(history::Start { identities, sha256 })
                }
                None => None,
            };
            let verdict_pairs = match &highs_verdicts_pairs {
                Some(file) => Some(read_arrow_pairs(file)?),
                None => None,
            };
            let item_paths = item_paths(&repo, kit);
            let options = Options {
                into,
                cutoff,
                settling_days,
                dry_run,
                branches,
                sort: seriation::Settings {
                    phases: parse_phases(&phases)?,
                    // The graph built for the reports --stats prints
                    // (spec 0510 S6).
                    score_edges: stats,
                    window,
                    exact_limit,
                    exact_cap: highs_cap.unwrap_or(defaults.exact_cap),
                    separate_producers: producer.is_some(),
                    sources,
                    exact_arrows: highs_arrows_out.is_some(),
                    exact_verdicts: highs_verdicts_out
                        .as_ref()
                        .map(|_| seriation::VerdictScope::BothWays),
                    ..seriation::Settings::default()
                },
                producer,
                verdict_pairs,
                plugins: Plugins {
                    renderer: kit.renderer.as_ref(),
                    canonicalizer: kit.canonicalizer.as_ref(),
                    item_paths: &item_paths,
                    comparator,
                    legacy: kit.legacy.as_deref(),
                    dominance: kit.dominance.as_deref(),
                },
                verify_canon,
                verbose: kit.verbose,
                start,
            };
            let settled = history::settle(&repo, &options)?;
            for n in &settled.notes {
                eprintln!("{n}");
            }
            if let Some(start) = &options.start {
                let sorted: HashSet<&str> = settled
                    .lineages
                    .iter()
                    .flat_map(|r| r.sorted.iter().map(|(id, _)| id.as_str()))
                    .collect();
                let ignored = start
                    .identities
                    .iter()
                    .filter(|id| !sorted.contains(id.as_str()))
                    .count();
                if ignored > 0 {
                    eprintln!(
                        "{ignored} identit(ies) of the starting order not being sorted: ignored"
                    );
                }
            }
            if let Some(file) = &order_out {
                write_order(file, &settled)?;
            }
            if let Some(file) = &highs_arrows_out {
                write_arrows(file, &settled)?;
            }
            if let Some(pairs) = &options.verdict_pairs {
                let ignored = pairs_not_sorted_together(pairs, &settled);
                if ignored > 0 {
                    eprintln!(
                        "{ignored} pair(s) of the arrows file not sorted together in one \
                         lineage: ignored"
                    );
                }
            }
            if let Some(file) = &highs_verdicts_out {
                write_verdicts(file, &settled)?;
            }
            let verb = if dry_run { "would move" } else { "moved" };
            for (identity, from, to) in &settled.moved {
                println!("{verb} {identity}: {from} -> {to}");
            }
            for branch in &settled.emptied {
                let verb = if dry_run { "would empty" } else { "emptied" };
                println!("{verb} {branch}: every snapshot of it moved");
            }
            let mut false_markers = Vec::new();
            for report in &settled.lineages {
                for w in &report.warnings {
                    eprintln!("warning: {w}");
                }
                for n in &report.notes {
                    eprintln!("{n}");
                }
                for r in &report.replayed {
                    println!("replay {r}");
                }
                if stats {
                    eprint!("{}", sort_stats(report));
                }
                let verb = if dry_run { "would settle" } else { "settled" };
                println!(
                    "{verb} {}: kept {}, wrote {} snapshot(s), replayed {} commit(s)",
                    report.branch,
                    report.kept,
                    report.written.len(),
                    report.replayed.len(),
                );
                false_markers.extend(report.false_markers.iter().cloned());
            }
            print_saved(settled.saved.as_ref(), dry_run);
            if settled.record.is_some() {
                println!(
                    "recorded in {}",
                    crate::layout::record_ref(&settled.history)?.as_bstr()
                );
            }
            if !false_markers.is_empty() {
                for f in &false_markers {
                    eprintln!("not canonical: {f}");
                }
                return Err(Error::Refused(format!(
                    "{} item(s) of the history are not what their commit's canon_rules and \
                     renderer claim",
                    false_markers.len()
                )));
            }
        }
        Command::Forget {
            into,
            reason,
            dry_run,
            identities,
        } => {
            let into_name = into.clone();
            let item_paths = item_paths(&repo, kit);
            let forgotten = history::forget(
                &repo,
                &history::ForgetOptions {
                    into,
                    patterns: identities,
                    reason,
                    dry_run,
                    sort: seriation::Settings::default(),
                    plugins: Plugins {
                        renderer: kit.renderer.as_ref(),
                        canonicalizer: kit.canonicalizer.as_ref(),
                        item_paths: &item_paths,
                        comparator: kit.comparator.as_ref(),
                        legacy: kit.legacy.as_deref(),
                        dominance: kit.dominance.as_deref(),
                    },
                },
            )?;
            for report in &forgotten.settles {
                for w in &report.warnings {
                    eprintln!("warning: {w}");
                }
                for n in &report.notes {
                    eprintln!("{n}");
                }
            }
            let verb = if dry_run { "would forget" } else { "forgot" };
            for identity in &forgotten.forgotten {
                println!("{verb} {identity}");
            }
            for b in &forgotten.deleted {
                let verb = if dry_run { "would delete" } else { "deleted" };
                println!("{verb} its snapshot {b}");
            }
            for branch in &forgotten.emptied {
                let verb = if dry_run { "would empty" } else { "emptied" };
                println!("{verb} {branch}: every snapshot of it forgotten");
            }
            for report in &forgotten.settles {
                println!(
                    "{} {}: kept {}, rewrote {} snapshot(s), replayed {} commit(s)",
                    if dry_run { "would rewrite" } else { "rewrote" },
                    report.branch,
                    report.kept,
                    report.written.len(),
                    report.replayed.len(),
                );
            }
            print_saved(forgotten.saved.as_ref(), dry_run);
            let kept = if dry_run {
                "would be kept by"
            } else {
                "kept by"
            };
            println!("{kept} {}", forgotten.record);
            let history = history::resolve_history(&repo, into_name.as_deref())?;
            println!(
                "next: extract their replacements, if any, then settle, before sharing {history}"
            );
        }
        Command::Compact {
            into,
            cutoff,
            level,
            dry_run,
        } => {
            let options = crate::compact::Options {
                into,
                cutoff: parse_date(&cutoff)?,
                level,
                dry_run,
                verbose: kit.verbose,
            };
            let plugins = crate::compact::Plugins {
                legacy: kit.legacy.as_deref(),
                renderer: kit.renderer.as_ref(),
                canonicalizer: kit.canonicalizer.as_ref(),
            };
            let compacted = crate::compact::compact(&repo, &options, &plugins)?;
            for report in &compacted.lineages {
                for a in &report.actions {
                    println!("{a}");
                }
                for w in &report.warnings {
                    eprintln!("warning: {w}");
                }
                let verb = if dry_run {
                    "would compact"
                } else {
                    "compacted"
                };
                println!(
                    "{verb} {}: dropped {}, reduced {}, converted {}, marked {}",
                    report.branch, report.dropped, report.reduced, report.converted, report.marked,
                );
            }
            print_saved(compacted.saved.as_ref(), dry_run);
        }
        Command::List { record_only } => {
            for listed in store::list_with(&repo, kit.legacy.as_deref())? {
                if listed.block.contents.is_none() == record_only {
                    println!("{}", listed.identity);
                }
            }
        }
        Command::Drop { glob, record_only } => {
            eprintln!("warning: drop is now prune, which says what it does: use prune");
            prune(&repo, glob.as_deref(), record_only, kit)?;
        }
        Command::Prune { glob, record_only } => prune(&repo, glob.as_deref(), record_only, kit)?,
        Command::Import { repos } => {
            for from in repos {
                let meeter = meeter(&repo, kit)?;
                let report = store::import(&repo, &from, kit.legacy.as_deref(), Some(&meeter))?;
                println!(
                    "{}: copied {}, already here {}{}",
                    from.display(),
                    report.copied.len(),
                    report.present.len(),
                    if report.replaced.is_empty() {
                        String::new()
                    } else {
                        format!(
                            ", {} original(s) replacing copies rebuilt from the history",
                            report.replaced.len()
                        )
                    }
                );
                met(&meeter, kit)?;
            }
        }
        Command::Lineage { action } => lineage(&repo, action, kit)?,
        Command::Roots {
            into,
            lineages,
            out,
        } => {
            let item_paths = item_paths(&repo, kit);
            let name = history::resolve_history(&repo, into.as_deref())?;
            let history = history::read_history(&repo, &name)?;
            let order = crate::combine::order(&repo, &history, &lineages, &item_paths)?;
            for line in order.left_out_lines() {
                eprintln!("{line}");
            }
            for dir in crate::combine::roots(&repo, &history, &order, &item_paths, &out)? {
                println!("-I {}", dir.display());
            }
        }
        Command::Accept {
            reason,
            from,
            dry_run,
            identities,
        } => accept(&repo, kit, &reason, from.as_deref(), dry_run, &identities)?,
        Command::Migrate {
            into,
            dry_run,
            history,
        } => {
            let moved = crate::layout::migrate_snapshots(&repo, dry_run, kit.legacy.as_deref())?;
            let verb = if dry_run { "would move" } else { "moved" };
            println!(
                "{verb} {} snapshot(s) to {}",
                moved.len(),
                crate::layout::SNAPSHOTS
            );
            if let Some(h) = history {
                let done = history::migrate_history(&repo, &h, into.as_deref(), dry_run)?;
                let verb = if dry_run { "would write" } else { "wrote" };
                println!("{verb} history {h} as {}", done.branch);
                match &done.kept {
                    Some(kept) => println!("its former branch kept as {kept}"),
                    None => println!("{h} left as it is"),
                }
            }
        }
    }
    Ok(())
}

/// `lineage set`, `unset`, `list` (spec 0499 S1).
fn lineage(repo: &gix::Repository, action: LineageAction, kit: &Kit) -> Result<(), Error> {
    use crate::layout::DEFAULT_LINEAGE;
    let (statements, command, dry_run) = match action {
        LineageAction::List { name } => {
            for (identity, lineage) in crate::lineage::read(repo)?.lineages {
                if name.as_deref().is_none_or(|n| n == lineage) {
                    println!("{identity} {lineage}");
                }
            }
            return Ok(());
        }
        LineageAction::Set {
            from: Some(file),
            dry_run,
            ..
        } => {
            let text = if file.as_os_str() == "-" {
                std::io::read_to_string(std::io::stdin())?
            } else {
                std::fs::read_to_string(&file).map_err(|e| {
                    Error::Io(std::io::Error::new(
                        e.kind(),
                        format!("{}: {e}", file.display()),
                    ))
                })?
            };
            let statements = crate::lineage::parse_statements(&text)
                .map_err(|e| Error::Refused(format!("{}: {e}", file.display())))?;
            if let Some((_, l)) = statements.iter().find(|(_, l)| l == DEFAULT_LINEAGE) {
                crate::layout::check_lineage_name(l)?;
            }
            // The record is shared: no local path in its message, only
            // whether the statements came from a file or standard input.
            let from = if file.as_os_str() == "-" { "-" } else { "FILE" };
            (statements, format!("set --from {from}"), dry_run)
        }
        LineageAction::Set {
            from: None,
            dry_run,
            name,
            identities,
        } => {
            let Some(name) = name.filter(|_| !identities.is_empty()) else {
                return Err(Error::Refused(
                    "lineage set: give NAME and IDENTITY..., or --from FILE".into(),
                ));
            };
            crate::layout::check_lineage_name(&name)?;
            let statements = identities.into_iter().map(|i| (i, name.clone())).collect();
            (statements, format!("set {name}"), dry_run)
        }
        LineageAction::Unset {
            dry_run,
            identities,
        } => {
            let statements = identities
                .into_iter()
                .map(|i| (i, DEFAULT_LINEAGE.to_string()))
                .collect();
            (statements, "unset".to_string(), dry_run)
        }
    };
    let stated =
        crate::lineage::state(repo, &statements, &command, dry_run, kit.legacy.as_deref())?;
    for (identity, from, to) in &stated.changed {
        let verb = if dry_run { "would move" } else { "moved" };
        println!("{verb} {identity}: {from} -> {to}");
    }
    for identity in &stated.unchanged {
        println!("unchanged {identity}");
    }
    match stated.record {
        Some(record) => println!(
            "recorded in {} ({}); settle to move them",
            crate::layout::LINEAGES,
            record.to_hex_with_len(8)
        ),
        None if !stated.changed.is_empty() => {}
        None => println!("nothing to record"),
    }
    Ok(())
}

/// A repository whose snapshots are still branches, as before spec 0499,
/// refused, naming `migrate`: for a front end's own commands that read or
/// write the store.
pub fn refuse_former_layout(repo: &gix::Repository, kit: &Kit) -> Result<(), Error> {
    store::refuse_former_layout(repo, kit.legacy.as_deref())
}

/// `prune`, and `drop` under its former name: the snapshots deleted,
/// listed.
fn prune(
    repo: &gix::Repository,
    glob: Option<&str>,
    record_only: bool,
    kit: &Kit,
) -> Result<(), Error> {
    let legacy = kit.legacy.as_deref();
    // Raw forms are lost by design (spec 0500 S5): said, not refused.
    let lost = crate::meet::raw_forms_lost(
        repo,
        &store::to_prune(repo, glob, record_only, legacy)?,
        legacy,
    )?;
    let deleted = store::prune(repo, glob, record_only, legacy)?;
    for identity in &deleted {
        println!("deleted {identity}");
    }
    if lost > 0 {
        println!(
            "{lost} of the {} snapshot(s) deleted had a raw form their history doesn't hold: \
             it rebuilds them as it holds them",
            deleted.len()
        );
    }
    Ok(())
}

/// The command's meetings with the histories (spec 0500), with the kit's
/// plugins.
pub fn meeter<'k>(repo: &gix::Repository, kit: &'k Kit) -> Result<crate::meet::Meeter<'k>, Error> {
    crate::meet::Meeter::new(
        repo,
        kit.renderer.as_ref(),
        kit.canonicalizer.as_ref(),
        kit.legacy.as_deref(),
    )
}

/// After a command's meetings: the labels that differed, on standard
/// error, then the refusal of every snapshot refused, if any (spec 0500
/// S1a, S2).
/// The item pattern: the repository's `seriate.itemPattern`, else the
/// kit's.
pub fn item_paths(repo: &gix::Repository, kit: &Kit) -> Pattern {
    Pattern(
        repo.config_snapshot()
            .string("seriate.itemPattern")
            .map(|p| p.to_string())
            .or_else(|| kit.item_pattern.clone()),
    )
}

pub fn met(meeter: &crate::meet::Meeter, kit: &Kit) -> Result<(), Error> {
    for line in meeter.labels_report(kit.verbose) {
        eprintln!("{line}");
    }
    for line in meeter
        .pins_report(kit.verbose)
        .into_iter()
        .chain(meeter.builds_report(kit.verbose))
    {
        eprintln!("{line}");
    }
    match meeter.refusal() {
        Some(refusal) => Err(refusal),
        None => Ok(()),
    }
}

/// `accept` (spec 0500 S3).
fn accept(
    repo: &gix::Repository,
    kit: &Kit,
    reason: &str,
    from: Option<&Path>,
    dry_run: bool,
    identities: &[String],
) -> Result<(), Error> {
    let legacy = kit.legacy.as_deref();
    let meeter = meeter(repo, kit)?;
    let chosen: Vec<(String, gix::ObjectId)> = match from {
        Some(file) => {
            let text = if file.as_os_str() == "-" {
                std::io::read_to_string(std::io::stdin())?
            } else {
                std::fs::read_to_string(file)?
            };
            let mut chosen = Vec::new();
            for (n, line) in text.lines().enumerate() {
                let line = line.trim();
                if line.is_empty() {
                    continue;
                }
                let parsed = line.split_once(' ').and_then(|(i, c)| {
                    gix::ObjectId::from_hex(c.trim().as_bytes())
                        .ok()
                        .map(|c| (i.to_string(), c))
                });
                match parsed {
                    Some(entry) => chosen.push(entry),
                    None => {
                        return Err(Error::Refused(format!(
                            "{}: line {}: expected `<identity> <commit>`: {line:?}",
                            file.display(),
                            n + 1
                        )))
                    }
                }
            }
            chosen
        }
        None => {
            if identities.is_empty() {
                return Err(Error::Refused(
                    "accept: give IDENTITY..., or --from FILE".into(),
                ));
            }
            let undecided = crate::meet::undecided_in_store(repo, &meeter, legacy)?;
            for p in identities {
                if !undecided
                    .iter()
                    .any(|m| &m.identity == p || crate::plugins::glob_matches(p, &m.identity))
                {
                    return Err(Error::Refused(format!(
                        "no undecided snapshot matches {p:?}: nothing accepted"
                    )));
                }
            }
            undecided
                .into_iter()
                .filter(|m| {
                    identities
                        .iter()
                        .any(|p| p == &m.identity || crate::plugins::glob_matches(p, &m.identity))
                })
                .map(|m| (m.identity, m.commit))
                .collect()
        }
    };
    let lines = crate::meet::accept(repo, &meeter, &chosen, reason, dry_run, legacy)?;
    let verb = if dry_run { "would accept" } else { "accepted" };
    for line in &lines {
        let mut fields = line.split('\t');
        let identity = fields.next().unwrap_or("");
        let commit = fields.next().unwrap_or("");
        println!("{verb} {identity} ({})", &commit[..commit.len().min(8)]);
    }
    if !dry_run && !lines.is_empty() {
        println!(
            "recorded in {}; settle to re-canonicalize from them",
            crate::meet::ACCEPTED
        );
    }
    Ok(())
}

/// Every file under `dir`, path relative to it, and the newest
/// modification time, in seconds.
pub fn read_dir(dir: &Path) -> Result<(Vec<Item>, i64), Error> {
    let mut items = Vec::new();
    let mut newest = 0i64;
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for entry in std::fs::read_dir(&d)? {
            let entry = entry?;
            let kind = entry.file_type()?;
            let path = entry.path();
            if kind.is_dir() {
                stack.push(path);
            } else if kind.is_file() {
                let modified = entry.metadata()?.modified()?;
                let seconds = modified
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_or(0, |d| d.as_secs() as i64);
                newest = newest.max(seconds);
                let relative = path
                    .strip_prefix(dir)
                    .expect("walked from dir")
                    .to_string_lossy()
                    .replace(std::path::MAIN_SEPARATOR, "/");
                items.push(Item {
                    path: relative,
                    bytes: std::fs::read(&path)?,
                    record: Vec::new(),
                    origin: None,
                    registrant: None,
                });
            }
        }
    }
    items.sort_by(|a, b| a.path.cmp(&b.path));
    Ok((items, newest))
}

/// `YYYY-MM-DD` (midnight UTC), or seconds since the epoch.
pub fn parse_date(text: &str) -> Result<i64, Error> {
    if let Ok(seconds) = text.parse::<i64>() {
        return Ok(seconds);
    }
    let bad = || Error::Refused(format!("{text:?}: expected YYYY-MM-DD or seconds"));
    let parts: Vec<&str> = text.split('-').collect();
    let [y, m, d] = parts[..] else {
        return Err(bad());
    };
    let (y, m, d): (i64, i64, i64) = (
        y.parse().map_err(|_| bad())?,
        m.parse().map_err(|_| bad())?,
        d.parse().map_err(|_| bad())?,
    );
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return Err(bad());
    }
    // Days from the civil date (Howard Hinnant's algorithm).
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Ok((era * 146_097 + doe - 719_468) * 86_400)
}
