// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The store tools (spec 0555 S5-S8): a seriation store's read-only
//! commands, and the dry runs of those that write, through git-seriate's
//! library with git-seriate-fdp's kit (D1). Nothing here writes (S13): a
//! dry run is every call, never an argument.
//!
//! Each result gives the outcome's main fields as data, and `lines`, the
//! command line's report, for the rest (S7).

use std::path::{Path, PathBuf};

use git_seriate::cli::Kit;
use git_seriate::commands::{self, render};
use git_seriate::history::Cutoff;
use git_seriate::Error;
use serde_json::{json, Value};

use crate::args::*;
use crate::long::LongEngine;

/// A store opened: its repository and the front end's plugins.
struct Store {
    repo: gix::Repository,
    kit: Kit,
}

/// A git-seriate error as a tool's.
fn failed(e: Error) -> String {
    e.to_string()
}

/// The lines a renderer writes, its standard output's then its standard
/// error's, as the command line would print them.
fn lines(
    render: impl FnOnce(&mut dyn std::io::Write, &mut dyn std::io::Write) -> Result<(), Error>,
) -> Result<Vec<String>, String> {
    let mut out = Vec::new();
    let mut err = Vec::new();
    render(&mut out, &mut err).map_err(failed)?;
    Ok(String::from_utf8_lossy(&out)
        .lines()
        .chain(String::from_utf8_lossy(&err).lines())
        .map(str::to_string)
        .collect())
}

fn window(w: &Option<String>) -> Result<Option<std::time::Duration>, String> {
    w.as_deref()
        .map(|w| git_seriate::cli::parse_window(Some(w)).map_err(failed))
        .transpose()
}

fn saved(s: Option<&git_seriate::backups::Saved>) -> Value {
    match s {
        Some(s) => json!({"set": s.set, "lineages": s.lineages}),
        None => Value::Null,
    }
}

impl LongEngine {
    /// The store at `given` (S8): under the roots, a repository, opened as
    /// it is (no search upward, which could leave the roots), in the layout
    /// of spec 0499 unless `former_ok`.
    fn store(&self, given: &str, former_ok: bool) -> Result<Store, String> {
        let path: PathBuf = self.fence.rooted(Path::new(given))?;
        let repo = gix::open(&path)
            .map_err(|e| format!("{} is not a store: {e}", self.fence.given(Path::new(given))))?;
        let kit = git_seriate_fdp::kit(&repo).map_err(failed)?;
        if !former_ok {
            git_seriate::cli::refuse_former_layout(&repo, &kit).map_err(failed)?;
        }
        Ok(Store { repo, kit })
    }

    // ── Read only (S5, S6) ──────────────────────────────────────────────

    pub fn store_list(&self, a: StoreList) -> Result<Value, String> {
        let s = self.store(&a.store, false)?;
        let mut options = commands::ListStoreOptions::default();
        options.record_only = a.record_only.unwrap_or(false);
        let rows = commands::list(&s.repo, &s.kit, &options).map_err(failed)?;
        Ok(json!({
            "record_only": options.record_only,
            "snapshots": rows.iter().map(|r| &r.identity).collect::<Vec<_>>(),
        }))
    }

    pub fn store_lineage_list(&self, a: StoreLineageList) -> Result<Value, String> {
        let s = self.store(&a.store, false)?;
        let mut options = commands::ListOptions::default();
        options.lineage = a.lineage;
        let rows = commands::lineage_list(&s.repo, &s.kit, &options).map_err(failed)?;
        Ok(json!({
            "statements": rows.iter().map(|r| json!({
                "identity": r.identity,
                "lineage": r.lineage,
            })).collect::<Vec<_>>(),
        }))
    }

    pub fn store_score(&self, a: StoreScore) -> Result<Value, String> {
        let s = self.store(&a.store, false)?;
        let mut options = commands::ScoreOptions::default();
        options.into = a.into;
        options.lineage = a.lineage;
        options.order = a.identities.unwrap_or_default();
        options.comparator = a.comparator;
        options.window = window(&a.window)?;
        let o = commands::score(&s.repo, &s.kit, &options).map_err(failed)?;
        Ok(json!({
            "comparator": o.comparator,
            "scored": o.scored.iter().map(|x| {
                let c = &x.scores;
                json!({
                    "branch": x.branch,
                    "snapshots": c.snapshots,
                    "edge_score": c.edge_score,
                    "interleaving_score": c.interleaving_score,
                    "tau": c.tau,
                    "comparisons": c.comparisons,
                    "version_pairs": c.version_pairs,
                    "signals": c.signals,
                    "unreadable": c.unreadable,
                    "warnings": x.warnings,
                })
            }).collect::<Vec<_>>(),
        }))
    }

    pub fn store_retention(&self, a: StoreRetention) -> Result<Value, String> {
        let s = self.store(&a.store, false)?;
        let report = git_seriate_fdp::retention::assess(&s.repo).map_err(failed)?;
        Ok(json!({
            "summary": git_seriate_fdp::retention::summary(&report, 0).trim_end(),
            "disagreements": report.disagreements,
            "loose_only": report.loose_only,
            "verdicts": report.verdicts.iter().map(|v| json!({
                "identity": v.identity,
                "state": v.state.word(),
                "lineage": v.lineage,
                "twins": v.twins,
                "traces": v.traces,
                "evidence": v.evidence.as_ref().map(|(path, option)| json!({
                    "path": path,
                    "option": option,
                })),
                "lacking": v.lacking,
            })).collect::<Vec<_>>(),
        }))
    }

    pub fn store_advise(&self, a: StoreAdvise) -> Result<Value, String> {
        use git_seriate_fdp::advise;
        let s = self.store(&a.store, false)?;
        let check_dir = a
            .check_dir
            .as_deref()
            .map(|d| self.fence.rooted(Path::new(d)))
            .transpose()?;
        let report = a
            .report
            .as_deref()
            .map(|r| self.fence.rooted(Path::new(r)))
            .transpose()?;
        let options = advise::Options {
            into: a.into,
            lineages: a.lineages.unwrap_or_default(),
            out: check_dir.clone(),
            json: check_dir.is_none(),
            check: check_dir.is_some(),
            report,
            strict: false,
        };
        let mut text = String::new();
        let status =
            advise::run(&s.repo, &s.kit, &advise::Generic, &options, &mut text).map_err(failed)?;
        if check_dir.is_some() {
            // `--check`'s lines, and 1 when stale.
            return Ok(json!({
                "stale": status != 0,
                "lines": text.lines().collect::<Vec<_>>(),
            }));
        }
        let advice: Value =
            serde_json::from_str(&text).map_err(|e| format!("advise's JSON: {e}"))?;
        // 1 is advise's answer, not a failure: a problem left undecided.
        Ok(json!({"undecided": status != 0, "advice": advice}))
    }

    pub fn store_roots(&self, a: StoreRoots) -> Result<Value, String> {
        let s = self.store(&a.store, false)?;
        let name =
            git_seriate::history::resolve_history(&s.repo, a.into.as_deref()).map_err(failed)?;
        let history = git_seriate::history::read_history(&s.repo, &name).map_err(failed)?;
        let items = git_seriate::cli::item_paths(&s.repo, &s.kit);
        let order =
            git_seriate::combine::order(&s.repo, &history, &a.lineages.unwrap_or_default(), &items)
                .map_err(failed)?;
        Ok(json!({
            "history": name,
            "lineages": order.named,
            "left_out": order.left_out.iter().map(|(lineage, files)| json!({
                "lineage": lineage,
                "files": files,
            })).collect::<Vec<_>>(),
        }))
    }

    // ── Dry runs (S7) ───────────────────────────────────────────────────

    pub fn store_settle(&self, a: StoreSettle) -> Result<Value, String> {
        let s = self.store(&a.store, false)?;
        let mut options = commands::SettleOptions::default();
        options.into = a.into;
        options.cutoff = match a.cutoff.as_deref() {
            None => Cutoff::Auto,
            Some("none") => Cutoff::Off,
            Some(date) => Cutoff::At(git_seriate::cli::parse_date(date).map_err(failed)?),
        };
        if let Some(days) = a.settling_days {
            options.settling_days = days;
        }
        options.dry_run = true;
        options.verify_canon = a.verify_canon.unwrap_or(false);
        options.stats = a.stats.unwrap_or(false);
        options.branches = a.identities.unwrap_or_default();
        options.research.comparator = a.comparator;
        options.research.window = window(&a.window)?;
        let (o, not_canonical) = match commands::settle(&s.repo, &s.kit, &options) {
            Ok(o) => (o, Vec::new()),
            // Under verify_canon, the outcome is still the answer.
            Err(Error::NotCanonical { outcome, .. }) => {
                let items = outcome
                    .not_canonical()
                    .into_iter()
                    .map(str::to_string)
                    .collect();
                (*outcome, items)
            }
            Err(e) => return Err(failed(e)),
        };
        let st = &o.settled;
        Ok(json!({
            "dry_run": true,
            "history": st.history,
            "lineages": st.lineages.iter().map(|r| json!({
                "branch": r.branch,
                "kept": r.kept,
                "written": r.written,
                "replayed": r.replayed,
                "backup": r.backup,
                "order": r.order.iter().map(|&i| &r.sorted[i].0).collect::<Vec<_>>(),
                "notes": r.notes,
                "warnings": r.warnings,
            })).collect::<Vec<_>>(),
            "moved": st.moved.iter().map(|(identity, from, to)| json!({
                "identity": identity, "from": from, "to": to,
            })).collect::<Vec<_>>(),
            "emptied": st.emptied,
            "saved": saved(st.saved.as_ref()),
            "not_canonical": not_canonical,
            "notes": st.notes,
            "lines": lines(|out, err| render::settle(&o, out, err))?,
        }))
    }

    pub fn store_forget(&self, a: StoreForget) -> Result<Value, String> {
        let s = self.store(&a.store, false)?;
        let mut options = commands::ForgetOptions::default();
        options.into = a.into;
        options.dry_run = true;
        let o = commands::forget(&s.repo, &s.kit, &a.identities, &a.reason, &options)
            .map_err(failed)?;
        let f = &o.forgotten;
        Ok(json!({
            "dry_run": true,
            "history": o.history,
            "forgotten": f.forgotten,
            "deleted": f.deleted,
            "emptied": f.emptied,
            "record": f.record,
            "saved": saved(f.saved.as_ref()),
            "lines": lines(|out, err| render::forget(&o, out, err))?,
        }))
    }

    pub fn store_prune(&self, a: StorePrune) -> Result<Value, String> {
        let s = self.store(&a.store, false)?;
        // As the command line (0538): a glob or `all`, never neither.
        let selection = match (a.glob, a.all.unwrap_or(false)) {
            (Some(_), true) => return Err("give glob or all, not both".to_string()),
            (Some(g), false) => commands::Prune::Glob(g),
            (None, true) => commands::Prune::All,
            (None, false) => {
                return Err("name what to prune: a glob, or all for every snapshot".to_string())
            }
        };
        let mut options = commands::PruneOptions::default();
        options.record_only = a.record_only.unwrap_or(false);
        options.dry_run = true;
        let o = commands::prune(&s.repo, &s.kit, selection, &options).map_err(failed)?;
        Ok(json!({
            "dry_run": true,
            "deleted": o.deleted.iter().map(|r| json!({
                "identity": r.identity,
                "held": r.held,
            })).collect::<Vec<_>>(),
            "raw_forms_lost": o.raw_forms_lost,
            "held_by_none": o.held_by_none(),
            "lines": lines(|out, _| render::prune(&o, out))?,
        }))
    }

    pub fn store_accept(&self, a: StoreAccept) -> Result<Value, String> {
        let s = self.store(&a.store, false)?;
        let o = commands::accept(
            &s.repo,
            &s.kit,
            &commands::Accepting::Patterns(a.identities),
            &a.reason,
            true,
        )
        .map_err(failed)?;
        Ok(json!({
            "dry_run": true,
            "accepted": o.accepted.iter().map(|(identity, commit)| json!({
                "identity": identity,
                "commit": commit,
            })).collect::<Vec<_>>(),
        }))
    }

    pub fn store_compact(&self, a: StoreCompact) -> Result<Value, String> {
        let s = self.store(&a.store, false)?;
        let cutoff = git_seriate::cli::parse_date(&a.cutoff).map_err(failed)?;
        let mut options = commands::CompactOptions::default();
        options.into = a.into;
        if let Some(level) = a.level {
            options.level = level;
        }
        options.dry_run = true;
        let o = commands::compact(&s.repo, &s.kit, cutoff, &options).map_err(failed)?;
        Ok(json!({
            "dry_run": true,
            "lineages": o.compacted.lineages.iter().map(|r| json!({
                "branch": r.branch,
                "dropped": r.dropped,
                "reduced": r.reduced,
                "converted": r.converted,
                "marked": r.marked,
                "snapshots_deleted": r.snapshots_deleted,
                "warnings": r.warnings,
            })).collect::<Vec<_>>(),
            "saved": saved(o.compacted.saved.as_ref()),
            "lines": lines(|out, err| render::compact(&o, out, err))?,
        }))
    }

    pub fn store_lineage_set(&self, a: StoreLineageSet) -> Result<Value, String> {
        let statements = a
            .identities
            .into_iter()
            .map(|id| (id, a.lineage.clone()))
            .collect();
        self.lineage_statements(&a.store, statements, commands::Origin::Named)
    }

    pub fn store_lineage_unset(&self, a: StoreLineageUnset) -> Result<Value, String> {
        let statements = a
            .identities
            .into_iter()
            .map(|id| (id, git_seriate::layout::DEFAULT_LINEAGE.to_string()))
            .collect();
        self.lineage_statements(&a.store, statements, commands::Origin::Unset)
    }

    fn lineage_statements(
        &self,
        store: &str,
        statements: Vec<(String, String)>,
        origin: commands::Origin,
    ) -> Result<Value, String> {
        if statements.is_empty() {
            return Err("give at least one identity".to_string());
        }
        let s = self.store(store, false)?;
        let mut options = commands::SetOptions::default();
        options.statements = statements;
        options.origin = origin;
        options.dry_run = true;
        let o = commands::lineage_set(&s.repo, &s.kit, &options).map_err(failed)?;
        Ok(json!({
            "dry_run": true,
            "changed": o.stated.changed.iter().map(|(identity, from, to)| json!({
                "identity": identity, "from": from, "to": to,
            })).collect::<Vec<_>>(),
            "unchanged": o.stated.unchanged,
            "lines": lines(|out, _| render::lineage_set(&o, out))?,
        }))
    }

    pub fn store_migrate(&self, a: StoreMigrate) -> Result<Value, String> {
        let s = self.store(&a.store, true)?;
        let moved = git_seriate::layout::migrate_snapshots(&s.repo, true, s.kit.legacy.as_deref())
            .map_err(failed)?;
        let history = match &a.history {
            Some(h) => {
                let done =
                    git_seriate::history::migrate_history(&s.repo, h, a.into.as_deref(), true)
                        .map_err(failed)?;
                json!({"history": h, "branch": done.branch, "kept": done.kept})
            }
            None => Value::Null,
        };
        Ok(json!({
            "dry_run": true,
            "snapshots_moved": moved,
            "history": history,
        }))
    }
}
