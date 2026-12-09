// SPDX-FileCopyrightText: 2025-2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
// SPDX-FileCopyrightText: 2025-2026 THALES CLOUD SECURISE SAS
//
// SPDX-License-Identifier: MIT

//! End-to-end tests driven by the craft_a fixture registry (spec 0009).

use std::path::{Path, PathBuf};
use std::process::Command;

// Pull in the protocraft module (test-only).
#[path = "../src/protocraft/mod.rs"]
mod protocraft;

use protocraft::craft_a;

// ── Helpers ───────────────────────────────────────────────────────────────────

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

fn index_schema(name: &str) -> Option<(String, String)> {
    let index_path = repo_root().join("fixtures/index.toml");
    let text = std::fs::read_to_string(&index_path)
        .unwrap_or_else(|e| panic!("cannot read {}: {}", index_path.display(), e));
    let doc: toml::Value = text
        .parse()
        .unwrap_or_else(|e| panic!("cannot parse index.toml: {e}"));
    doc.get("fixture")
        .and_then(|v| v.as_array())
        .unwrap_or(&vec![])
        .iter()
        .find(|entry| entry["name"].as_str() == Some(name))
        .map(|entry| {
            (
                entry["schema"].as_str().unwrap().to_owned(),
                entry["message"].as_str().unwrap().to_owned(),
            )
        })
}

fn schema_path(schema_rel: &str) -> PathBuf {
    let generated = ["descriptor.pb", "knife.pb", "enum_collision.pb"];
    if let Some(name) = generated
        .iter()
        .find(|&&n| schema_rel == format!("fixtures/schemas/{n}"))
    {
        return PathBuf::from(env!("OUT_DIR")).join(name);
    }
    repo_root().join(schema_rel)
}

/// A `Command` for the `prototext` binary with the database
/// environment variables removed (spec 0228 S8).
///
/// The dev-shell exports `PROTOTEXT_DESCRIPTOR_SET`, and `nix-build` does
/// not. Every test here passes `--db` explicitly or means to
/// exercise the built-in fallback, so an inherited value would silently
/// make the two environments test different things.
fn prototext_cmd() -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_prototext"));
    cmd.env_remove("PROTOTOOLS_DB")
        .env_remove("PROTOTEXT_DESCRIPTOR_SET")
        .env_remove("PROTOTEXT_DEFAULT_DESCRIPTOR")
        .env_remove("PROTOTOOLS_CATALOG");
    cmd
}

/// Run `prototext --db <schema> decode --type <message>` on binary
/// input, then `prototext encode` on the text output.
/// Returns (text, re-encoded binary).
fn cli_roundtrip(
    wire: &[u8],
    schema_path: &Path,
    message: &str,
    annotations: bool,
) -> (Vec<u8>, Vec<u8>) {
    let mut decode_cmd = prototext_cmd();
    decode_cmd
        .arg("--db")
        .arg(schema_path)
        .arg("decode")
        .args(["--type", message]);
    if !annotations {
        decode_cmd.arg("--no-annotations");
    }
    let decode_out = decode_cmd
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn prototext")
        .wait_with_output_and_stdin(wire);

    assert!(
        decode_out.status.success(),
        "prototext decode failed:\n{}",
        String::from_utf8_lossy(&decode_out.stderr)
    );
    let text = decode_out.stdout;

    let encode_out = prototext_cmd()
        .arg("encode")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn prototext")
        .wait_with_output_and_stdin(&text);

    assert!(
        encode_out.status.success(),
        "prototext encode failed:\n{}",
        String::from_utf8_lossy(&encode_out.stderr)
    );

    (text, encode_out.stdout)
}

trait SpawnExt {
    fn wait_with_output_and_stdin(self, input: &[u8]) -> std::process::Output;
}

impl SpawnExt for std::process::Child {
    fn wait_with_output_and_stdin(mut self, input: &[u8]) -> std::process::Output {
        use std::io::Write;
        if let Some(mut stdin) = self.stdin.take() {
            stdin.write_all(input).ok();
        }
        self.wait_with_output().expect("wait_with_output failed")
    }
}

// ── §3.1 Lossless round-trip with annotations (all fixtures) ─────────────────

/// CLI: `prototext decode` then `prototext encode` must reproduce the original wire bytes.
///
/// Pipeline: craft_a() → wire → `prototext decode` → text → `prototext encode` → wire2
/// Assert: wire2 == wire (bit-exact).
#[test]
fn fixture_roundtrip_annotated_craft_a() {
    let mut ran = 0;
    let mut skipped = 0;

    for &(name, func) in craft_a::ALL_FIXTURES {
        let Some((schema_rel, message)) = index_schema(name) else {
            eprintln!("SKIP  {name} (not in index.toml)");
            skipped += 1;
            continue;
        };

        let wire = func();
        let sp = schema_path(&schema_rel);
        let (text, wire2) = cli_roundtrip(&wire, &sp, &message, true);

        assert_eq!(
            wire2,
            wire,
            "{name}: binary→text→binary round-trip must be bit-exact\n  text:\n{}",
            String::from_utf8_lossy(&text),
        );
        ran += 1;
    }

    eprintln!("fixture_roundtrip_annotated_craft_a: {ran} passed, {skipped} skipped");
    assert!(ran > 0, "no fixtures ran");
}

// ── §3.3 Unknown LEN field decoded as nested message (spec 0097) ─────────────

/// A hand-crafted SwissArmyKnife wire payload that contains a known field
/// (field 25 / int32Op = 42) followed by an unknown LEN field (field 9001)
/// whose payload is itself a valid protobuf message.
///
/// Spec 0097 S3 requires that the unknown LEN field be rendered as a nested
/// message (not raw bytes), and that the round-trip is lossless.
///
/// Wire layout (16 bytes):
///   \xc8\x01      — tag: field 25, wire type 0 (varint)
///   \x2a          — value: 42
///   \xca\xb2\x04  — tag: field 9001, wire type 2 (LEN)
///   \x09          — length: 9
///   \x08\x07      — inner field 1, varint 7
///   \x12\x05hello — inner field 2, string "hello"
#[test]
fn unknown_len_decoded_as_nested_message() {
    #[rustfmt::skip]
    let wire: &[u8] = &[
        0xc8, 0x01,              // tag: field 25, varint
        0x2a,                    // value: 42
        0xca, 0xb2, 0x04,        // tag: field 9001, LEN
        0x09,                    // length: 9
        0x08, 0x07,              // inner: field 1 varint 7
        0x12, 0x05,              // inner: field 2 LEN length 5
        b'h', b'e', b'l', b'l', b'o', // "hello"
    ];

    let sp = schema_path("fixtures/schemas/knife.pb");
    let (text, wire2) = cli_roundtrip(wire, &sp, "SwissArmyKnife", true);
    let text_str = String::from_utf8_lossy(&text);

    // The unknown field must be rendered as a nested message (brace syntax),
    // not as raw bytes.
    assert!(
        text_str.contains("9001 {"),
        "unknown LEN field must be rendered as nested message, got:\n{text_str}"
    );

    // Round-trip must be lossless.
    assert_eq!(
        wire2, wire,
        "binary→text→binary round-trip must be bit-exact\n  text:\n{text_str}"
    );
}

// ── Spec 0106 TC-7: --type typo suggests the closest match ───────────────────

/// `decode --type <typo>` against a schema containing a near-but-not-exact
/// match must report a closest-match-by-edit-distance suggestion, not a
/// full dump of every message name in the pool.
#[test]
fn decode_type_typo_suggests_closest_match() {
    let sp = schema_path("fixtures/schemas/knife.pb");
    let out = prototext_cmd()
        .arg("--db")
        .arg(&sp)
        .arg("decode")
        .args(["--type", "SwissArmyKnif"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn prototext")
        .wait_with_output_and_stdin(&[]);
    assert!(
        !out.status.success(),
        "decode with a nonexistent --type must fail"
    );
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(
        stderr.contains("did you mean 'SwissArmyKnife'?"),
        "expected closest-match suggestion, got: {stderr}"
    );
}

// ── Spec 0238 S11: the CLI's ScoringOpts still carries what the flags say ────

/// `prototext score` must keep honoring `--no-expand-any`.
///
/// This drives the binary rather than `score_all` on purpose. `run.rs` builds
/// `ScoringOpts` at three sites, and spec 0238 S11 converted them to
/// `..Default::default()` so future fields cost nothing — which is exactly
/// the shape that lets a flag quietly stop being wired up, since a dropped
/// field then silently takes its default instead of failing to compile.
/// `ScoringOpts::default()` would agree with the CLI either way, so a
/// library-level test cannot see the difference.
///
/// The payload is a `google.protobuf.Option` whose `value` is an `Any`
/// wrapping a `Duration`: Any expansion is reached only from a *field*
/// pointing at the Any block, so the Any has to be nested rather than the
/// scored type itself. Expanded, the inner `seconds` is a third match.
#[test]
#[cfg(feature = "wkt-db")]
fn score_still_honors_no_expand_any() {
    #[rustfmt::skip]
    let payload: &[u8] = &[
        0x0a, 0x01, b'x',                       // Option.name = "x"
        0x12, 0x32,                             // Option.value, LEN 50
          0x0a, 0x2c,                           //   Any.type_url, LEN 44
            b't', b'y', b'p', b'e', b'.', b'g', b'o', b'o', b'g', b'l', b'e',
            b'a', b'p', b'i', b's', b'.', b'c', b'o', b'm', b'/',
            b'g', b'o', b'o', b'g', b'l', b'e', b'.', b'p', b'r', b'o', b't',
            b'o', b'b', b'u', b'f', b'.', b'D', b'u', b'r', b'a', b't', b'i',
            b'o', b'n',
          0x12, 0x02,                           //   Any.value, LEN 2
            0x08, 0x05,                         //     Duration.seconds = 5
    ];

    let score = |extra: &[&str]| -> String {
        let out = prototext_cmd()
            .args([
                "score",
                "--type",
                "google.protobuf.Option",
                "--assume-binary",
            ])
            .args(extra)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("failed to spawn prototext")
            .wait_with_output_and_stdin(payload);
        assert!(
            out.status.success(),
            "prototext score failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("score output is UTF-8")
    };

    assert!(
        score(&[]).contains("score: 3"),
        "expanding the Any must score the wrapped Duration's field too, got:\n{}",
        score(&[])
    );
    assert!(
        score(&["--no-expand-any"]).contains("score: 2"),
        "--no-expand-any must score the Any's value as plain bytes, got:\n{}",
        score(&["--no-expand-any"])
    );
}

// ── Spec 0314: the CLI scores a whole file ───────────────────────────────────

/// A capture cut mid-token is scored, not vetoed, and says that it was cut.
///
/// Driven through the binary for the same reason as the test above: the three
/// `ScoringOpts` literals use `..Default::default()`, so a field that stops
/// being wired up takes its default silently rather than failing to compile,
/// and `ScoringOpts::default()` has `end_undeclared: false`.
///
/// `score --type` rather than `list-schemas`, so the assertion does not depend
/// on which of the well-known types happens to rank first; `list-schemas` is
/// checked only for being non-empty, which is the half of the defect the
/// reader actually met.
#[test]
#[cfg(feature = "wkt-db")]
fn a_cut_capture_is_scored_and_says_so() {
    // `google.protobuf.Option { name: "xyz" }`, then a second field whose
    // length prefix claims 50 bytes and delivers two.
    let intact: &[u8] = &[0x0a, 0x03, b'x', b'y', b'z'];
    let cut: &[u8] = &[0x0a, 0x03, b'x', b'y', b'z', 0x12, 0x32, 0x0a, 0x2c];

    let run = |args: &[&str], payload: &[u8]| -> String {
        let out = prototext_cmd()
            .args(args)
            .arg("--assume-binary")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("failed to spawn prototext")
            .wait_with_output_and_stdin(payload);
        assert!(
            out.status.success(),
            "prototext {:?} failed:\n{}",
            args,
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).expect("output is UTF-8")
    };

    let score = ["score", "--type", "google.protobuf.Option"];
    let cut_score = run(&score, cut);
    assert!(
        !cut_score.contains("truncated: 0"),
        "a cut capture must report a non-zero truncated count, got:\n{cut_score}"
    );
    assert!(
        !cut_score.contains("vetoed"),
        "a cut capture must not be vetoed, got:\n{cut_score}"
    );

    let intact_score = run(&score, intact);
    assert!(
        intact_score.contains("truncated: 0"),
        "an intact capture must report truncated: 0, got:\n{intact_score}"
    );

    let listed = run(&["list-schemas", "--top", "1", "--detailed-score"], cut);
    assert!(
        listed.contains("- type: "),
        "a cut capture must offer at least one candidate, got:\n{listed}"
    );
}

// ── Spec 0548: candidates by name ────────────────────────────────────────────

/// Runs prototext on `payload` from stdin, as binary; (status, stdout, stderr).
#[cfg(feature = "wkt-db")]
fn on_stdin(args: &[&str], payload: &[u8]) -> (Option<i32>, String, String) {
    let out = prototext_cmd()
        .args(args)
        .arg("--assume-binary")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("failed to spawn prototext")
        .wait_with_output_and_stdin(payload);
    (
        out.status.code(),
        String::from_utf8_lossy(&out.stdout).into_owned(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Test plan 1: list-schemas ranks only the matching types, says so, and a
/// pattern matching nothing fails naming it.
#[test]
#[cfg(feature = "wkt-db")]
fn candidates_by_name() {
    // Field 1, a string: every well-known type with a string field 1 ties.
    let blob: &[u8] = &[0x0a, 0x03, b'x', b'y', b'z'];
    let (code, all, err) = on_stdin(&["list-schemas"], blob);
    assert_eq!(code, Some(0), "{err}");
    assert!(all.matches("- type: ").count() > 1, "{all}");
    assert!(!all.contains("candidates:"), "{all}");

    let (code, only, err) = on_stdin(
        &["list-schemas", "--candidates", "google.protobuf.Option*"],
        blob,
    );
    assert_eq!(code, Some(0), "{err}");
    assert!(only.contains("- type: google.protobuf.Option\n"), "{only}");
    assert!(
        only.lines()
            .filter(|l| l.trim_start().starts_with("- type: "))
            .all(|l| l.contains("google.protobuf.Option")),
        "{only}"
    );
    assert!(
        only.contains("  candidates:\n    patterns:\n    - 'google.protobuf.Option*'\n    types: "),
        "{only}"
    );

    let (code, by_file, err) = on_stdin(
        &[
            "list-schemas",
            "--top",
            "50",
            "--candidate-files",
            "google/protobuf/type.proto",
        ],
        blob,
    );
    assert_eq!(code, Some(0), "{err}");
    assert!(
        by_file.contains("- type: google.protobuf.Option\n"),
        "{by_file}"
    );
    assert!(
        !by_file.contains("google.protobuf.FileDescriptorProto"),
        "{by_file}"
    );

    let (code, _, err) = on_stdin(&["list-schemas", "--candidates", "no.such.*"], blob);
    assert_eq!(code, Some(1), "{err}");
    // Spec 0551 S9: the error names the database.
    assert!(
        err.contains("no candidate type matches no.such.* in (built-in well-known types)"),
        "{err}"
    );
}

/// Test plan 2: a blob tying among types decodes clearly once the others
/// are left out.
#[test]
#[cfg(feature = "wkt-db")]
fn inference_among_candidates() {
    let blob: &[u8] = &[0x0a, 0x03, b'x', b'y', b'z'];
    let (code, out, err) = on_stdin(&["decode"], blob);
    assert_eq!(code, Some(0), "{err}");
    assert!(
        err.contains("ambiguous") || out.is_empty(),
        "a tie: {out}{err}"
    );

    let (code, out, err) = on_stdin(&["decode", "--candidates", "google.protobuf.Option"], blob);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.contains("# Type: google.protobuf.Option"), "{out}{err}");
    assert!(out.contains("name: \"xyz\""), "{out}");
}

// ── §3.2 No crash without annotations (all fixtures) ─────────────────────────

/// CLI: `prototext decode --no-annotations` must exit 0 for every fixture.
///
/// Without annotations the header is suppressed and encode is not possible,
/// so this test only checks that decode itself succeeds cleanly.
#[test]
fn fixture_no_panic_no_annotations() {
    let mut ran = 0;
    let mut skipped = 0;

    for &(name, func) in craft_a::ALL_FIXTURES {
        let Some((schema_rel, message)) = index_schema(name) else {
            eprintln!("SKIP  {name} (not in index.toml)");
            skipped += 1;
            continue;
        };

        let wire = func();
        let sp = schema_path(&schema_rel);
        let out = prototext_cmd()
            .arg("--db")
            .arg(&sp)
            .arg("decode")
            .args(["--type", &message])
            .arg("--no-annotations")
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .expect("failed to spawn prototext")
            .wait_with_output_and_stdin(&wire);
        assert!(
            out.status.success(),
            "{name}: prototext decode --no-annotations must exit 0:\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
        ran += 1;
    }

    eprintln!("fixture_no_panic_no_annotations: {ran} passed, {skipped} skipped");
    assert!(ran > 0, "no fixtures ran");
}

// ── Spec 0540: prototext in scripts ───────────────────────────────────────────

/// S4: a reader gone (`prototext decode … | head`) stops prototext
/// quietly, exit 0. Far more text than a pipe holds, the pipe's read end
/// closed before prototext writes.
#[test]
fn closed_stdout_exits_zero() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("e2e-closed-stdout");
    std::fs::create_dir_all(&dir).unwrap();
    let blob = dir.join("big.pb");
    std::fs::write(&blob, [0x08u8, 0x01].repeat(100_000)).unwrap();
    let mut child = prototext_cmd()
        .args(["decode", "--raw"])
        .arg(&blob)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(0), "{stderr}");
    assert_eq!(stderr, "");
}

/// S5: the top-level options parse the same after the subcommand.
#[test]
fn options_after_the_subcommand() {
    use clap::Parser as _;
    let parse = |args: &[&str]| format!("{:?}", prototext::Cli::try_parse_from(args).unwrap());
    assert_eq!(
        parse(&["prototext", "encode", "a.txtpb", "-o", "a.pb", "-q"]),
        parse(&["prototext", "-o", "a.pb", "-q", "encode", "a.txtpb"]),
    );
    assert_eq!(
        parse(&[
            "prototext",
            "decode",
            "a.pb",
            "--db",
            "d.desc",
            "--in-dir",
            "in"
        ]),
        parse(&[
            "prototext",
            "--db",
            "d.desc",
            "--in-dir",
            "in",
            "decode",
            "a.pb"
        ]),
    );
    assert_eq!(
        parse(&["prototext", "decode", "a.pb", "-O", "out"]),
        parse(&["prototext", "-O", "out", "decode", "a.pb"]),
    );
}

/// S6: every example of `prototext --help` parses.
#[test]
fn help_examples_parse() {
    use clap::{CommandFactory as _, Parser as _};
    // clap's own consistency checks, which release-like builds skip:
    // global options clashing with a subcommand's.
    prototext::Cli::command().debug_assert();
    let help = prototext::Cli::command()
        .get_after_help()
        .expect("prototext's help has examples")
        .to_string();
    let examples = help
        .replace("\\\n", " ")
        .lines()
        .map(str::trim)
        .filter(|l| l.starts_with("prototext "))
        .map(String::from)
        .collect::<Vec<_>>();
    assert_eq!(examples.len(), 5, "{help}");
    for example in &examples {
        let words: Vec<&str> = example.split_whitespace().collect();
        if let Err(e) = prototext::Cli::try_parse_from(&words) {
            panic!("{example}: {e}");
        }
    }
}

/// S3: without the scoring graph beside the descriptor, the message names
/// the path looked for.
#[test]
fn missing_graph_names_its_path() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("e2e-missing-graph");
    std::fs::create_dir_all(&dir).unwrap();
    // An empty FileDescriptorSet.
    std::fs::write(dir.join("x.desc"), b"").unwrap();
    std::fs::write(dir.join("a.pb"), [0x08u8, 0x01]).unwrap();
    let out = prototext_cmd()
        .current_dir(&dir)
        .args(["list-schemas", "a.pb", "--db", "x.desc"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("no x/hopcroft.rkyv"), "{stderr}");
}

// ── Spec 0542: byte ranges as input ───────────────────────────────────────────

/// `Outer { 1: 42, 2: "abc" }` between junk bytes: the message is 4..11.
const EMBEDDED: &[u8] = b"JUNK\x08\x2a\x12\x03abcJUNK";

fn embedded(test: &str) -> (PathBuf, PathBuf) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("b.bin"), EMBEDDED).unwrap();
    std::fs::write(dir.join("cut.pb"), &EMBEDDED[4..11]).unwrap();
    (dir.clone(), dir.join("b.bin"))
}

fn run_in(dir: &Path, args: &[&str]) -> std::process::Output {
    prototext_cmd()
        .current_dir(dir)
        .args(args)
        .output()
        .unwrap()
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

/// Test plan 3: a range decodes as its bytes cut out would, with the
/// `# Range:` line after the header, or first without one; the annotated
/// output encodes back to the range's bytes.
#[test]
fn decode_a_range() {
    let (dir, blob) = embedded("e2e-decode-a-range");
    let range_line = format!("# Range: {}@4..11\n", blob.display());
    for (flags, header) in [
        (&["--raw"][..], "#@ prototext: protoc\n"),
        (&["--raw", "--no-annotations"][..], ""),
    ] {
        let decode = |input: &str| {
            let out = run_in(&dir, &[&["decode"], flags, &[input]].concat());
            assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
            text(&out.stdout)
        };
        let cut = decode("cut.pb");
        let body = cut.strip_prefix(header).expect("the header comes first");
        assert_eq!(
            decode("b.bin@4..11"),
            format!("{header}{range_line}\n{body}")
        );
        assert_eq!(
            decode("b.bin@0x4..0xB"),
            format!("{header}{range_line}\n{body}")
        );
    }

    let out = run_in(&dir, &["decode", "--raw", "b.bin@4..11", "-o", "t.txtpb"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let out = run_in(&dir, &["encode", "t.txtpb"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert_eq!(out.stdout, &EMBEDDED[4..11]);
}

/// Test plan 5, and S3's checks through the command line: `path:` carries
/// the range; a glob or a directory with a range, `--in-place` with one,
/// `encode` of one, a range past the end and a mistyped one are refused,
/// each saying why.
#[test]
fn list_schemas_a_range() {
    let (dir, blob) = embedded("e2e-list-schemas-a-range");
    let out = run_in(&dir, &["list-schemas", "b.bin@4..11"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    let stdout = text(&out.stdout);
    let path = format!("- path: {}@4..11\n", blob.display());
    assert!(stdout.starts_with(&path), "{stdout}");

    for (args, why) in [
        (
            &["decode", "--raw", "*.bin@4..11"][..],
            "a range applies to one file",
        ),
        (
            &["decode", "--raw", ".@4..11"][..],
            "a range applies to one file",
        ),
        (
            &["decode", "--raw", "-i", "b.bin@4..11"][..],
            "--in-place would replace",
        ),
        (&["encode", "b.bin@4..11"][..], "encode reads text"),
        (
            &["decode", "--raw", "b.bin@4..99"][..],
            "END 99 is past the end of the file (15 bytes)",
        ),
        (
            &["decode", "--raw", "b.bin@4..1x"][..],
            "b.bin@4..1x: not a range: 4..1x",
        ),
        (
            &["decode", "--raw", "b.bin@4.."][..],
            "open end: not supported yet",
        ),
    ] {
        let out = run_in(&dir, args);
        let stderr = text(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{args:?}: {stderr}");
        assert!(stderr.contains(why), "{args:?}: {stderr}");
    }

    // With -O, the output is named after the argument.
    let out = run_in(&dir, &["decode", "--raw", "-O", "out", "b.bin@4..11"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(dir.join("out/b.bin@4..11").is_file());
}

// ── Spec 0551 S6: decode --field ──────────────────────────────────────────────

/// A `FileDescriptorProto` after 3 junk bytes: `name`, a `message_type`
/// `M` with a field `f`, and field 99, undeclared, holding a message.
fn file_with_fields(dir: &Path) -> (PathBuf, Vec<u8>) {
    fn len(number: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![number << 3 | 2, payload.len() as u8];
        out.extend_from_slice(payload);
        out
    }
    let field = [len(1, b"f"), vec![3 << 3, 7]].concat();
    let message = [len(1, b"M"), len(2, &field)].concat();
    let unknown = [vec![0xd8, 0x01, 0x05], len(2, b"x")].concat();
    let mut file = b"JNK".to_vec();
    file.extend(len(1, b"a.proto"));
    file.extend(len(4, &message));
    file.extend([0x9a, 0x06, unknown.len() as u8]);
    file.extend(&unknown);
    std::fs::create_dir_all(dir).unwrap();
    let path = dir.join("file.pb");
    std::fs::write(&path, &file).unwrap();
    (path, file)
}

/// Test plan 4: `--field` prints what the field's payload as its type
/// prints; an untyped field decodes without a schema; a scalar is refused.
#[test]
fn decode_field() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("e2e-decode-field");
    let (path, file) = file_with_fields(&dir);
    let end = file.len();
    let input = format!("{}@3..{end}", path.display());
    let file_type = "google.protobuf.FileDescriptorProto";
    let decode = |args: &[&str]| {
        let out = run_in(&dir, &[&["decode"], args].concat());
        assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
        text(&out.stdout)
    };
    // message_type: bytes 3 + 9 (name) + 2 (its tag and length) on.
    let start = 3 + 9 + 2;
    let message_end = start + 10;
    assert_eq!(
        decode(&["--type", file_type, "--field", "4", &input]),
        decode(&[
            "--type",
            "google.protobuf.DescriptorProto",
            &format!("{}@{start}..{message_end}", path.display()),
        ])
    );
    // One level down: field 2 of the message type.
    assert_eq!(
        decode(&["--type", file_type, "--field", "4/2", &input]),
        decode(&[
            "--type",
            "google.protobuf.FieldDescriptorProto",
            &format!("{}@{}..{message_end}", path.display(), start + 5),
        ])
    );
    // Field 99 has no type: no schema.
    let unknown_start = message_end + 3;
    assert_eq!(
        decode(&["--type", file_type, "--field", "99", &input]),
        decode(&[
            "--raw",
            &format!("{}@{unknown_start}..{end}", path.display()),
        ])
    );

    let refused = |args: &[&str], why: &str| {
        let out = run_in(&dir, &[&["decode"], args].concat());
        assert_eq!(out.status.code(), Some(1), "{}", text(&out.stdout));
        assert!(text(&out.stderr).contains(why), "{}", text(&out.stderr));
    };
    refused(
        &["--type", file_type, "--field", "1", &input],
        "--field 1: not a message but a string",
    );
    refused(
        &["--type", file_type, "--field", "7", &input],
        "--field 7: no field 7[0] here",
    );
}

// ── Spec 0553: streams, exit codes, old spellings ───────────────────────────

/// A blob of one varint field, in a directory of its own.
fn one_varint(test: &str) -> (PathBuf, PathBuf) {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join(test);
    std::fs::create_dir_all(&dir).unwrap();
    let blob = dir.join("m.bin");
    std::fs::write(&blob, [0x08u8, 0x01]).unwrap();
    (dir, blob)
}

/// C3: `-o -` is stdout, never a file named `-`; `-` alone reads stdin;
/// `-` with another input is a usage error.
#[test]
fn dash_is_stdout_and_stdin() {
    let (dir, blob) = one_varint("dash_is_stdout_and_stdin");
    let out = prototext_cmd()
        .current_dir(&dir)
        .args([
            "decode",
            "m.bin",
            "--type",
            "google.protobuf.Empty",
            "-o",
            "-",
        ])
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(String::from_utf8_lossy(&out.stdout).contains("1: 1"));
    assert!(!dir.join("-").exists());
    let stdin = prototext_cmd()
        .args(["decode", "-", "--type", "google.protobuf.Empty"])
        .stdin(std::fs::File::open(&blob).unwrap())
        .output()
        .unwrap();
    assert_eq!(stdin.stdout, out.stdout);
    let both = prototext_cmd()
        .args(["decode", "-", blob.to_str().unwrap()])
        .output()
        .unwrap();
    assert_eq!(both.status.code(), Some(2));
}

/// C4, test 10: `decode --strict` exits 3 when the type can't be inferred,
/// and under `-q` still prints why; without `--strict`, exit 0.
#[test]
#[cfg(feature = "wkt-db")]
fn strict_is_three_and_says_why_under_quiet() {
    let (_, blob) = one_varint("strict_is_three_and_says_why_under_quiet");
    let blob = blob.to_str().unwrap();
    let lax = prototext_cmd().args(["decode", blob]).output().unwrap();
    assert_eq!(
        lax.status.code(),
        Some(0),
        "{}",
        String::from_utf8_lossy(&lax.stderr)
    );
    let strict = prototext_cmd()
        .args(["-q", "decode", "--strict", blob])
        .output()
        .unwrap();
    assert_eq!(
        strict.status.code(),
        Some(3),
        "{}",
        String::from_utf8_lossy(&strict.stderr)
    );
    assert!(
        String::from_utf8_lossy(&strict.stderr).contains("type inference issues"),
        "{}",
        String::from_utf8_lossy(&strict.stderr)
    );
}

/// C4, F24: `is-canonical` is a predicate: any error is 2, a bad `--type`
/// included.
#[test]
fn is_canonical_errors_are_two() {
    let (_, blob) = one_varint("is_canonical_errors_are_two");
    let out = prototext_cmd()
        .args(["is-canonical", blob.to_str().unwrap(), "--type", "no.Such"])
        .output()
        .unwrap();
    assert_eq!(
        out.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

/// C7: each former spelling works, warns once in C7's form, and is a usage
/// error with its new spelling.
#[test]
fn former_spellings_warn() {
    let (dir, _) = one_varint("former_spellings_warn");
    let desc = schema_path("fixtures/schemas/knife.pb");
    let desc = desc.to_str().unwrap();
    for (old, new) in [
        (
            &["--descriptor-set", desc][..],
            "prototext: deprecated: --descriptor-set: use -d, --db\n",
        ),
        (
            &["--descriptor", desc][..],
            "prototext: deprecated: --descriptor: use -d, --db\n",
        ),
        (
            &["-I", "."][..],
            "prototext: deprecated: -I, --input-root: use --in-dir\n",
        ),
    ] {
        let out = prototext_cmd()
            .current_dir(&dir)
            .args(old)
            .args(["decode", "m.bin", "--raw"])
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(
            String::from_utf8_lossy(&out.stderr).starts_with(new),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
    let both = prototext_cmd()
        .current_dir(&dir)
        .args([
            "--db",
            desc,
            "--descriptor-set",
            desc,
            "decode",
            "m.bin",
            "--raw",
        ])
        .output()
        .unwrap();
    assert_eq!(
        both.status.code(),
        Some(2),
        "{}",
        String::from_utf8_lossy(&both.stderr)
    );
    // PROTOTOOLS_DB with an old spelling: the command line wins, no error.
    let env = prototext_cmd()
        .current_dir(&dir)
        .env("PROTOTOOLS_DB", desc)
        .args(["--descriptor-set", desc, "decode", "m.bin", "--raw"])
        .output()
        .unwrap();
    assert!(
        env.status.success(),
        "{}",
        String::from_utf8_lossy(&env.stderr)
    );
}

/// Spec 0554 test plan 10: `-d NAME` through `PROTOTOOLS_CATALOG`; a name
/// that is also a file is a usage error, 2; a missing entry fails, 1,
/// saying why.
#[test]
fn db_takes_a_catalog_name() {
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR")).join("e2e-db-catalog");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("dbs")).unwrap();
    std::fs::write(dir.join("dbs/wkt.desc"), prototext::EMBEDDED_DESCRIPTOR).unwrap();
    std::fs::write(
        dir.join("dbs/catalog.toml"),
        "[db.wkt]\npath = \"wkt.desc\"\n[db.gone]\npath = \"nowhere.desc\"\n",
    )
    .unwrap();
    // A FileDescriptorProto named "a".
    std::fs::write(dir.join("a.pb"), b"\x0a\x01a").unwrap();
    let run = |db: &str| {
        prototext_cmd()
            .current_dir(&dir)
            .env("PROTOTOOLS_CATALOG", "dbs/catalog.toml")
            .args(["-d", db, "decode", "--type"])
            .arg("google.protobuf.FileDescriptorProto")
            .arg("a.pb")
            .output()
            .unwrap()
    };
    let out = run("wkt");
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(
        text(&out.stdout).contains("name: \"a\""),
        "{}",
        text(&out.stdout)
    );

    let out = run("gone");
    assert_eq!(out.status.code(), Some(1), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("catalog entry gone: nowhere.desc"));

    std::fs::write(dir.join("wkt"), b"").unwrap();
    let out = run("wkt");
    assert_eq!(out.status.code(), Some(2), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("both a catalog entry"));
}
