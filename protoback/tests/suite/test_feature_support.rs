// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! `feature_support`, rendered (spec 0522).
//!
//! An ordinary option of runtime retention, valid in proto2: it says in
//! which editions a feature field or a feature's enum value exists, and
//! protoc checks a file's uses against it. Rendered live, it compiles back to
//! the same set, and the rendering refuses what its original refused.

use crate::common::{
    protoc_set, render_set, render_to, stock_include, tmp, tools, without_option, write,
};

/// A feature set: its feature introduced in 2024, one of its values
/// deprecated there.
const FEATURES: &str = r#"edition = "2023";

package my;

import "google/protobuf/descriptor.proto";

extend google.protobuf.FeatureSet {
  MyFeatures my = 9995;
}

message MyFeatures {
  enum Mode {
    MODE_UNKNOWN = 0;
    A = 1;
    B = 2 [feature_support = {
      edition_introduced: EDITION_2024
      edition_deprecated: EDITION_2024
      deprecation_warning: "use A"
    }];
  }

  Mode mode = 1 [
    targets = TARGET_TYPE_FILE,
    targets = TARGET_TYPE_FIELD,
    feature_support = { edition_introduced: EDITION_2024 },
    edition_defaults = { edition: EDITION_LEGACY, value: "A" }
  ];
}
"#;

/// The lines of a set's rendering that open a `feature_support`.
fn supports(set: &[u8]) -> usize {
    render_set(set)
        .iter()
        .filter(|l| l.trim_start().starts_with("feature_support "))
        .count()
}

#[test]
fn test_a_feature_set_round_trips() {
    if !tools(&["protoc"]) {
        return;
    }
    let dir = tmp("test_a_feature_set_round_trips");
    let (src, input, output) = (dir.join("src"), dir.join("in"), dir.join("out"));
    write(&src.join("my.proto"), FEATURES);
    std::fs::create_dir_all(&input).unwrap();
    let before = protoc_set(&src, "my.proto", &input.join("my.pb"), false);
    render_to(&input, &output, &["my.pb"]);
    let text = std::fs::read_to_string(output.join("my.proto")).unwrap();
    assert_eq!(supports(&before), 2);
    assert_eq!(text.matches("feature_support = {").count(), 2, "{text}");
    let after = protoc_set(&output, "my.proto", &dir.join("again.pb"), false);
    assert_eq!(before, after, "{}", crate::common::pb_diff(&before, &after));

    // The rendering refuses, as the original, the feature in a 2023 file.
    let user = "edition = \"2023\";\npackage u;\nimport \"my.proto\";\n\
                option features.(my.my).mode = A;\n";
    write(&output.join("user.proto"), user);
    let o = std::process::Command::new("protoc")
        .arg(format!("-I{}", output.display()))
        .args(["-o", "/dev/null", "user.proto"])
        .output()
        .unwrap();
    assert!(!o.status.success());
    assert!(
        String::from_utf8_lossy(&o.stderr).contains("wasn't introduced until edition 2024"),
        "{}",
        String::from_utf8_lossy(&o.stderr)
    );
}

/// protoc's descriptor.proto, built with and without the source-retention
/// options: with 0521, the round trip leaves nothing behind.
#[test]
fn test_descriptor_proto_round_trips() {
    if !tools(&["protoc"]) {
        return;
    }
    let dir = tmp("test_descriptor_proto_round_trips");
    let name = "google/protobuf/descriptor.proto";
    for retain in [true, false] {
        let run = dir.join(if retain { "kept" } else { "stripped" });
        let (input, output) = (run.join("in"), run.join("out"));
        std::fs::create_dir_all(input.join("google/protobuf")).unwrap();
        let before = protoc_set(
            &stock_include(),
            name,
            &input.join("google/protobuf/descriptor.pb"),
            retain,
        );
        assert!(supports(&before) > 0);
        render_to(&input, &output, &["google/protobuf/descriptor.pb"]);
        let after = protoc_set(&output, name, &run.join("again.pb"), retain);
        assert_eq!(
            before,
            after,
            "retain {retain}: {}",
            crate::common::pb_diff(&before, &after)
        );
    }
}

/// S3: read against a descriptor.proto that lacks the field, the option is
/// an unknown field, written as an orphan with W22.
#[test]
fn test_a_descriptor_without_the_feature_support_field() {
    if !tools(&["protoc"]) {
        return;
    }
    let dir = tmp("test_a_descriptor_without_the_feature_support_field");
    let (src, old, input, output) = (
        dir.join("src"),
        dir.join("old"),
        dir.join("in"),
        dir.join("out"),
    );
    let name = "google/protobuf/descriptor.proto";
    write(&src.join("my.proto"), FEATURES);
    std::fs::create_dir_all(input.join("google/protobuf")).unwrap();
    protoc_set(&src, "my.proto", &input.join("my.pb"), false);
    let stock = std::fs::read_to_string(stock_include().join(name)).unwrap();
    write(
        &old.join(name),
        &without_option(
            &stock,
            "feature_support",
            &[
                "optional FeatureSupport feature_support = 22;",
                "optional FieldOptions.FeatureSupport feature_support = 4;",
            ],
        ),
    );
    protoc_set(
        &old,
        name,
        &input.join("google/protobuf/descriptor.pb"),
        false,
    );
    let stderr = render_to(&input, &output, &["my.pb", "google/protobuf/descriptor.pb"]);
    if crate::via_text::on() {
        // protoc prints the option by its name, which the input's
        // descriptor.proto lacks: the text path skips it, with T4.
        assert!(
            stderr.contains(
                "field feature_support of google.protobuf.FieldOptions is declared nowhere"
            ),
            "{stderr}"
        );
        return;
    }
    assert!(
        stderr.contains("option field 22 of google.protobuf.FieldOptions is declared nowhere"),
        "{stderr}"
    );
    assert!(
        stderr.contains("option field 4 of google.protobuf.EnumValueOptions is declared nowhere"),
        "{stderr}"
    );
    let text = std::fs::read_to_string(output.join("my.proto")).unwrap();
    assert!(!text.contains("feature_support = {"), "{text}");
    // Each an orphan line, by its field number.
    let orphan = |n: &str| {
        text.lines()
            .any(|l| l.starts_with("///") && l.contains(&format!("<{n}> = ")))
    };
    assert!(orphan("22") && orphan("4"), "{text}");
}
