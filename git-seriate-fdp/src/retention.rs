// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Snapshots that keep source-only options, and those that strip them
//! (spec 0531): `git seriate-fdp retention`.
//!
//! protoc strips options marked `retention = RETENTION_SOURCE` from the
//! descriptors compilers embed; sets built with `--retain_options` keep
//! them. A store mixing both holds full and stripped copies of the same
//! files, equal by elements, so a stripped copy can hide a full one. This
//! says, per snapshot, `keeps`, `strips` (with its evidence, counted by
//! kind: twins, spec 0535, and traces) or `unknown`, for a front end to
//! state lineages from.
//!
//! Everything is read from the wire, by field number: the options
//! messages' fields, unknown ones and extensions included, and which of
//! them are source-only, from the schema (S1), never from a list.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use sha2::{Digest, Sha256};

use git_seriate::lineage;
use git_seriate::meet::snapshot_items;
use git_seriate::store;
use git_seriate::Error;

/// A blob's digest: the key each distinct blob is read once under.
type Digest32 = [u8; 32];
/// A snapshot's files: (path, blob digest).
type SnapshotFiles = Vec<(String, Digest32)>;

/// An options message, by its role: the same under `google.protobuf` and
/// `proto2` (S1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Role {
    File,
    Message,
    Field,
    Oneof,
    Enum,
    EnumValue,
    Service,
    Method,
    ExtensionRange,
    Features,
}

impl Role {
    fn of_message(name: &str) -> Option<Role> {
        Some(match name {
            "FileOptions" => Role::File,
            "MessageOptions" => Role::Message,
            "FieldOptions" => Role::Field,
            "OneofOptions" => Role::Oneof,
            "EnumOptions" => Role::Enum,
            "EnumValueOptions" => Role::EnumValue,
            "ServiceOptions" => Role::Service,
            "MethodOptions" => Role::Method,
            "ExtensionRangeOptions" => Role::ExtensionRange,
            "FeatureSet" => Role::Features,
            _ => return None,
        })
    }

    /// An extendee, `.google.protobuf.FieldOptions` or `.proto2.FieldOptions`
    /// (a leading dot or not).
    fn of_extendee(extendee: &str) -> Option<Role> {
        let e = extendee.strip_prefix('.').unwrap_or(extendee);
        let name = e
            .strip_prefix("google.protobuf.")
            .or_else(|| e.strip_prefix("proto2."))?;
        Role::of_message(name)
    }
}

// ── The wire ────────────────────────────────────────────────────────────

enum Value<'a> {
    Varint(u64),
    Bytes(&'a [u8]),
    Other,
}

fn varint(b: &[u8], i: &mut usize) -> Option<u64> {
    let mut v = 0u64;
    for shift in (0..64).step_by(7) {
        let byte = *b.get(*i)?;
        *i += 1;
        v |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return Some(v);
        }
    }
    None
}

/// The fields of a message, in order; `None` if it doesn't parse.
fn fields(b: &[u8]) -> Option<Vec<(u32, Value<'_>)>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let key = varint(b, &mut i)?;
        let number = u32::try_from(key >> 3).ok()?;
        let value = match key & 7 {
            0 => Value::Varint(varint(b, &mut i)?),
            1 => {
                i = i.checked_add(8).filter(|&j| j <= b.len())?;
                Value::Other
            }
            2 => {
                let len = usize::try_from(varint(b, &mut i)?).ok()?;
                let end = i.checked_add(len).filter(|&j| j <= b.len())?;
                let v = &b[i..end];
                i = end;
                Value::Bytes(v)
            }
            5 => {
                i = i.checked_add(4).filter(|&j| j <= b.len())?;
                Value::Other
            }
            _ => return None,
        };
        out.push((number, value));
    }
    Some(out)
}

/// The bytes of field `n`, each occurrence: slices of the wire buffer, not
/// of the field list.
fn bytes_of<'w, 'f>(fs: &'f [(u32, Value<'w>)], n: u32) -> impl Iterator<Item = &'w [u8]> + 'f {
    fs.iter().filter_map(move |(k, v)| match v {
        Value::Bytes(b) if *k == n => Some(*b),
        _ => None,
    })
}

fn string_of(fs: &[(u32, Value<'_>)], n: u32) -> String {
    bytes_of(fs, n)
        .last()
        .map(|b| String::from_utf8_lossy(b).into_owned())
        .unwrap_or_default()
}

fn varint_of(fs: &[(u32, Value<'_>)], n: u32) -> Option<u64> {
    fs.iter().rev().find_map(|(k, v)| match v {
        Value::Varint(x) if *k == n => Some(*x),
        _ => None,
    })
}

/// `FieldOptions.retention` (17) is `RETENTION_SOURCE` (2).
fn source_only(field: &[(u32, Value<'_>)]) -> bool {
    bytes_of(field, 8).any(|options| fields(options).is_some_and(|o| varint_of(&o, 17) == Some(2)))
}

// ── S1: which options are source-only ──────────────────────────────────

/// The schema read so far: per option (role, number), whether each copy or
/// declaration that has it marks it source-only, and its name.
#[derive(Default, Debug)]
pub struct Schema {
    marks: BTreeMap<(Role, u32), BTreeSet<bool>>,
    names: BTreeMap<(Role, u32), String>,
}

impl Schema {
    /// Our own `descriptor.proto` (S1: always in the union).
    pub fn ours() -> Self {
        let mut s = Schema::default();
        if let Some(set) = fields(prototext::EMBEDDED_DESCRIPTOR) {
            for fdp in bytes_of(&set, 1) {
                s.read(fdp);
            }
        }
        s
    }

    /// What a `FileDescriptorProto` says: a copy of `descriptor.proto`
    /// (recognized by its content, S1), and its extension declarations.
    pub fn read(&mut self, fdp: &[u8]) {
        let Some(f) = fields(fdp) else { return };
        let package = string_of(&f, 2);
        let messages: Vec<_> = bytes_of(&f, 4).filter_map(fields).collect();
        let is_descriptor = (package == "google.protobuf" || package == "proto2")
            && messages.iter().any(|m| string_of(m, 1) == "FileOptions");
        if is_descriptor {
            for m in &messages {
                let Some(role) = Role::of_message(&string_of(m, 1)) else {
                    continue;
                };
                for field in bytes_of(m, 2).filter_map(fields) {
                    let Some(n) = varint_of(&field, 3).and_then(|n| u32::try_from(n).ok()) else {
                        continue;
                    };
                    self.mark(role, n, source_only(&field), string_of(&field, 1));
                }
            }
        }
        // Extension declarations, at the file's level and in its messages.
        self.extensions(&f, 7, &package);
        for m in &messages {
            self.message_extensions(m, &package);
        }
    }

    fn message_extensions(&mut self, m: &[(u32, Value<'_>)], scope: &str) {
        let full = qualified(scope, &string_of(m, 1));
        self.extensions(m, 6, &full);
        for nested in bytes_of(m, 3).filter_map(fields) {
            self.message_extensions(&nested, &full);
        }
    }

    fn extensions(&mut self, holder: &[(u32, Value<'_>)], n: u32, scope: &str) {
        for ext in bytes_of(holder, n).filter_map(fields) {
            let Some(role) = Role::of_extendee(&string_of(&ext, 2)) else {
                continue;
            };
            let Some(number) = varint_of(&ext, 3).and_then(|x| u32::try_from(x).ok()) else {
                continue;
            };
            let name = format!("{} ({number})", qualified(scope, &string_of(&ext, 1)));
            self.mark(role, number, source_only(&ext), name);
        }
    }

    fn mark(&mut self, role: Role, number: u32, source: bool, name: String) {
        self.marks.entry((role, number)).or_default().insert(source);
        self.names.entry((role, number)).or_insert(name);
    }

    /// The union (S1): marked source-only by any copy or declaration.
    pub fn is_source_only(&self, role: Role, number: u32) -> bool {
        self.marks
            .get(&(role, number))
            .is_some_and(|m| m.contains(&true))
    }

    /// Options marked source-only in one copy and otherwise in another.
    pub fn disagreements(&self) -> usize {
        self.marks.values().filter(|m| m.len() > 1).count()
    }

    /// An option's name: a built-in's field name, an extension's full name
    /// with its number (S6).
    pub fn name(&self, role: Role, number: u32) -> String {
        self.names
            .get(&(role, number))
            .cloned()
            .unwrap_or_else(|| format!("{role:?}Options.{number}"))
    }
}

fn qualified(scope: &str, name: &str) -> String {
    if scope.is_empty() {
        name.to_string()
    } else {
        format!("{scope}.{name}")
    }
}

// ── S2: per descriptor ──────────────────────────────────────────────────

/// What one file shows: every option it sets, at every level, by role and
/// number; whether it holds the trace (S3).
#[derive(Debug, Clone, Default)]
pub struct File {
    pub options: BTreeSet<(Role, u32)>,
    pub trace: bool,
}

/// A `FileDescriptorProto`'s options and trace.
pub fn read_file(fdp: &[u8]) -> File {
    let mut out = File::default();
    let Some(f) = fields(fdp) else { return out };
    for options in bytes_of(&f, 8) {
        options_of(Role::File, options, &mut out.options);
        // The trace: an empty file-level `features {}` (S3), file-level only.
        if let Some(o) = fields(options) {
            if bytes_of(&o, 50).any(<[u8]>::is_empty) {
                out.trace = true;
            }
        }
    }
    for m in bytes_of(&f, 4) {
        message_options(m, &mut out.options);
    }
    for e in bytes_of(&f, 5) {
        enum_options(e, &mut out.options);
    }
    for s in bytes_of(&f, 6).filter_map(fields) {
        for o in bytes_of(&s, 3) {
            options_of(Role::Service, o, &mut out.options);
        }
        for method in bytes_of(&s, 2).filter_map(fields) {
            for o in bytes_of(&method, 4) {
                options_of(Role::Method, o, &mut out.options);
            }
        }
    }
    for x in bytes_of(&f, 7) {
        field_options(x, &mut out.options);
    }
    out
}

fn options_of(role: Role, bytes: &[u8], out: &mut BTreeSet<(Role, u32)>) {
    let Some(o) = fields(bytes) else { return };
    for (n, v) in &o {
        out.insert((role, *n));
        if *n == 50 {
            if let Value::Bytes(features) = v {
                if let Some(fs) = fields(features) {
                    for (m, _) in fs {
                        out.insert((Role::Features, m));
                    }
                }
            }
        }
    }
}

fn message_options(bytes: &[u8], out: &mut BTreeSet<(Role, u32)>) {
    let Some(m) = fields(bytes) else { return };
    for o in bytes_of(&m, 7) {
        options_of(Role::Message, o, out);
    }
    for x in bytes_of(&m, 2).chain(bytes_of(&m, 6)) {
        field_options(x, out);
    }
    for nested in bytes_of(&m, 3) {
        message_options(nested, out);
    }
    for e in bytes_of(&m, 4) {
        enum_options(e, out);
    }
    for range in bytes_of(&m, 5).filter_map(fields) {
        for o in bytes_of(&range, 3) {
            options_of(Role::ExtensionRange, o, out);
        }
    }
    for oneof in bytes_of(&m, 8).filter_map(fields) {
        for o in bytes_of(&oneof, 2) {
            options_of(Role::Oneof, o, out);
        }
    }
}

fn field_options(bytes: &[u8], out: &mut BTreeSet<(Role, u32)>) {
    if let Some(f) = fields(bytes) {
        for o in bytes_of(&f, 8) {
            options_of(Role::Field, o, out);
        }
    }
}

fn enum_options(bytes: &[u8], out: &mut BTreeSet<(Role, u32)>) {
    let Some(e) = fields(bytes) else { return };
    for o in bytes_of(&e, 3) {
        options_of(Role::Enum, o, out);
    }
    for value in bytes_of(&e, 2).filter_map(fields) {
        for o in bytes_of(&value, 3) {
            options_of(Role::EnumValue, o, out);
        }
    }
}

// ── Spec 0535 S1: the twin key ──────────────────────────────────────────

/// A message of `descriptor.proto` the twin key walks into: what each of its
/// fields holds, so that it can be written in one form (spec 0535 S1).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    File,
    Message,
    ExtensionRange,
    Field,
    Oneof,
    Enum,
    EnumValue,
    Service,
    Method,
    /// A message of varints only (a reserved range).
    Plain,
    /// An options message, or a `FeatureSet` (`Role::Features`).
    Options(Role),
}

/// What field `n` of a message of kind `kind` holds.
enum Holds {
    Message(Kind),
    /// A repeated scalar that may come packed: written unpacked.
    Packable,
    /// A scalar, or a payload the walk doesn't interpret (a custom option's
    /// value): kept as it came, moved whole with its field.
    Opaque,
}

fn holds(kind: Kind, n: u32) -> Holds {
    use Holds::{Message as M, Opaque, Packable};
    match (kind, n) {
        (Kind::File, 4) | (Kind::Message, 3) => M(Kind::Message),
        (Kind::File, 5) | (Kind::Message, 4) => M(Kind::Enum),
        (Kind::File, 6) => M(Kind::Service),
        (Kind::File, 7) | (Kind::Message, 2 | 6) => M(Kind::Field),
        (Kind::File, 8) => M(Kind::Options(Role::File)),
        (Kind::File, 10 | 11) => Packable,
        (Kind::Message, 5) => M(Kind::ExtensionRange),
        (Kind::Message, 7) => M(Kind::Options(Role::Message)),
        (Kind::Message, 8) => M(Kind::Oneof),
        (Kind::Message, 9) | (Kind::Enum, 4) => M(Kind::Plain),
        (Kind::ExtensionRange, 3) => M(Kind::Options(Role::ExtensionRange)),
        (Kind::Field, 8) => M(Kind::Options(Role::Field)),
        (Kind::Oneof, 2) => M(Kind::Options(Role::Oneof)),
        (Kind::Enum, 2) => M(Kind::EnumValue),
        (Kind::Enum, 3) => M(Kind::Options(Role::Enum)),
        (Kind::EnumValue, 3) => M(Kind::Options(Role::EnumValue)),
        (Kind::Service, 2) => M(Kind::Method),
        (Kind::Service, 3) => M(Kind::Options(Role::Service)),
        (Kind::Method, 4) => M(Kind::Options(Role::Method)),
        // Every options message's `features`.
        (Kind::Options(r), 50) if r != Role::Features => M(Kind::Options(Role::Features)),
        // `FieldOptions.targets`, a repeated enum.
        (Kind::Options(Role::Field), 19) => Packable,
        _ => Opaque,
    }
}

/// One field as it came: its number, wire type, and value (a varint's
/// value, else its bytes).
struct Raw<'a> {
    number: u32,
    wire: u8,
    varint: u64,
    bytes: &'a [u8],
}

fn raw_fields(b: &[u8]) -> Option<Vec<Raw<'_>>> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        let key = varint(b, &mut i)?;
        let number = u32::try_from(key >> 3).ok()?;
        let wire = (key & 7) as u8;
        let (v, bytes) = match wire {
            0 => (varint(b, &mut i)?, &b[0..0]),
            1 | 5 => {
                let len = if wire == 1 { 8 } else { 4 };
                let end = i.checked_add(len).filter(|&j| j <= b.len())?;
                let bytes = &b[i..end];
                i = end;
                (0, bytes)
            }
            2 => {
                let len = usize::try_from(varint(b, &mut i)?).ok()?;
                let end = i.checked_add(len).filter(|&j| j <= b.len())?;
                let bytes = &b[i..end];
                i = end;
                (0, bytes)
            }
            _ => return None,
        };
        out.push(Raw {
            number,
            wire,
            varint: v,
            bytes,
        });
    }
    Some(out)
}

fn put_varint(out: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        out.push((v as u8) | 0x80);
        v >>= 7;
    }
    out.push(v as u8);
}

fn put_key(out: &mut Vec<u8>, number: u32, wire: u8) {
    put_varint(out, (u64::from(number) << 3) | u64::from(wire));
}

/// A field's JSON name by default, as protoc derives it: underscores
/// dropped, the letter after one upper-cased.
fn default_json_name(name: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(name.len());
    let mut upper = false;
    for &c in name {
        if c == b'_' {
            upper = true;
        } else if upper {
            out.push(c.to_ascii_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// What the twin key keeps, and how (spec 0535 S1).
struct Twin<'s> {
    schema: &'s Schema,
}

/// A message being written: its fields in one buffer, and each field's
/// number and range in it, to sort.
#[derive(Default)]
struct Body {
    bytes: Vec<u8>,
    ranges: Vec<(u32, usize, usize)>,
}

impl Body {
    /// One field: its key, then what `value` writes.
    fn field(&mut self, number: u32, wire: u8, value: impl FnOnce(&mut Vec<u8>)) {
        let start = self.bytes.len();
        put_key(&mut self.bytes, number, wire);
        value(&mut self.bytes);
        self.ranges.push((number, start, self.bytes.len()));
    }

    /// Appended to `out`, sorted by number, stably: repeated values keep
    /// their order, the declaration order, part of the version. Usually
    /// sorted already.
    fn finish(mut self, out: &mut Vec<u8>) {
        if self.ranges.windows(2).all(|w| w[0].0 <= w[1].0) {
            out.extend_from_slice(&self.bytes);
        } else {
            self.ranges.sort_by_key(|(n, _, _)| *n);
            for (_, a, z) in self.ranges {
                out.extend_from_slice(&self.bytes[a..z]);
            }
        }
    }
}

impl Twin<'_> {
    /// A message of kind `kind`, written in one form, appended to `out`;
    /// with `loose`, its looser form too, in the same walk (custom options'
    /// values, options or features fields numbered from 1000, the
    /// extension range of every options message, dropped as well: the
    /// measured outcome's count only). `None` if it doesn't parse.
    fn message(
        &self,
        kind: Kind,
        b: &[u8],
        out: &mut Vec<u8>,
        loose: Option<&mut Vec<u8>>,
    ) -> Option<()> {
        let fields = raw_fields(b)?;
        let dual = loose.is_some();
        let mut body = Body {
            bytes: Vec::with_capacity(b.len()),
            ranges: Vec::with_capacity(fields.len()),
        };
        let mut lbody = Body::default();
        let (mut inner, mut linner) = (Vec::new(), Vec::new());
        for f in &fields {
            if self.dropped(kind, f, &fields) {
                continue;
            }
            let custom = matches!(kind, Kind::Options(_)) && f.number >= 1000;
            let to_loose = dual && !custom;
            match (holds(kind, f.number), f.wire) {
                (Holds::Message(child), 2) => {
                    inner.clear();
                    linner.clear();
                    self.message(child, f.bytes, &mut inner, to_loose.then_some(&mut linner))?;
                    // An options or features message left empty: as if
                    // absent, the empty `features {}` protoc leaves
                    // included.
                    let options = matches!(child, Kind::Options(_));
                    let nested = |into: &mut Body, payload: &[u8]| {
                        if !(payload.is_empty() && options) {
                            into.field(f.number, 2, |b| {
                                put_varint(b, payload.len() as u64);
                                b.extend_from_slice(payload);
                            });
                        }
                    };
                    nested(&mut body, &inner);
                    if to_loose {
                        nested(&mut lbody, &linner);
                    }
                }
                (Holds::Packable, 2) => {
                    let mut i = 0;
                    while i < f.bytes.len() {
                        let v = varint(f.bytes, &mut i)?;
                        body.field(f.number, 0, |b| put_varint(b, v));
                        if to_loose {
                            lbody.field(f.number, 0, |b| put_varint(b, v));
                        }
                    }
                }
                _ => {
                    let value = |b: &mut Vec<u8>| match f.wire {
                        0 => put_varint(b, f.varint),
                        2 => {
                            put_varint(b, f.bytes.len() as u64);
                            b.extend_from_slice(f.bytes);
                        }
                        _ => b.extend_from_slice(f.bytes),
                    };
                    body.field(f.number, f.wire, value);
                    if to_loose {
                        lbody.field(f.number, f.wire, value);
                    }
                }
            }
        }
        body.finish(out);
        if let Some(l) = loose {
            lbody.finish(l);
        }
        Some(())
    }

    /// Whether the key leaves field `f` of a message of kind `kind` out.
    fn dropped(&self, kind: Kind, f: &Raw<'_>, siblings: &[Raw<'_>]) -> bool {
        match kind {
            Kind::Options(role) => self.schema.is_source_only(role, f.number),
            // `source_code_info`: a build flag, not a version.
            Kind::File if f.number == 9 => true,
            // `syntax = "proto2"`: protoc omits it, another producer may not.
            Kind::File if f.number == 12 => f.bytes == b"proto2",
            // `json_name` where it is the default for the field's name.
            Kind::Field if f.number == 10 => siblings
                .iter()
                .rev()
                .find(|s| s.number == 1 && s.wire == 2)
                .is_some_and(|name| default_json_name(name.bytes) == f.bytes),
            _ => false,
        }
    }
}

/// A `FileDescriptorProto`'s twin key (spec 0535 S1), and with `dual` its
/// looser key, in one walk; `None` if it doesn't parse.
fn twin_keys(fdp: &[u8], schema: &Schema, dual: bool) -> Option<(Digest32, Option<Digest32>)> {
    let (mut strict, mut loose) = (Vec::with_capacity(fdp.len()), Vec::new());
    Twin { schema }.message(Kind::File, fdp, &mut strict, dual.then_some(&mut loose))?;
    Some((
        Sha256::digest(strict).into(),
        dual.then(|| Sha256::digest(loose).into()),
    ))
}

// ── S3 to S7: per snapshot ──────────────────────────────────────────────

/// A snapshot's state (S3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum State {
    Keeps,
    Strips,
    Unknown,
}

impl State {
    pub fn word(self) -> &'static str {
        match self {
            State::Keeps => "keeps",
            State::Strips => "strips",
            State::Unknown => "unknown",
        }
    }
}

/// One snapshot's verdict.
#[derive(Debug, Clone)]
pub struct Verdict {
    pub identity: String,
    pub state: State,
    /// Its stated lineage, if any.
    pub lineage: Option<String>,
    /// Its files with a twin: a copy at the same path elsewhere, the same
    /// file but for its source-only options, setting one (spec 0535 S2).
    pub twins: usize,
    pub traces: usize,
    /// The first evidence: a path, and the option (or the trace).
    pub evidence: Option<(String, String)>,
    /// `keeps`: its files lacking an option their twin keeps (S3: counted,
    /// nothing concluded).
    pub lacking: usize,
}

/// The whole store's verdicts, and the schema's disagreements.
pub struct Report {
    pub verdicts: Vec<Verdict>,
    pub disagreements: usize,
    /// Files with no twin that the looser key (custom options' values
    /// dropped) would give one: what the opaque payloads cost (spec 0535,
    /// measured outcome). Counted only, never a verdict.
    pub loose_only: usize,
}

/// Read the store (S5): every snapshot, not the lineages.
pub fn assess(repo: &gix::Repository) -> Result<Report, Error> {
    let statements = lineage::read(repo)?;
    // Each snapshot's files, by path, as blob digests; each distinct blob
    // read once (S3: elements by digest).
    let mut snapshots: Vec<(String, SnapshotFiles)> = Vec::new();
    let mut wires: HashMap<Digest32, Vec<u8>> = HashMap::new();
    for listed in store::list(repo)? {
        let Some(contents) = &listed.block.contents else {
            continue;
        };
        let wanted: BTreeSet<&str> = contents.iter().map(String::as_str).collect();
        let mut files = Vec::new();
        for (path, bytes) in snapshot_items(repo, listed.commit)? {
            if !wanted.contains(path.as_str()) {
                continue;
            }
            let key: Digest32 = Sha256::digest(&bytes).into();
            if let std::collections::hash_map::Entry::Vacant(slot) = wires.entry(key) {
                if let Ok(wire) = crate::wire_of_stored(&bytes) {
                    slot.insert(wire);
                }
            }
            files.push((path, key));
        }
        snapshots.push((listed.identity.clone(), files));
    }

    // S1: the union, over every distinct blob and ours.
    let mut schema = Schema::ours();
    for wire in wires.values() {
        schema.read(wire);
    }
    let read: HashMap<Digest32, File> = wires.iter().map(|(k, w)| (*k, read_file(w))).collect();
    let kept = |key: &Digest32| -> Vec<(Role, u32)> {
        read.get(key)
            .map(|f| {
                f.options
                    .iter()
                    .copied()
                    .filter(|(r, n)| schema.is_source_only(*r, *n))
                    .collect()
            })
            .unwrap_or_default()
    };

    // Twins (spec 0535): same path, the same twin key, keeping an option.
    // The looser key is compared only at a path where some copy keeps an
    // option: computed, in the same walk, for the blobs found at one.
    let keeping_paths: HashSet<&str> = snapshots
        .iter()
        .flat_map(|(_, files)| files)
        .filter(|(_, key)| !kept(key).is_empty())
        .map(|(path, _)| path.as_str())
        .collect();
    let dual: HashSet<Digest32> = snapshots
        .iter()
        .flat_map(|(_, files)| files)
        .filter(|(path, _)| keeping_paths.contains(path.as_str()))
        .map(|(_, key)| *key)
        .collect();
    let keys: HashMap<Digest32, (Digest32, Option<Digest32>)> = wires
        .iter()
        .filter_map(|(k, w)| twin_keys(w, &schema, dual.contains(k)).map(|keys| (*k, keys)))
        .collect();
    let mut keeping: HashMap<(&str, Digest32), (Role, u32)> = HashMap::new();
    let mut keeping_loose: HashSet<(&str, Digest32)> = HashSet::new();
    for (_, files) in &snapshots {
        for (path, key) in files {
            let (Some(first), Some((twin, loose))) = (kept(key).first().copied(), keys.get(key))
            else {
                continue;
            };
            keeping.entry((path.as_str(), *twin)).or_insert(first);
            if let Some(l) = loose {
                keeping_loose.insert((path.as_str(), *l));
            }
        }
    }

    let mut verdicts = Vec::new();
    let mut loose_only = 0;
    for (identity, files) in &snapshots {
        let mut keeps: Option<(String, String)> = None;
        let mut twins = Vec::new();
        let mut traces = Vec::new();
        for (path, key) in files {
            let k = kept(key);
            if let Some((r, n)) = k.first() {
                keeps.get_or_insert_with(|| (path.clone(), schema.name(*r, *n)));
                continue;
            }
            let Some(file) = read.get(key) else { continue };
            if let Some((twin, loose)) = keys.get(key) {
                if let Some((r, n)) = keeping.get(&(path.as_str(), *twin)) {
                    twins.push((path.clone(), schema.name(*r, *n)));
                } else if loose.is_some_and(|l| keeping_loose.contains(&(path.as_str(), l))) {
                    loose_only += 1;
                }
            }
            if file.trace {
                traces.push((path.clone(), "empty features {}".to_string()));
            }
        }
        let (state, evidence, lacking) = match keeps {
            Some(e) => (State::Keeps, Some(e), twins.len()),
            None if !twins.is_empty() || !traces.is_empty() => {
                (State::Strips, twins.first().or(traces.first()).cloned(), 0)
            }
            None => (State::Unknown, None, 0),
        };
        verdicts.push(Verdict {
            identity: identity.clone(),
            state,
            lineage: statements.lineages.get(identity).cloned(),
            twins: twins.len(),
            traces: traces.len(),
            evidence,
            lacking,
        });
    }
    Ok(Report {
        verdicts,
        disagreements: schema.disagreements(),
        loose_only,
    })
}

/// What the command prints (S6), and its summary (S7).
pub struct Options {
    /// `--keeps-as`: the lineage to state the `keeps` snapshots in.
    pub keeps_as: Option<String>,
    /// `--all`: every `keeps` snapshot, stated or not.
    pub all: bool,
    /// `--states`: the per-snapshot listing.
    pub states: bool,
}

/// Standard output (identities, asked for) and the summary (counts only,
/// 0517 G4).
pub fn run(repo: &gix::Repository, options: &Options) -> Result<(String, String), Error> {
    let report = assess(repo)?;
    let mut out = String::new();
    let mut skipped = 0;
    if let Some(lineage) = &options.keeps_as {
        for v in report.verdicts.iter().filter(|v| v.state == State::Keeps) {
            if v.lineage.is_some() && !options.all {
                skipped += 1;
                continue;
            }
            out.push_str(&format!("{} {lineage}\n", v.identity));
        }
    }
    if options.states {
        let dash = |s: Option<&str>| s.filter(|s| !s.is_empty()).unwrap_or("-").to_string();
        for v in &report.verdicts {
            let count = |n: usize| {
                if n == 0 {
                    "-".to_string()
                } else {
                    n.to_string()
                }
            };
            out.push_str(&format!(
                "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n",
                v.identity,
                v.state.word(),
                dash(v.lineage.as_deref()),
                count(v.twins),
                count(v.traces),
                dash(v.evidence.as_ref().map(|e| e.0.as_str())),
                dash(v.evidence.as_ref().map(|e| e.1.as_str())),
                count(v.lacking),
            ));
        }
    }
    Ok((out, summary(&report, skipped)))
}

/// The summary (S7): counts only.
pub fn summary(report: &Report, skipped: usize) -> String {
    let v = &report.verdicts;
    let n = |s: State| v.iter().filter(|x| x.state == s).count();
    let strips: Vec<&Verdict> = v.iter().filter(|x| x.state == State::Strips).collect();
    let mut by_lineage: BTreeMap<&str, BTreeSet<&'static str>> = BTreeMap::new();
    for x in v {
        by_lineage
            .entry(
                x.lineage
                    .as_deref()
                    .unwrap_or(git_seriate::layout::DEFAULT_LINEAGE),
            )
            .or_default()
            .insert(x.state.word());
    }
    let mixing = by_lineage
        .values()
        .filter(|s| s.contains("keeps") && s.contains("strips"))
        .count();
    format!(
        "retention: {} snapshots: {} keep, {} strip, {} unknown (spec 0531)\n\
         strips: {} on twins ({} on one only), {} on traces alone\n\
         keeps with a lacking twin: {}\n\
         lineages holding both keeps and strips: {}\n\
         keeps skipped as already stated: {}\n\
         source-only marks in disagreement between copies: {}\n\
         files a looser key would twin (custom options' values dropped): {}\n",
        v.len(),
        n(State::Keeps),
        n(State::Strips),
        n(State::Unknown),
        strips.iter().filter(|x| x.twins > 0).count(),
        strips.iter().filter(|x| x.twins == 1).count(),
        strips
            .iter()
            .filter(|x| x.twins == 0 && x.traces > 0)
            .count(),
        v.iter().filter(|x| x.lacking > 0).count(),
        mixing,
        skipped,
        report.disagreements,
        report.loose_only,
    )
}
