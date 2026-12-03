// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Source-only features a descriptor lacks, assumed as the caller declares
//! (spec 0523).
//!
//! A compiler strips `enforce_naming_style` and `default_symbol_visibility`
//! from what it embeds; a file that set them to compile renders to a file
//! protoc refuses. `--assume-feature` writes the value declared, marked; a
//! feature the descriptor holds is written as stored (S9), never replaced.

use crate::common::{protoback, protoc, render_to, tmp, tools, write};
use std::path::Path;

/// An edition 2024 file whose names protoc's 2024 style refuses, opting out.
const NAMING: &str = r#"edition = "2024";

package n;

option features.enforce_naming_style = STYLE_LEGACY;

message bad_name {
  int32 BadField = 1;
}
"#;

const MARK: &str = "  // assumed: not in the descriptor (--assume-feature)";

/// `names` under `dir` compiled into the set `out`: imports included,
/// source-retention options kept or not, edition 2026 allowed.
fn compile(dir: &Path, names: &[&str], out: &Path, retain: bool) -> Vec<u8> {
    let mut args = vec![
        format!("-I{}", dir.display()),
        "--include_imports".into(),
        "--experimental_editions".into(),
        format!("--descriptor_set_out={}", out.display()),
    ];
    if retain {
        args.push("--retain_options".into());
    }
    args.extend(names.iter().map(|n| n.to_string()));
    protoc(args);
    std::fs::read(out).unwrap()
}

/// Whether protoc compiles `name` under `dir`, and what it said.
fn compiles(dir: &Path, name: &str) -> (bool, String) {
    let o = std::process::Command::new("protoc")
        .arg(format!("-I{}", dir.display()))
        .args(["--experimental_editions", "-o", "/dev/null", name])
        .output()
        .unwrap();
    (
        o.status.success(),
        String::from_utf8_lossy(&o.stderr).into_owned(),
    )
}

/// `source` as `n.proto`, compiled into `in/n.pb`.
fn naming_input(dir: &Path, retain: bool) -> Vec<u8> {
    write(&dir.join("src/n.proto"), NAMING);
    std::fs::create_dir_all(dir.join("in")).unwrap();
    compile(&dir.join("src"), &["n.proto"], &dir.join("in/n.pb"), retain)
}

/// Test plan 1: stripped, the rendering is refused; declared, the line is
/// written, marked, W38, and the rendering compiles back to the input.
#[test]
fn test_an_assumed_naming_style() {
    if !tools(&["protoc"]) {
        return;
    }
    let dir = tmp("test_an_assumed_naming_style");
    let before = naming_input(&dir, false);

    let plain = dir.join("plain");
    render_to(&dir.join("in"), &plain, &["n.pb"]);
    let (ok, said) = compiles(&plain, "n.proto");
    assert!(!ok && said.contains("should be TitleCase"), "{said}");

    let assumed = dir.join("assumed");
    let stderr = render_to(
        &dir.join("in"),
        &assumed,
        &[
            "--assume-feature",
            "enforce_naming_style=STYLE_LEGACY",
            "n.pb",
        ],
    );
    assert!(
        stderr.contains(
            "'n.proto': option features.enforce_naming_style = STYLE_LEGACY assumed: \
             not in the descriptor"
        ),
        "{stderr}"
    );
    let text = std::fs::read_to_string(assumed.join("n.proto")).unwrap();
    assert!(
        text.contains(&format!(
            "option features.enforce_naming_style = STYLE_LEGACY;{MARK}"
        )),
        "{text}"
    );
    let after = compile(&assumed, &["n.proto"], &dir.join("again.pb"), false);
    assert_eq!(before, after, "{}", crate::common::pb_diff(&before, &after));
}

/// Test plan 2 and S9: retained, the stored feature is written, unmarked,
/// whatever the declaration; the rendering compiles back to the input.
#[test]
fn test_a_stored_feature_is_written_and_kept() {
    if !tools(&["protoc"]) {
        return;
    }
    let dir = tmp("test_a_stored_feature_is_written_and_kept");
    let before = naming_input(&dir, true);
    let out = dir.join("out");
    let stderr = render_to(
        &dir.join("in"),
        &out,
        &["--assume-feature", "enforce_naming_style=STYLE2024", "n.pb"],
    );
    assert!(!stderr.contains("W38"), "{stderr}");
    let text = std::fs::read_to_string(out.join("n.proto")).unwrap();
    assert!(
        text.contains("option features.enforce_naming_style = STYLE_LEGACY;\n"),
        "{text}"
    );
    assert!(
        !text.contains("STYLE2024") && !text.contains(MARK),
        "{text}"
    );
    let after = compile(&out, &["n.proto"], &dir.join("again.pb"), true);
    assert_eq!(before, after, "{}", crate::common::pb_diff(&before, &after));
}

/// Test plan 3: an edition 2026 file exporting a nested message, which its
/// default `STRICT` forbids; the visibility declared for 2026 alone.
#[test]
fn test_an_assumed_visibility_for_2026() {
    if !tools(&["protoc"]) {
        return;
    }
    let dir = tmp("test_an_assumed_visibility_for_2026");
    write(
        &dir.join("src/a.proto"),
        "edition = \"2026\";\npackage a;\n\
         option features.default_symbol_visibility = EXPORT_TOP_LEVEL;\n\
         message Outer {\n  export message Inner { int32 x = 1; }\n}\n",
    );
    write(
        &dir.join("src/b.proto"),
        "edition = \"2026\";\npackage b;\nimport \"a.proto\";\n\
         message User { a.Outer.Inner i = 1; }\n",
    );
    std::fs::create_dir_all(dir.join("in")).unwrap();
    compile(&dir.join("src"), &["b.proto"], &dir.join("in/s.pb"), false);

    let plain = dir.join("plain");
    render_to(&dir.join("in"), &plain, &["s.pb"]);
    let (ok, said) = compiles(&plain, "a.proto");
    assert!(!ok && said.contains("STRICT"), "{said}");

    // Declared for 2024 only: nothing changes in a 2026 file.
    let other = dir.join("other");
    let stderr = render_to(
        &dir.join("in"),
        &other,
        &[
            "--assume-feature",
            "2024:default_symbol_visibility=EXPORT_TOP_LEVEL",
            "s.pb",
        ],
    );
    assert!(!stderr.contains("W38"), "{stderr}");

    let assumed = dir.join("assumed");
    render_to(
        &dir.join("in"),
        &assumed,
        &[
            "--assume-feature",
            "2026:default_symbol_visibility=EXPORT_TOP_LEVEL",
            "--export-used",
            "s.pb",
        ],
    );
    let text = std::fs::read_to_string(assumed.join("a.proto")).unwrap();
    assert!(
        text.contains(&format!(
            "option features.default_symbol_visibility = EXPORT_TOP_LEVEL;{MARK}"
        )),
        "{text}"
    );
    // --export-used computes with the default assumed (S5): Inner is
    // exported as stored, nothing added.
    assert!(!text.contains("export used"), "{text}");
    let (ok, said) = compiles(&assumed, "b.proto");
    assert!(ok, "{said}");
}

/// Test plan 4: the declarations S2 refuses, each a usage error.
#[test]
fn test_refused_declarations() {
    if !tools(&["protoc"]) {
        return;
    }
    let dir = tmp("test_refused_declarations");
    naming_input(&dir, false);
    for (args, said) in [
        (vec!["bad"], "'bad' is not [EDITION:]FEATURE=VALUE"),
        (
            vec!["field_presence=IMPLICIT"],
            "'field_presence' is not a source-only feature",
        ),
        (
            vec!["enforce_naming_style=NOPE"],
            "'NOPE' is not a value of 'enforce_naming_style'",
        ),
        (
            vec!["2099:enforce_naming_style=STYLE_LEGACY"],
            "no edition '2099' in the descriptor",
        ),
        (
            vec![
                "enforce_naming_style=STYLE_LEGACY",
                "enforce_naming_style=STYLE2024",
            ],
            "'enforce_naming_style' declared twice for one edition",
        ),
    ] {
        let mut argv: Vec<String> = vec![
            format!("-I{}", dir.join("in").display()),
            format!("--proto-out={}", dir.join("out").display()),
        ];
        for a in &args {
            argv.extend(["--assume-feature".to_string(), a.to_string()]);
        }
        argv.push("n.pb".into());
        let run = protoback(&argv);
        assert_eq!(run.code, Some(2), "{args:?}: {}", run.stderr);
        assert!(run.stderr.contains(said), "{args:?}: {}", run.stderr);
    }
}
