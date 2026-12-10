// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Snapshots that keep source-only options (spec 0531 test plan), on public
//! inputs only: protobuf's own `descriptor.proto`, compiled with and without
//! `--retain_options` by the protoc on `PATH`, small files of our own, and
//! the protoc binary itself as a released executable. Skipped without
//! protoc.

use std::path::{Path, PathBuf};
use std::process::Command;

use git_seriate::format::Source;
use git_seriate::store::{self, Item, NewSnapshot};
use git_seriate_fdp::retention::{self, Options, Role, Schema, State, Verdict};
use prototext_upb::text_format::parse_descriptor;

// ── Helpers ─────────────────────────────────────────────────────────────

fn protoc_available() -> bool {
    Command::new("protoc").arg("--version").output().is_ok()
}

/// protoc's own include directory, holding its `descriptor.proto`.
fn stock_include() -> PathBuf {
    let out = Command::new("sh")
        .args(["-c", "command -v protoc"])
        .output()
        .unwrap();
    let protoc = std::fs::canonicalize(String::from_utf8_lossy(&out.stdout).trim()).unwrap();
    protoc.parent().unwrap().parent().unwrap().join("include")
}

fn varint(b: &[u8], i: &mut usize) -> u64 {
    let mut v = 0u64;
    let mut shift = 0;
    loop {
        let byte = b[*i];
        *i += 1;
        v |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return v;
        }
        shift += 7;
    }
}

/// A set's files (field 1 of a `FileDescriptorSet`).
fn files_of(set: &[u8]) -> Vec<Vec<u8>> {
    let (mut i, mut out) = (0, Vec::new());
    while i < set.len() {
        let key = varint(set, &mut i);
        assert_eq!(key, 0x0a, "a FileDescriptorSet holds files only");
        let len = varint(set, &mut i) as usize;
        out.push(set[i..i + len].to_vec());
        i += len;
    }
    out
}

/// A file's name (field 1).
fn name_of(fdp: &[u8]) -> String {
    let mut i = 0;
    while i < fdp.len() {
        let key = varint(fdp, &mut i);
        match key & 7 {
            0 => {
                varint(fdp, &mut i);
            }
            2 => {
                let len = varint(fdp, &mut i) as usize;
                if key >> 3 == 1 {
                    return String::from_utf8_lossy(&fdp[i..i + len]).into_owned();
                }
                i += len;
            }
            1 => i += 8,
            5 => i += 4,
            _ => panic!("bad wire"),
        }
    }
    panic!("no name")
}

/// protoc's set of `proto`, with its imports, under `include`.
fn compile(include: &[&Path], proto: &str, retain: bool, out: &Path) -> Vec<Vec<u8>> {
    let mut cmd = Command::new("protoc");
    for dir in include {
        cmd.arg(format!("-I{}", dir.display()));
    }
    if retain {
        cmd.arg("--retain_options");
    }
    let output = cmd
        .arg("--include_imports")
        .arg(format!("--descriptor_set_out={}", out.display()))
        .arg(proto)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    files_of(&std::fs::read(out).unwrap())
}

/// The one file of `files` named `name`.
fn file(files: &[Vec<u8>], name: &str) -> Vec<u8> {
    files
        .iter()
        .find(|f| name_of(f) == name)
        .unwrap_or_else(|| panic!("no {name}"))
        .clone()
}

struct Store {
    dir: tempfile::TempDir,
    repo: gix::Repository,
    kit: git_seriate::cli::Kit,
}

impl Store {
    fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("repo.git");
        gix::init_bare(&path).unwrap();
        // Lineage statements are commits: the repository's own committer,
        // whatever the environment (the Nix sandbox has none).
        let config = path.join("config");
        let mut text = std::fs::read_to_string(&config).unwrap();
        text.push_str("[user]\n\tname = retention test\n\temail = test@example.com\n");
        std::fs::write(&config, text).unwrap();
        let repo = gix::open(&path).unwrap();
        let kit = git_seriate_fdp::kit(&repo).unwrap();
        Store { dir, repo, kit }
    }

    fn tmp(&self) -> &Path {
        self.dir.path()
    }

    /// A snapshot of `files`, stored as extraction stores them.
    fn add(&self, identity: &str, files: &[Vec<u8>]) {
        let items = files
            .iter()
            .map(|wire| {
                let path = name_of(wire).replace(".proto", ".pb");
                let bytes = self.kit.renderer.render(&path, wire).unwrap();
                Item {
                    path,
                    bytes,
                    record: Vec::new(),
                    origin: None,
                    registrant: None,
                }
            })
            .collect();
        store::add(
            &self.repo,
            NewSnapshot {
                source: Source {
                    identity: identity.to_string(),
                    build_time: 1_700_000_000,
                    order_hint: None,
                    group: None,
                    metadata: Vec::new(),
                },
                items,
                rejected: Vec::new(),
                record: Vec::new(),
                builds: Default::default(),
            },
        )
        .unwrap();
    }

    fn state(&self, identity: &str, lineage: &str) {
        git_seriate::lineage::state(
            &self.repo,
            &[(identity.to_string(), lineage.to_string())],
            "lineage set",
            false,
            None,
        )
        .unwrap();
    }

    fn verdict(&self, identity: &str) -> Verdict {
        retention::assess(&self.repo)
            .unwrap()
            .verdicts
            .into_iter()
            .find(|v| v.identity == identity)
            .unwrap()
    }

    fn run(&self, keeps_as: Option<&str>, all: bool, states: bool) -> (String, String) {
        retention::run(
            &self.repo,
            &Options {
                keeps_as: keeps_as.map(str::to_string),
                all,
                states,
            },
        )
        .unwrap()
    }
}

/// protoc's `descriptor.proto`, retained and stripped; with `package`, the
/// same file renamed into that package (the variant some corpora compile
/// against), at `<package>/descriptor.proto`.
fn descriptor(s: &Store, package: Option<&str>) -> (Vec<u8>, Vec<u8>) {
    let (include, name) = match package {
        None => (
            stock_include(),
            "google/protobuf/descriptor.proto".to_string(),
        ),
        Some(p) => {
            let text =
                std::fs::read_to_string(stock_include().join("google/protobuf/descriptor.proto"))
                    .unwrap()
                    .replace("package google.protobuf;", &format!("package {p};"));
            let dir = s.tmp().join("variant");
            std::fs::create_dir_all(dir.join(p)).unwrap();
            std::fs::write(dir.join(p).join("descriptor.proto"), text).unwrap();
            (dir, format!("{p}/descriptor.proto"))
        }
    };
    let kept = compile(&[&include], &name, true, &s.tmp().join("kept.pb"));
    let stripped = compile(&[&include], &name, false, &s.tmp().join("stripped.pb"));
    (file(&kept, &name), file(&stripped, &name))
}

// ── 1: descriptor.proto three ways, in both packages ────────────────────

#[test]
fn descriptor_proto_kept_stripped_and_alone() {
    if !protoc_available() {
        return;
    }
    for package in [None, Some("proto2")] {
        let s = Store::new();
        let (kept, stripped) = descriptor(&s, package);
        s.add("set", std::slice::from_ref(&kept));
        s.add("bin", std::slice::from_ref(&stripped));
        let set = s.verdict("set");
        assert_eq!(set.state, State::Keeps, "{package:?}");
        assert_eq!(
            set.evidence.as_ref().unwrap().1,
            "declaration",
            "{package:?}"
        );
        let bin = s.verdict("bin");
        assert_eq!(bin.state, State::Strips, "{package:?}");
        assert_eq!((bin.twins, bin.traces), (1, 0), "{package:?}");

        let alone = Store::new();
        alone.add("bin", &[stripped]);
        assert_eq!(alone.verdict("bin").state, State::Unknown, "{package:?}");
    }
}

// ── 2: the trace ────────────────────────────────────────────────────────

#[test]
fn an_empty_features_trace_alone_makes_strips() {
    if !protoc_available() {
        return;
    }
    let s = Store::new();
    std::fs::write(
        s.tmp().join("e.proto"),
        "edition = \"2024\";\npackage e;\noption features.enforce_naming_style = STYLE_LEGACY;\nmessage M {}\n",
    )
    .unwrap();
    let files = compile(&[s.tmp()], "e.proto", false, &s.tmp().join("e.pb"));
    s.add("e", &[file(&files, "e.proto")]);
    let v = s.verdict("e");
    assert_eq!(v.state, State::Strips);
    assert_eq!((v.twins, v.traces), (0, 1));
    assert_eq!(v.evidence.unwrap().1, "empty features {}");
}

// ── 3, 4: a custom source-only extension, and a snapshot both keeping and lacking ──

fn custom(s: &Store, retain: bool) -> Vec<Vec<u8>> {
    std::fs::write(
        s.tmp().join("ext.proto"),
        "syntax = \"proto2\";\npackage c;\nimport \"google/protobuf/descriptor.proto\";\n\
         extend google.protobuf.FieldOptions {\n  optional int32 secret = 50123 [retention = RETENTION_SOURCE];\n}\n",
    )
    .unwrap();
    std::fs::write(
        s.tmp().join("user.proto"),
        "syntax = \"proto3\";\npackage c;\nimport \"ext.proto\";\nmessage M {\n  int32 a = 1 [(c.secret) = 7];\n}\n",
    )
    .unwrap();
    let out = s.tmp().join(if retain {
        "user-kept.pb"
    } else {
        "user-stripped.pb"
    });
    compile(&[s.tmp(), &stock_include()], "user.proto", retain, &out)
}

#[test]
fn a_custom_source_only_extension_is_found_from_its_declaration() {
    if !protoc_available() {
        return;
    }
    let s = Store::new();
    let kept = custom(&s, true);
    s.add(
        "full",
        &[file(&kept, "user.proto"), file(&kept, "ext.proto")],
    );
    let v = s.verdict("full");
    assert_eq!(v.state, State::Keeps);
    assert_eq!(
        v.evidence.unwrap(),
        ("user.pb".to_string(), "c.secret (50123)".to_string())
    );

    let stripped = custom(&s, false);
    s.add(
        "thin",
        &[file(&stripped, "user.proto"), file(&stripped, "ext.proto")],
    );
    let v = s.verdict("thin");
    assert_eq!(v.state, State::Strips);
    assert_eq!(v.twins, 1);
}

#[test]
fn a_snapshot_keeping_one_option_and_lacking_another_is_keeps_and_counted() {
    if !protoc_available() {
        return;
    }
    let s = Store::new();
    let (kept_descriptor, _) = descriptor(&s, None);
    let kept = custom(&s, true);
    let stripped = custom(&s, false);
    s.add(
        "full",
        &[file(&kept, "user.proto"), file(&kept, "ext.proto")],
    );
    s.add(
        "mixed",
        &[
            kept_descriptor,
            file(&stripped, "user.proto"),
            file(&stripped, "ext.proto"),
        ],
    );
    let v = s.verdict("mixed");
    assert_eq!(v.state, State::Keeps);
    assert_eq!(v.lacking, 1);
    let (_, summary) = s.run(None, false, false);
    assert!(
        summary.contains("keeps with a lacking twin: 1"),
        "{summary}"
    );
}

// ── 5, 6, 8: --keeps-as, the summary, a mixing lineage ──────────────────

#[test]
fn keeps_as_skips_the_stated_and_the_summary_counts_a_mixing_lineage() {
    if !protoc_available() {
        return;
    }
    let s = Store::new();
    let (kept, stripped) = descriptor(&s, None);
    s.add("alpha-kept", std::slice::from_ref(&kept));
    s.add("beta-kept", std::slice::from_ref(&kept));
    s.add("gamma-stripped", &[stripped]);
    s.state("alpha-kept", "mixed");
    s.state("gamma-stripped", "mixed");

    let (out, summary) = s.run(Some("full-sets"), false, false);
    assert_eq!(out, "beta-kept full-sets\n");
    assert!(
        summary.contains("keeps skipped as already stated: 1"),
        "{summary}"
    );
    assert!(
        summary.contains("lineages holding both keeps and strips: 1"),
        "{summary}"
    );
    // Spec 0557 F5: what a tool prints cites no spec (0553 C6).
    assert!(!summary.contains("spec"), "{summary}");
    for identity in ["alpha-kept", "beta-kept", "gamma-stripped"] {
        assert!(
            !summary.contains(identity),
            "the summary names {identity}: {summary}"
        );
    }

    let (out, _) = s.run(Some("full-sets"), true, false);
    assert_eq!(out, "alpha-kept full-sets\nbeta-kept full-sets\n");

    // `--states`: tab-separated, every field present.
    let (out, _) = s.run(None, false, true);
    for line in out.lines() {
        assert_eq!(line.split('\t').count(), 8, "{line:?}");
    }
    assert!(
        out.contains("gamma-stripped\tstrips\tmixed\t1\t-\t"),
        "{out}"
    );
    assert!(out.contains("beta-kept\tkeeps\t-\t-\t-\t"), "{out}");
}

// ── 7: the union, and a store whose only copy is stripped ───────────────

fn options_copy(name: &str, fields: &str) -> Vec<u8> {
    parse_descriptor(
        &format!(r#"name: "{name}" package: "google.protobuf" message_type {{ name: "FileOptions" {fields} }}"#),
        false,
    )
    .unwrap()
}

#[test]
fn the_source_of_truth_is_the_union_of_copies() {
    let field = |n: u32, retention: &str| {
        format!(
            r#"field {{ name: "f{n}" number: {n} label: LABEL_OPTIONAL type: TYPE_INT32 options {{ retention: {retention} }} }}"#
        )
    };
    let mut schema = Schema::default();
    schema.read(&options_copy(
        "a/descriptor.proto",
        &format!(
            "{}{}",
            field(100, "RETENTION_SOURCE"),
            field(101, "RETENTION_SOURCE")
        ),
    ));
    schema.read(&options_copy(
        "b/descriptor.proto",
        &field(101, "RETENTION_RUNTIME"),
    ));
    assert!(
        schema.is_source_only(Role::File, 100),
        "a field one copy lacks"
    );
    assert!(schema.is_source_only(Role::File, 101), "marked in one copy");
    assert_eq!(schema.disagreements(), 1);
}

#[test]
fn a_stripped_descriptor_proto_alone_still_says_which_options_are_source_only() {
    if !protoc_available() {
        return;
    }
    let s = Store::new();
    let (_, stripped) = descriptor(&s, None);
    let mut schema = Schema::default();
    schema.read(&stripped);
    // ExtensionRangeOptions.declaration and verification; FeatureSet's
    // enforce_naming_style and default_symbol_visibility.
    assert!(schema.is_source_only(Role::ExtensionRange, 2));
    assert!(schema.is_source_only(Role::ExtensionRange, 3));
    assert!(schema.is_source_only(Role::Features, 7));
    assert!(schema.is_source_only(Role::Features, 8));
}

// ── 9: which verdicts move ──────────────────────────────────────────────

#[test]
fn unknown_turns_strips_when_a_fuller_copy_arrives_and_keeps_stays() {
    if !protoc_available() {
        return;
    }
    let s = Store::new();
    let (kept, stripped) = descriptor(&s, None);
    s.add("early-kept", std::slice::from_ref(&kept));
    let other = Store::new();
    other.add("bin", std::slice::from_ref(&stripped));
    assert_eq!(other.verdict("bin").state, State::Unknown);
    other.add("set", &[kept]);
    assert_eq!(other.verdict("bin").state, State::Strips);
    assert_eq!(s.verdict("early-kept").state, State::Keeps);
    s.add("later", &[stripped]);
    assert_eq!(s.verdict("early-kept").state, State::Keeps);
}

// ── 10: a null run on a released executable ─────────────────────────────

/// The shared library protoc links its descriptors from, `libprotobuf.so`:
/// from `ldd`, else from the library path protoc's binary names (Nix
/// writes it there); `None` when neither says.
fn libprotobuf() -> Option<PathBuf> {
    let out = Command::new("sh")
        .args(["-c", "command -v protoc"])
        .output()
        .ok()?;
    let protoc = std::fs::canonicalize(String::from_utf8_lossy(&out.stdout).trim()).ok()?;
    if let Ok(ldd) = Command::new("ldd").arg(&protoc).output() {
        for line in String::from_utf8_lossy(&ldd.stdout).lines() {
            if let Some((name, rest)) = line.trim().split_once(" => ") {
                if name.starts_with("libprotobuf.so") {
                    let path = rest.split(" (").next()?.trim();
                    return Some(PathBuf::from(path));
                }
            }
        }
    }
    let bytes = std::fs::read(&protoc).ok()?;
    for dir in bytes
        .split(|b| *b == 0 || *b == b':')
        .map(String::from_utf8_lossy)
    {
        if dir.starts_with('/') && dir.ends_with("/lib") {
            for entry in std::fs::read_dir(dir.as_ref()).ok()?.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                if name.starts_with("libprotobuf.so.") {
                    return Some(entry.path());
                }
            }
        }
    }
    None
}

#[test]
fn a_released_libprotobuf_keeps_nothing() {
    if !protoc_available() {
        return;
    }
    let Some(lib) = libprotobuf() else {
        eprintln!("no libprotobuf found beside protoc: the null run is skipped");
        return;
    };
    let s = Store::new();
    let mut warnings = Vec::new();
    git_seriate_fdp::extract::extract_files(
        &s.repo,
        &s.kit,
        &[lib],
        &git_seriate_fdp::extract::Options {
            id: Some("libprotobuf".into()),
            build_time: Some(1_700_000_000),
            ..Default::default()
        },
        &mut warnings,
    )
    .unwrap();
    let report = retention::assess(&s.repo).unwrap();
    assert!(
        !report.verdicts.is_empty(),
        "libprotobuf embeds descriptors"
    );
    assert!(
        report.verdicts.iter().all(|v| v.state != State::Keeps),
        "a released library keeping a source-only option: a bug or a finding"
    );
}

// ── Spec 0535: twins, on protoc's output ────────────────────────────────

/// protoc's descriptor set of `proto` under `include`, with `args`.
fn protoc_set(include: &[&Path], proto: &str, args: &[&str], out: &Path) -> Vec<Vec<u8>> {
    let mut cmd = Command::new("protoc");
    for dir in include {
        cmd.arg(format!("-I{}", dir.display()));
    }
    let output = cmd
        .args(args)
        .arg("--include_imports")
        .arg(format!("--descriptor_set_out={}", out.display()))
        .arg(proto)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    files_of(&std::fs::read(out).unwrap())
}

/// The descriptor protoc's C++ generator embeds for `proto` (stripped, as
/// every generator embeds it): the string literals of its
/// `descriptor_table_protodef_` array in the generated `.pb.cc`, unescaped.
fn cpp_embedded(include: &[&Path], proto: &str, out: &Path) -> Vec<u8> {
    std::fs::create_dir_all(out).unwrap();
    let mut cmd = Command::new("protoc");
    for dir in include {
        cmd.arg(format!("-I{}", dir.display()));
    }
    let output = cmd
        .arg(format!("--cpp_out={}", out.display()))
        .arg(proto)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let cc = std::fs::read(out.join(proto.replace(".proto", ".pb.cc"))).unwrap();
    let start = cc
        .windows(26)
        .position(|w| w == b"descriptor_table_protodef_")
        .expect("an embedded descriptor");
    let open = start + cc[start..].iter().position(|&b| b == b'{').unwrap();
    let close = open + cc[open..].windows(2).position(|w| w == b"};").unwrap();
    let body = &cc[open + 1..close];
    let (mut out, mut i, mut quoted) = (Vec::new(), 0, false);
    while i < body.len() {
        let c = body[i];
        i += 1;
        if !quoted {
            assert!(c == b'"' || c.is_ascii_whitespace(), "a char list: {c}");
            quoted = c == b'"';
            continue;
        }
        match c {
            b'"' => quoted = false,
            b'\\' => {
                let e = body[i];
                i += 1;
                match e {
                    b'n' => out.push(b'\n'),
                    b'r' => out.push(b'\r'),
                    b't' => out.push(b'\t'),
                    b'0'..=b'7' => {
                        let mut v = u32::from(e - b'0');
                        for _ in 0..2 {
                            match body.get(i) {
                                Some(d @ b'0'..=b'7') => {
                                    v = v * 8 + u32::from(d - b'0');
                                    i += 1;
                                }
                                _ => break,
                            }
                        }
                        out.push(v as u8);
                    }
                    other => out.push(other),
                }
            }
            _ => out.push(c),
        }
    }
    out
}

/// The custom extensions the twin tests use: a source-only scalar on
/// fields, and a message option whose type has a source-only field.
fn twin_extensions(s: &Store) {
    std::fs::write(
        s.tmp().join("ext.proto"),
        "syntax = \"proto2\";\npackage c;\nimport \"google/protobuf/descriptor.proto\";\n\
         extend google.protobuf.FieldOptions {\n  optional int32 secret = 50123 [retention = RETENTION_SOURCE];\n}\n\
         message Opt {\n  optional int32 a = 1;\n  optional int32 b = 2;\n  optional int32 hidden = 3 [retention = RETENTION_SOURCE];\n}\n\
         extend google.protobuf.MessageOptions {\n  optional Opt opt = 50124;\n}\n",
    )
    .unwrap();
}

/// `t.proto` with `body`, as a set kept and as one stripped: the stripped
/// copy's twin count against the kept one, both in one store.
fn twins_of(header: &str, kept_body: &str, stripped_body: &str) -> (usize, State) {
    let s = Store::new();
    twin_extensions(&s);
    let include = stock_include();
    let compile_one = |body: &str, retain: bool, out: &str| {
        std::fs::write(s.tmp().join("t.proto"), format!("{header}{body}")).unwrap();
        let args: &[&str] = if retain { &["--retain_options"] } else { &[] };
        let set = protoc_set(&[s.tmp(), &include], "t.proto", args, &s.tmp().join(out));
        // ext.proto beside it: its declarations say `c.secret` is
        // source-only (0531 S1).
        vec![file(&set, "t.proto"), file(&set, "ext.proto")]
    };
    let kept = compile_one(kept_body, true, "kept.pb");
    let stripped = compile_one(stripped_body, false, "stripped.pb");
    s.add("full", &kept);
    s.add("thin", &stripped);
    assert_eq!(s.verdict("full").state, State::Keeps);
    let v = s.verdict("thin");
    (v.twins, v.state)
}

const PROTO3: &str = "syntax = \"proto3\";\npackage c;\nimport \"ext.proto\";\n";

/// 0535 test 1's basis, on a small file: kept and stripped are twins.
#[test]
fn kept_and_stripped_are_twins() {
    if !protoc_available() {
        return;
    }
    let body = "message M {\n  int32 a = 1 [(c.secret) = 7];\n}\n";
    assert_eq!(twins_of(PROTO3, body, body), (1, State::Strips));
}

/// 0535 test 11: the summary says twin, never candidate.
#[test]
fn the_summary_says_twin() {
    if !protoc_available() {
        return;
    }
    let s = Store::new();
    let (kept, stripped) = descriptor(&s, None);
    s.add("set", &[kept]);
    s.add("bin", &[stripped]);
    let (_, summary) = s.run(None, false, false);
    assert!(
        summary.contains("strips: 1 on twins (1 on one only)"),
        "{summary}"
    );
    assert!(
        summary.contains("keeps with a lacking twin: 0"),
        "{summary}"
    );
    assert!(!summary.contains("candidate"), "{summary}");
}

/// 0535 test 2: another edition of the same file is no twin, though equal
/// by elements: the edition moves features in and out of being explicit.
#[test]
fn another_edition_is_no_twin() {
    if !protoc_available() {
        return;
    }
    let s = Store::new();
    let compile_one = |edition: &str, option: &str, retain: bool, out: &str| {
        std::fs::write(
            s.tmp().join("e.proto"),
            format!(
                "edition = \"{edition}\";\npackage e;\n{option}message M {{\n  int32 a = 1;\n}}\n"
            ),
        )
        .unwrap();
        let args: &[&str] = if retain { &["--retain_options"] } else { &[] };
        file(
            &protoc_set(&[s.tmp()], "e.proto", args, &s.tmp().join(out)),
            "e.proto",
        )
    };
    let kept = compile_one(
        "2024",
        "option features.enforce_naming_style = STYLE_LEGACY;\n",
        true,
        "kept.pb",
    );
    let other = compile_one("2023", "", false, "other.pb");
    s.add("full", &[kept]);
    s.add("older", &[other]);
    let v = s.verdict("older");
    assert_eq!((v.twins, v.state), (0, State::Unknown));
}

/// 0535 test 3: a revision adding a non-source-only option beside the
/// source-only one is no twin.
#[test]
fn a_revision_with_another_option_is_no_twin() {
    if !protoc_available() {
        return;
    }
    let kept = "message M {\n  int32 a = 1 [(c.secret) = 7, deprecated = true];\n}\n";
    let stripped = "message M {\n  int32 a = 1 [(c.secret) = 7];\n}\n";
    assert_eq!(twins_of(PROTO3, kept, stripped), (0, State::Unknown));
}

/// 0535 test 4: a file whose only file-level features are source-only,
/// kept and stripped (protoc leaves an empty `features {}`): twins.
#[test]
fn an_emptied_features_is_as_if_absent() {
    if !protoc_available() {
        return;
    }
    let s = Store::new();
    std::fs::write(
        s.tmp().join("e.proto"),
        "edition = \"2024\";\npackage e;\noption features.enforce_naming_style = STYLE_LEGACY;\nmessage M {}\n",
    )
    .unwrap();
    let kept = protoc_set(
        &[s.tmp()],
        "e.proto",
        &["--retain_options"],
        &s.tmp().join("k.pb"),
    );
    let stripped = protoc_set(&[s.tmp()], "e.proto", &[], &s.tmp().join("s.pb"));
    s.add("full", &[file(&kept, "e.proto")]);
    s.add("thin", &[file(&stripped, "e.proto")]);
    let v = s.verdict("thin");
    assert_eq!((v.twins, v.traces, v.state), (1, 1, State::Strips));
}

/// 0535 test 5: `source_code_info` is no version.
#[test]
fn source_code_info_is_no_version() {
    if !protoc_available() {
        return;
    }
    let s = Store::new();
    twin_extensions(&s);
    std::fs::write(
        s.tmp().join("t.proto"),
        format!("{PROTO3}message M {{\n  int32 a = 1 [(c.secret) = 7];\n}}\n"),
    )
    .unwrap();
    let include = stock_include();
    let kept = protoc_set(
        &[s.tmp(), &include],
        "t.proto",
        &["--retain_options", "--include_source_info"],
        &s.tmp().join("k.pb"),
    );
    let stripped = protoc_set(&[s.tmp(), &include], "t.proto", &[], &s.tmp().join("s.pb"));
    s.add("full", &[file(&kept, "t.proto"), file(&kept, "ext.proto")]);
    s.add(
        "thin",
        &[file(&stripped, "t.proto"), file(&stripped, "ext.proto")],
    );
    assert_eq!(s.verdict("thin").twins, 1);
}

/// 0535 test 6: the same file written in another form (its file-level
/// fields rotated, the name last): twins.
#[test]
fn another_field_order_is_the_same_file() {
    if !protoc_available() {
        return;
    }
    let s = Store::new();
    twin_extensions(&s);
    std::fs::write(
        s.tmp().join("t.proto"),
        format!("{PROTO3}message M {{\n  int32 a = 1 [(c.secret) = 7];\n}}\n"),
    )
    .unwrap();
    let include = stock_include();
    let kept = protoc_set(
        &[s.tmp(), &include],
        "t.proto",
        &["--retain_options"],
        &s.tmp().join("k.pb"),
    );
    let stripped_set = protoc_set(&[s.tmp(), &include], "t.proto", &[], &s.tmp().join("s.pb"));
    let stripped = file(&stripped_set, "t.proto");
    // The name (field 1, first) moved last.
    let mut i = 0;
    let key = varint(&stripped, &mut i);
    assert_eq!(key, 0x0a);
    let len = varint(&stripped, &mut i) as usize;
    let mut rotated = stripped[i + len..].to_vec();
    rotated.extend_from_slice(&stripped[..i + len]);
    assert_ne!(rotated, stripped);
    s.add("full", &[file(&kept, "t.proto"), file(&kept, "ext.proto")]);
    s.add("thin", &[rotated, file(&stripped_set, "ext.proto")]);
    assert_eq!(s.verdict("thin").twins, 1);
}

/// 0535 tests 7 and 10: a descriptor set kept, and the descriptor the C++
/// generator embeds for the same file: twins, though the set carries
/// `json_name` on every field and the embedded one only where the source
/// wrote it; and an edition 2024 file with `import option`.
#[test]
fn a_set_and_its_cpp_embedding_are_twins() {
    if !protoc_available() {
        return;
    }
    for (header, body) in [
        (
            PROTO3,
            "message M {\n  int32 a_b = 1 [(c.secret) = 7];\n  string x = 2 [json_name = \"why\"];\n}\n",
        ),
        (
            "edition = \"2024\";\npackage c;\nimport option \"ext.proto\";\n",
            "message M {\n  int32 a_b = 1 [(c.secret) = 7];\n}\n",
        ),
    ] {
        let s = Store::new();
        twin_extensions(&s);
        std::fs::write(s.tmp().join("t.proto"), format!("{header}{body}")).unwrap();
        let include = stock_include();
        let kept = protoc_set(&[s.tmp(), &include], "t.proto", &["--retain_options"], &s.tmp().join("k.pb"));
        let embedded = cpp_embedded(&[s.tmp(), &include], "t.proto", &s.tmp().join("cc"));
        s.add("set", &[file(&kept, "t.proto"), file(&kept, "ext.proto")]);
        s.add("binary", &[embedded, file(&kept, "ext.proto")]);
        let v = s.verdict("binary");
        assert_eq!((v.twins, v.state), (1, State::Strips), "{header}");
    }
}

/// 0535 test 8: an explicit `json_name` other than the default, in one
/// revision only: no twin.
#[test]
fn an_explicit_json_name_is_part_of_the_version() {
    if !protoc_available() {
        return;
    }
    let kept = "message M {\n  int32 a_b = 1 [(c.secret) = 7, json_name = \"other\"];\n}\n";
    let stripped = "message M {\n  int32 a_b = 1 [(c.secret) = 7];\n}\n";
    assert_eq!(twins_of(PROTO3, kept, stripped), (0, State::Unknown));
}

/// 0535 test 9: inside a custom option's value, the stated limit. A
/// message option set by two statements out of number order, and one whose
/// type has a source-only field set: no twin either way (stripping writes
/// the value again, the kept copy has it as the statements gave it), and
/// the looser key, which drops custom options' values, pairs them: the
/// count the measured outcome reads.
#[test]
fn inside_a_custom_option_s_value() {
    if !protoc_available() {
        return;
    }
    for (case, body) in [
        (
            "two statements out of order",
            "message M {\n  option (c.opt).b = 2;\n  option (c.opt).a = 1;\n  int32 x = 1 [(c.secret) = 7];\n}\n",
        ),
        (
            "a source-only field inside the value",
            "message M {\n  option (c.opt).hidden = 5;\n  option (c.opt).a = 1;\n  int32 x = 1 [(c.secret) = 7];\n}\n",
        ),
    ] {
        let s = Store::new();
        twin_extensions(&s);
        std::fs::write(s.tmp().join("t.proto"), format!("{PROTO3}{body}")).unwrap();
        let include = stock_include();
        let both = |args: &[&str], out: &str| {
            let set = protoc_set(&[s.tmp(), &include], "t.proto", args, &s.tmp().join(out));
            vec![file(&set, "t.proto"), file(&set, "ext.proto")]
        };
        s.add("full", &both(&["--retain_options"], "k.pb"));
        s.add("thin", &both(&[], "s.pb"));
        let v = s.verdict("thin");
        assert_eq!((v.twins, v.state), (0, State::Unknown), "{case}");
        let report = retention::assess(&s.repo).unwrap();
        assert_eq!(report.loose_only, 1, "{case}");
        let (_, summary) = s.run(None, false, false);
        assert!(
            summary.contains("files a looser key would twin (custom options' values dropped): 1"),
            "{case}: {summary}"
        );
    }
}
