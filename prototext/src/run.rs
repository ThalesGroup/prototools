// SPDX-FileCopyrightText: 2025-2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
// SPDX-FileCopyrightText: 2025-2026 THALES CLOUD SECURISE SAS
//
// SPDX-License-Identifier: MIT

use std::borrow::Cow;
use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use prototools_complete::outln;
use prototools_complete::stdout::Stdout;
use serde::Serialize;

use prototext_core::schema::{Kind, LoadReport, Message, Pool};
use prototext_core::serialize::render_text::EXTRA_HEADER;
use prototext_core::{
    clear_any_loader, decode_pool, is_prototext_text, render_as_bytes, render_as_text,
    set_any_loader, set_ext_loader, AnyLoader, CodecError, ExtLoader, ExtLoaderGuard, RenderOpts,
};
use prototext_graph::score::{
    database_name,
    load::{load_graph, LoadedGraph},
    score_all, score_one, score_subset, Candidates, EntryScore, MinScore, ScoringOpts,
};

use crate::inputs::{expand_path, refuse_ranges, InputFile};
use crate::lazy_pool::LazyPool;

#[cfg(feature = "wkt-db")]
use crate::WKT_GRAPH;
use crate::{Cli, Command, EMBEDDED_DESCRIPTOR};

// ── DescriptorContext ─────────────────────────────────────────────────────────

/// Result of resolving `--descriptor-set`: a pool for type lookup plus an optional
/// Hopcroft scoring graph.
///
/// When a `<stem>/index.rkyv` sidecar is present, `lazy` holds a `LazyPool`
/// that mmaps the FDS and decodes FDPs on demand; `pool` is `None`.  On the
/// eager path (no sidecar) `pool` holds the fully-decoded pool and `lazy` is
/// `None`.  Always use the `pool()` accessor.
pub struct DescriptorContext {
    /// Populated only on the eager path (no index.rkyv sidecar).
    pool: Option<Pool>,
    pub graph: Option<LoadedGraph>,
    pub lazy: Option<LazyPool>,
    /// The files of an eagerly loaded set that could not be loaded (spec
    /// 0415 S3); `run` warns about each.
    pub report: LoadReport,
}

/// The scoring graph of a database: `X/hopcroft.rkyv` beside `X.desc`, or
/// `DIR/hopcroft.rkyv` in a database directory (spec 0553 C2).
pub fn graph_path(descriptor: &Path) -> PathBuf {
    prototools_complete::db::layout(descriptor)
        .dir
        .join("hopcroft.rkyv")
}

/// Why a command needing the scoring graph has none (spec 0540 S3): the
/// path looked for, when there is a descriptor.
fn no_graph(command: &str, descriptor: Option<&Path>) -> String {
    match descriptor {
        Some(p) => format!(
            "{command} requires a DB-backed descriptor: no {}",
            graph_path(p).display()
        ),
        None => format!(
            "{command} requires --db with a scoring graph (hopcroft.rkyv), \
             or a wkt-db-enabled build"
        ),
    }
}

impl DescriptorContext {
    /// The descriptor pool, regardless of which path was taken. A upb pool
    /// is shared and takes files through `&self` (spec 0415 S2), so this is
    /// all callers need, adding files included.
    pub fn pool(&self) -> &Pool {
        if let Some(lazy) = &self.lazy {
            &lazy.pool
        } else {
            self.pool.as_ref().unwrap()
        }
    }

    /// The name of the file defining type `fqdn`, for candidate files
    /// (spec 0548 S2): from the index when there is one, so that nothing
    /// is loaded.
    pub fn file_of_type(&self, fqdn: &str) -> Option<String> {
        prototext_schema::file_of_type(self.lazy.as_ref(), self.pool(), fqdn)
    }

    /// The candidate roots of the graph (spec 0548 S2), every root when
    /// unrestricted.
    /// `database` names it in the error (spec 0551 S9).
    pub fn candidate_roots(
        &self,
        candidates: &Candidates,
        database: &str,
    ) -> Result<Vec<u32>, String> {
        let graph = self
            .graph
            .as_ref()
            .ok_or("candidates need a scoring graph")?;
        candidates.roots(graph.graph(), |fqdn| self.file_of_type(fqdn), database)
    }

    /// Load a `DescriptorContext` from an optional descriptor path.
    ///
    /// When `path` is `None`, uses the embedded WKT descriptor (eager).
    /// When `path` is `Some(p)` and `<stem>/index.rkyv` exists, opens a
    /// `LazyPool`; otherwise falls back to eager `decode_pool`.
    /// In both `Some` cases checks for `<stem>/hopcroft.rkyv`.
    pub fn load(path: Option<&Path>) -> Result<Self, String> {
        match path {
            None => {
                let bytes = EMBEDDED_DESCRIPTOR.to_vec();
                #[cfg(feature = "wkt-db")]
                let graph = Some(
                    LoadedGraph::from_static_bytes(WKT_GRAPH)
                        .map_err(|e| format!("wkt graph: {e}"))?,
                );
                #[cfg(not(feature = "wkt-db"))]
                let graph = None;
                let (pool, report) =
                    decode_pool(&bytes).map_err(|e| format!("embedded descriptor: {e}"))?;
                Ok(DescriptorContext {
                    pool: Some(pool),
                    graph,
                    lazy: None,
                    report,
                })
            }
            Some(given) => {
                let layout = prototools_complete::db::layout(given);
                let p = layout.desc.as_path();
                let rkyv_path = layout.dir.join("hopcroft.rkyv");
                let index_path = layout.dir.join("index.rkyv");

                let graph =
                    if rkyv_path.exists() {
                        Some(load_graph(&rkyv_path).map_err(|e| {
                            format!("loading graph '{}': {}", rkyv_path.display(), e)
                        })?)
                    } else {
                        None
                    };

                if index_path.exists() {
                    let lazy = LazyPool::open(p, &index_path, crate::EMBEDDED_DESCRIPTOR)
                        .map_err(|e| format!("opening lazy pool: {e}"))?;
                    Ok(DescriptorContext {
                        pool: None,
                        graph,
                        lazy: Some(lazy),
                        report: LoadReport::default(),
                    })
                } else {
                    let bytes = read_descriptor_file(p)?;
                    let (pool, report) =
                        decode_pool(&bytes).map_err(|e| format!("descriptor: {e}"))?;
                    Ok(DescriptorContext {
                        pool: Some(pool),
                        graph,
                        lazy: None,
                        report,
                    })
                }
            }
        }
    }
}

/// Read a descriptor file: accepts binary `FileDescriptorSet`, `#@` prototext
/// `FileDescriptorSet`, or a single `FileDescriptorProto`.
fn read_descriptor_file(path: &Path) -> Result<Vec<u8>, String> {
    let bytes =
        std::fs::read(path).map_err(|e| format!("cannot read '{}': {}", path.display(), e))?;
    // The prototext_core parser handles both binary and #@ prototext FDS/FDP
    // transparently via render_as_bytes — but we need raw binary FDS bytes for
    // decode_pool.  If the file starts with the #@ magic, decode it first.
    if bytes.starts_with(b"#@") {
        let opts = RenderOpts {
            assume_binary: false,
            include_annotations: false,
            indent: 1,
            expand_any: false,
            ..RenderOpts::default()
        };
        render_as_bytes(&bytes, opts)
            .map(|b| b.into_owned())
            .map_err(|e: CodecError| {
                format!("decoding prototext descriptor '{}': {}", path.display(), e)
            })
    } else {
        Ok(bytes)
    }
}

// ── Type inference helpers ────────────────────────────────────────────────────

/// Maximum number of tied type names shown per ambiguous file in warnings.
const MAX_AMBIGUOUS_TYPES: usize = 10;

/// Result of auto-inference: the winning FQDN and its score breakdown.
///
/// The counters are declared — and reported — in increasing order of suspicion
/// (spec 0178 S4), which is also the order their coefficients rank in.
pub struct InferredType {
    pub fqdn: String,
    pub score: i64,
    pub matches: u64,
    pub unknowns: u64,
    pub out_of_range: u64,
    pub non_canonical: u64,
    pub mismatches: u64,
    /// Number of frames cut mid-stream (spec 0310, spec 0347).  Zero is the
    /// normal case; suppressed in the score header when zero.
    pub truncated: u64,
    /// Records whose encoding contradicts their declared packing (spec
    /// 0371); suppressed in the score header when zero.
    pub packing: u64,
}

/// Outcome of attempting to infer the message type of a protobuf blob.
pub enum InferOutcome {
    /// A unique winner was found.
    Unique(InferredType),
    /// Multiple types tied at the top score; contains the tied entries
    /// (lexicographically sorted, capped at MAX_AMBIGUOUS_TYPES).
    Ambiguous(Vec<InferredType>),
    /// A unique winner, but its score is below `--min-score` (spec 0389):
    /// reported like an ambiguous result rather than used.
    BelowThreshold {
        best: InferredType,
        threshold: MinScore,
    },
}

/// Score `pb_bytes` against `graph` and return the inference outcome,
/// or a hard error (e.g. all entries vetoed, or encoding failure). An untied
/// winner scoring below `min_score` is `BelowThreshold` (spec 0389 S1).
pub fn infer_type(
    pb_bytes: &[u8],
    graph: &LoadedGraph,
    scoring_opts: &ScoringOpts,
    min_score: MinScore,
    roots: Option<&[u32]>,
) -> Result<InferOutcome, String> {
    let binary_buf;
    let pb_bytes = {
        let opts = RenderOpts {
            assume_binary: false,
            include_annotations: false,
            indent: 1,
            expand_any: false,
            ..RenderOpts::default()
        };
        binary_buf = render_as_bytes(pb_bytes, opts)
            .map_err(|e: CodecError| format!("encoding prototext to binary: {}", e))?;
        binary_buf.as_ref()
    };
    judge_ranking(&rank_types(pb_bytes, graph, scoring_opts, roots), min_score)
}

/// Every root of `graph` scored against the wire bytes `pb`, in the order
/// [`infer_type`] judges them: the non-vetoed first, by score then name,
/// then the vetoed by name. Shared with prototools-mcp's `guess_type`
/// (spec 0543 S4), which lists the candidates with their counters.
/// `roots`: the candidates (spec 0548 S2), every root when `None`.
pub fn rank_types<'g>(
    pb: &[u8],
    graph: &'g LoadedGraph,
    scoring_opts: &ScoringOpts,
    roots: Option<&[u32]>,
) -> Vec<EntryScore<'g>> {
    let mut results = match roots {
        Some(roots) => score_subset(pb, graph, scoring_opts, roots, None),
        None => score_all(pb, graph, scoring_opts),
    };
    results.sort_by(|a, b| match (a.vetoed, b.vetoed) {
        (false, true) => std::cmp::Ordering::Less,
        (true, false) => std::cmp::Ordering::Greater,
        (true, true) => a.fqdn.cmp(b.fqdn),
        (false, false) => b.score().cmp(&a.score()).then(a.fqdn.cmp(b.fqdn)),
    });
    results
}

/// [`infer_type`]'s verdict on a [`rank_types`] ranking (spec 0389).
pub fn judge_ranking(
    results: &[EntryScore<'_>],
    min_score: MinScore,
) -> Result<InferOutcome, String> {
    if results.is_empty() {
        return Err("schema DB is empty; cannot infer message type".into());
    }
    let non_vetoed: Vec<_> = results.iter().filter(|r| !r.vetoed).collect();
    if non_vetoed.is_empty() {
        return Err("all entries vetoed; cannot infer message type".into());
    }

    let top_score = non_vetoed[0].score();
    let tied: Vec<_> = non_vetoed
        .iter()
        .filter(|r| r.score() == top_score)
        .collect();

    if tied.len() > 1 {
        let mut ambiguous: Vec<InferredType> = tied.iter().map(|r| inferred(r)).collect();
        ambiguous.sort_by(|a, b| a.fqdn.cmp(&b.fqdn));
        ambiguous.truncate(MAX_AMBIGUOUS_TYPES);
        return Ok(InferOutcome::Ambiguous(ambiguous));
    }

    let inferred = inferred(non_vetoed[0]);
    if !min_score.admits(top_score) {
        return Ok(InferOutcome::BelowThreshold {
            best: inferred,
            threshold: min_score,
        });
    }
    Ok(InferOutcome::Unique(inferred))
}

/// One entry's counters, owned.
fn inferred(r: &EntryScore<'_>) -> InferredType {
    InferredType {
        fqdn: r.fqdn.to_owned(),
        score: r.score(),
        matches: r.matches,
        unknowns: r.unknowns,
        out_of_range: r.out_of_range,
        non_canonical: r.non_canonical,
        mismatches: r.mismatches,
        truncated: r.truncated,
        packing: r.packing,
    }
}

/// Spec 0542 S5: the decode header for one render — `# Range:` for a
/// ranged input, then the inference's `# Type:`/`# Score:` — written after
/// the `#@ prototext:` line, or first without it. Cleared on drop.
struct DecodeHeader;

impl DecodeHeader {
    fn set(f: Option<&InputFile>, inferred: Option<&InferredType>) -> Self {
        let mut header = match f {
            Some(f) if f.range.is_some() => format!("# Range: {}\n", f.label()),
            _ => String::new(),
        };
        match inferred {
            Some(inferred) => header.push_str(&inferred_header(inferred)),
            None if !header.is_empty() => header.push('\n'),
            None => {}
        }
        EXTRA_HEADER.with(|h| *h.borrow_mut() = header);
        DecodeHeader
    }
}

impl Drop for DecodeHeader {
    fn drop(&mut self) {
        EXTRA_HEADER.with(|h| h.borrow_mut().clear());
    }
}

/// Format the `# Type:` / `# Score:` inference header (with trailing blank line).
fn inferred_header(inferred: &InferredType) -> String {
    let score_str = if inferred.score == i64::MIN {
        "-inf".to_string()
    } else {
        inferred.score.to_string()
    };
    let mut parts: Vec<String> = Vec::new();
    if inferred.matches != 0 {
        parts.push(format!("matched: {}", inferred.matches));
    }
    if inferred.unknowns != 0 {
        parts.push(format!("unknown: {}", inferred.unknowns));
    }
    if inferred.out_of_range != 0 {
        parts.push(format!("out_of_range: {}", inferred.out_of_range));
    }
    if inferred.non_canonical != 0 {
        parts.push(format!("non_canonical: {}", inferred.non_canonical));
    }
    if inferred.mismatches != 0 {
        parts.push(format!("mismatches: {}", inferred.mismatches));
    }
    if inferred.truncated != 0 {
        parts.push(format!("truncated: {}", inferred.truncated));
    }
    if inferred.packing != 0 {
        parts.push(format!("packing: {}", inferred.packing));
    }
    let detail = if parts.is_empty() {
        String::new()
    } else {
        format!("  ({})", parts.join(", "))
    };
    format!(
        "# Type: {}\n# Score: {}{}\n\n",
        inferred.fqdn, score_str, detail,
    )
}

/// Write a YAML type-entry block (used by both `InferFailureReporter` and
/// `list_schemas_one`).  When `detailed_score` is true the five sub-dimensions
/// are included; otherwise only `type` and `score` are emitted.
fn write_type_entry(w: &mut dyn Write, indent: &str, t: &InferredType, detailed_score: bool) {
    let _ = writeln!(w, "{indent}- type: {}", t.fqdn);
    let _ = writeln!(w, "{indent}  score: {}", t.score);
    if detailed_score {
        let _ = writeln!(w, "{indent}  matched: {}", t.matches);
        let _ = writeln!(w, "{indent}  unknown: {}", t.unknowns);
        let _ = writeln!(w, "{indent}  out_of_range: {}", t.out_of_range);
        let _ = writeln!(w, "{indent}  non_canonical: {}", t.non_canonical);
        let _ = writeln!(w, "{indent}  mismatches: {}", t.mismatches);
        let _ = writeln!(w, "{indent}  truncated: {}", t.truncated);
        let _ = writeln!(w, "{indent}  packing: {}", t.packing);
    }
}

// ── Per-file processing ───────────────────────────────────────────────────────

pub fn process(
    data: &[u8],
    decode: bool,
    root_desc: Option<&Message>,
    opts: RenderOpts,
) -> Result<Vec<u8>, String> {
    if decode {
        render_as_text(data, root_desc, opts).map_err(|e: CodecError| e.to_string())
    } else {
        // encode path: require the `#@ prototext:` header
        if !is_prototext_text(data) {
            return Err(CodecError::NotPrototext.to_string());
        }
        render_as_bytes(data, opts)
            .map(|b| b.into_owned())
            .map_err(|e: CodecError| e.to_string())
    }
}

// ── Output helpers ────────────────────────────────────────────────────────────

/// Compute the output path for a batch-mode file.
pub fn output_path_for(f: &InputFile, in_place: bool, output_root: Option<&PathBuf>) -> PathBuf {
    if let Some(root) = output_root {
        root.join(&f.rel)
    } else if in_place {
        f.abs.clone()
    } else {
        unreachable!("output_path_for called without in_place or output_root")
    }
}

/// Write `data` to `explicit_output` path, or to stdout when `None` or `-`
/// (spec 0553 C3).
pub fn write_output(data: &[u8], explicit_output: Option<&Path>) -> Result<(), String> {
    let explicit_output = explicit_output.filter(|p| !prototools_complete::stdout::is_stdout(p));
    if let Some(path) = explicit_output {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("creating '{}': {}", parent.display(), e))?;
        }
        std::fs::write(path, data).map_err(|e| format!("writing '{}': {}", path.display(), e))
    } else {
        Stdout::lock()
            .write_all(data)
            .map_err(|e| format!("writing stdout: {}", e))
    }
}

// ── Candidates (spec 0548) ────────────────────────────────────────────────────

/// The candidate roots for `candidates`: `None` when unrestricted (every
/// root), else the subset, an error when it is empty.
pub fn candidate_roots(
    desc_ctx: &DescriptorContext,
    candidates: &Candidates,
    descriptor: Option<&Path>,
) -> Result<Option<Vec<u32>>, String> {
    if candidates.is_unrestricted() {
        return Ok(None);
    }
    desc_ctx
        .candidate_roots(candidates, &database_name(descriptor))
        .map(Some)
}

// ── Schema listing helpers ────────────────────────────────────────────────────

/// What `list-schemas` prints for each input.
pub struct Listing<'a> {
    pub top: Option<usize>,
    pub detailed_score: bool,
    /// The candidate patterns and roots (spec 0548), when restricted.
    pub candidates: Option<&'a Candidates>,
    pub roots: Option<&'a [u32]>,
}

pub fn list_schemas_one(
    pb_bytes: &[u8],
    graph: &LoadedGraph,
    path_label: &str,
    listing: &Listing<'_>,
    scoring_opts: &ScoringOpts,
    out: &mut dyn Write,
) -> Result<(), String> {
    let top = listing.top;
    let detailed_score = listing.detailed_score;
    let results = rank_types(pb_bytes, graph, scoring_opts, listing.roots);

    let non_vetoed: Vec<_> = results.iter().filter(|r| !r.vetoed).collect();

    let to_print: Vec<_> = match top {
        Some(n) if n > 0 => non_vetoed[..n.min(non_vetoed.len())].to_vec(),
        _ => {
            if non_vetoed.is_empty() {
                vec![]
            } else {
                let top_score = non_vetoed[0].score();
                let mut tied: Vec<_> = non_vetoed
                    .iter()
                    .filter(|r| r.score() == top_score)
                    .copied()
                    .collect();
                tied.sort_by(|a, b| a.fqdn.cmp(b.fqdn));
                tied
            }
        }
    };

    let entries: Vec<InferredType> = to_print
        .iter()
        .map(|r| InferredType {
            fqdn: r.fqdn.to_owned(),
            score: r.score(),
            matches: r.matches,
            unknowns: r.unknowns,
            out_of_range: r.out_of_range,
            non_canonical: r.non_canonical,
            mismatches: r.mismatches,
            truncated: r.truncated,
            packing: r.packing,
        })
        .collect();

    writeln!(out, "- path: {path_label}").map_err(|e| format!("writing list: {}", e))?;
    if let (Some(candidates), Some(roots)) = (listing.candidates, listing.roots) {
        // Spec 0548 S4: a ranking among the candidates says so.
        writeln!(out, "  candidates:").map_err(|e| format!("writing list: {}", e))?;
        writeln!(out, "    patterns:").map_err(|e| format!("writing list: {}", e))?;
        for p in candidates.patterns() {
            writeln!(out, "    - '{}'", p.replace('\'', "''"))
                .map_err(|e| format!("writing list: {}", e))?;
        }
        writeln!(out, "    types: {}", roots.len()).map_err(|e| format!("writing list: {}", e))?;
    }
    writeln!(out, "  types:").map_err(|e| format!("writing list: {}", e))?;
    for t in &entries {
        write_type_entry(out, "  ", t, detailed_score);
    }
    Ok(())
}

// ── Top-level run ─────────────────────────────────────────────────────────────

/// Run a command. `is-canonical` is a predicate: 0 canonical, 1 anomalous,
/// and 2 for any error, however it leaves (spec 0553 C4, F24); the other
/// commands' errors are the caller's to print, exit 1.
pub fn run(cli: Cli) -> Result<(), String> {
    let predicate = matches!(cli.command, Command::IsCanonical { .. });
    match run_command(cli) {
        Err(e) if predicate => {
            eprintln!("error: {e}");
            std::process::exit(2);
        }
        result => result,
    }
}

fn run_command(mut cli: Cli) -> Result<(), String> {
    // Deprecation shim for old env var name.
    if prototools_complete::db::from_env().is_none() {
        if let Some(val) = std::env::var_os("PROTOTEXT_DEFAULT_DESCRIPTOR") {
            if !cli.quiet {
                eprintln!(
                    "warning: PROTOTEXT_DEFAULT_DESCRIPTOR is deprecated; \
                     use PROTOTOOLS_DB"
                );
            }
            // Fall back to the old var when the new one is absent and the
            // flag was not supplied on the command line.
            if cli.descriptor.is_none() {
                cli.descriptor = Some(PathBuf::from(val));
            }
        }
    }

    // Resolve the descriptor once up front.
    let mut desc_ctx = DescriptorContext::load(cli.descriptor.as_deref())?;
    // A file the set could not load is a warning, not an error: the command
    // fails only if the type it needs is in one (spec 0415 S8).
    if !cli.quiet {
        for (file, why) in &desc_ctx.report.skipped {
            eprintln!("warning: {file}: skipped ({why})");
        }
    }

    match cli.command {
        // ── decode ────────────────────────────────────────────────────────────
        Command::Decode {
            r#type,
            raw,
            in_place,
            assume_binary,
            no_annotations,
            detailed_score,
            no_expand_any,
            no_packing_penalty,
            no_expand_message_set,
            hide_unknown_fields,
            min_score,
            strict,
            candidates,
            field,
            paths,
        } => {
            let annotations = !no_annotations;
            let candidates = candidates.patterns();
            let output_root = cli.output_root.clone();
            let scoring_opts = ScoringOpts {
                expand_any: !no_expand_any,
                packing_penalty: !no_packing_penalty,
                // Every buffer this CLI scores is a whole input (spec 0314).
                end_undeclared: true,
                ..Default::default()
            };

            validate_input_root_absolute(&cli.input_root, &paths)?;
            validate_not_in_place_and_output_root(in_place, &output_root)?;
            validate_roots_not_same(&cli.input_root, &output_root)?;

            let auto_infer = r#type.is_none() && !raw;
            if auto_infer && desc_ctx.graph.is_none() {
                return Err(no_graph("decode auto-inference", cli.descriptor.as_deref()));
            }
            let roots = if auto_infer {
                candidate_roots(&desc_ctx, &candidates, cli.descriptor.as_deref())?
            } else {
                None
            };
            // Spec 0551 S6: the field becomes the input, as its own type.
            let (paths, r#type, raw) = match &field {
                None => (paths, r#type, raw),
                Some(field) => {
                    if output_root.is_some() {
                        return Err("--field: one input, written to stdout or --output".into());
                    }
                    let focus = focus_field(
                        &mut desc_ctx,
                        field,
                        &FieldOf {
                            type_name: r#type.as_deref(),
                            raw,
                            paths: &paths,
                            input_root: &cli.input_root,
                            scoring_opts: &scoring_opts,
                            min_score,
                            roots: roots.as_deref(),
                        },
                    )?;
                    let raw = focus.type_name.is_none();
                    (vec![focus.input], focus.type_name, raw)
                }
            };

            run_decode(
                &mut desc_ctx,
                &DecodeOpts {
                    type_name: r#type.as_deref(),
                    raw,
                    in_place,
                    assume_binary,
                    annotations,
                    expand_any: !no_expand_any,
                    hide_unknown_fields,
                    expand_message_set: !no_expand_message_set,
                    detailed_score,
                    scoring_opts: &scoring_opts,
                    min_score,
                    strict,
                    roots: roots.as_deref(),
                    output: &cli.output,
                    output_root: output_root.as_ref(),
                    input_root: &cli.input_root,
                },
                &paths,
            )
        }

        // ── encode ────────────────────────────────────────────────────────────
        Command::Encode { in_place, paths } => {
            let output_root = cli.output_root.clone();

            validate_input_root_absolute(&cli.input_root, &paths)?;
            validate_not_in_place_and_output_root(in_place, &output_root)?;
            validate_roots_not_same(&cli.input_root, &output_root)?;

            run_encode(
                in_place,
                &cli.output,
                output_root.as_ref(),
                &cli.input_root,
                &paths,
            )
        }

        // ── list-schemas ──────────────────────────────────────────────────────
        Command::ListSchemas {
            top,
            assume_binary,
            detailed_score,
            no_expand_any,
            no_packing_penalty,
            candidates,
            paths,
        } => {
            if desc_ctx.graph.is_none() {
                return Err(no_graph("list-schemas", cli.descriptor.as_deref()));
            }
            let candidates = candidates.patterns();
            let roots = candidate_roots(&desc_ctx, &candidates, cli.descriptor.as_deref())?;
            let graph = desc_ctx.graph.as_ref().expect("checked above");
            let scoring_opts = ScoringOpts {
                expand_any: !no_expand_any,
                packing_penalty: !no_packing_penalty,
                // Every buffer this CLI scores is a whole input (spec 0314).
                end_undeclared: true,
                ..Default::default()
            };
            run_list_schemas(
                graph,
                &Listing {
                    top,
                    detailed_score,
                    candidates: roots.as_ref().map(|_| &candidates),
                    roots: roots.as_deref(),
                },
                assume_binary,
                &scoring_opts,
                &cli.input_root,
                &paths,
            )
        }

        // ── score ─────────────────────────────────────────────────────────────
        Command::Score {
            r#type,
            assume_binary,
            no_expand_any,
            no_packing_penalty,
            paths,
        } => {
            let graph = desc_ctx
                .graph
                .as_ref()
                .ok_or_else(|| no_graph("score", cli.descriptor.as_deref()))?;
            let scoring_opts = ScoringOpts {
                expand_any: !no_expand_any,
                packing_penalty: !no_packing_penalty,
                // Every buffer this CLI scores is a whole input (spec 0314).
                end_undeclared: true,
                ..Default::default()
            };
            run_score(
                graph,
                &r#type,
                assume_binary,
                &scoring_opts,
                &cli.input_root,
                &paths,
            )
        }

        // ── is-canonical ────────────────────────────────────────────────────────
        Command::IsCanonical {
            r#type,
            assume_binary,
            paths,
        } => run_is_canonical(
            &mut desc_ctx,
            r#type.as_deref(),
            assume_binary,
            &cli.input_root,
            &paths,
        ),
    }
}

// ── Validation helpers ────────────────────────────────────────────────────────

fn validate_input_root_absolute(
    input_root: &Option<PathBuf>,
    paths: &[String],
) -> Result<(), String> {
    if input_root.is_some() {
        for raw in paths {
            if Path::new(raw).is_absolute() {
                return Err(format!(
                    "absolute path '{}' is not allowed when --in-dir is given",
                    raw
                ));
            }
        }
    }
    Ok(())
}

fn validate_not_in_place_and_output_root(
    in_place: bool,
    output_root: &Option<PathBuf>,
) -> Result<(), String> {
    if in_place && output_root.is_some() {
        return Err("--in-place and --out-dir are mutually exclusive".into());
    }
    Ok(())
}

fn validate_roots_not_same(
    input_root: &Option<PathBuf>,
    output_root: &Option<PathBuf>,
) -> Result<(), String> {
    if let (Some(ir), Some(or)) = (input_root, output_root) {
        let ir_canon =
            std::fs::canonicalize(ir).map_err(|e| format!("--in-dir '{}': {}", ir.display(), e))?;
        let or_canon = std::fs::canonicalize(or).unwrap_or_else(|_| or.clone());
        if ir_canon == or_canon {
            return Err("--in-dir and --out-dir resolve to the same directory; \
                 use --in-place instead"
                .into());
        }
    }
    Ok(())
}

// ── Root type resolution ──────────────────────────────────────────────────────

/// Resolve `lookup` to a `MessageDescriptor` directly from `desc_ctx`'s pool
/// (spec 0106 S4).  The caller is responsible for having already loaded the
/// type on the lazy path (`lazy.get_message(lookup)`) before calling this.
///
/// On a miss, the error names the closest match in the pool by edit
/// distance rather than dumping every message name (as
/// `schema_from_pool`/`parse_schema` in `prototext-core` do).
fn resolve_root_desc(desc_ctx: &DescriptorContext, lookup: &str) -> Result<Message, String> {
    desc_ctx.pool().get_message_by_name(lookup).ok_or_else(|| {
        let closest = desc_ctx
            .pool()
            .all_messages()
            .into_iter()
            .min_by_key(|m| strsim::levenshtein(m.full_name(), lookup));
        match closest {
            Some(m) => format!(
                "type '{lookup}' not found (did you mean '{}'?)",
                m.full_name()
            ),
            None => format!("type '{lookup}' not found"),
        }
    })
}

// ── JIT loaders ───────────────────────────────────────────────────────────────

/// Install the two render-time JIT loaders: one for `google.protobuf.Any` type
/// resolution (spec 0099), one for extension resolution (spec 0248).
///
/// On the lazy-pool path, `lazy.get_message`/`lazy.get_extension` loads the FDP
/// on demand. On the eager-pool path, the type is either already in the pool or
/// absent. In both cases the loader then returns the descriptor from the shared
/// pool.
///
/// The caller must call `clear_any_loader()` after rendering completes, and must
/// hold the returned guard for at least that long — it clears the extension
/// loader on drop.
#[must_use]
pub fn install_loaders(desc_ctx: &mut DescriptorContext) -> ExtLoaderGuard {
    // SAFETY: `desc_ctx` outlives every rendering call that uses this loader.
    // The loader is cleared by `clear_any_loader()` before the caller that
    // holds `desc_ctx` returns, so the raw pointer is never dangling.
    let ctx_ptr: *mut DescriptorContext = desc_ctx as *mut DescriptorContext;
    let loader: AnyLoader = Box::new(move |key: &str| {
        let ctx = unsafe { &mut *ctx_ptr };
        // Both paths follow the same pattern:
        //   1. JIT-load the relevant FDP into lazy.pool (no-op on eager path).
        //   2. Look up the descriptor from ctx.pool() and return it.
        //
        // ctx.pool() is &lazy.pool on the lazy path: the pool the JIT-load
        // just grew. A upb pool is shared rather than forked on a load (spec
        // 0415 S2), so a descriptor obtained earlier would see the new
        // symbols too; going through the pool keeps one lookup path.

        if let Some(slash) = key.rfind('/') {
            // MessageSet extension sentinel: "extendee_fqdn/field_number" (spec 0100 §5.2).
            if let Ok(number) = key[slash + 1..].parse::<u32>() {
                let extendee = &key[..slash];
                if let Some(lazy) = ctx.lazy.as_mut() {
                    let _ = lazy.get_extension(extendee, number);
                }
                return ctx
                    .pool()
                    .get_message_by_name(extendee)
                    .and_then(|ed| ed.get_extension(number))
                    .and_then(|ext| {
                        if let Kind::Message(inner) = ext.kind() {
                            Some(std::sync::Arc::new(inner))
                        } else {
                            None
                        }
                    });
            }
        }
        // Normal Any path: key is a FQDN.
        if let Some(lazy) = ctx.lazy.as_mut() {
            let _ = lazy.get_message(key);
        }
        ctx.pool().get_message_by_name(key).map(std::sync::Arc::new)
    });
    set_any_loader(loader);

    // Spec 0248. The extendee resolves from the root's closure; the file that
    // *declares* the extension is in nobody's closure, so on the lazy path it
    // has to be pulled in here. The post-load lookup goes through
    // `ctx.pool()`, as above.
    let ext_loader: ExtLoader = Box::new(move |extendee: &str, number: u32| {
        let ctx = unsafe { &mut *ctx_ptr };
        if let Some(lazy) = ctx.lazy.as_mut() {
            let _ = lazy.get_extension(extendee, number);
        }
        ctx.pool()
            .get_message_by_name(extendee)
            .and_then(|ed| ed.get_extension(number))
    });
    set_ext_loader(ext_loader)
}

// ── decode --field (spec 0551 S6) ─────────────────────────────────────────────

/// Where `decode --field` looks for its field.
struct FieldOf<'a> {
    type_name: Option<&'a str>,
    raw: bool,
    paths: &'a [String],
    input_root: &'a Option<PathBuf>,
    scoring_opts: &'a ScoringOpts,
    min_score: MinScore,
    roots: Option<&'a [u32]>,
}

/// A field, as an input of its own.
struct Focus {
    /// `FILE@START..END`: the field's payload.
    input: String,
    /// The field's message type; `None` for a field with no type, decoded
    /// without a schema.
    type_name: Option<String>,
}

/// The field `field` names in the one input of `of`, decoded as `of`
/// says (a type, `--raw`, or the type inferred), as an input of its own.
fn focus_field(
    desc_ctx: &mut DescriptorContext,
    field: &str,
    of: &FieldOf<'_>,
) -> Result<Focus, String> {
    use prototext_core::serialize::render_text::paths::{
        find_field, parse_path, payload_range, tree,
    };
    use prototext_core::serialize::render_text::{
        decode_and_render_indexed, DecodeRenderOpts, FqdnTable, NodeKind,
    };

    let base = of
        .input_root
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
    let files = match of.paths {
        [] => return Err("--field needs an input file, not stdin".into()),
        paths => expand_all_paths(paths, &base)?,
    };
    let [f] = files.as_slice() else {
        return Err(format!("--field needs one input file, not {}", files.len()));
    };
    let data = f
        .read()
        .map_err(|e| format!("reading '{}': {}", f.label(), e))?;
    if is_prototext_text(&data) {
        return Err(format!(
            "{}: --field needs a binary input: its offsets are the file's",
            f.label()
        ));
    }
    let root_name = match (of.raw, of.type_name) {
        (true, _) => None,
        (false, Some(t)) => Some(t.trim_start_matches('.').to_string()),
        (false, None) => {
            let graph = desc_ctx.graph.as_ref().expect("checked by the caller");
            match infer_type(&data, graph, of.scoring_opts, of.min_score, of.roots)? {
                InferOutcome::Unique(inferred) => {
                    Some(inferred.fqdn.trim_start_matches('.').to_string())
                }
                _ => {
                    return Err(format!(
                        "{}: --field: its type is not clear; give --type",
                        f.label()
                    ))
                }
            }
        }
    };
    let root = match &root_name {
        Some(name) => {
            if let Some(lazy) = &mut desc_ctx.lazy {
                lazy.get_message(name)
                    .map_err(|e| format!("loading type '{name}': {e}"))?;
            }
            Some(resolve_root_desc(desc_ctx, name)?)
        }
        None => None,
    };
    let mut fqdns = FqdnTable::new();
    let rendered = {
        let _ext_guard = install_loaders(desc_ctx);
        let r = decode_and_render_indexed(
            &data,
            root.as_ref(),
            &mut fqdns,
            DecodeRenderOpts {
                annotations: false,
                expand_any: false,
                expand_message_set: false,
                ..DecodeRenderOpts::default()
            },
        );
        clear_any_loader();
        r.map_err(|e| format!("{}: {e}", f.label()))?
    };
    let spans = &rendered.spans;
    let top = tree(spans);
    let (node, _) = find_field(&top, spans, &parse_path(field)?)
        .map_err(|e| format!("--field {field}: {e}"))?;
    let span = &spans[node.span];
    if span.kind != NodeKind::Message {
        return Err(format!(
            "--field {field}: not a message but {}",
            match span.kind {
                NodeKind::Varint => "a varint",
                NodeKind::Fixed32 => "a 32-bit value",
                NodeKind::Fixed64 => "a 64-bit value",
                NodeKind::String => "a string",
                _ => "bytes",
            }
        ));
    }
    let raw = span.raw_range.start as usize..span.raw_range.end as usize;
    let payload = payload_range(&data, raw);
    let place = f
        .range
        .clone()
        .unwrap_or_else(|| prototools_complete::range::RangedPath::file(f.abs.clone(), None))
        .sub(payload.start as u64, payload.end as u64);
    Ok(Focus {
        input: place.to_string(),
        type_name: fqdns
            .get(span.type_fqdn)
            .map(|t| t.trim_start_matches('.').to_string()),
    })
}

// ── decode handler ────────────────────────────────────────────────────────────

struct DecodeOpts<'a> {
    type_name: Option<&'a str>,
    raw: bool,
    in_place: bool,
    assume_binary: bool,
    annotations: bool,
    expand_any: bool,
    hide_unknown_fields: bool,
    expand_message_set: bool,
    detailed_score: bool,
    scoring_opts: &'a ScoringOpts,
    min_score: MinScore,
    strict: bool,
    /// The candidate roots of inference (spec 0548), all when `None`.
    roots: Option<&'a [u32]>,
    output: &'a Option<PathBuf>,
    output_root: Option<&'a PathBuf>,
    input_root: &'a Option<PathBuf>,
}

fn run_decode(
    desc_ctx: &mut DescriptorContext,
    opts: &DecodeOpts<'_>,
    paths: &[String],
) -> Result<(), String> {
    let type_name = opts.type_name;
    let raw = opts.raw;
    let in_place = opts.in_place;
    let assume_binary = opts.assume_binary;
    let annotations = opts.annotations;
    let expand_any = opts.expand_any;
    let hide_unknown_fields = opts.hide_unknown_fields;
    let expand_message_set = opts.expand_message_set;
    let detailed_score = opts.detailed_score;
    let scoring_opts = opts.scoring_opts;
    let min_score = opts.min_score;
    let strict = opts.strict;
    let output = opts.output;
    let output_root = opts.output_root;
    let input_root = opts.input_root;
    // --raw: bypass all schema / inference logic and render field numbers +
    // wire types directly.  No descriptor set required.
    if raw {
        let base = input_root
            .clone()
            .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));
        if paths.is_empty() {
            if in_place {
                return Err("--in-place cannot be used with stdin input".into());
            }
            if output_root.is_some() {
                return Err("--out-dir cannot be used with stdin input".into());
            }
            let mut data = Vec::new();
            io::stdin()
                .read_to_end(&mut data)
                .map_err(|e| format!("reading stdin: {}", e))?;
            let out = process(
                &data,
                true,
                None,
                RenderOpts {
                    assume_binary,
                    include_annotations: annotations,
                    indent: 1,
                    ..RenderOpts::default()
                },
            )?;
            write_output(&out, output.as_deref())?;
        } else {
            let all_files = expand_all_paths(paths, &base)?;
            if in_place {
                refuse_ranges(&all_files, IN_PLACE_RANGE)?;
            }
            if all_files.len() == 1 && !in_place && output_root.is_none() {
                let f = &all_files[0];
                let data = f
                    .read()
                    .map_err(|e| format!("reading '{}': {}", f.label(), e))?;
                let _header = DecodeHeader::set(Some(f), None);
                let out = process(
                    &data,
                    true,
                    None,
                    RenderOpts {
                        assume_binary,
                        include_annotations: annotations,
                        indent: 1,
                        ..RenderOpts::default()
                    },
                )?;
                write_output(&out, output.as_deref())?;
            } else {
                if !in_place && output_root.is_none() {
                    return Err(
                        "multiple input files require --in-place (-i) or --out-dir (-O)".into(),
                    );
                }
                run_batch(
                    all_files,
                    true,
                    None,
                    RenderOpts {
                        assume_binary,
                        include_annotations: annotations,
                        indent: 1,
                        ..RenderOpts::default()
                    },
                    in_place,
                    output_root,
                )?;
            }
        }
        return Ok(());
    }

    let auto_infer = type_name.is_none();

    // Render options for all schema-based decode calls in this function.
    let decode_opts = RenderOpts {
        assume_binary,
        include_annotations: annotations,
        indent: 1,
        expand_any,
        hide_unknown_fields,
        expand_message_set,
    };

    // Resolve the root descriptor if a type was given explicitly.
    let root_desc: Option<Message> = if let Some(t) = type_name {
        let lookup = t.trim_start_matches('.');
        if let Some(lazy) = &mut desc_ctx.lazy {
            lazy.get_message(lookup)
                .map_err(|e| format!("loading type '{lookup}': {e}"))?;
        }
        Some(resolve_root_desc(desc_ctx, lookup)?)
    } else {
        None
    };

    let base = input_root
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    if paths.is_empty() {
        // stdin path
        if in_place {
            return Err("--in-place cannot be used with stdin input".into());
        }
        if output_root.is_some() {
            return Err("--out-dir cannot be used with stdin input".into());
        }
        let mut data = Vec::new();
        io::stdin()
            .read_to_end(&mut data)
            .map_err(|e| format!("reading stdin: {}", e))?;

        if auto_infer {
            let graph = desc_ctx.graph.as_ref().unwrap(); // checked earlier
            match infer_type(&data, graph, scoring_opts, min_score, opts.roots)? {
                InferOutcome::Ambiguous(tied) => {
                    let mut rep = InferFailureReporter::new();
                    rep.report_ambiguous("<stdin>", &tied, detailed_score);
                    std::process::exit(if strict { 3 } else { 0 });
                }
                InferOutcome::BelowThreshold { best, threshold } => {
                    let mut rep = InferFailureReporter::new();
                    rep.report_below_threshold("<stdin>", &best, threshold, detailed_score);
                    std::process::exit(if strict { 3 } else { 0 });
                }
                InferOutcome::Unique(inferred) => {
                    let lookup = inferred.fqdn.trim_start_matches('.');
                    if let Some(lazy) = &mut desc_ctx.lazy {
                        lazy.get_message(lookup)
                            .map_err(|e| format!("loading inferred type '{lookup}': {e}"))?;
                    }
                    let infer_desc = resolve_root_desc(desc_ctx, lookup)?;
                    let header = DecodeHeader::set(None, Some(&inferred));
                    let _ext_guard = install_loaders(desc_ctx);
                    let out = process(&data, true, Some(&infer_desc), decode_opts.clone());
                    clear_any_loader();
                    drop(header);
                    write_output(&out?, output.as_deref())?;
                    return Ok(());
                }
            }
        }

        let _ext_guard = install_loaders(desc_ctx);
        let out = process(&data, true, root_desc.as_ref(), decode_opts.clone());
        clear_any_loader();
        write_output(&out?, output.as_deref())?;
        return Ok(());
    }

    // Expand paths.
    let all_files = expand_all_paths(paths, &base)?;
    if in_place {
        refuse_ranges(&all_files, IN_PLACE_RANGE)?;
    }

    // Single file, no batch flags — write to stdout / --output.
    if all_files.len() == 1 && !in_place && output_root.is_none() {
        let f = &all_files[0];
        let data = f
            .read()
            .map_err(|e| format!("reading '{}': {}", f.label(), e))?;

        if auto_infer {
            let graph = desc_ctx.graph.as_ref().unwrap();
            match infer_type(&data, graph, scoring_opts, min_score, opts.roots)? {
                InferOutcome::Ambiguous(tied) => {
                    let mut rep = InferFailureReporter::new();
                    rep.report_ambiguous(&f.label(), &tied, detailed_score);
                    std::process::exit(if strict { 3 } else { 0 });
                }
                InferOutcome::BelowThreshold { best, threshold } => {
                    let mut rep = InferFailureReporter::new();
                    let path = f.label();
                    rep.report_below_threshold(&path, &best, threshold, detailed_score);
                    std::process::exit(if strict { 3 } else { 0 });
                }
                InferOutcome::Unique(inferred) => {
                    let lookup = inferred.fqdn.trim_start_matches('.');
                    if let Some(lazy) = &mut desc_ctx.lazy {
                        lazy.get_message(lookup)
                            .map_err(|e| format!("loading inferred type '{lookup}': {e}"))?;
                    }
                    let infer_desc = resolve_root_desc(desc_ctx, lookup)?;
                    let header = DecodeHeader::set(Some(f), Some(&inferred));
                    let _ext_guard = install_loaders(desc_ctx);
                    let out = process(&data, true, Some(&infer_desc), decode_opts.clone());
                    clear_any_loader();
                    drop(header);
                    write_output(&out?, output.as_deref())?;
                    return Ok(());
                }
            }
        }

        let header = DecodeHeader::set(Some(f), None);
        let _ext_guard = install_loaders(desc_ctx);
        let out = process(&data, true, root_desc.as_ref(), decode_opts.clone());
        clear_any_loader();
        drop(header);
        write_output(&out?, output.as_deref())?;
        return Ok(());
    }

    // Batch mode.
    if !in_place && output_root.is_none() {
        return Err("multiple input files require --in-place (-i) or --out-dir (-O)".into());
    }

    if auto_infer {
        return run_batch_infer(
            all_files,
            decode_opts,
            &BatchInferOpts {
                scoring_opts,
                min_score,
                detailed_score,
                strict,
                roots: opts.roots,
            },
            in_place,
            output_root,
            desc_ctx,
        );
    }

    run_batch(
        all_files,
        true,
        root_desc.as_ref(),
        decode_opts,
        in_place,
        output_root,
    )
}

/// Spec 0542 S4: `--in-place` would replace the whole file with the decode
/// of one range.
const IN_PLACE_RANGE: &str = "--in-place would replace the whole file with one range's decode";

// ── encode handler ────────────────────────────────────────────────────────────

fn run_encode(
    in_place: bool,
    output: &Option<PathBuf>,
    output_root: Option<&PathBuf>,
    input_root: &Option<PathBuf>,
    paths: &[String],
) -> Result<(), String> {
    let base = input_root
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    if paths.is_empty() {
        if in_place {
            return Err("--in-place cannot be used with stdin input".into());
        }
        if output_root.is_some() {
            return Err("--out-dir cannot be used with stdin input".into());
        }
        let mut data = Vec::new();
        io::stdin()
            .read_to_end(&mut data)
            .map_err(|e| format!("reading stdin: {}", e))?;
        let out = process(&data, false, None, RenderOpts::default())?;
        write_output(&out, output.as_deref())?;
        return Ok(());
    }

    let all_files = expand_all_paths(paths, &base)?;
    // Spec 0542 N3.
    refuse_ranges(
        &all_files,
        "encode reads text: a range applies to a binary input",
    )?;

    if all_files.len() == 1 && !in_place && output_root.is_none() {
        let f = &all_files[0];
        let data = f
            .read()
            .map_err(|e| format!("reading '{}': {}", f.label(), e))?;
        let out = process(&data, false, None, RenderOpts::default())?;
        write_output(&out, output.as_deref())?;
        return Ok(());
    }

    if !in_place && output_root.is_none() {
        return Err("multiple input files require --in-place (-i) or --out-dir (-O)".into());
    }

    run_batch(
        all_files,
        false,
        None,
        RenderOpts::default(),
        in_place,
        output_root,
    )
}

// ── list-schemas handler ──────────────────────────────────────────────────────

fn run_list_schemas(
    graph: &LoadedGraph,
    listing: &Listing<'_>,
    assume_binary: bool,
    scoring_opts: &ScoringOpts,
    input_root: &Option<PathBuf>,
    paths: &[String],
) -> Result<(), String> {
    let base = input_root
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    let mut out = Stdout::lock();

    // Called rather than closed over: the result borrows its argument in the
    // pass-through case, and a closure's return type cannot name the lifetime
    // of its own parameter.
    fn read_data(raw: &[u8], assume_binary: bool) -> Result<Cow<'_, [u8]>, String> {
        let opts = RenderOpts {
            assume_binary,
            include_annotations: false,
            indent: 1,
            expand_any: false,
            ..RenderOpts::default()
        };
        render_as_bytes(raw, opts)
            .map_err(|e: CodecError| format!("encoding prototext to binary: {}", e))
    }

    if paths.is_empty() {
        let mut data = Vec::new();
        io::stdin()
            .read_to_end(&mut data)
            .map_err(|e| format!("reading stdin: {}", e))?;
        let binary = read_data(&data, assume_binary)?;
        return list_schemas_one(&binary, graph, "<stdin>", listing, scoring_opts, &mut out);
    }

    let all_files = expand_all_paths(paths, &base)?;
    for f in &all_files {
        let data = f
            .read()
            .map_err(|e| format!("reading '{}': {}", f.label(), e))?;
        let binary = read_data(&data, assume_binary)?;
        let label = f.label();
        list_schemas_one(&binary, graph, &label, listing, scoring_opts, &mut out)?;
    }
    Ok(())
}

// ── score handler ─────────────────────────────────────────────────────────────

fn run_score(
    graph: &LoadedGraph,
    type_name: &str,
    assume_binary: bool,
    scoring_opts: &ScoringOpts,
    input_root: &Option<PathBuf>,
    paths: &[String],
) -> Result<(), String> {
    let base = input_root
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    /// The score breakdown, reported in increasing order of suspicion
    /// (spec 0178 S4). `serde` emits the fields in declaration order, so this
    /// is also the YAML key order.
    #[derive(Serialize)]
    struct Breakdown {
        score: i64,
        matches: u64,
        unknowns: u64,
        out_of_range: u64,
        non_canonical: u64,
        mismatches: u64,
        /// Number of frames cut mid-stream (spec 0310, spec 0347).
        truncated: u64,
        /// Records whose encoding contradicts their declared packing
        /// (spec 0371).
        packing: u64,
    }

    #[derive(Serialize)]
    #[serde(untagged)]
    enum ScoreEntry {
        Scored {
            path: String,
            #[serde(flatten)]
            breakdown: Breakdown,
        },
        Vetoed {
            path: String,
            vetoed: bool,
        },
    }

    // Returns the veto flag separately from the breakdown: a vetoed candidate
    // reports only `vetoed: true`, so its counters are never read.
    let score_input = |data: &[u8]| -> Result<(bool, Breakdown), String> {
        let binary = render_as_bytes(
            data,
            RenderOpts {
                assume_binary,
                include_annotations: false,
                indent: 1,
                expand_any: false,
                ..RenderOpts::default()
            },
        )
        .map_err(|e: CodecError| format!("encoding prototext to binary: {}", e))?;
        let result = score_one(&binary, type_name, graph, scoring_opts)
            .ok_or_else(|| format!("type '{}' not found in scoring graph", type_name))?;
        Ok((
            result.vetoed,
            Breakdown {
                score: result.score(),
                matches: result.matches,
                unknowns: result.unknowns,
                out_of_range: result.out_of_range,
                non_canonical: result.non_canonical,
                mismatches: result.mismatches,
                truncated: result.truncated,
                packing: result.packing,
            },
        ))
    };

    let entry = |path: String, (vetoed, breakdown): (bool, Breakdown)| {
        if vetoed {
            ScoreEntry::Vetoed { path, vetoed: true }
        } else {
            ScoreEntry::Scored { path, breakdown }
        }
    };

    let mut entries: Vec<ScoreEntry> = Vec::new();

    if paths.is_empty() {
        let mut data = Vec::new();
        io::stdin()
            .read_to_end(&mut data)
            .map_err(|e| format!("reading stdin: {}", e))?;
        entries.push(entry("<stdin>".into(), score_input(&data)?));
    } else {
        let all_files = expand_all_paths(paths, &base)?;
        for f in &all_files {
            let data = f
                .read()
                .map_err(|e| format!("reading '{}': {}", f.label(), e))?;
            let label = f.label();
            entries.push(entry(label, score_input(&data)?));
        }
    }

    let yaml = serde_yaml::to_string(&entries).map_err(|e| format!("serializing YAML: {}", e))?;
    Stdout::lock()
        .write_all(yaml.as_bytes())
        .map_err(|e| format!("writing stdout: {}", e))
}

/// `prototext is-canonical` (spec 0396): a per-file canonical/anomalous
/// verdict with per-kind counts, and an exit status (0 all canonical, 1 any
/// anomalous, 2 operational error).
///
/// Type resolution follows `decode` (spec 0396 S4): an explicit `--type`,
/// else inference when a DB-backed descriptor is present, else raw — raw
/// being enough for the wire-level anomalies and needing no schema.
fn run_is_canonical(
    desc_ctx: &mut DescriptorContext,
    type_name: Option<&str>,
    assume_binary: bool,
    input_root: &Option<PathBuf>,
    paths: &[String],
) -> Result<(), String> {
    use crate::is_canonical::FileReport;

    let base = input_root
        .clone()
        .unwrap_or_else(|| std::env::current_dir().unwrap_or_else(|_| PathBuf::from(".")));

    // Render with annotations on and a type in force when there is one.
    let opts = |assume_binary: bool| RenderOpts {
        assume_binary,
        include_annotations: true,
        ..RenderOpts::default()
    };

    // One descriptor for every file: an explicit --type, else inference is
    // per-file (it depends on the bytes), else None (raw).
    let fixed_desc = match type_name {
        Some(t) => Some(resolve_root_desc(desc_ctx, t.trim_start_matches('.'))?),
        None => None,
    };
    // Inference runs per file (it depends on the bytes), only when no
    // --type was given and a DB-backed descriptor is present.
    let infer = type_name.is_none() && desc_ctx.graph.is_some();
    let scoring_opts = ScoringOpts {
        end_undeclared: true,
        ..Default::default()
    };

    let render_one = |desc_ctx: &mut DescriptorContext, data: &[u8]| -> Result<String, String> {
        // Per-file inferred type, when inference is in play. The graph is
        // borrowed only to score; the lookup then goes through the pool.
        let inferred = if infer {
            let lookup = desc_ctx.graph.as_ref().and_then(|g| {
                match infer_type(data, g, &scoring_opts, MinScore::default(), None) {
                    Ok(InferOutcome::Unique(t)) => Some(t.fqdn.trim_start_matches('.').to_string()),
                    // Ambiguous, below threshold, or an error: fall back to raw,
                    // the honest answer when no single type is clear.
                    _ => None,
                }
            });
            lookup.and_then(|l| {
                if let Some(lazy) = &mut desc_ctx.lazy {
                    let _ = lazy.get_message(&l);
                }
                desc_ctx.pool().get_message_by_name(&l)
            })
        } else {
            None
        };
        let desc = fixed_desc.as_ref().or(inferred.as_ref());
        let guard = install_loaders(desc_ctx);
        let rendered =
            render_as_text(data, desc, opts(assume_binary)).map_err(|e| format!("rendering: {e}"));
        drop(guard);
        clear_any_loader();
        rendered.map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
    };

    let mut any_anomalous = false;

    if paths.is_empty() {
        use std::io::Read;
        let mut data = Vec::new();
        std::io::stdin()
            .read_to_end(&mut data)
            .map_err(|e| format!("reading stdin: {e}"))?;
        let annotated = match render_one(desc_ctx, &data) {
            Ok(a) => a,
            Err(e) => {
                eprintln!("error: {e}");
                std::process::exit(2);
            }
        };
        let report = FileReport::from_annotated("<stdin>".into(), &annotated);
        outln!("{}", report.render());
        any_anomalous = report.anomalous();
    } else {
        // Expand directly (not via expand_all_paths, which exits 1): an
        // unreadable or missing path is an operational error, exit 2 (S5).
        let mut all_files: Vec<InputFile> = Vec::new();
        for raw in paths {
            match expand_path(raw, &base) {
                Ok(files) => all_files.extend(files),
                Err(e) => {
                    eprintln!("error: {e}");
                    std::process::exit(2);
                }
            }
        }
        for f in &all_files {
            let path = f.label();
            let data = match f.read() {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("error: reading '{path}': {e}");
                    std::process::exit(2);
                }
            };
            let annotated = match render_one(desc_ctx, &data) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("error: {path}: {e}");
                    std::process::exit(2);
                }
            };
            let report = FileReport::from_annotated(path, &annotated);
            outln!("{}", report.render());
            any_anomalous |= report.anomalous();
        }
    }

    if any_anomalous {
        std::process::exit(1);
    }
    Ok(())
}

// ── inference failure reporter ────────────────────────────────────────────────

/// Stateful reporter that prints a single heading on the first failure, then
/// emits each entry on-the-go as it is discovered.
///
/// Output format:
/// ```text
/// warning: type inference issues:
/// - path: foo.pb
///   types:
///   - TypeA
///   - TypeB
/// - path: bar.pb
///   types: []
///   error: all entries vetoed
/// ```
struct InferFailureReporter {
    heading_printed: bool,
    had_hard_error: bool,
    had_warning: bool,
}

impl InferFailureReporter {
    fn new() -> Self {
        Self {
            heading_printed: false,
            had_hard_error: false,
            had_warning: false,
        }
    }

    fn report_ambiguous(&mut self, path: &str, tied: &[InferredType], detailed_score: bool) {
        self.ensure_heading();
        self.had_warning = true;
        let mut stderr = io::stderr();
        let _ = writeln!(stderr, "- path: {path}");
        let _ = writeln!(stderr, "  types:");
        for t in tied {
            write_type_entry(&mut stderr, "  ", t, detailed_score);
        }
    }

    /// An untied winner below `--min-score` (spec 0389 S4): listed like an
    /// ambiguous file's one candidate, with the floor it missed.
    fn report_below_threshold(
        &mut self,
        path: &str,
        best: &InferredType,
        threshold: MinScore,
        detailed_score: bool,
    ) {
        self.ensure_heading();
        self.had_warning = true;
        let mut stderr = io::stderr();
        let _ = writeln!(stderr, "- path: {path}");
        let _ = writeln!(stderr, "  below_min_score: {threshold}");
        let _ = writeln!(stderr, "  types:");
        write_type_entry(&mut stderr, "  ", best, detailed_score);
    }

    fn report_error(&mut self, path: &str, error: &str) {
        self.ensure_heading();
        self.had_hard_error = true;
        eprintln!("- path: {path}");
        eprintln!("  types: []");
        eprintln!("  error: {error}");
    }

    fn ensure_heading(&mut self) {
        if !self.heading_printed {
            eprintln!("warning: type inference issues:");
            self.heading_printed = true;
        }
    }

    /// Compute the appropriate exit code.
    /// - 0: no failures, or warnings without --strict
    /// - 1: hard errors, or warnings with --strict
    fn exit_code(&self, strict: bool) -> i32 {
        if self.had_hard_error {
            1
        } else if self.had_warning && strict {
            3
        } else {
            0
        }
    }
}

// ── batch auto-infer ──────────────────────────────────────────────────────────

struct BatchInferOpts<'a> {
    scoring_opts: &'a ScoringOpts,
    min_score: MinScore,
    detailed_score: bool,
    strict: bool,
    roots: Option<&'a [u32]>,
}

fn run_batch_infer(
    all_files: Vec<InputFile>,
    opts: RenderOpts,
    infer: &BatchInferOpts<'_>,
    in_place: bool,
    output_root: Option<&PathBuf>,
    desc_ctx: &mut DescriptorContext,
) -> Result<(), String> {
    // Detect output collisions eagerly.
    {
        let mut seen: HashMap<PathBuf, PathBuf> = HashMap::new();
        for f in &all_files {
            let out_path = output_path_for(f, in_place, output_root);
            if let Some(prev_abs) = seen.get(&out_path) {
                return Err(format!(
                    "output collision: '{}' and '{}' both map to '{}'",
                    prev_abs.display(),
                    f.abs.display(),
                    out_path.display()
                ));
            }
            seen.insert(out_path, f.abs.clone());
        }
    }

    let graph = desc_ctx.graph.as_ref().unwrap(); // guaranteed by caller

    // First pass: read + infer every file.
    // Failures are reported on-the-go; successes are collected with their data
    // so the second pass can use &mut desc_ctx without re-reading.
    let mut reporter = InferFailureReporter::new();
    let mut successes: Vec<(InputFile, Vec<u8>, InferredType)> = Vec::new();

    for f in all_files {
        let data = match f.read() {
            Ok(d) => d,
            Err(e) => {
                reporter.report_error(&f.label(), &e.to_string());
                continue;
            }
        };
        match infer_type(
            &data,
            graph,
            infer.scoring_opts,
            infer.min_score,
            infer.roots,
        ) {
            Err(e) => reporter.report_error(&f.label(), &e),
            Ok(InferOutcome::Ambiguous(tied)) => {
                reporter.report_ambiguous(&f.label(), &tied, infer.detailed_score)
            }
            Ok(InferOutcome::BelowThreshold { best, threshold }) => {
                reporter.report_below_threshold(&f.label(), &best, threshold, infer.detailed_score)
            }
            Ok(InferOutcome::Unique(inferred)) => successes.push((f, data, inferred)),
        }
    }

    // Second pass: process successful files (needs &mut desc_ctx for lazy loading).
    let mut had_hard_error = false;
    for (f, data, inferred) in &successes {
        let lookup = inferred.fqdn.trim_start_matches('.');
        let root_desc = match (|| {
            if let Some(lazy) = &mut desc_ctx.lazy {
                lazy.get_message(lookup)
                    .map_err(|e| format!("loading inferred type '{lookup}': {e}"))?;
            }
            resolve_root_desc(desc_ctx, lookup)
        })() {
            Ok(d) => d,
            Err(e) => {
                eprintln!("error: '{}': {}", f.label(), e);
                had_hard_error = true;
                continue;
            }
        };
        let header = DecodeHeader::set(Some(f), Some(inferred));
        let _ext_guard = install_loaders(desc_ctx);
        let raw_out = process(data, true, Some(&root_desc), opts.clone());
        clear_any_loader();
        drop(header);
        let raw_out = match raw_out {
            Ok(o) => o,
            Err(e) => {
                eprintln!("error: '{}': {}", f.label(), e);
                had_hard_error = true;
                continue;
            }
        };
        let dest = output_path_for(f, in_place, output_root);
        if let Err(e) = write_output(&raw_out, Some(&dest)) {
            eprintln!("error: {}", e);
            had_hard_error = true;
        }
    }

    let code = if had_hard_error {
        1
    } else {
        reporter.exit_code(infer.strict)
    };
    if code != 0 {
        std::process::exit(code);
    }
    Ok(())
}

// ── batch helper ──────────────────────────────────────────────────────────────

fn run_batch(
    all_files: Vec<InputFile>,
    decode: bool,
    root_desc: Option<&Message>,
    opts: RenderOpts,
    in_place: bool,
    output_root: Option<&PathBuf>,
) -> Result<(), String> {
    // Detect output collisions eagerly.
    {
        let mut seen: HashMap<PathBuf, PathBuf> = HashMap::new();
        for f in &all_files {
            let out_path = output_path_for(f, in_place, output_root);
            if let Some(prev_abs) = seen.get(&out_path) {
                return Err(format!(
                    "output collision: '{}' and '{}' both map to '{}'",
                    prev_abs.display(),
                    f.abs.display(),
                    out_path.display()
                ));
            }
            seen.insert(out_path, f.abs.clone());
        }
    }

    // In-place: sponge semantics — read all files before writing any.
    let file_data: Vec<(InputFile, Option<Vec<u8>>)> = if in_place {
        let mut v = Vec::with_capacity(all_files.len());
        for f in all_files {
            let data = f
                .read()
                .map_err(|e| format!("reading '{}': {}", f.label(), e))?;
            v.push((f, Some(data)));
        }
        v
    } else {
        all_files.into_iter().map(|f| (f, None)).collect()
    };

    let mut had_error = false;
    for (f, preread) in file_data {
        let data: Vec<u8> = if let Some(d) = preread {
            d
        } else {
            match f.read() {
                Ok(d) => d,
                Err(e) => {
                    eprintln!("error: reading '{}': {}", f.label(), e);
                    had_error = true;
                    continue;
                }
            }
        };

        let dest = output_path_for(&f, in_place, output_root);
        let header = decode.then(|| DecodeHeader::set(Some(&f), None));
        let out = process(&data, decode, root_desc, opts.clone());
        drop(header);
        match out {
            Ok(out) => {
                if let Err(e) = write_output(&out, Some(&dest)) {
                    eprintln!("error: {}", e);
                    had_error = true;
                }
            }
            Err(e) => {
                eprintln!("error: '{}': {}", f.label(), e);
                had_error = true;
            }
        }
    }

    if had_error {
        std::process::exit(1);
    }
    Ok(())
}

// ── Path expansion helper ─────────────────────────────────────────────────────

fn expand_all_paths(paths: &[String], base: &Path) -> Result<Vec<InputFile>, String> {
    let mut all_files: Vec<InputFile> = Vec::new();
    let mut expand_errors: Vec<String> = Vec::new();

    for raw in paths {
        match expand_path(raw, base) {
            Ok(files) => all_files.extend(files),
            Err(e) => expand_errors.push(e),
        }
    }

    if !expand_errors.is_empty() {
        for e in &expand_errors {
            eprintln!("error: {}", e);
        }
        std::process::exit(1);
    }

    Ok(all_files)
}

#[cfg(test)]
mod tests {
    use super::*;
    use clap::Parser;
    use prototext_graph::build_scoring_graph::build_from_strings;

    /// A one-message scoring graph, built in memory: `Msg { uint64 = 1 }`.
    fn one_entry_graph() -> LoadedGraph {
        let yaml = "entries:\n- Msg\nmessages:\n  Msg:\n    fields:\n    - number: 1\n      \
                    type: uint64\n"
            .to_string();
        let (bytes, _, _) =
            build_from_strings(&[yaml], false, false, |_, _| {}).expect("test graph must build");
        LoadedGraph::from_static_bytes(Box::leak(bytes.into_boxed_slice()))
            .expect("test graph must load")
    }

    fn opts() -> ScoringOpts {
        ScoringOpts {
            end_undeclared: true,
            ..Default::default()
        }
    }

    /// Field 1 as a varint: what `Msg` declares, so a positive score.
    const MATCHING: &[u8] = &[0x08, 0x05];
    /// Field 1, then fields 2 and 3, which `Msg` does not declare: two
    /// unknowns (−10 each) outweigh the one match, so a negative score
    /// without a veto (a wire-type mismatch would veto `Msg` outright).
    const UNDECLARED: &[u8] = &[0x08, 0x05, 0x10, 0x01, 0x18, 0x01];

    /// Spec 0389 test plan 4: an untied winner below the floor is
    /// `BelowThreshold`, and the same winner is used when the floor allows it.
    #[test]
    fn a_winner_below_the_floor_is_not_used() {
        let graph = one_entry_graph();
        let score = match infer_type(UNDECLARED, &graph, &opts(), MinScore::Any, None).unwrap() {
            InferOutcome::Unique(t) => t.score,
            _ => panic!("with no floor, the one candidate wins"),
        };
        assert!(score < 0, "the mismatch must score below zero, got {score}");
        match infer_type(UNDECLARED, &graph, &opts(), MinScore::default(), None).unwrap() {
            InferOutcome::BelowThreshold { best, threshold } => {
                assert_eq!(best.fqdn.trim_start_matches('.'), "Msg");
                assert_eq!(best.score, score);
                assert_eq!(threshold, MinScore::AtLeast(0));
            }
            _ => panic!("below the default floor of 0, the winner is not used"),
        }
        assert!(matches!(
            infer_type(UNDECLARED, &graph, &opts(), MinScore::AtLeast(score), None).unwrap(),
            InferOutcome::Unique(_)
        ));
        assert!(matches!(
            infer_type(MATCHING, &graph, &opts(), MinScore::default(), None).unwrap(),
            InferOutcome::Unique(_)
        ));
    }

    /// Spec 0389 test plan 5: `--min-score` takes negative integers, in
    /// both spellings, and `any`; anything else is refused.
    #[test]
    fn min_score_parses_negative_numbers_and_any() {
        let parse = |args: &[&str]| -> Result<MinScore, String> {
            let mut argv = vec!["prototext", "decode"];
            argv.extend_from_slice(args);
            argv.push("x.pb");
            match crate::Cli::try_parse_from(argv)
                .map_err(|e| e.to_string())?
                .command
            {
                crate::Command::Decode { min_score, .. } => Ok(min_score),
                _ => unreachable!(),
            }
        };
        assert_eq!(parse(&["--min-score", "-100"]), Ok(MinScore::AtLeast(-100)));
        assert_eq!(parse(&["--min-score=-100"]), Ok(MinScore::AtLeast(-100)));
        assert_eq!(parse(&["--min-score", "any"]), Ok(MinScore::Any));
        assert!(parse(&["--min-score", "abc"]).is_err());
    }

    fn inferred(packing: u64) -> InferredType {
        InferredType {
            fqdn: "p.M".to_string(),
            score: 5,
            matches: 229,
            unknowns: 0,
            out_of_range: 0,
            non_canonical: 0,
            mismatches: 0,
            truncated: 0,
            packing,
        }
    }

    /// Spec 0371 test plan 7: the header names the `packing` charge when
    /// there is one, and stays as it was when there is none.
    #[test]
    fn the_score_header_shows_packing() {
        assert_eq!(
            inferred_header(&inferred(224)),
            "# Type: p.M\n# Score: 5  (matched: 229, packing: 224)\n\n"
        );
        assert_eq!(
            inferred_header(&inferred(0)),
            "# Type: p.M\n# Score: 5  (matched: 229)\n\n"
        );
    }

    /// Spec 0371 test plan 7: `--detailed-score` lists `packing`.
    #[test]
    fn the_detailed_score_lists_packing() {
        let mut out = Vec::new();
        write_type_entry(&mut out, "", &inferred(3), true);
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("  packing: 3\n"), "{text}");
    }
}
