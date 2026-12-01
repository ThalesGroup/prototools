// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The element-wise comparator for descriptors (spec 0512): a version
//! contains another when its elements are a strict superset of the
//! other's, by seriate-tuto's definition of strict containment, exactly
//! (S1). Selected with `--comparator elements`; not the default.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;

use prototext_upb::descriptor_access::{
    DescriptorProto, EnumDescriptorProto, FileDescriptorProto, ServiceDescriptorProto,
};
use prototext_upb::{DynamicMessage, Pool};
use seriation::{Comparator, Containment};
use sha2::{Digest, Sha256};

/// One element: its kind, then the parts of its identity (S1's table).
type Element = Vec<String>;

/// A version's elements; `None` when it doesn't read as a descriptor.
type Elements = Option<Rc<BTreeSet<Element>>>;

/// The comparator. Each version is read once per file: its elements are
/// kept, by its bytes' digest, until phase 3 is done with the file (S4).
#[derive(Default)]
pub struct ByElements {
    cache: RefCell<HashMap<[u8; 32], Elements>>,
    unreadable: Cell<u64>,
    reads: Cell<u64>,
}

impl ByElements {
    pub fn new() -> Self {
        Self::default()
    }

    /// The versions read so far, each read once per file (S4).
    pub fn reads(&self) -> u64 {
        self.reads.get()
    }

    fn elements(&self, stored: &[u8]) -> Elements {
        let key: [u8; 32] = Sha256::digest(stored).into();
        if let Some(e) = self.cache.borrow().get(&key) {
            return e.clone();
        }
        self.reads.set(self.reads.get() + 1);
        let read = crate::wire_of_stored(stored)
            .ok()
            .and_then(|wire| elements_of(&wire))
            .map(Rc::new);
        if read.is_none() {
            self.unreadable.set(self.unreadable.get() + 1);
        }
        self.cache.borrow_mut().insert(key, read.clone());
        read
    }
}

impl Comparator for ByElements {
    fn name(&self) -> &str {
        "elements"
    }

    /// Directed only on a strict subset; everything else, equal element
    /// sets and unreadable versions included, is `Incomparable` (S2).
    fn compare(&self, a: &[u8], b: &[u8]) -> Containment {
        let (Some(a), Some(b)) = (self.elements(a), self.elements(b)) else {
            return Containment::Incomparable;
        };
        if a.len() < b.len() && a.is_subset(&b) {
            Containment::FirstInSecond
        } else if b.len() < a.len() && b.is_subset(&a) {
            Containment::SecondInFirst
        } else {
            Containment::Incomparable
        }
    }

    fn end_file(&self) {
        self.cache.borrow_mut().clear();
    }

    fn unreadable(&self) -> u64 {
        self.unreadable.get()
    }
}

fn text(b: &[u8]) -> String {
    String::from_utf8_lossy(b).into_owned()
}

/// `scope.name`, or `name` alone in an empty scope.
fn qualified(scope: &str, name: &[u8]) -> String {
    if scope.is_empty() {
        text(name)
    } else {
        format!("{scope}.{}", text(name))
    }
}

/// A serialized `FileDescriptorProto`'s elements (S1), or `None` if it
/// doesn't decode.
pub fn elements_of(fdp: &[u8]) -> Option<BTreeSet<Element>> {
    let def = Pool::vendored().get_message_by_name("google.protobuf.FileDescriptorProto")?;
    let msg = DynamicMessage::decode(&def, fdp).ok()?;
    let f = FileDescriptorProto::new(msg.as_ref())?;
    let package = text(f.package());
    let mut out = BTreeSet::new();
    for m in f.message_type() {
        message(&mut out, &m, &package);
    }
    for e in f.enum_type() {
        enumeration(&mut out, &e, &package);
    }
    for s in f.service() {
        service(&mut out, &s, &package);
    }
    Some(out)
}

fn message(out: &mut BTreeSet<Element>, m: &DescriptorProto, scope: &str) {
    let full = qualified(scope, m.name());
    out.insert(vec!["message".into(), full.clone()]);
    for f in m.field() {
        out.insert(vec![
            "field".into(),
            full.clone(),
            text(f.name()),
            f.number().to_string(),
            f.r#type().to_string(),
            text(f.type_name()),
            f.label().to_string(),
        ]);
    }
    // Nested messages, a map's entry message among them, and nested enums.
    for n in m.nested_type() {
        message(out, &n, &full);
    }
    for e in m.enum_type() {
        enumeration(out, &e, &full);
    }
}

fn enumeration(out: &mut BTreeSet<Element>, e: &EnumDescriptorProto, scope: &str) {
    let full = qualified(scope, e.name());
    out.insert(vec!["enum".into(), full.clone()]);
    for v in e.value() {
        out.insert(vec![
            "value".into(),
            full.clone(),
            text(v.name()),
            v.number().to_string(),
        ]);
    }
}

fn service(out: &mut BTreeSet<Element>, s: &ServiceDescriptorProto, package: &str) {
    let name = text(s.name());
    out.insert(vec!["service".into(), package.to_string(), name.clone()]);
    for m in s.method() {
        out.insert(vec![
            "method".into(),
            package.to_string(),
            name.clone(),
            text(m.name()),
            text(m.input_type()),
            text(m.output_type()),
        ]);
    }
}
