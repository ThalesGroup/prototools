// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Extension range declarations, rendered when stored (spec 0521).
//!
//! `declaration` and `verification` are source-retention options: a
//! binary's descriptors never hold them, a set written with
//! `protoc --retain_options` does. Those are rendered live and compile back
//! to the same set; a set without them renders as before.

use crate::common::{protoback, protoc, render_set, stock_include, tmp, tools};
use std::path::Path;

/// Three declarations (one matching an `extend`, one repeated, one
/// reserved) and a range with `verification` alone.
const DECLARED: &str = r#"syntax = "proto2";

package t;

message M {
  extensions 100 to 199 [
    declaration = { number: 100, full_name: ".t.a", type: "int32" },
    declaration = { number: 101, full_name: ".t.b", type: ".t.M", repeated: true },
    declaration = { number: 102, reserved: true }
  ];
  extensions 300 to 399 [verification = UNVERIFIED];
}

extend M { optional int32 a = 100; }
"#;

/// `name` in `dir` compiled to `out`, source-retention options kept or not.
fn compile(dir: &Path, name: &str, out: &Path, retain: bool) -> Vec<u8> {
    let mut args = vec![
        format!("-I{}", dir.display()),
        format!("--descriptor_set_out={}", out.display()),
    ];
    if retain {
        args.push("--retain_options".into());
    }
    args.push(name.into());
    protoc(args);
    std::fs::read(out).unwrap()
}

/// protoback run on `files` under `input`, into `output`; its stderr.
fn render(input: &Path, output: &Path, files: &[&str]) -> String {
    let mut args = vec![
        format!("-I{}", input.display()),
        format!("--proto-out={}", output.display()),
    ];
    args.extend(files.iter().map(|f| f.to_string()));
    let run = protoback(&args);
    assert_eq!(run.code, Some(0), "{}", run.stderr);
    run.stderr
}

/// `source` compiled with the options retained, rendered, and the rendering
/// compiled the same way: both sets, and the rendered text.
fn round_trip(test: &str, source: &str) -> (Vec<u8>, Vec<u8>, String) {
    let dir = tmp(test);
    let (src, input, output) = (dir.join("src"), dir.join("in"), dir.join("out"));
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&input).unwrap();
    std::fs::write(src.join("d.proto"), source).unwrap();
    let before = compile(&src, "d.proto", &input.join("d.pb"), true);
    render(&input, &output, &["d.pb"]);
    let text = std::fs::read_to_string(output.join("d.proto")).unwrap();
    let after = compile(&output, "d.proto", &dir.join("again.pb"), true);
    (before, after, text)
}

/// The lines of a set's rendering that open a declaration.
fn declarations(set: &[u8]) -> usize {
    render_set(set)
        .iter()
        .filter(|l| l.trim_start().starts_with("declaration "))
        .count()
}

#[test]
fn test_declarations_round_trip() {
    if !tools(&["protoc"]) {
        return;
    }
    let (before, after, text) = round_trip("test_declarations_round_trip", DECLARED);
    assert_eq!(declarations(&before), 3, "{text}");
    assert_eq!(text.matches("declaration = {").count(), 3, "{text}");
    assert!(!text.contains("///"), "{text}");
    assert_eq!(before, after, "{}", crate::common::pb_diff(&before, &after));
}

/// The range with `verification` alone: an orphan before spec 0521 S2,
/// live after.
#[test]
fn test_verification_alone_is_live() {
    if !tools(&["protoc"]) {
        return;
    }
    let source = r#"syntax = "proto2";

package t;

message M {
  extensions 300 to 399 [verification = UNVERIFIED];
}
"#;
    let (before, after, text) = round_trip("test_verification_alone_is_live", source);
    assert!(
        text.contains("  extensions 300 to 399 [verification = UNVERIFIED];\n"),
        "{text}"
    );
    assert!(!text.contains("///"), "{text}");
    assert_eq!(before, after, "{}", crate::common::pb_diff(&before, &after));
}

/// G2: a set compiled without the options renders as before spec 0521.
#[test]
fn test_a_stripped_set_renders_bare_ranges() {
    if !tools(&["protoc"]) {
        return;
    }
    let dir = tmp("test_a_stripped_set_renders_bare_ranges");
    let (src, input, output) = (dir.join("src"), dir.join("in"), dir.join("out"));
    std::fs::create_dir_all(&src).unwrap();
    std::fs::create_dir_all(&input).unwrap();
    std::fs::write(src.join("d.proto"), DECLARED).unwrap();
    compile(&src, "d.proto", &input.join("d.pb"), false);
    render(&input, &output, &["d.pb"]);
    let text = std::fs::read_to_string(output.join("d.proto")).unwrap();
    assert_eq!(
        text,
        r#"// d.proto

syntax = "proto2";

package t;

message M {
  extensions 100 to 199;
  extensions 300 to 399;
}

extend M {
  optional int32 a = 100;
}
"#
    );
}

/// protobuf's own descriptor.proto: its declarations, kept, come back; the
/// set built without them renders none.
#[test]
fn test_descriptor_proto_declarations() {
    if !tools(&["protoc"]) {
        return;
    }
    let dir = tmp("test_descriptor_proto_declarations");
    let name = "google/protobuf/descriptor.proto";
    for retain in [true, false] {
        let run = dir.join(if retain { "kept" } else { "stripped" });
        let (input, output) = (run.join("in"), run.join("out"));
        std::fs::create_dir_all(input.join("google/protobuf")).unwrap();
        let before = compile(
            &stock_include(),
            name,
            &input.join("google/protobuf/descriptor.pb"),
            retain,
        );
        render(&input, &output, &["google/protobuf/descriptor.pb"]);
        let text = std::fs::read_to_string(output.join(name)).unwrap();
        if retain {
            assert!(declarations(&before) > 0);
            let after = compile(&output, name, &run.join("again.pb"), true);
            assert_eq!(declarations(&after), declarations(&before), "{text}");
            assert_eq!(
                text.matches("declaration = {").count(),
                declarations(&before)
            );
        } else {
            assert_eq!(declarations(&before), 0);
            assert!(!text.contains("declaration = {"), "{text}");
        }
    }
}

/// `source` without its `[declaration = {…}]` lists, and without the
/// `declaration` field: a descriptor.proto older than the option.
fn without_declarations(source: &str) -> String {
    let mut out = String::new();
    let mut rest = source;
    while let Some(at) = rest.find("declaration = {") {
        let open = rest[..at].rfind('[').unwrap();
        let close = at + rest[at..].find("];").unwrap();
        out.push_str(rest[..open].trim_end());
        out.push(';');
        rest = &rest[close + 2..];
    }
    out.push_str(rest);
    out.lines()
        .filter(|l| !l.contains("repeated Declaration declaration = 2"))
        .map(|l| format!("{l}\n"))
        .collect()
}

/// S4: read against a descriptor.proto that lacks the field, the
/// declarations are unknown fields, written as orphans with W22.
#[test]
fn test_a_descriptor_without_the_field() {
    if !tools(&["protoc"]) {
        return;
    }
    let dir = tmp("test_a_descriptor_without_the_field");
    let (src, old, input, output) = (
        dir.join("src"),
        dir.join("old"),
        dir.join("in"),
        dir.join("out"),
    );
    let name = "google/protobuf/descriptor.proto";
    std::fs::create_dir_all(src.join("google/protobuf")).unwrap();
    std::fs::create_dir_all(old.join("google/protobuf")).unwrap();
    std::fs::create_dir_all(input.join("google/protobuf")).unwrap();
    std::fs::write(src.join("d.proto"), DECLARED).unwrap();
    compile(&src, "d.proto", &input.join("d.pb"), true);
    let stock = std::fs::read_to_string(stock_include().join(name)).unwrap();
    std::fs::write(old.join(name), without_declarations(&stock)).unwrap();
    compile(
        &old,
        name,
        &input.join("google/protobuf/descriptor.pb"),
        false,
    );
    let stderr = render(&input, &output, &["d.pb", "google/protobuf/descriptor.pb"]);
    if crate::via_text::on() {
        // protoc prints the option by its name, which the input's
        // descriptor.proto lacks: the text path skips it, with T4.
        assert!(
            stderr.contains(
                "field declaration of google.protobuf.ExtensionRangeOptions is declared nowhere"
            ),
            "{stderr}"
        );
        return;
    }
    assert!(
        stderr.contains(
            "option field 2 of google.protobuf.ExtensionRangeOptions is declared nowhere"
        ),
        "{stderr}"
    );
    let text = std::fs::read_to_string(output.join("d.proto")).unwrap();
    assert!(text.contains("  extensions 100 to 199;\n///[\n"), "{text}");
    assert_eq!(text.matches("/// <2> = ").count(), 3, "{text}");
    assert!(text.contains("[verification = UNVERIFIED];"), "{text}");
}
