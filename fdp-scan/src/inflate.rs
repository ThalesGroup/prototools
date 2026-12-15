// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Descriptors inside zip, gzip and zstd members (specs 0480, 0548).
//!
//! A container walker around the unchanged scanner: each buffer, the input
//! first, is scanned as [`crate::scan_explained_with_options`] scans it, and
//! the zip and gzip members it holds are read and walked in turn,
//! depth-first. The caller sees each buffer once, through a visitor, and
//! nothing is kept once visited (spec 0480 G5).

use memchr::memmem;
use prototext_graph::score::load::LoadedGraph;
use prototools_members::class::{self, Read};
use prototools_members::python;
pub use prototools_members::{escape, Layer, MemberKind, Origin};
use prototools_members::{
    gzip_check, gzip_header, zip_check, zip_header, Decoded, ZipHeader, CHUNK, GZIP, ZIP_ENCRYPTED,
    ZIP_LOCAL, ZSTD,
};

use crate::{decode_varint, scan_explained_with_options, wkt_graph, Explained, ScanOptions, FDP};

/// How far [`scan_inflating`] goes (spec 0480 S4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InflateLimits {
    /// Containers within containers: 3 reads a gzip in a zip in a zip.
    pub max_depth: usize,
    /// Bytes inflated per member. Memory follows the largest member at each
    /// level (spec 0480 G5), so this bounds it: 3 levels of 256 MiB.
    pub max_member: usize,
    /// Bytes inflated per input, which bounds time. Overlapping zip members
    /// and nesting, the ways a decompression bomb gets its size, stop here.
    pub max_total: usize,
}

impl Default for InflateLimits {
    fn default() -> Self {
        InflateLimits {
            max_depth: 3,
            max_member: 256 << 20,
            max_total: 1 << 30,
        }
    }
}

/// Why a member found was not read (spec 0480 S5), or a descriptor found
/// not kept (spec 0481 S3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SkipReason {
    Encrypted,
    /// A zip compression method other than stored (0) and deflate (8).
    Method(u16),
    /// One container too deep.
    DepthLimit,
    /// Inflated past [`InflateLimits::max_member`].
    MemberLimit,
    /// The input's budget spent: no member after this one is inflated.
    InputLimit,
    /// A class file's magic and version, or a member named `*.class`, but
    /// no constant pool that parses (spec 0481 S1): not scanned raw either,
    /// its raw bytes being what truncates descriptors.
    ClassFile,
    /// A member named `*.py` that isn't UTF-8 text, or holds a string that
    /// doesn't end (spec 0563 S1): not read as Python, nor scanned raw.
    PythonFile,
    /// A descriptor in a class file's strings that doesn't start and end
    /// where string constants do: reassembled wrong, so not kept (spec 0481
    /// S3). Its range is in the decoded strings.
    Cut {
        /// The record's name field, its bytes as they are.
        name: Vec<u8>,
        start: usize,
        end: usize,
    },
}

impl SkipReason {
    /// As records and messages show it.
    pub fn code(&self) -> String {
        match self {
            SkipReason::Encrypted => "encrypted".into(),
            SkipReason::Method(m) => format!("method {m}"),
            SkipReason::DepthLimit => "depth-limit".into(),
            SkipReason::MemberLimit => "member-limit".into(),
            SkipReason::InputLimit => "input-limit".into(),
            SkipReason::ClassFile => "class-file".into(),
            SkipReason::PythonFile => "python-file".into(),
            SkipReason::Cut { name, .. } => format!("cut {}", escape(name)),
        }
    }

    /// Where what was skipped is, as text: the member's chain, or for a
    /// descriptor cut its range too.
    pub fn place(&self, origin: &Origin, prefix: Option<&str>) -> String {
        match self {
            SkipReason::Cut { start, end, .. } => origin.text(prefix, *start, *end),
            _ => origin.chain(prefix),
        }
    }
}

/// What the visitor of [`scan_inflating`] is shown, in order: the input
/// first, then each member depth-first, its own members right after it.
#[derive(Debug)]
pub enum Visit<'a> {
    /// A buffer scanned: the input, or a member read.
    Scanned {
        origin: &'a Origin,
        /// Valid during the call only.
        data: &'a [u8],
        /// As [`crate::scan_explained`] gives it, ranges into `data`, less
        /// what the stored members of `data` report themselves.
        explained: &'a Explained,
    },
    /// A member found and not read, its origin ending with its own layer;
    /// or a descriptor not kept, where [`SkipReason::place`] says.
    Skipped {
        origin: &'a Origin,
        reason: SkipReason,
    },
}

/// What a [`scan_inflating`] walk read and skipped (spec 0547 S11), so
/// that finding nothing is told from finding no member: protoscan's closing
/// line, and the server's `scan` (spec 0555 S1).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Members {
    pub zip: usize,
    pub gzip: usize,
    pub zstd: usize,
    pub class: usize,
    /// Python modules read for their literals (spec 0563).
    pub python: usize,
    pub skipped: usize,
}

impl Members {
    /// Counts a visit: a buffer scanned is a member when it has a layer, the
    /// input when not; a descriptor not kept is no member skipped.
    pub fn count(&mut self, visit: &Visit<'_>) {
        match visit {
            Visit::Scanned { origin, .. } => match origin.layers.last().map(|l| &l.kind) {
                Some(MemberKind::Zip { .. }) => self.zip += 1,
                Some(MemberKind::Gzip) => self.gzip += 1,
                Some(MemberKind::Class) => self.class += 1,
                Some(MemberKind::Python) => self.python += 1,
                Some(MemberKind::Zstd) => self.zstd += 1,
                // Never found by the walk: read only where an origin names
                // them (spec 0548 N4).
                Some(MemberKind::Brotli | MemberKind::Snappy) | None => {}
            },
            Visit::Skipped { reason, .. } => {
                if !matches!(reason, SkipReason::Cut { .. }) {
                    self.skipped += 1;
                }
            }
        }
    }

    /// Whether any member was read.
    pub fn any(&self) -> bool {
        self.zip + self.gzip + self.class + self.python + self.zstd > 0
    }
}

impl std::fmt::Display for Members {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.any() {
            write!(
                f,
                "members read: zip {}, gzip {}, zstd {}, class {}",
                self.zip, self.gzip, self.zstd, self.class
            )?;
            // Only when some were read: the line stays as it was for every
            // input that holds none (spec 0563 S5).
            if self.python > 0 {
                write!(f, ", python {}", self.python)?;
            }
        } else {
            write!(f, "members read: none")?;
        }
        write!(f, "; skipped: {}", self.skipped)
    }
}

/// [`crate::scan_explained_options`], looking into zip and gzip members
/// (spec 0480).
pub fn scan_inflating(
    data: &[u8],
    options: &ScanOptions,
    limits: &InflateLimits,
    visit: impl FnMut(Visit<'_>),
) {
    scan_inflating_with(data, wkt_graph(), FDP, options, limits, visit);
}

/// [`scan_inflating`] against the caller's own descriptor schema, as
/// [`crate::scan_explained_with_options`].
pub fn scan_inflating_with(
    data: &[u8],
    graph: &LoadedGraph,
    root: &str,
    options: &ScanOptions,
    limits: &InflateLimits,
    visit: impl FnMut(Visit<'_>),
) {
    scan_inflating_filtered(data, graph, root, options, limits, |_, _| true, visit);
}

/// [`scan_inflating_with`], the caller deciding which buffers are scanned
/// (spec 0482): `scan` is offered each buffer the walk would scan, with its
/// origin and bytes, before scanning it (for a class file, its decoded
/// strings). Declined, the buffer is not scanned and gets no visit, but its
/// members are still found, read and offered in turn.
pub fn scan_inflating_filtered(
    data: &[u8],
    graph: &LoadedGraph,
    root: &str,
    options: &ScanOptions,
    limits: &InflateLimits,
    scan: impl FnMut(&Origin, &[u8]) -> bool,
    visit: impl FnMut(Visit<'_>),
) {
    let mut walk = Walk {
        graph,
        root,
        options,
        limits: *limits,
        scan,
        visit,
        spent: 0,
        exhausted: false,
        buffers: vec![Vec::new(); limits.max_depth],
        scratch: vec![0; CHUNK],
    };
    walk.walk(data, &mut Origin::default(), 0);
}

/// A member's header, parsed.
enum Header {
    Zip(ZipHeader),
    /// A gzip member: where its deflate data starts.
    Gzip {
        body: usize,
    },
    /// A zstd frame (spec 0548 S10).
    Zstd,
}

/// A zstd frame, decoded before its buffer is scanned.
enum Frame {
    /// Where it ends in the buffer, and what it decodes to.
    Read {
        end: usize,
        bytes: Vec<u8>,
    },
    Limit(SkipReason),
}

enum Inflated {
    /// The deflate stream ended after `consumed` bytes of input.
    Done {
        consumed: usize,
        crc: u32,
        size: u64,
    },
    /// Not a deflate stream: a signature found by chance.
    Failed,
    Limit(SkipReason),
}

struct Walk<'g, S, F> {
    graph: &'g LoadedGraph,
    root: &'g str,
    options: &'g ScanOptions,
    limits: InflateLimits,
    /// Whether to scan a buffer (spec 0482).
    scan: S,
    visit: F,
    /// Bytes inflated so far, for [`InflateLimits::max_total`].
    spent: usize,
    /// The input's budget is spent: nothing more is inflated.
    exhausted: bool,
    /// One per level, reused for each member inflated at that level.
    buffers: Vec<Vec<u8>>,
    scratch: Vec<u8>,
}

impl<S: FnMut(&Origin, &[u8]) -> bool, F: FnMut(Visit<'_>)> Walk<'_, S, F> {
    fn walk(&mut self, data: &[u8], origin: &mut Origin, depth: usize) {
        let named_class = matches!(
            origin.layers.last(),
            Some(Layer { kind: MemberKind::Zip { name }, .. }) if name.ends_with(b".class")
        );
        match class::read(data) {
            Read::Class(strings) => return self.class_file(data, strings, origin),
            Read::Broken => return self.skipped(origin, SkipReason::ClassFile),
            Read::NotClass if named_class => return self.skipped(origin, SkipReason::ClassFile),
            Read::NotClass => {}
        }
        // A Python module, by its name (spec 0563 S1): its text holds no
        // descriptor bytes, its literals may.
        let named_python = matches!(
            origin.layers.last(),
            Some(Layer { kind: MemberKind::Zip { name }, .. }) if name.ends_with(b".py")
        );
        if named_python {
            return match python::read(data) {
                python::Read::Module(literals) => self.python_module(data, literals, origin),
                python::Read::NotPython => self.skipped(origin, SkipReason::PythonFile),
            };
        }
        let headers = headers(data);
        let deep = depth >= self.limits.max_depth;

        // Stored members are checked first: their descriptors are theirs to
        // report, not the parent's, unless they are one level too deep.
        let mut stored: Vec<(usize, std::ops::Range<usize>)> = Vec::new();
        for (at, header) in &headers {
            let Header::Zip(h) = header else { continue };
            if stored.last().is_some_and(|(_, r)| *at < r.end) {
                continue;
            }
            if h.method == 0 && h.flags & ZIP_ENCRYPTED == 0 && h.compressed == h.uncompressed {
                if let Some(end) = h.end(data.len()) {
                    if prototools_members::crc32(&data[h.data..end]) == h.crc {
                        stored.push((*at, h.data..end));
                    }
                }
            }
        }

        // zstd frames likewise (spec 0548 S10): their literals are often in
        // the clear, so a descriptor in one is the frame's to report. They
        // are decoded now, within the limits, and walked below.
        let mut frames: Vec<(usize, Frame)> = Vec::new();
        for (at, header) in &headers {
            let Header::Zstd = header else { continue };
            let within = |r: &std::ops::Range<usize>| r.contains(at);
            if stored.iter().any(|(_, r)| within(r))
                || frames
                    .iter()
                    .any(|(s, f)| matches!(f, Frame::Read { end, .. } if (*s..*end).contains(at)))
            {
                continue;
            }
            if self.exhausted {
                break;
            }
            if let Some(frame) = self.zstd_frame(data, *at) {
                frames.push((*at, frame));
            }
        }

        // Declined, the buffer is not scanned, and its stored members have
        // nothing from it to give up (spec 0482 S3).
        if (self.scan)(origin, data) {
            let mut explained =
                scan_explained_with_options(data, self.graph, self.root, self.options);
            if !deep {
                let inside = |start: usize| {
                    stored.iter().any(|(_, r)| r.contains(&start))
                        || frames.iter().any(|(at, f)| {
                            matches!(f, Frame::Read { end, .. } if (*at..*end).contains(&start))
                        })
                };
                explained.found.retain(|&(start, _)| !inside(start));
                explained.rejected.retain(|r| !inside(r.start));
                explained.order_cuts.retain(|c| !inside(c.start));
            }
            (self.visit)(Visit::Scanned {
                origin,
                data,
                explained: &explained,
            });
        }

        let mut claimed = 0;
        for (at, header) in headers {
            if let Some((_, range)) = stored.iter().find(|(s, _)| *s == at) {
                claimed = claimed.max(range.end);
                let Header::Zip(h) = header else { continue };
                origin.layers.push(Layer {
                    at,
                    kind: MemberKind::Zip { name: h.name },
                });
                if deep {
                    self.skipped(origin, SkipReason::DepthLimit);
                } else {
                    self.walk(&data[range.clone()], origin, depth + 1);
                }
                origin.layers.pop();
                continue;
            }
            if at < claimed {
                continue;
            }
            match header {
                Header::Zip(h) => self.zip_member(data, at, h, origin, depth, &mut claimed),
                Header::Gzip { body } => {
                    self.gzip_member(data, at, body, origin, depth, &mut claimed)
                }
                Header::Zstd => {
                    let Some(i) = frames.iter().position(|(s, _)| *s == at) else {
                        continue;
                    };
                    let (_, frame) = frames.swap_remove(i);
                    origin.layers.push(Layer {
                        at,
                        kind: MemberKind::Zstd,
                    });
                    match frame {
                        Frame::Read { end, bytes } => {
                            claimed = claimed.max(end);
                            if deep {
                                self.skipped(origin, SkipReason::DepthLimit);
                            } else {
                                self.walk(&bytes, origin, depth + 1);
                            }
                        }
                        Frame::Limit(reason) => self.skipped(origin, reason),
                    }
                    origin.layers.pop();
                }
            }
        }
    }

    fn zip_member(
        &mut self,
        data: &[u8],
        at: usize,
        h: ZipHeader,
        origin: &mut Origin,
        depth: usize,
        claimed: &mut usize,
    ) {
        let known_end = h.end(data.len());
        let reason = if h.flags & ZIP_ENCRYPTED != 0 {
            Some(SkipReason::Encrypted)
        } else if h.method != 0 && h.method != 8 {
            Some(SkipReason::Method(h.method))
        } else {
            None
        };
        // A stored member that failed its check, or whose size only a
        // trailing descriptor gives, can't be read: its bytes stay the
        // parent's, scanned in the clear.
        if reason.is_none() && h.method == 0 {
            return;
        }
        if reason.is_none() && self.exhausted {
            return;
        }
        let start = h.data;
        let name = h.name.clone();
        origin.layers.push(Layer {
            at,
            kind: MemberKind::Zip { name },
        });
        if let Some(reason) = reason {
            *claimed = (*claimed).max(known_end.unwrap_or(at));
            self.skipped(origin, reason);
        } else {
            self.member(
                data,
                start,
                depth,
                origin,
                claimed,
                |data, consumed, sum, size| zip_check(data, &h, consumed, sum, size),
            );
        }
        origin.layers.pop();
    }

    fn gzip_member(
        &mut self,
        data: &[u8],
        at: usize,
        body: usize,
        origin: &mut Origin,
        depth: usize,
        claimed: &mut usize,
    ) {
        if self.exhausted {
            return;
        }
        origin.layers.push(Layer {
            at,
            kind: MemberKind::Gzip,
        });
        self.member(
            data,
            body,
            depth,
            origin,
            claimed,
            |data, consumed, sum, size| gzip_check(data, body, consumed, sum, size),
        );
        origin.layers.pop();
    }

    /// The zstd frame at `at` in `data` (spec 0548 S10), decoded within the
    /// limits; `None` for a magic number found by chance, whose frame
    /// doesn't decode.
    fn zstd_frame(&mut self, data: &[u8], at: usize) -> Option<Frame> {
        let input = &data[at..];
        let (limits, spent) = (self.limits, &mut self.spent);
        let mut size = 0usize;
        let mut over = None;
        let mut bytes = Vec::new();
        let decoded = prototools_members::zstd(input, &mut bytes, &mut |n| {
            size += n;
            *spent += n;
            if *spent > limits.max_total {
                over = Some(SkipReason::InputLimit);
            } else if size > limits.max_member {
                over = Some(SkipReason::MemberLimit);
            }
            over.is_none()
        });
        match decoded {
            Decoded::Done { consumed, .. } => Some(Frame::Read {
                end: at + consumed,
                bytes,
            }),
            Decoded::Failed => None,
            Decoded::Limit => {
                let reason = over.expect("a limit says which");
                if reason == SkipReason::InputLimit {
                    self.exhausted = true;
                }
                Some(Frame::Limit(reason))
            }
        }
    }

    /// Inflates the member whose deflate data starts at `start` and whose
    /// layer `origin` ends with, checks it with `check` (given the bytes
    /// consumed, the crc and size inflated, it answers where the member
    /// ends, or `None`), then walks it, or reports it skipped.
    fn member(
        &mut self,
        data: &[u8],
        start: usize,
        depth: usize,
        origin: &mut Origin,
        claimed: &mut usize,
        check: impl Fn(&[u8], usize, u32, u64) -> Option<usize>,
    ) {
        let deep = depth >= self.limits.max_depth;
        // One level too deep, the member is still inflated, its bytes
        // dropped: only a checked member is reported skipped.
        let mut buffer = if deep {
            None
        } else {
            Some(std::mem::take(&mut self.buffers[depth]))
        };
        if let Some(b) = buffer.as_mut() {
            b.clear();
        }
        match self.inflate(&data[start..], buffer.as_mut()) {
            Inflated::Done {
                consumed,
                crc,
                size,
            } => {
                if let Some(end) = check(data, consumed, crc, size) {
                    *claimed = (*claimed).max(end);
                    match &buffer {
                        Some(inflated) => self.walk(inflated, origin, depth + 1),
                        None => self.skipped(origin, SkipReason::DepthLimit),
                    }
                }
            }
            Inflated::Failed => {}
            Inflated::Limit(reason) => self.skipped(origin, reason),
        }
        if let Some(b) = buffer {
            self.buffers[depth] = b;
        }
    }

    /// Inflates the raw deflate stream at the start of `input` into `out`
    /// (or nowhere), within the limits.
    fn inflate(&mut self, input: &[u8], out: Option<&mut Vec<u8>>) -> Inflated {
        let (limits, spent) = (self.limits, &mut self.spent);
        let mut size = 0usize;
        let mut over = None;
        let decoded = prototools_members::inflate(input, out, &mut self.scratch, &mut |n| {
            size += n;
            *spent += n;
            if *spent > limits.max_total {
                over = Some(SkipReason::InputLimit);
            } else if size > limits.max_member {
                over = Some(SkipReason::MemberLimit);
            }
            over.is_none()
        });
        match decoded {
            Decoded::Done {
                consumed,
                size,
                crc,
            } => Inflated::Done {
                consumed,
                crc,
                size,
            },
            Decoded::Failed => Inflated::Failed,
            Decoded::Limit => {
                let reason = over.expect("a limit says which");
                if reason == SkipReason::InputLimit {
                    self.exhausted = true;
                }
                Inflated::Limit(reason)
            }
        }
    }

    /// A class file (spec 0481 S3): its decoded strings, keeping only the
    /// descriptors that fill a run of string constants exactly, in
    /// protoc's part sizes.
    fn class_file(&mut self, data: &[u8], strings: Vec<Vec<u8>>, origin: &mut Origin) {
        self.decoded(
            data,
            strings,
            MemberKind::Class,
            class::protoc_shape,
            origin,
        );
    }

    /// A Python module (spec 0563 S3): its literals' values, keeping only
    /// the descriptors that are one literal's whole value, as protoc writes
    /// them.
    fn python_module(&mut self, data: &[u8], literals: Vec<Vec<u8>>, origin: &mut Origin) {
        self.decoded(
            data,
            literals,
            MemberKind::Python,
            |run| run.len() == 1,
            origin,
        );
    }

    /// A member read as parts decoded from it (a class file's strings, a
    /// Python module's literals): its raw bytes visited with nothing found,
    /// then the parts, joined, scanned under the layer `kind`. A descriptor
    /// counts when it spans whole parts whose lengths `fits`; one that
    /// doesn't is reported cut.
    fn decoded(
        &mut self,
        data: &[u8],
        parts: Vec<Vec<u8>>,
        kind: MemberKind,
        fits: fn(&[usize]) -> bool,
        origin: &mut Origin,
    ) {
        let mut decoded = Vec::new();
        let mut bounds = vec![0];
        for part in parts {
            decoded.extend_from_slice(&part);
            bounds.push(decoded.len());
        }
        // What is offered is what would be scanned: the decoded parts.
        // Declined, the member gets no visit at all (spec 0482 S2, S3).
        origin.layers.push(Layer {
            at: 0,
            kind: kind.clone(),
        });
        let accepted = (self.scan)(origin, &decoded);
        origin.layers.pop();
        if !accepted {
            return;
        }
        (self.visit)(Visit::Scanned {
            origin,
            data,
            explained: &Explained::default(),
        });
        // Empty parts would give a part of length 0 inside a run.
        bounds.dedup();
        // A descriptor counts if it fills a run of parts exactly, cut as
        // protoc cuts it (specs 0481 S3, 0563 S3).
        let whole_run = |start: usize, end: usize| {
            let (Ok(first), Ok(last)) = (bounds.binary_search(&start), bounds.binary_search(&end))
            else {
                return false;
            };
            let lengths: Vec<usize> = bounds[first..=last]
                .windows(2)
                .map(|w| w[1] - w[0])
                .collect();
            fits(&lengths)
        };
        let mut explained =
            scan_explained_with_options(&decoded, self.graph, self.root, self.options);
        let (whole, cut): (Vec<_>, Vec<_>) = explained
            .found
            .iter()
            .partition(|&&(start, end)| whole_run(start, end));
        explained.found = whole;
        origin.layers.push(Layer { at: 0, kind });
        (self.visit)(Visit::Scanned {
            origin,
            data: &decoded,
            explained: &explained,
        });
        for (start, end) in cut {
            let name = record_name(&decoded[start..end]);
            self.skipped(origin, SkipReason::Cut { name, start, end });
        }
        origin.layers.pop();
    }

    fn skipped(&mut self, origin: &Origin, reason: SkipReason) {
        (self.visit)(Visit::Skipped { origin, reason });
    }
}

/// Every plausible member header in `data`, in order.
fn headers(data: &[u8]) -> Vec<(usize, Header)> {
    let mut found: Vec<(usize, Header)> = memmem::find_iter(data, ZIP_LOCAL)
        .filter_map(|at| Some((at, Header::Zip(zip_header(data, at)?))))
        .chain(memmem::find_iter(data, GZIP).filter_map(|at| {
            Some((
                at,
                Header::Gzip {
                    body: gzip_header(data, at)?,
                },
            ))
        }))
        .chain(memmem::find_iter(data, ZSTD).map(|at| (at, Header::Zstd)))
        .collect();
    found.sort_by_key(|(at, _)| *at);
    found
}

/// The name a record starts with: field 1, a string, its bytes as they are.
fn record_name(record: &[u8]) -> Vec<u8> {
    record
        .split_first()
        .filter(|(&tag, _)| tag == 0x0a)
        .and_then(|(_, rest)| {
            let (len, n) = decode_varint(rest)?;
            rest.get(n..n.checked_add(usize::try_from(len).ok()?)?)
        })
        .map(<[u8]>::to_vec)
        .unwrap_or_default()
}
