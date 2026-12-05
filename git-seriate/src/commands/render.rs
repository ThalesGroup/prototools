// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The command line's text, rendered from the outcomes (spec 0536 S4):
//! our command line prints these; a front end may, or word its own.
//!
//! `out` is what the command line prints on standard output, `err` on
//! standard error. To get both in one stream, wrap one buffer, e.g.:
//!
//! ```
//! use std::{cell::RefCell, io::Write, rc::Rc};
//! #[derive(Clone)]
//! struct Shared(Rc<RefCell<Vec<u8>>>);
//! impl Write for Shared {
//!     fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
//!         self.0.borrow_mut().write(b)
//!     }
//!     fn flush(&mut self) -> std::io::Result<()> {
//!         Ok(())
//!     }
//! }
//! let one = Shared(Rc::default());
//! let (mut out, mut err) = (one.clone(), one.clone());
//! writeln!(out, "on out").unwrap();
//! writeln!(err, "on err").unwrap();
//! assert_eq!(*one.0.borrow(), b"on out\non err\n");
//! ```

use std::io::Write;

use super::{
    AddOutcome, CompactOutcome, ForgetOutcome, ImportOutcome, LineageRow, MeetingReport,
    PruneOutcome, RootsOutcome, ScoreOutcome, SetOutcome, SettleOutcome, StoreRow,
};
use crate::backups::Saved;
use crate::history::{Report, Settled};
use crate::layout::LINEAGES;
use crate::Error;

/// `settle`'s lines, in the order the command line always printed them on
/// each stream; the items not canonical last, on `err`, before the
/// refusal [`Error::NotCanonical`] carries.
pub fn settle(o: &SettleOutcome, out: &mut dyn Write, err: &mut dyn Write) -> Result<(), Error> {
    let settled = &o.settled;
    for n in &settled.notes {
        writeln!(err, "{n}")?;
    }
    if o.start_ignored > 0 {
        writeln!(
            err,
            "{} identit(ies) of the starting order not being sorted: ignored",
            o.start_ignored
        )?;
    }
    if o.pairs_ignored > 0 {
        writeln!(
            err,
            "{} pair(s) of the arrows file not sorted together in one lineage: ignored",
            o.pairs_ignored
        )?;
    }
    let verb = if o.dry_run { "would move" } else { "moved" };
    for (identity, from, to) in &settled.moved {
        writeln!(out, "{verb} {identity}: {from} -> {to}")?;
    }
    for branch in &settled.emptied {
        let verb = if o.dry_run { "would empty" } else { "emptied" };
        writeln!(out, "{verb} {branch}: every snapshot of it moved")?;
    }
    for report in &settled.lineages {
        for w in &report.warnings {
            writeln!(err, "warning: {w}")?;
        }
        for n in &report.notes {
            writeln!(err, "{n}")?;
        }
        for r in &report.replayed {
            writeln!(out, "replay {r}")?;
        }
        if o.stats {
            write!(err, "{}", stats(report))?;
        }
        let verb = if o.dry_run { "would settle" } else { "settled" };
        writeln!(
            out,
            "{verb} {}: kept {}, wrote {} snapshot(s), replayed {} commit(s)",
            report.branch,
            report.kept,
            report.written.len(),
            report.replayed.len(),
        )?;
    }
    saved(out, settled.saved.as_ref(), o.dry_run)?;
    if let Some(r) = &o.recorded_in {
        writeln!(out, "recorded in {r}")?;
    }
    for f in o.not_canonical() {
        writeln!(err, "not canonical: {f}")?;
    }
    Ok(())
}

/// The backup set an operation took (spec 0505 S6), once, after the
/// per-lineage lines; with `dry_run`, the lineages it would hold too.
pub fn saved(out: &mut dyn Write, saved: Option<&Saved>, dry_run: bool) -> Result<(), Error> {
    let Some(saved) = saved else { return Ok(()) };
    if dry_run {
        writeln!(
            out,
            "would save previous tips as {}/*: {}",
            saved.set,
            saved.lineages.join(", ")
        )?;
    } else {
        writeln!(out, "previous tips saved as {}/*", saved.set)?;
    }
    Ok(())
}

/// `lineage set` and `unset`'s lines.
pub fn lineage_set(o: &SetOutcome, out: &mut dyn Write) -> Result<(), Error> {
    let stated = &o.stated;
    for (identity, from, to) in &stated.changed {
        let verb = if o.dry_run { "would move" } else { "moved" };
        writeln!(out, "{verb} {identity}: {from} -> {to}")?;
    }
    for identity in &stated.unchanged {
        writeln!(out, "unchanged {identity}")?;
    }
    match stated.record {
        Some(record) => writeln!(
            out,
            "recorded in {LINEAGES} ({}); settle to move them",
            record.to_hex_with_len(8)
        )?,
        None if !stated.changed.is_empty() => {}
        None => writeln!(out, "nothing to record")?,
    }
    Ok(())
}

/// `lineage list`'s lines, `<identity> <lineage>`.
pub fn lineage_list(rows: &[LineageRow], out: &mut dyn Write) -> Result<(), Error> {
    for r in rows {
        writeln!(out, "{} {}", r.identity, r.lineage)?;
    }
    Ok(())
}

/// `roots`' lines: each lineage left out on `err` (spec 0504 S3), each
/// root as a `-I` option on `out`.
pub fn roots(o: &RootsOutcome, out: &mut dyn Write, err: &mut dyn Write) -> Result<(), Error> {
    for line in o.order.left_out_lines() {
        writeln!(err, "{line}")?;
    }
    for dir in &o.dirs {
        writeln!(out, "-I {}", dir.display())?;
    }
    Ok(())
}

/// `score`'s lines: per order or lineage, its scores on `out`; its
/// warnings and the versions the comparator couldn't read on `err`.
pub fn score(o: &ScoreOutcome, out: &mut dyn Write, err: &mut dyn Write) -> Result<(), Error> {
    for s in &o.scored {
        for w in &s.warnings {
            writeln!(err, "warning: {w}")?;
        }
        let c = &s.scores;
        let prefix = s.branch.as_ref().map_or(String::new(), |b| format!("{b} "));
        writeln!(
            out,
            "{prefix}snapshots={} edge_score={} interleaving_score={} tau={} comparisons={} \
             signals={}",
            c.snapshots, c.edge_score, c.interleaving_score, c.tau, c.comparisons, c.signals
        )?;
        if c.unreadable > 0 {
            writeln!(
                err,
                "{prefix}{} version(s) the {} comparator couldn't read: incomparable",
                c.unreadable, o.comparator
            )?;
        }
    }
    Ok(())
}

/// `list`'s lines, one identity each.
pub fn list(rows: &[StoreRow], out: &mut dyn Write) -> Result<(), Error> {
    for r in rows {
        writeln!(out, "{}", r.identity)?;
    }
    Ok(())
}

/// `forget`'s lines.
pub fn forget(o: &ForgetOutcome, out: &mut dyn Write, err: &mut dyn Write) -> Result<(), Error> {
    let f = &o.forgotten;
    for report in &f.settles {
        for w in &report.warnings {
            writeln!(err, "warning: {w}")?;
        }
        for n in &report.notes {
            writeln!(err, "{n}")?;
        }
    }
    let verb = if o.dry_run { "would forget" } else { "forgot" };
    for identity in &f.forgotten {
        writeln!(out, "{verb} {identity}")?;
    }
    for b in &f.deleted {
        let verb = if o.dry_run { "would delete" } else { "deleted" };
        writeln!(out, "{verb} its snapshot {b}")?;
    }
    for branch in &f.emptied {
        let verb = if o.dry_run { "would empty" } else { "emptied" };
        writeln!(out, "{verb} {branch}: every snapshot of it forgotten")?;
    }
    for report in &f.settles {
        writeln!(
            out,
            "{} {}: kept {}, rewrote {} snapshot(s), replayed {} commit(s)",
            if o.dry_run {
                "would rewrite"
            } else {
                "rewrote"
            },
            report.branch,
            report.kept,
            report.written.len(),
            report.replayed.len(),
        )?;
    }
    saved(out, f.saved.as_ref(), o.dry_run)?;
    let kept = if o.dry_run {
        "would be kept by"
    } else {
        "kept by"
    };
    writeln!(out, "{kept} {}", f.record)?;
    writeln!(
        out,
        "next: extract their replacements, if any, then settle, before sharing {}",
        o.history
    )?;
    Ok(())
}

/// `prune`'s lines (spec 0538 S2, S3): each snapshot, marked when no
/// history holds it; the raw forms lost; how many are lost for good.
pub fn prune(o: &PruneOutcome, out: &mut dyn Write) -> Result<(), Error> {
    let verb = if o.dry_run { "would delete" } else { "deleted" };
    for r in &o.deleted {
        let mark = if r.held { "" } else { ", held by no history" };
        writeln!(out, "{verb} {}{mark}", r.identity)?;
    }
    let n = o.deleted.len();
    if o.raw_forms_lost > 0 {
        if o.dry_run {
            writeln!(
                out,
                "{} of the {n} snapshot(s) to delete have a raw form their history doesn't hold: \
                 it would rebuild them as it holds them",
                o.raw_forms_lost
            )?;
        } else {
            writeln!(
                out,
                "{} of the {n} snapshot(s) deleted had a raw form their history doesn't hold: it \
                 rebuilds them as it holds them",
                o.raw_forms_lost
            )?;
        }
    }
    let none = o.held_by_none();
    if none > 0 {
        if o.dry_run {
            writeln!(
                out,
                "{none} of the {n} snapshot(s) are held by no history and cannot be rebuilt"
            )?;
        } else {
            writeln!(
                out,
                "{none} of the {n} snapshot(s) deleted were held by no history: they cannot be \
                 rebuilt"
            )?;
        }
    }
    Ok(())
}

/// `compact`'s lines.
pub fn compact(o: &CompactOutcome, out: &mut dyn Write, err: &mut dyn Write) -> Result<(), Error> {
    for report in &o.compacted.lineages {
        for a in &report.actions {
            writeln!(out, "{a}")?;
        }
        for w in &report.warnings {
            writeln!(err, "warning: {w}")?;
        }
        let verb = if o.dry_run {
            "would compact"
        } else {
            "compacted"
        };
        writeln!(
            out,
            "{verb} {}: dropped {}, reduced {}, converted {}, marked {}",
            report.branch, report.dropped, report.reduced, report.converted, report.marked,
        )?;
    }
    saved(out, o.compacted.saved.as_ref(), o.dry_run)
}

/// `add`'s line, and the rejected items' warnings on `err`; `dir`, the
/// directory added from, names an empty one. With `--tar-out -` our
/// command line passes standard error as `out`.
pub fn added(
    added: &crate::store::Added,
    dir: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), Error> {
    use crate::store::Added;
    match added {
        Added::Written { identity, rejected } => {
            for r in rejected {
                writeln!(err, "warning: {}: refused ({})", r.name, r.reason)?;
            }
            writeln!(out, "added {identity}")?;
        }
        Added::Unchanged { identity } => writeln!(out, "unchanged {identity}")?,
        Added::Replaced { identity } => writeln!(
            out,
            "replaced {identity}: the original of the copy rebuilt from its history"
        )?,
        Added::Refused { .. } => {}
        Added::Nothing => writeln!(out, "nothing to add: {dir} holds no file")?,
    }
    Ok(())
}

/// `add`'s lines: [`added`], then the meeting's.
pub fn add(
    o: &AddOutcome,
    dir: &str,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> Result<(), Error> {
    added(&o.added, dir, out, err)?;
    meeting(&o.meeting, err)
}

/// `import`'s lines: per repository, what it copied, then its meeting's;
/// after a refusal, the refusing repository's meeting.
pub fn import(o: &ImportOutcome, out: &mut dyn Write, err: &mut dyn Write) -> Result<(), Error> {
    for i in &o.imported {
        let r = &i.imported;
        writeln!(
            out,
            "{}: copied {}, already here {}{}",
            i.from.display(),
            r.copied.len(),
            r.present.len(),
            if r.replaced.is_empty() {
                String::new()
            } else {
                format!(
                    ", {} original(s) replacing copies rebuilt from the history",
                    r.replaced.len()
                )
            }
        )?;
        meeting(&i.meeting, err)?;
    }
    meeting(&o.meeting, err)
}

/// A meeting's lines (spec 0500 S1a): the labels that differed, the pins
/// and build info not recorded. The refusal itself is the error's message.
pub fn meeting(m: &MeetingReport, err: &mut dyn Write) -> Result<(), Error> {
    for line in &m.lines {
        writeln!(err, "{line}")?;
    }
    Ok(())
}

/// `settle --order-out` (spec 0510 S6): each lineage's order, under a line
/// `# lineage NAME`, in `--start`'s format.
pub fn order(settled: &Settled) -> String {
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
    text
}

/// `settle --highs-arrows-out` (spec 0517 S14): the highs phase's arrows,
/// from its last run in each lineage, as its documentation says.
pub fn arrows(settled: &Settled) -> String {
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
    text
}

/// `settle --highs-verdicts-out` (spec 0518 S2, S3): the highs phase's
/// verdicts per file, from its last run in each lineage; pairs in identity
/// order, files in path order.
pub fn verdicts(settled: &Settled) -> String {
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
    text
}

/// `settle --stats`: a line per phase of the sort, and one per move of the
/// greedy phases, its snapshot named with its group and its neighbors.
pub fn stats(report: &Report) -> String {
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
    // Last, so that no earlier line moves (spec 0539 S5): the work each
    // comparing phase did, beside the pairs it counted.
    for p in &report.phases {
        let phase = match p.phase {
            Phase::Containment => "3 containment",
            Phase::Exact => "highs",
            _ => continue,
        };
        if !p.skipped && p.comparisons > 0 {
            let _ = writeln!(
                out,
                "pairs of versions compared, phase {phase}: {}, for {} pair(s) of files of \
                 different versions",
                p.version_pairs, p.comparisons
            );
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
