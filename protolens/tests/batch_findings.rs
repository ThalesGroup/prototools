// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! `protolens BLOB findings` (spec 0543 S16, test plan 14; 0547's 5), as a
//! subprocess, on descriptor.proto's own types (the embedded database).

use std::path::PathBuf;
use std::process::{Command, Output};

fn run(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_protolens"))
        .args(subcommand_first(args))
        // As tests/batch_export.rs: the dev-shell's database must not
        // leak in.
        .env_remove("PROTOTOOLS_DB")
        .env_remove("PROTOTEXT_DESCRIPTOR_SET")
        .env_remove("PROTOTEXT_DEFAULT_DESCRIPTOR")
        .output()
        .expect("failed to spawn protolens")
}

/// A directory removed on drop, holding the blob and a database.
struct TempDir(PathBuf);

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// descriptor.proto's types as a database, with its scoring graph beside
/// it, as reproto lays one out: `db.desc` and `db/hopcroft.rkyv`.
fn database(dir: &TempDir) -> String {
    let desc = dir.0.join("db.desc");
    std::fs::write(&desc, prototext::EMBEDDED_DESCRIPTOR).expect("write the descriptor");
    std::fs::create_dir(dir.0.join("db")).expect("mkdir");
    std::fs::write(dir.0.join("db/hopcroft.rkyv"), prototext::WKT_GRAPH).expect("write the graph");
    desc.to_str().expect("UTF-8 path").to_string()
}

fn varint(mut v: u64, out: &mut Vec<u8>) {
    loop {
        let b = (v & 0x7f) as u8;
        v >>= 7;
        if v == 0 {
            out.push(b);
            return;
        }
        out.push(b | 0x80);
    }
}

fn len_field(number: u64, payload: &[u8], out: &mut Vec<u8>) {
    varint(number << 3 | 2, out);
    varint(payload.len() as u64, out);
    out.extend_from_slice(payload);
}

fn varint_field(number: u64, v: u64, out: &mut Vec<u8>) {
    varint(number << 3, out);
    varint(v, out);
}

/// `NOISE`, then a message (bytes 5..34): field 1 a string, field 4 a
/// message holding only a name, field 99 holding a
/// `FieldDescriptorProto`; then `TAIL`.
fn fixture(dir: &TempDir) -> PathBuf {
    let mut field = Vec::new();
    len_field(1, b"f", &mut field);
    varint_field(3, 7, &mut field);
    varint_field(4, 1, &mut field);
    varint_field(5, 9, &mut field);
    len_field(10, b"f", &mut field);
    let mut message = Vec::new();
    len_field(1, b"M", &mut message);
    let mut file = b"NOISE".to_vec();
    len_field(1, b"a.proto", &mut file);
    len_field(4, &message, &mut file);
    len_field(99, &field, &mut file);
    assert_eq!(file.len(), 34);
    file.extend_from_slice(b"TAIL");
    let path = dir.0.join("blob.pb");
    std::fs::write(&path, file).expect("write the fixture");
    path
}

fn lines(out: &Output) -> Vec<serde_json::Value> {
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8(out.stdout.clone())
        .expect("UTF-8")
        .lines()
        .map(|l| serde_json::from_str(l).expect("a JSON line"))
        .collect()
}

#[test]
fn findings_cli() {
    let dir = TempDir(
        std::env::temp_dir().join(format!("protolens-batch-findings-{}", std::process::id())),
    );
    std::fs::create_dir_all(&dir.0).expect("mkdir");
    let db = database(&dir);
    let blob = fixture(&dir);
    let path = blob.to_str().expect("UTF-8 path");
    let ranged = format!("{path}@5..34");
    let typed = |blob: &str, more: &[&str]| {
        let mut args = vec![
            "--db",
            &db,
            "--type",
            "google.protobuf.FileDescriptorProto",
            blob,
            "findings",
        ];
        args.extend_from_slice(more);
        run(&args)
    };

    let all = lines(&typed(&ranged, &[]));
    let (summary, findings) = all.split_last().expect("a summary line");
    assert_eq!(summary["type"], "google.protobuf.FileDescriptorProto");
    assert_eq!(summary["findings"], findings.len());
    assert!(
        !findings.iter().any(|f| f["path"] == "1"),
        "a string that is no message: no finding"
    );
    let tie = findings
        .iter()
        .find(|f| f["path"] == "4")
        .expect("the name-only message ties");
    assert_eq!(tie["kind"], "tie");
    assert_eq!(tie["current_type"], "google.protobuf.DescriptorProto");
    assert!(tie["tie_count"].as_u64().unwrap() > 1);
    assert_eq!(summary["omitted"], serde_json::Value::Null);

    let unknown = findings
        .iter()
        .find(|f| f["path"] == "99")
        .expect("field 99 is a finding");
    assert_eq!(unknown["kind"], "mismatch");
    assert_eq!(
        unknown["best_types"][0],
        "google.protobuf.FieldDescriptorProto"
    );
    // Its bytes in the file: the payload of field 99, after its tag (2
    // bytes) and length, 5 bytes into the file.
    assert_eq!(unknown["at"], serde_json::json!([17, 29]));
    assert_eq!(unknown["range"], format!("{path}@22..34"));
    // Spec 0551 test plan 3: its two fields are collapsed under it, and
    // --expand-unknown sweeps them.
    assert_eq!(unknown["collapsed"], 2, "{unknown}");
    assert_eq!(summary["collapsed"], 2);
    let expanded = lines(&typed(&ranged, &["--expand-unknown"]));
    let wide = expanded.last().unwrap();
    assert_eq!(
        wide["swept"].as_u64().unwrap(),
        summary["swept"].as_u64().unwrap() + 2,
        "{wide}"
    );
    assert_eq!(wide["collapsed"], 0);

    // The range feeds back: field 99's payload, read alone.
    let back = lines(&run(&[
        "--db",
        &db,
        "--type",
        "google.protobuf.FieldDescriptorProto",
        unknown["range"].as_str().unwrap(),
        "findings",
    ]));
    assert_eq!(
        back.last().unwrap()["swept"],
        2,
        "its two strings: {back:?}"
    );

    // --field and --max-nodes.
    let one = lines(&typed(&ranged, &["--field", "99", "--max-nodes", "1"]));
    assert_eq!(one.len(), 2, "{one:?}");
    assert_eq!(one[0]["path"], "99");
    assert_eq!(one[1]["swept"], 1);
    assert_eq!(one[1]["omitted"], 2);

    let none = typed(&ranged, &["--field", "7"]);
    assert_eq!(none.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&none.stderr).contains("no such field"));

    // Spec 0547 test plan 5: --min-len spends --max-nodes on field 99,
    // the only payload of 8 bytes or more; --kind keeps the mismatches
    // and still sweeps every node.
    let large = lines(&typed(&ranged, &["--min-len", "8", "--max-nodes", "1"]));
    assert_eq!(large.len(), 2, "{large:?}");
    assert_eq!(large[0]["path"], "99");
    assert_eq!(large[1]["swept"], 1);
    assert_eq!(large[1]["omitted"], serde_json::Value::Null);

    let mismatches = lines(&typed(&ranged, &["--kind", "mismatch"]));
    let (only, kept) = mismatches.split_last().unwrap();
    assert_eq!(only["swept"], summary["swept"]);
    assert!(!kept.is_empty() && kept.iter().all(|f| f["kind"] == "mismatch"));
    assert!(kept.len() < findings.len(), "the tie is dropped");
}

/// Spec 0551 test plan 5: `export --field` names the node export's
/// positional path names; with both, or a field not there, an error.
#[test]
fn export_field() {
    let dir = TempDir(
        std::env::temp_dir().join(format!("protolens-export-field-{}", std::process::id())),
    );
    std::fs::create_dir_all(&dir.0).expect("mkdir");
    let db = database(&dir);
    let blob = fixture(&dir);
    let ranged = format!("{}@5..34", blob.to_str().expect("UTF-8 path"));
    let export = |more: &[&str]| {
        let mut args = vec![
            "--db",
            &db,
            "--type",
            "google.protobuf.FileDescriptorProto",
            &ranged,
            "export",
        ];
        args.extend_from_slice(more);
        run(&args)
    };
    let ok = |out: Output| {
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        out.stdout
    };
    // Fields 1, 4 and 99 are the root's 1st, 2nd and 3rd children.
    for (field, position) in [("4", "/2"), ("99", "/3"), ("4/1", "/2/1")] {
        assert_eq!(
            ok(export(&["--field", field])),
            ok(export(&[position])),
            "{field}"
        );
    }
    for field in ["4", "99"] {
        let range = ok(export(&["--field", field, "--format", "range"]));
        assert!(String::from_utf8(range).unwrap().contains("blob.pb@"));
    }
    let both = export(&["/2", "--field", "4"]);
    assert!(!both.status.success());
    let missing = export(&["--field", "7"]);
    assert_eq!(missing.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&missing.stderr).contains("--field 7: no such field"));
}

/// The arguments in protolens' grammar (spec 0553 C1): the subcommand
/// first, then the rest in their order. The tests below were written in
/// the old order, the blob first; the shim that still reads it has tests
/// of its own (`the_old_order_still_works_and_warns`).
fn subcommand_first(args: &[&str]) -> Vec<String> {
    let mut out: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    if let Some(i) = out
        .iter()
        .position(|a| ["export", "script", "findings", "quit"].contains(&a.as_str()))
    {
        let sub = out.remove(i);
        out.insert(0, sub);
    }
    out
}
