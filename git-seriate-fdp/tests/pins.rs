// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Pins in snapshots (spec 0509), through `extract`: executables made by
//! hand, each a Go `pclntab` naming `proto_init` functions, a module
//! information block between its sentinels, descriptors in the clear and
//! in a gzip member, and symbol strings naming a descriptor variable.

use std::path::{Path, PathBuf};

use git_seriate::format::{Block, Registrant};
use git_seriate_fdp::extract::{extract_files, Options as ExtractOptions};
use git_seriate_fdp::gobuild::name_hash;
use git_seriate_fdp::kit;
use prototext_upb::text_format::parse_descriptor;

const INFO_START: [u8; 16] = [
    0x30, 0x77, 0xaf, 0x0c, 0x92, 0x74, 0x08, 0x02, 0x41, 0xe1, 0xc1, 0x07, 0xe6, 0xd6, 0x18, 0xe6,
];
const INFO_END: [u8; 16] = [
    0xf9, 0x32, 0x43, 0x31, 0x86, 0x18, 0x20, 0x72, 0x00, 0x82, 0x42, 0x10, 0x41, 0x16, 0xd8, 0xf2,
];

/// A 1.20 `pclntab`, 64-bit, its function names `names` and one file name.
fn pclntab(names: &[u8]) -> Vec<u8> {
    let files = b"main.go\0";
    let header = 8 + 8 * 8;
    let mut v = vec![0xf1, 0xff, 0xff, 0xff, 0, 0, 1, 8];
    let (n, f, h) = (names.len() as u64, files.len() as u64, header as u64);
    for w in [1, 1, 0, h, h + n, h + n, h + n + f, h + n + f] {
        v.extend_from_slice(&u64::to_le_bytes(w));
    }
    v.extend_from_slice(names);
    v.extend_from_slice(files);
    v
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(bytes).unwrap();
    e.finish().unwrap()
}

fn descriptor(name: &str, message: &str, go_package: Option<&str>) -> Vec<u8> {
    let options = go_package.map_or(String::new(), |p| {
        format!(r#" options {{ go_package: "{p}" }}"#)
    });
    parse_descriptor(
        &format!(
            r#"name: "{name}" package: "p" message_type {{ name: "{message}" field {{ name: "f" number: 1 label: LABEL_OPTIONAL type: TYPE_INT32 }} }}{options}"#
        ),
        false,
    )
    .unwrap()
}

/// An executable: its parts, each after 64 bytes of padding.
struct Exe {
    parts: Vec<Vec<u8>>,
}

impl Exe {
    fn new() -> Exe {
        Exe { parts: Vec::new() }
    }
    fn go(mut self, inits: &[&str]) -> Exe {
        let mut names = Vec::new();
        for i in inits {
            names.extend_from_slice(i.as_bytes());
            names.push(0);
        }
        names.extend_from_slice(b"main.main\0");
        self.parts.push(pclntab(&names));
        self
    }
    fn modinfo(mut self, lines: &str) -> Exe {
        let mut v = INFO_START.to_vec();
        v.extend_from_slice(lines.as_bytes());
        v.extend_from_slice(&INFO_END);
        self.parts.push(v);
        self
    }
    /// The build info's header (spec 0514 S1): the magic, an 8-byte pointer
    /// size, the flags (inline or not), then, inline, the Go release as a
    /// uvarint length and its bytes.
    fn header(mut self, release: &str, inline: bool) -> Exe {
        let mut v = b"\xff Go buildinf:".to_vec();
        v.push(8);
        v.push(if inline { 0x2 } else { 0x0 });
        v.resize(32, 0);
        v.push(release.len() as u8);
        v.extend_from_slice(release.as_bytes());
        self.parts.push(v);
        self
    }
    fn symbols(mut self, strings: &[String]) -> Exe {
        let mut v = vec![0u8];
        for s in strings {
            v.extend_from_slice(s.as_bytes());
            v.push(0);
        }
        self.parts.push(v);
        self
    }
    fn part(mut self, bytes: Vec<u8>) -> Exe {
        self.parts.push(bytes);
        self
    }
    fn write(&self, dir: &Path, name: &str) -> PathBuf {
        let mut bytes = Vec::new();
        for p in &self.parts {
            bytes.extend_from_slice(&[0u8; 64]);
            bytes.extend_from_slice(p);
        }
        bytes.extend_from_slice(&[0u8; 64]);
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }
}

fn repo(root: &Path) -> gix::Repository {
    let path = root.join("repo.git");
    gix::init_bare(&path).unwrap();
    gix::open(&path).unwrap()
}

/// `file` extracted, with `--inflate`, as snapshot `id`: its block.
fn extracted(root: &Path, file: &Path, id: &str) -> Block {
    let r = repo(root);
    let kit = kit(&r).unwrap();
    extract_files(
        &r,
        &kit,
        std::slice::from_ref(&file.to_path_buf()),
        &ExtractOptions {
            id: Some(id.into()),
            build_time: Some(1_700_000_000),
            inflate: true,
            ..ExtractOptions::default()
        },
        &mut Vec::new(),
    )
    .unwrap();
    git_seriate::store::list_with(&r, None)
        .unwrap()
        .remove(0)
        .block
}

fn registrant(by: &str, module: Option<&str>, pin: Option<&str>) -> Registrant {
    Registrant {
        by: by.into(),
        module: module.map(str::to_string),
        pin: pin.map(str::to_string),
    }
}

const MODINFO: &str = "path\texample.com/m/cmd\nmod\texample.com/m\t(devel)\t\n\
    dep\texample.com/old\tv1.3.0\th1:x=\n\
    dep\tcloud.google.com/go/iam\tv1.1.0\th1:y=\n\
    dep\tgoogle.golang.org/genproto\tv0.0.0-20230101000000-abcdefabcdef\th1:z=\n\
    dep\texample.com/m/sdk\tv0.0.0-00010101000000-000000000000\n=>\t./sdk\t(devel)\t\n\
    build\tvcs.revision=abc123\n";

/// Tests 1, 2 and 12: a clear copy by its `proto_init`, the main module's,
/// pinned at the revision; a gzip copy by its name's hash; a clear copy
/// whose `go_package` names genproto, registered by `cloud.google.com/go/iam`'s
/// code, recorded as the latter's. A gzip copy whose hash pairs nothing
/// gets none.
#[test]
fn copies_get_their_registrant_module_and_pin() {
    let tmp = tempfile::tempdir().unwrap();
    let clear = descriptor("x/a.proto", "A", None);
    let iam = descriptor(
        "google/iam/v1/policy.proto",
        "Policy",
        Some("google.golang.org/genproto/googleapis/iam/v1;iam"),
    );
    let packed = descriptor("y/b.proto", "B", None);
    let unpaired = descriptor("y/c.proto", "C", None);
    let file = Exe::new()
        .go(&[
            "example.com/m/gen.file_x_a_proto_init",
            "cloud.google.com/go/iam/apiv1/iampb.file_google_iam_v1_policy_proto_init",
            "example.com/m/sdk/pb.file_z_s_proto_init",
        ])
        .modinfo(MODINFO)
        .symbols(&[format!(
            "example.com/old/pb.fileDescriptor{}",
            name_hash("y/b.proto")
        )])
        .part(clear)
        .part(iam)
        .part(gzip(&packed))
        .part(gzip(&unpaired))
        .part(descriptor("z/s.proto", "S", None))
        .write(tmp.path(), "exe");
    let block = extracted(tmp.path(), &file, "exe");
    // A directory replacement, as real builds write it (`=> ./sdk
    // (devel)`): the main module at its revision (seriate-tuto 0008 S28).
    assert_eq!(
        block.pins.get("z/s.pb"),
        Some(&registrant(
            "go:example.com/m/sdk/pb",
            Some("example.com/m/sdk"),
            Some("example.com/m@abc123")
        ))
    );
    // Format 4: the input's build info is recorded too (spec 0514).
    assert_eq!(block.format(), 4);
    assert_eq!(
        block.pins.get("x/a.pb"),
        Some(&registrant(
            "go:example.com/m/gen",
            Some("example.com/m"),
            Some("example.com/m@abc123")
        ))
    );
    assert_eq!(
        block.pins.get("google/iam/v1/policy.pb"),
        Some(&registrant(
            "go:cloud.google.com/go/iam/apiv1/iampb",
            Some("cloud.google.com/go/iam"),
            Some("cloud.google.com/go/iam@v1.1.0")
        ))
    );
    assert_eq!(
        block.pins.get("y/b.pb"),
        Some(&registrant(
            "go:example.com/old/pb",
            Some("example.com/old"),
            Some("example.com/old@v1.3.0")
        ))
    );
    assert_eq!(block.pins.get("y/c.pb"), None);
    // Every copy keeps its origin; the unpaired one as a plain string.
    assert_eq!(block.evidence.len(), 5, "{:?}", block.evidence);
    let message = block.message();
    assert!(message.contains("\"c.pb\": \"gzip@"), "{message}");
}

/// Test 6: no build info, `by` alone.
#[test]
fn no_build_info_gives_by_alone() {
    let tmp = tempfile::tempdir().unwrap();
    let file = Exe::new()
        .go(&["example.com/m/gen.file_x_a_proto_init"])
        .part(descriptor("x/a.proto", "A", None))
        .write(tmp.path(), "exe");
    let block = extracted(tmp.path(), &file, "exe");
    assert_eq!(
        block.pins.get("x/a.pb"),
        Some(&registrant("go:example.com/m/gen", None, None))
    );
}

/// Test 7: two packages for one sanitized name, no registrant.
#[test]
fn two_packages_give_no_registrant() {
    let tmp = tempfile::tempdir().unwrap();
    let file = Exe::new()
        .go(&[
            "example.com/m/gen.file_x_a_proto_init",
            "example.com/other/gen.file_x_a_proto_init",
        ])
        .modinfo(MODINFO)
        .part(descriptor("x/a.proto", "A", None))
        .write(tmp.path(), "exe");
    let block = extracted(tmp.path(), &file, "exe");
    assert!(block.pins.is_empty(), "{:?}", block.pins);
    // No pin, but the Go input's build info recorded: format 4 (spec 0514).
    assert_eq!(block.format(), 4);
}

/// Test 8: an input with no Go (no `pclntab`) is extracted as before:
/// origins only, format 2.
#[test]
fn a_snapshot_without_pins_is_as_before() {
    let tmp = tempfile::tempdir().unwrap();
    let file = Exe::new()
        .modinfo(MODINFO)
        .part(descriptor("x/a.proto", "A", None))
        .write(tmp.path(), "exe");
    let block = extracted(tmp.path(), &file, "exe");
    assert!(block.pins.is_empty());
    assert_eq!(block.format(), 2);
    assert!(!block.message().contains("!evidence"));
}

/// Test 10: `settle` doesn't read pins. The same three copies of a growing
/// file, extracted from Go executables (pinned) and from plain ones (not),
/// their dates against their contents: both histories settle to the same
/// order.
#[test]
fn settle_ignores_pins() {
    use git_seriate::history::{self, Cutoff, Options, Plugins};
    use git_seriate::plugins::Pattern;
    std::env::set_var("GIT_COMMITTER_NAME", "Tester");
    std::env::set_var("GIT_COMMITTER_EMAIL", "tester@example.com");
    let grown = |fields: u32| {
        let fields: String = (1..=fields)
            .map(|n| {
                format!(r#" field {{ name: "f{n}" number: {n} label: LABEL_OPTIONAL type: TYPE_INT32 }}"#)
            })
            .collect();
        parse_descriptor(
            &format!(r#"name: "x/a.proto" package: "p" message_type {{ name: "A"{fields} }}"#),
            false,
        )
        .unwrap()
    };
    let order = |go: bool| -> Vec<String> {
        let tmp = tempfile::tempdir().unwrap();
        let r = repo(tmp.path());
        let kit = kit(&r).unwrap();
        // Built in the order 2, 1, 3: the contents say 1, 2, 3.
        for (id, fields, day) in [("s1", 1, 1), ("s2", 2, 0), ("s3", 3, 2)] {
            let mut exe = Exe::new();
            if go {
                exe = exe
                    .go(&["example.com/m/gen.file_x_a_proto_init"])
                    .modinfo(MODINFO);
            }
            let file = exe.part(grown(fields)).write(tmp.path(), id);
            extract_files(
                &r,
                &kit,
                std::slice::from_ref(&file),
                &ExtractOptions {
                    id: Some(id.into()),
                    build_time: Some(1_700_000_000 + day * 86_400),
                    ..ExtractOptions::default()
                },
                &mut Vec::new(),
            )
            .unwrap();
        }
        let blocks = git_seriate::store::list_with(&r, None).unwrap();
        assert_eq!(blocks.iter().all(|l| !l.block.pins.is_empty()), go);
        let pattern = Pattern(kit.item_pattern.clone());
        let settled = history::settle(
            &r,
            &Options {
                into: Some("main".into()),
                cutoff: Cutoff::Off,
                settling_days: 60,
                dry_run: false,
                branches: Vec::new(),
                sort: seriation::Settings::default(),
                plugins: Plugins {
                    renderer: kit.renderer.as_ref(),
                    canonicalizer: kit.canonicalizer.as_ref(),
                    item_paths: &pattern,
                    comparator: kit.comparator.as_ref(),
                    legacy: None,
                    dominance: None,
                },
                verify_canon: false,
                start: None,
                producer: None,
                verdict_pairs: None,
                verbose: false,
            },
        )
        .unwrap();
        // What records build info, counted (spec 0514 S6, test 8).
        let report = &settled.lineages[0];
        assert_eq!(report.builds_recorded, if go { 3 } else { 0 });
        assert_eq!(report.builds_lacking, 0);
        report.written.clone()
    };
    let pinned = order(true);
    assert_eq!(pinned, ["s1", "s2", "s3"]);
    assert_eq!(pinned, order(false));
}

/// Spec 0509 S8: a snapshot met as the same as its history's, extracted
/// again with pins its history commit doesn't hold, is left as it was;
/// the command says the pins weren't recorded.
#[test]
fn unrecorded_pins_are_said() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = tmp.path().join("repo.git");
    gix::init_bare(&repo).unwrap();
    let run = |args: &[&str]| {
        let out = std::process::Command::new(env!("CARGO_BIN_EXE_git-seriate-fdp"))
            .arg("-C")
            .arg(&repo)
            .args(args)
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("GIT_CONFIG_GLOBAL")
            .env("HOME", tmp.path())
            .env("XDG_CONFIG_HOME", tmp.path())
            .env_remove("SSH_AUTH_SOCK")
            .env("GIT_COMMITTER_NAME", "Tester")
            .env("GIT_COMMITTER_EMAIL", "tester@example.com")
            .env("GIT_AUTHOR_NAME", "Tester")
            .env("GIT_AUTHOR_EMAIL", "tester@example.com")
            .output()
            .unwrap();
        let err = String::from_utf8_lossy(&out.stderr).into_owned();
        assert!(out.status.success(), "{args:?}: {err}");
        err
    };
    let copy = descriptor("x/a.proto", "A", None);
    let plain = Exe::new().part(copy.clone()).write(tmp.path(), "plain");
    let go = Exe::new()
        .go(&["example.com/m/gen.file_x_a_proto_init"])
        .modinfo(MODINFO)
        .part(copy)
        .write(tmp.path(), "go");
    let extract = |file: &PathBuf| {
        run(&[
            "extract",
            "--id",
            "x",
            "--build-time",
            "1700000000",
            file.to_str().unwrap(),
        ])
    };
    extract(&plain);
    run(&["settle", "--into", "main"]);
    let err = extract(&go);
    assert!(err.contains("pins on 1 snapshot(s), not recorded"), "{err}");
    // Its build info neither (spec 0514 S5, test 7).
    assert!(
        err.contains("build info on 1 snapshot(s), not recorded"),
        "{err}"
    );
    // The plain one again: nothing to say.
    let err = extract(&plain);
    assert!(
        !err.contains("pins on") && !err.contains("build info on"),
        "{err}"
    );
}

// ── Spec 0514: each Go input's build info ─────────────────────────────────

/// The value recorded for the snapshot's single input.
fn build_of(block: &Block) -> &serde_yaml::Value {
    block.builds.get("").expect("an entry for the input")
}

fn yaml(text: &str) -> serde_yaml::Value {
    serde_yaml::from_str(text).unwrap()
}

/// Test 1: the entry as written, `dep` order kept, a replacement kept as
/// written; format 4; read back and written again the same.
#[test]
fn a_go_input_records_its_build_info() {
    let tmp = tempfile::tempdir().unwrap();
    let file = Exe::new()
        .go(&["example.com/m/gen.file_x_a_proto_init"])
        .header("go1.21.4", true)
        .modinfo(&format!(
            "{MODINFO}build\tvcs.time=2026-01-01T00:00:00Z\nbuild\t-ldflags=-X a=b\n"
        ))
        .part(descriptor("x/a.proto", "A", None))
        .write(tmp.path(), "exe");
    let block = extracted(tmp.path(), &file, "exe");
    assert_eq!(block.format(), 4);
    assert_eq!(
        build_of(&block),
        &yaml(
            r#"
path: example.com/m/cmd
main: {path: example.com/m, version: (devel)}
go: go1.21.4
build:
  - [vcs.revision, abc123]
  - [vcs.time, "2026-01-01T00:00:00Z"]
  - [-ldflags, -X a=b]
deps:
  - {path: example.com/old, version: v1.3.0}
  - {path: cloud.google.com/go/iam, version: v1.1.0}
  - {path: google.golang.org/genproto, version: v0.0.0-20230101000000-abcdefabcdef}
  - {path: example.com/m/sdk, version: v0.0.0-00010101000000-000000000000,
     replace: {path: ./sdk, version: (devel)}}
"#
        )
    );
    let message = block.message();
    let again = Block::read(&message).unwrap().unwrap();
    assert_eq!(again, block, "read back the same");
    assert_eq!(again.message(), message, "written again byte for byte");
}

/// Test 1a: a header without the inline flag gives no `go`, the rest
/// unchanged.
#[test]
fn the_go_release_is_read_from_an_inline_header() {
    let tmp = tempfile::tempdir().unwrap();
    let file = Exe::new()
        .go(&["example.com/m/gen.file_x_a_proto_init"])
        .header("go1.17", false)
        .modinfo(MODINFO)
        .part(descriptor("x/a.proto", "A", None))
        .write(tmp.path(), "exe");
    let block = extracted(tmp.path(), &file, "exe");
    let entry = build_of(&block).as_mapping().unwrap();
    assert!(!entry.contains_key("go"), "{entry:?}");
    assert!(entry.contains_key("deps"));
}

/// Test 2: a `pclntab` without sentinels gives `none`.
#[test]
fn a_stripped_go_input_records_none() {
    let tmp = tempfile::tempdir().unwrap();
    let file = Exe::new()
        .go(&["example.com/m/gen.file_x_a_proto_init"])
        .part(descriptor("x/a.proto", "A", None))
        .write(tmp.path(), "exe");
    let block = extracted(tmp.path(), &file, "exe");
    assert_eq!(build_of(&block), &yaml("none"));
    assert_eq!(block.format(), 4);
}

/// Test 3: an input that isn't Go records nothing, and its block keeps
/// its format.
#[test]
fn a_non_go_input_is_as_before() {
    let tmp = tempfile::tempdir().unwrap();
    let file = Exe::new()
        .part(descriptor("x/a.proto", "A", None))
        .write(tmp.path(), "exe");
    let block = extracted(tmp.path(), &file, "exe");
    assert!(block.builds.is_empty());
    assert!(block.format() < 4);
    assert!(!block.message().contains("builds:"));
}

/// Test 4: a build with no dependency has an empty `deps`, not `none`.
#[test]
fn an_empty_deps_list_is_not_none() {
    let tmp = tempfile::tempdir().unwrap();
    let file = Exe::new()
        .go(&["example.com/m/gen.file_x_a_proto_init"])
        .modinfo("path\texample.com/m/cmd\nmod\texample.com/m\tv1.0.0\t\n")
        .part(descriptor("x/a.proto", "A", None))
        .write(tmp.path(), "exe");
    let block = extracted(tmp.path(), &file, "exe");
    let entry = build_of(&block);
    assert_eq!(entry["deps"], yaml("[]"));
    assert_ne!(entry, &yaml("none"));
}

/// Test 5: two inputs as one snapshot (`--as-one`, a group): each entry
/// under its input's label, the Go one only.
#[test]
fn a_group_keys_each_input_by_its_label() {
    let tmp = tempfile::tempdir().unwrap();
    let go = Exe::new()
        .go(&["example.com/m/gen.file_x_a_proto_init"])
        .modinfo(MODINFO)
        .part(descriptor("x/a.proto", "A", None))
        .write(tmp.path(), "go-exe");
    let plain = Exe::new()
        .part(descriptor("y/b.proto", "B", None))
        .write(tmp.path(), "plain-exe");
    let r = repo(tmp.path());
    let kit = kit(&r).unwrap();
    let go_label = go.to_str().unwrap().to_string();
    extract_files(
        &r,
        &kit,
        &[go, plain],
        &ExtractOptions {
            as_one: Some("both".into()),
            build_time: Some(1_700_000_000),
            ..ExtractOptions::default()
        },
        &mut Vec::new(),
    )
    .unwrap();
    let blocks = git_seriate::store::list_with(&r, None).unwrap();
    let keys: Vec<Vec<String>> = blocks
        .iter()
        .map(|l| l.block.builds.keys().cloned().collect())
        .collect();
    // A file's label is its path (`extract_files`), escaped as an origin's
    // prefix; this one needs no escaping.
    assert_eq!(keys, [vec![go_label]], "{keys:?}");
}
