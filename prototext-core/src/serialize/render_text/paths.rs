// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! A render's spans as a tree, and fields found in it by path (spec 0551
//! S6): what prototext's `decode --field`, the field walk and the findings
//! sweep share.

use std::ops::Range;

use crate::helpers::{
    parse_varint, parse_wiretag, write_tag, WT_END_GROUP, WT_LEN, WT_START_GROUP,
};

use super::{NodeSpan, NO_PACKED_RECORD};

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

/// Parses a path in field numbers (spec 0543 S5), `3[2]/1`, into
/// `(number, occurrence)` pairs; `3` is `3[0]`.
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

/// The node `path` names among `top` (a path from [`parse_path`]), and its
/// parent, `None` at the top. Packed elements have no path of their own.
pub fn find_field<'t>(
    top: &'t [Tree],
    spans: &[NodeSpan],
    path: &[(u32, u32)],
) -> Result<(&'t Tree, Option<&'t Tree>), String> {
    let mut forest = top;
    let mut parent: Option<&Tree> = None;
    let mut found: Option<&Tree> = None;
    for &(number, occurrence) in path {
        if let Some(node) = found {
            parent = Some(node);
            forest = &node.children;
        }
        found = Some(
            forest
                .iter()
                .filter(|t| {
                    spans[t.span].field_number == number
                        && spans[t.span].packed_record_start == NO_PACKED_RECORD
                })
                .nth(occurrence as usize)
                .ok_or_else(|| format!("no field {number}[{occurrence}] here"))?,
        );
    }
    found
        .map(|node| (node, parent))
        .ok_or_else(|| "an empty path".to_string())
}
