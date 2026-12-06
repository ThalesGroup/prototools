// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The Findings sweep without a terminal (spec 0543 S13-S14): every node of
//! a message whose bytes another type fits better (Mismatch) or as well
//! (Tie), the rule protolens' heat cues show (specs 0138, 0154, 0331).
//!
//! What defines a finding lives here, for protolens (its TUI and its
//! `findings` command) and for `prototools-mcp`: which nodes are asked,
//! the range scored, the ranking, the classification. What schedules the
//! TUI's work (its sharded sweep, its seating on the fast cores, its
//! caches) stays in protolens: a batch here is divided by node instead.

pub mod fields;

use std::cmp::Ordering;
use std::collections::HashMap;
use std::ops::{Range, RangeInclusive};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering as AtomicOrdering};
use std::sync::Mutex;
use std::thread;
use std::time::Instant;

use prototext_core::helpers::{
    parse_varint, parse_wiretag, write_tag, WT_END_GROUP, WT_LEN, WT_START_GROUP,
};
use prototext_core::schema::Message;
use prototext_core::serialize::render_text::{
    decode_and_render_indexed, DecodeRenderOpts, FqdnTable, IndexedRender, NodeKind, NodeSpan,
    NO_PACKED_RECORD,
};
use prototext_core::CodecError;
use prototext_graph::build_scoring_graph::serial::ArchivedCompiledGraph;
use prototext_graph::score::{score_subset, ScoringOpts};

/// Stack reservation for any thread that runs the scoring walk (spec 0180
/// S4, 0217 S5): depth × frame, where depth is bounded only by
/// `MAX_WIRE_DEPTH` (1000) and a frame of `score_message_multi` is about
/// 590 B in release. 16 MiB is a ~28× margin. protolens' sweep uses this
/// same constant.
pub const SCORING_THREAD_STACK_SIZE: usize = 16 * 1024 * 1024;

/// How the candidates of one range are ranked: higher score first, then
/// the lexicographically smaller name (spec 0217 S3). A total order, which
/// is what lets a ranking assembled from parts equal a whole sweep's.
pub fn candidate_order(a: &(String, i64), b: &(String, i64)) -> Ordering {
    b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0))
}

/// A range's candidates: `(type, score)`, vetoed ones dropped, in
/// [`candidate_order`].
pub type Ranking = Vec<(String, i64)>;

/// What the rule needs of a range's ranked candidates (spec 0151 G1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stats {
    /// `None` when every candidate is vetoed: a real answer, not "not
    /// scored".
    pub best_score: Option<i64>,
    /// How many candidates share `best_score`; `0` when it is `None`.
    pub best_count: usize,
}

/// [`Stats`] of a list ranked by [`candidate_order`], vetoed entries
/// already dropped.
pub fn stats(ranked: &[(String, i64)]) -> Stats {
    let Some(&(_, best)) = ranked.first() else {
        return Stats {
            best_score: None,
            best_count: 0,
        };
    };
    Stats {
        best_score: Some(best),
        best_count: ranked.iter().filter(|(_, s)| *s == best).count(),
    }
}

/// A range's answer under the rule (spec 0154 G6, 0331).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Another type fits strictly better, or the current type is vetoed or
    /// absent (`current: None`).
    Mismatch { current: Option<i64>, best: i64 },
    /// The current type is a best fit, and `tie_count` types share it.
    Tie { tie_count: usize, score: i64 },
    /// No finding: the current type is the unique best fit (`Some`), or
    /// every candidate is vetoed (`None`).
    Settled { score: Option<i64> },
}

/// The rule: `best` from the range's ranking, `current` the current type's
/// own score on it (`None`: vetoed, or no type).
pub fn classify(best: Stats, current: Option<i64>) -> Verdict {
    let Some(best_score) = best.best_score else {
        return Verdict::Settled { score: None };
    };
    match current {
        None => Verdict::Mismatch {
            current: None,
            best: best_score,
        },
        Some(c) if c < best_score => Verdict::Mismatch {
            current: Some(c),
            best: best_score,
        },
        Some(c) if c == best_score && best.best_count > 1 => Verdict::Tie {
            tie_count: best.best_count,
            score: best_score,
        },
        Some(c) => Verdict::Settled { score: Some(c) },
    }
}

/// The bytes a node's type is scored over: its payload, the tag and length
/// prefix (or a group's end tag) stripped. `raw` is the node's whole
/// record in `buf`.
pub fn payload_range(buf: &[u8], raw: Range<usize>) -> Range<usize> {
    let tag = parse_wiretag(buf, raw.start);
    let Some(wtype) = tag.wtype else {
        return raw;
    };
    if wtype == WT_LEN {
        let len = parse_varint(buf, tag.next_pos);
        if len.varint.is_some() {
            return len.next_pos..raw.end;
        }
    }
    if wtype == WT_START_GROUP {
        // A field number out of range would encode a different end tag
        // (write_tag takes a u32), and cut the group at the wrong byte.
        if let (Some(field_number), None) = (tag.wfield, tag.wfield_oor) {
            let mut end_tag = Vec::new();
            write_tag(field_number as u32, WT_END_GROUP, &mut end_tag);
            let end = raw.end.saturating_sub(end_tag.len()).max(tag.next_pos);
            return tag.next_pos..end;
        }
    }
    tag.next_pos..raw.end
}

/// Whether a range is scored as cut (spec 0310 S7): it ends where the
/// bytes do, so its end may be where the bytes ran out rather than where a
/// length said.
pub fn ends_where_the_bytes_end(range: &Range<usize>, len: usize) -> bool {
    range.end >= len
}

/// One step of a path: a field number, and which occurrence of it among
/// its siblings, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Step {
    pub number: u32,
    pub occurrence: u32,
    /// The field occurs more than once among its siblings, so the path
    /// writes `[occurrence]`.
    pub several: bool,
}

/// A path in field numbers (spec 0543 S5): `3[2]/1`. An occurrence is
/// written when the field occurs more than once; `3` is `3[0]`.
pub fn path_string(path: &[Step]) -> String {
    let mut out = String::new();
    for (i, step) in path.iter().enumerate() {
        if i > 0 {
            out.push('/');
        }
        out.push_str(&step.number.to_string());
        if step.several {
            out.push_str(&format!("[{}]", step.occurrence));
        }
    }
    out
}

/// Parses [`path_string`]'s syntax into `(number, occurrence)` pairs.
pub fn parse_path(text: &str) -> Result<Vec<(u32, u32)>, String> {
    let bad = |why: &str| format!("not a field path: {text:?}: {why}");
    if text.is_empty() {
        return Ok(Vec::new());
    }
    text.split('/')
        .map(|step| {
            let (number, occurrence) = match step.split_once('[') {
                Some((n, rest)) => {
                    let i = rest.strip_suffix(']').ok_or_else(|| bad("an unclosed ["))?;
                    (n, i.parse::<u32>().map_err(|_| bad("an occurrence"))?)
                }
                None => (step, 0),
            };
            let number = number
                .parse::<u32>()
                .ok()
                .filter(|&n| n > 0)
                .ok_or_else(|| bad("a field number"))?;
            Ok((number, occurrence))
        })
        .collect()
}

/// One node of a decoded message, as the sweep sees it.
#[derive(Clone, Debug)]
pub struct Node {
    pub path: Vec<Step>,
    /// The whole record (tag included) in the decoded buffer.
    pub raw: Range<usize>,
    /// What is scored: [`payload_range`] of `raw`.
    pub payload: Range<usize>,
    /// The type it was decoded as, `None` for an unknown field.
    pub current_type: Option<String>,
    /// Its depth: 0 for the message's own fields.
    pub depth: usize,
    /// Whether it is swept: length-delimited or a group.
    pub swept: bool,
    /// Its kind as the renderer read it.
    pub kind: NodeKind,
    /// The wire type of its tag.
    pub wire_type: u32,
}

/// Renders `buf` as `root` with the spans the sweep reads: Any and
/// MessageSet left as ordinary fields, as protolens does (spec 0120), so
/// that every field has a real span. The caller installs its extension
/// loader around the call if it has one.
pub fn render(
    buf: &[u8],
    root: Option<&Message>,
) -> Result<(IndexedRender, FqdnTable), CodecError> {
    let mut fqdns = FqdnTable::new();
    let rendered = decode_and_render_indexed(
        buf,
        root,
        &mut fqdns,
        DecodeRenderOpts {
            annotations: false,
            expand_any: false,
            expand_message_set: false,
            ..DecodeRenderOpts::default()
        },
    )?;
    Ok((rendered, fqdns))
}

/// A node of a render and the nodes under it, in document order.
#[derive(Clone, Debug)]
pub struct Tree {
    /// Its index in the render's spans.
    pub span: usize,
    pub children: Vec<Tree>,
}

/// The tree of a render's spans: its top-level nodes. Spans come in
/// post-order with their level, so a span's children are the spans before
/// it, not yet claimed, one level deeper.
pub fn tree(spans: &[NodeSpan]) -> Vec<Tree> {
    let mut stack: Vec<(u16, Tree)> = Vec::new();
    for (i, span) in spans.iter().enumerate() {
        let mut children = Vec::new();
        while stack.last().is_some_and(|(level, _)| *level > span.level) {
            children.push(stack.pop().expect("checked").1);
        }
        children.reverse();
        stack.push((span.level, Tree { span: i, children }));
    }
    stack.into_iter().map(|(_, t)| t).collect()
}

/// The nodes of a render of `buf`, outermost first then by offset (spec
/// 0543 S14). A node is swept when it is length-delimited or a group: the
/// nodes protolens' TUI gives a heat cue, declared strings included.
///
/// [`tree`] rebuilds the tree from the spans.
/// Virtual wrapper nodes (field number 0) and the elements of packed runs
/// have no field path of their own and are left out with what is under
/// them.
pub fn nodes(spans: &[NodeSpan], fqdns: &FqdnTable, buf: &[u8]) -> Vec<Node> {
    let top = tree(spans);

    let mut out = Vec::new();
    // Breadth-first: outermost first, each level in document order.
    let mut level: Vec<(Vec<Step>, Vec<Tree>)> = vec![(Vec::new(), top)];
    let mut depth = 0;
    while !level.is_empty() {
        let mut next = Vec::new();
        for (path, siblings) in level {
            let mut counts: HashMap<u32, u32> = HashMap::new();
            for b in &siblings {
                *counts.entry(spans[b.span].field_number).or_default() += 1;
            }
            let mut seen: HashMap<u32, u32> = HashMap::new();
            for b in siblings {
                let span = &spans[b.span];
                let number = span.field_number;
                if number == 0 || span.packed_record_start != NO_PACKED_RECORD {
                    continue;
                }
                let occurrence = seen.entry(number).or_default();
                let step = Step {
                    number,
                    occurrence: *occurrence,
                    several: counts[&number] > 1,
                };
                *occurrence += 1;
                let mut node_path = path.clone();
                node_path.push(step);
                let raw = span.raw_range.start as usize..span.raw_range.end as usize;
                let wire_type = u32::from(span.wire_type());
                let current_type = fqdns.get(span.type_fqdn).map(str::to_string);
                let swept = matches!(wire_type, WT_LEN | WT_START_GROUP);
                out.push(Node {
                    path: node_path.clone(),
                    payload: payload_range(buf, raw.clone()),
                    raw,
                    current_type,
                    depth,
                    swept,
                    kind: span.kind,
                    wire_type,
                });
                if !b.children.is_empty() {
                    next.push((node_path, b.children));
                }
            }
        }
        level = next;
        depth += 1;
    }
    out
}

/// Which nodes a sweep asks (spec 0547 S5, S7): those under `field` (a
/// path from [`parse_path`]), and of them, only those whose payload is
/// within `len` bytes are swept. An error when no node is under `field`.
pub fn select(
    nodes: &mut Vec<Node>,
    field: Option<&[(u32, u32)]>,
    len: RangeInclusive<usize>,
) -> Result<(), String> {
    if let Some(only) = field {
        nodes.retain(|n| {
            n.path.len() >= only.len()
                && n.path.iter().zip(only).all(|(s, &(number, occurrence))| {
                    s.number == number && s.occurrence == occurrence
                })
        });
        if nodes.is_empty() {
            return Err("no such field".to_string());
        }
    }
    for n in nodes.iter_mut() {
        n.swept &= len.contains(&n.payload.len());
    }
    Ok(())
}

/// A kind of finding, to list only that kind (spec 0547 S6).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FindingKind {
    Mismatch,
    Tie,
}

impl FindingKind {
    pub fn parse(text: &str) -> Result<FindingKind, String> {
        match text {
            "mismatch" => Ok(FindingKind::Mismatch),
            "tie" => Ok(FindingKind::Tie),
            _ => Err(format!("not a kind of finding: {text:?} (mismatch or tie)")),
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            FindingKind::Mismatch => "mismatch",
            FindingKind::Tie => "tie",
        }
    }

    /// A verdict's kind; `None` for a settled node, which is no finding.
    pub fn of(verdict: &Verdict) -> Option<FindingKind> {
        match verdict {
            Verdict::Mismatch { .. } => Some(FindingKind::Mismatch),
            Verdict::Tie { .. } => Some(FindingKind::Tie),
            Verdict::Settled { .. } => None,
        }
    }
}

impl Finding {
    /// As the server and `protolens findings` give it (spec 0543 S14),
    /// without its file range, which the caller knows.
    pub fn json(&self) -> serde_json::Value {
        let (kind, current_score) = match self.verdict {
            Verdict::Mismatch { current, .. } => ("mismatch", current),
            Verdict::Tie { score, .. } => ("tie", Some(score)),
            Verdict::Settled { .. } => unreachable!("a finding is never settled"),
        };
        serde_json::json!({
            "path": self.path,
            "at": [self.at.start, self.at.end],
            "kind": kind,
            "current_type": self.current_type,
            "current_score": current_score,
            "best_types": self.best_types,
            "best_score": self.best_score,
            "tie_count": self.tie_count,
        })
    }
}

/// Keeps the findings of `kind` only, every finding when `None`: the
/// answer is shortened, not the work (spec 0547 N2).
pub fn keep_kind(findings: &mut Vec<Finding>, kind: Option<FindingKind>) {
    if let Some(kind) = kind {
        findings.retain(|f| FindingKind::of(&f.verdict) == Some(kind));
    }
}

/// One finding (spec 0543 S14).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    pub path: String,
    /// The node's payload in the decoded buffer.
    pub at: Range<usize>,
    pub verdict: Verdict,
    pub current_type: Option<String>,
    pub current_score: Option<i64>,
    /// The types sharing the best score, at most [`BEST_TYPES`], in
    /// [`candidate_order`].
    pub best_types: Vec<String>,
    pub best_score: i64,
    /// How many types share the best score.
    pub tie_count: usize,
}

/// How many of the types sharing the best score a finding names.
pub const BEST_TYPES: usize = 5;

/// What a sweep of a list of nodes found.
#[derive(Clone, Debug, Default)]
pub struct Swept {
    /// Findings among the nodes swept, in the nodes' order.
    pub findings: Vec<Finding>,
    /// How many nodes were swept.
    pub swept: usize,
    /// The index of the first node not swept, when the sweep stopped
    /// before the end (budget or deadline): sweeping again from there
    /// gives the rest, each node once.
    pub resume_at: Option<usize>,
}

/// Limits of one sweep.
#[derive(Clone, Copy, Debug)]
pub struct Budget {
    /// At most this many nodes swept.
    pub max_nodes: usize,
    /// No node started past this instant, and the walks under way are
    /// abandoned at it.
    pub deadline: Option<Instant>,
    /// At most this many threads.
    pub threads: usize,
}

/// The ranking of `bytes` against every root (or `roots`, the candidates
/// of spec 0548), vetoed entries dropped, in [`candidate_order`]: what
/// protolens' sharded sweep computes, on one thread.
pub fn ranked(
    bytes: &[u8],
    graph: &ArchivedCompiledGraph,
    opts: &ScoringOpts,
    roots: Option<&[u32]>,
    cancel: Option<&AtomicBool>,
) -> Ranking {
    let all: Vec<u32>;
    let roots = match roots {
        Some(r) => r,
        None => {
            all = (0..graph.roots.len() as u32).collect();
            &all
        }
    };
    let mut out: Ranking = score_subset(bytes, graph, opts, roots, cancel)
        .into_iter()
        .filter(|r| !r.vetoed)
        .map(|r| (r.fqdn.to_owned(), r.score()))
        .collect();
    out.sort_by(candidate_order);
    out
}

/// `candidates` and the roots of the nodes' current types, sorted.
fn with_current_types(
    graph: &ArchivedCompiledGraph,
    candidates: &[u32],
    nodes: &[Node],
) -> Vec<u32> {
    let current: std::collections::HashSet<&str> = nodes
        .iter()
        .filter_map(|n| n.current_type.as_deref())
        .map(|t| t.trim_start_matches('.'))
        .collect();
    let mut roots: Vec<u32> = candidates.to_vec();
    roots.extend(
        (0..graph.roots.len() as u32)
            .filter(|&i| current.contains(graph.roots[i as usize].fqdn.as_str())),
    );
    roots.sort_unstable();
    roots.dedup();
    roots
}

/// One range's finding, if any: `best` from its ranking, `current` the
/// current type's own entry in it (absent: vetoed or not a root).
pub fn judge(ranked: &[(String, i64)], current_type: Option<&str>) -> (Verdict, Option<i64>) {
    let current = current_type.and_then(|t| {
        let t = t.trim_start_matches('.');
        ranked.iter().find(|(f, _)| f == t).map(|(_, s)| *s)
    });
    (classify(stats(ranked), current), current)
}

/// Sweeps `nodes[start..]` whose `swept` is set, in order, within `budget`.
///
/// The nodes are shared among the threads, each node's roots on one
/// thread. `opts` are the caller's
/// scoring options; `end_undeclared` is set per range (spec 0310 S7).
pub fn sweep(
    buf: &[u8],
    nodes: &[Node],
    start: usize,
    graph: &ArchivedCompiledGraph,
    opts: &ScoringOpts,
    budget: Budget,
    candidates: Option<&[u32]>,
) -> Swept {
    // Restricted candidates (spec 0548 S3): each node's own type is scored
    // too, so that a node is judged against the candidates rather than
    // found a mismatch for its type being left out.
    let roots: Option<Vec<u32>> = candidates.map(|c| with_current_types(graph, c, nodes));
    // The nodes to sweep, in order, at most `max_nodes`.
    let mut order: Vec<usize> = Vec::new();
    let mut stop = None;
    for (i, node) in nodes.iter().enumerate().skip(start) {
        if !node.swept {
            continue;
        }
        if order.len() == budget.max_nodes {
            stop = Some(i);
            break;
        }
        order.push(i);
    }

    let results: Vec<Mutex<Option<Ranking>>> = order.iter().map(|_| Mutex::new(None)).collect();
    let cursor = AtomicUsize::new(0);
    let cancel = AtomicBool::new(false);
    let done = AtomicBool::new(false);
    let threads = budget.threads.max(1).min(order.len().max(1));

    thread::scope(|scope| {
        let work = || loop {
            if cancel.load(AtomicOrdering::Relaxed) {
                break;
            }
            let k = cursor.fetch_add(1, AtomicOrdering::Relaxed);
            let Some(&i) = order.get(k) else { break };
            let range = nodes[i].payload.clone();
            let opts = ScoringOpts {
                end_undeclared: ends_where_the_bytes_end(&range, buf.len()),
                ..opts.clone()
            };
            let ranking = ranked(&buf[range], graph, &opts, roots.as_deref(), Some(&cancel));
            if !cancel.load(AtomicOrdering::Relaxed) {
                *results[k].lock().expect("no panic holds it") = Some(ranking);
            }
        };
        let handles: Vec<_> = (0..threads)
            .map(|_| {
                thread::Builder::new()
                    .name("findings".to_string())
                    .stack_size(SCORING_THREAD_STACK_SIZE)
                    .spawn_scoped(scope, work)
                    .expect("spawn a findings worker")
            })
            .collect();
        if let Some(deadline) = budget.deadline {
            let (cancel, done) = (&cancel, &done);
            scope.spawn(move || {
                while !done.load(AtomicOrdering::Relaxed) {
                    let now = Instant::now();
                    if now >= deadline {
                        cancel.store(true, AtomicOrdering::Relaxed);
                        break;
                    }
                    thread::park_timeout(
                        (deadline - now).min(std::time::Duration::from_millis(50)),
                    );
                }
            });
        }
        for h in handles {
            if let Err(e) = h.join() {
                std::panic::resume_unwind(e);
            }
        }
        done.store(true, AtomicOrdering::Relaxed);
    });

    let rankings: Vec<Option<Ranking>> = results
        .into_iter()
        .map(|m| m.into_inner().expect("no panic holds it"))
        .collect();
    // The sweep ends at the first range not scored: everything before it
    // was, so resuming there sweeps each node once.
    let complete = rankings.iter().position(Option::is_none);
    let cut_at = complete.map(|k| order[k]).or(stop);
    let mut out = Swept {
        swept: complete.unwrap_or(order.len()),
        resume_at: cut_at,
        findings: Vec::new(),
    };
    for (&i, ranking) in order.iter().zip(&rankings) {
        let Some(ranking) = ranking else { break };
        let node = &nodes[i];
        let (verdict, current_score) = judge(ranking, node.current_type.as_deref());
        let (best_score, tie_count) = match verdict {
            Verdict::Mismatch { best, .. } => (best, stats(ranking).best_count),
            Verdict::Tie { tie_count, score } => (score, tie_count),
            Verdict::Settled { .. } => continue,
        };
        out.findings.push(Finding {
            path: path_string(&node.path),
            at: node.payload.clone(),
            verdict,
            current_type: node.current_type.clone(),
            current_score,
            best_types: ranking
                .iter()
                .take_while(|(_, s)| *s == best_score)
                .take(BEST_TYPES)
                .map(|(f, _)| f.clone())
                .collect(),
            best_score,
            tie_count,
        });
    }
    out
}
