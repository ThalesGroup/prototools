// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! A decode's fields, in document order, with typed values (spec 0548 S5):
//! what the server's `decode` lists (spec 0543 S5) and what prototext's
//! Python `decode_fields` returns. It reads the render's span index; the
//! text renderer is not involved beyond producing it.

use std::collections::HashMap;
use std::ops::Range;

use prototext_core::helpers::{
    parse_varint, parse_wiretag, WT_I32, WT_I64, WT_LEN, WT_START_GROUP, WT_VARINT,
};
use prototext_core::schema::{Kind, Message};
use prototext_core::serialize::render_text::{FqdnTable, NodeKind, NodeSpan, NO_PACKED_RECORD};

use crate::{parse_path, payload_range, tree, Tree};

/// One field of the walk, before its value is read.
#[derive(Clone, Debug)]
pub struct Item {
    /// Its index in the render's spans.
    pub span: usize,
    /// Its path in field numbers (`3[2]/1`).
    pub path: String,
    pub depth: usize,
    /// The message type it is a field of.
    pub owner: Option<String>,
    pub children: usize,
    /// A message whose fields the depth budget left out.
    pub cut: bool,
}

/// A field's value, typed.
#[derive(Clone, Debug, PartialEq)]
pub enum FieldValue {
    Bool(bool),
    /// Any integer, signed or not, as its declared type reads it.
    Int(i128),
    Float(f32),
    Double(f64),
    Enum {
        number: i32,
        name: Option<String>,
    },
    Str(String),
    /// Bytes, a string that isn't UTF-8, or a payload read as neither: its
    /// payload's range in the buffer.
    Bytes(Range<usize>),
    /// A message or a group: its fields follow it in the walk.
    Message,
    /// A record whose value doesn't fit its wire type.
    Malformed,
}

/// One field, described.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub path: String,
    pub depth: usize,
    pub number: u32,
    pub wire_type: u32,
    /// Its declared name (`[full.name]` for an extension).
    pub name: Option<String>,
    /// Its declared type: a scalar's keyword or a message or enum's full
    /// name.
    pub type_name: Option<String>,
    /// The whole record, tag included, in the buffer.
    pub raw: Range<usize>,
    /// An element of a packed run.
    pub packed: bool,
    pub value: FieldValue,
    /// For a message: how many fields it has, and whether the walk left
    /// them out.
    pub children: usize,
    pub cut: bool,
    /// For a message or bytes: the payload's range in the buffer.
    pub payload: Option<Range<usize>>,
}

/// The fields of a render, in document order: every field once, each
/// followed by its own unless `max_depth` cuts it. With `field` (a path,
/// `3[2]/1`), that field first, at depth 0, then what is under it.
pub fn walk(
    spans: &[NodeSpan],
    fqdns: &FqdnTable,
    root_type: Option<String>,
    field: Option<&str>,
    max_depth: usize,
) -> Result<Vec<Item>, String> {
    let top = tree(spans);
    let walker = Walker {
        spans,
        fqdns,
        max_depth,
    };
    let mut out = Vec::new();
    match field {
        None => walker.flatten(&top, "", root_type, 0, &mut out),
        Some(field) => {
            let (node, owner) = select(&top, spans, fqdns, field, root_type)?;
            let cut = max_depth <= 1 && !node.children.is_empty();
            out.push(Item {
                span: node.span,
                path: field.to_string(),
                depth: 0,
                owner,
                children: node.children.len(),
                cut,
            });
            if !cut {
                let inner = fqdns.get(spans[node.span].type_fqdn).map(str::to_string);
                walker.flatten(&node.children, field, inner, 1, &mut out);
            }
        }
    }
    Ok(out)
}

/// The node `field` names, and the type it is a field of.
fn select<'t>(
    top: &'t [Tree],
    spans: &[NodeSpan],
    fqdns: &FqdnTable,
    field: &str,
    root_type: Option<String>,
) -> Result<(&'t Tree, Option<String>), String> {
    let mut forest = top;
    let mut owner = root_type;
    let mut found: Option<&Tree> = None;
    for (number, occurrence) in parse_path(field)? {
        if let Some(node) = found {
            owner = fqdns.get(spans[node.span].type_fqdn).map(str::to_string);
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
                .ok_or_else(|| format!("field {field}: no field {number}[{occurrence}] here"))?,
        );
    }
    found
        .map(|node| (node, owner))
        .ok_or_else(|| "field: an empty path".to_string())
}

/// The walk's fixed inputs.
struct Walker<'a> {
    spans: &'a [NodeSpan],
    fqdns: &'a FqdnTable,
    max_depth: usize,
}

impl Walker<'_> {
    fn flatten(
        &self,
        forest: &[Tree],
        path: &str,
        owner: Option<String>,
        depth: usize,
        out: &mut Vec<Item>,
    ) {
        let spans = self.spans;
        let mut counts = HashMap::<u32, u32>::new();
        for t in forest {
            *counts.entry(spans[t.span].field_number).or_default() += 1;
        }
        let mut seen = HashMap::<u32, u32>::new();
        for t in forest {
            let span = &spans[t.span];
            let number = span.field_number;
            let k = seen.entry(number).or_default();
            let step = if counts[&number] > 1 {
                format!("{number}[{k}]")
            } else {
                number.to_string()
            };
            *k += 1;
            let path = if path.is_empty() {
                step
            } else {
                format!("{path}/{step}")
            };
            let cut = depth + 1 >= self.max_depth && !t.children.is_empty();
            out.push(Item {
                span: t.span,
                path: path.clone(),
                depth,
                owner: owner.clone(),
                children: t.children.len(),
                cut,
            });
            if !cut {
                let inner = self.fqdns.get(span.type_fqdn).map(str::to_string);
                self.flatten(&t.children, &path, inner, depth + 1, out);
            }
        }
    }
}

/// `item`, described: its name and type from the schema (`message` looks a
/// message type up by full name, loading it if need be), its value from
/// `buf`, the buffer the spans index.
pub fn describe(
    item: &Item,
    spans: &[NodeSpan],
    fqdns: &FqdnTable,
    buf: &[u8],
    message: &mut dyn FnMut(&str) -> Option<Message>,
) -> Field {
    let span = &spans[item.span];
    let raw = span.raw_range.start as usize..span.raw_range.end as usize;
    let declared = item.owner.as_deref().and_then(&mut *message).and_then(|m| {
        m.get_field(span.field_number)
            .or_else(|| m.get_extension(span.field_number))
    });
    let wire = u32::from(span.wire_type());
    let packed = span.packed_record_start != NO_PACKED_RECORD;
    let mut field = Field {
        path: item.path.clone(),
        depth: item.depth,
        number: span.field_number,
        wire_type: wire,
        name: None,
        type_name: None,
        raw: raw.clone(),
        packed,
        value: FieldValue::Malformed,
        children: 0,
        cut: false,
        payload: None,
    };
    if let Some(f) = &declared {
        field.name = Some(if f.is_extension() {
            format!("[{}]", f.full_name())
        } else {
            f.name().to_string()
        });
        field.type_name = Some(kind_name(&f.kind()));
    } else if let Some(t) = fqdns.get(span.type_fqdn) {
        field.type_name = Some(t.to_string());
    }
    if span.kind == NodeKind::Message {
        if let Some(t) = fqdns.get(span.type_fqdn) {
            field.type_name = Some(t.to_string());
        }
        field.value = FieldValue::Message;
        field.children = item.children;
        field.cut = item.cut;
        field.payload = Some(payload_range(buf, raw));
        return field;
    }
    // The value's bytes: after the tag, unless an element of a packed run,
    // whose range is the value alone.
    let value_at = if packed {
        raw.start
    } else {
        parse_wiretag(buf, raw.start).next_pos
    };
    let kind = declared.as_ref().map(|f| f.kind());
    field.value = match wire {
        WT_VARINT => {
            let v = parse_varint(buf, value_at).varint.unwrap_or(0);
            varint_value(v, kind.as_ref())
        }
        WT_I64 if value_at + 8 <= raw.end => {
            let b: [u8; 8] = buf[value_at..value_at + 8].try_into().expect("8 bytes");
            match kind {
                Some(Kind::Double) => FieldValue::Double(f64::from_le_bytes(b)),
                Some(Kind::Sfixed64) => FieldValue::Int(i64::from_le_bytes(b) as i128),
                _ => FieldValue::Int(u64::from_le_bytes(b) as i128),
            }
        }
        WT_I32 if value_at + 4 <= raw.end => {
            let b: [u8; 4] = buf[value_at..value_at + 4].try_into().expect("4 bytes");
            match kind {
                Some(Kind::Float) => FieldValue::Float(f32::from_le_bytes(b)),
                Some(Kind::Sfixed32) => FieldValue::Int(i32::from_le_bytes(b) as i128),
                _ => FieldValue::Int(u32::from_le_bytes(b) as i128),
            }
        }
        WT_LEN | WT_START_GROUP => {
            let payload = payload_range(buf, raw);
            let text = !matches!(kind, Some(Kind::Bytes)) && span.kind == NodeKind::String;
            match std::str::from_utf8(&buf[payload.clone()]) {
                Ok(s) if text || matches!(kind, Some(Kind::String)) => {
                    FieldValue::Str(s.to_string())
                }
                _ => {
                    field.payload = Some(payload.clone());
                    FieldValue::Bytes(payload)
                }
            }
        }
        _ => FieldValue::Malformed,
    };
    field
}

fn varint_value(v: u64, kind: Option<&Kind>) -> FieldValue {
    match kind {
        Some(Kind::Bool) => FieldValue::Bool(v != 0),
        Some(Kind::Int64) => FieldValue::Int(v as i64 as i128),
        Some(Kind::Int32) => FieldValue::Int(v as i32 as i128),
        Some(Kind::Uint32) => FieldValue::Int(v as u32 as i128),
        Some(Kind::Sint32 | Kind::Sint64) => {
            FieldValue::Int(((v >> 1) as i64 ^ -((v & 1) as i64)) as i128)
        }
        Some(Kind::Enum(e)) => {
            let number = v as i32;
            FieldValue::Enum {
                number,
                name: e
                    .values()
                    .find(|x| x.number() == number)
                    .map(|x| x.name().to_string()),
            }
        }
        _ => FieldValue::Int(v as i128),
    }
}

/// A wire type's name, as results give it.
pub fn wire_name(wire: u32) -> &'static str {
    match wire {
        WT_VARINT => "varint",
        WT_I64 => "i64",
        WT_LEN => "len",
        WT_START_GROUP => "group",
        WT_I32 => "i32",
        _ => "malformed",
    }
}

/// A field type's name: a scalar's keyword, a message or enum's full name.
pub fn kind_name(kind: &Kind) -> String {
    match kind {
        Kind::Double => "double",
        Kind::Float => "float",
        Kind::Int64 => "int64",
        Kind::Uint64 => "uint64",
        Kind::Int32 => "int32",
        Kind::Fixed64 => "fixed64",
        Kind::Fixed32 => "fixed32",
        Kind::Bool => "bool",
        Kind::String => "string",
        Kind::Bytes => "bytes",
        Kind::Uint32 => "uint32",
        Kind::Sfixed32 => "sfixed32",
        Kind::Sfixed64 => "sfixed64",
        Kind::Sint32 => "sint32",
        Kind::Sint64 => "sint64",
        Kind::Message(m) => return m.full_name().to_string(),
        Kind::Enum(e) => return e.full_name().to_string(),
    }
    .to_string()
}
