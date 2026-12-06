// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Spec 0543 test plan 12 and 13, and 0547's 4, against descriptor.proto's own types
//! (prototext's embedded descriptor and scoring graph).

use prototext_core::schema::Pool;
use prototext_graph::score::load::LoadedGraph;
use prototext_graph::score::ScoringOpts;
use prototools_findings::{
    classify, keep_kind, nodes, parse_path, path_string, render, select, stats, sweep, Budget,
    FindingKind, Stats, Verdict,
};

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

/// A `FileDescriptorProto`: `name`, a `message_type` holding only a
/// name (which every `*DescriptorProto` with a `name` fits as well), and
/// field 99, which `FileDescriptorProto` doesn't declare, holding a
/// `FieldDescriptorProto`.
fn fixture() -> Vec<u8> {
    let mut message = Vec::new();
    len_field(1, b"M", &mut message);
    let mut field = Vec::new();
    len_field(1, b"f", &mut field);
    varint_field(3, 7, &mut field);
    varint_field(4, 1, &mut field);
    varint_field(5, 9, &mut field);
    len_field(10, b"f", &mut field);
    let mut file = Vec::new();
    len_field(1, b"a.proto", &mut file);
    len_field(4, &message, &mut file);
    len_field(99, &field, &mut file);
    file
}

fn setup() -> (Pool, LoadedGraph) {
    let (pool, _) =
        prototext_core::decode_pool(prototext::EMBEDDED_DESCRIPTOR).expect("descriptor");
    let graph = LoadedGraph::from_static_bytes(prototext::WKT_GRAPH).expect("graph");
    (pool, graph)
}

fn budget() -> Budget {
    Budget {
        max_nodes: usize::MAX,
        deadline: None,
        threads: 2,
    }
}

#[test]
fn findings_rule() {
    let s = |best: Option<i64>, count| Stats {
        best_score: best,
        best_count: count,
    };
    assert_eq!(
        classify(s(Some(5), 1), Some(3)),
        Verdict::Mismatch {
            current: Some(3),
            best: 5
        }
    );
    assert_eq!(
        classify(s(Some(5), 1), None),
        Verdict::Mismatch {
            current: None,
            best: 5
        },
        "vetoed or untyped"
    );
    assert_eq!(
        classify(s(Some(5), 3), Some(5)),
        Verdict::Tie {
            tie_count: 3,
            score: 5
        }
    );
    assert_eq!(
        classify(s(Some(5), 1), Some(5)),
        Verdict::Settled { score: Some(5) }
    );
    assert_eq!(classify(s(None, 0), None), Verdict::Settled { score: None });
    assert_eq!(
        stats(&[("a".into(), 4), ("b".into(), 4), ("c".into(), 1)]),
        s(Some(4), 2)
    );
    assert_eq!(stats(&[]), s(None, 0));
    assert_eq!(parse_path("3[2]/1"), Ok(vec![(3, 2), (1, 0)]));
    assert!(parse_path("3[x]").is_err());
    assert!(parse_path("0").is_err());
}

#[test]
fn findings_sweep() {
    let (pool, graph) = setup();
    let buf = fixture();
    let root = pool
        .get_message_by_name("google.protobuf.FileDescriptorProto")
        .expect("root");
    let (rendered, fqdns) = render(&buf, Some(&root)).expect("render");
    let all = nodes(&rendered.spans, &fqdns, &buf);
    let paths: Vec<(String, bool)> = all
        .iter()
        .map(|n| (prototools_findings::path_string(&n.path), n.swept))
        .collect();
    eprintln!("{paths:?}");
    assert!(
        paths.contains(&("99/3".to_string(), false)),
        "a varint is not swept"
    );
    assert!(
        paths.contains(&("1".to_string(), true)),
        "a declared string is, as the TUI cues it"
    );

    let swept = sweep(
        &buf,
        &all,
        0,
        graph.graph(),
        &ScoringOpts::default(),
        budget(),
        None,
    );
    for f in &swept.findings {
        eprintln!("{f:?}");
    }
    assert_eq!(swept.resume_at, None);

    let unknown = swept
        .findings
        .iter()
        .find(|f| f.path == "99")
        .expect("the unknown field is a finding");
    assert!(matches!(
        unknown.verdict,
        Verdict::Mismatch { current: None, .. }
    ));
    assert_eq!(unknown.current_type, None);
    assert!(
        unknown
            .best_types
            .iter()
            .any(|t| t == "google.protobuf.FieldDescriptorProto"),
        "{unknown:?}"
    );

    let tie = swept
        .findings
        .iter()
        .find(|f| f.path == "4")
        .expect("the name-only message ties");
    assert!(matches!(tie.verdict, Verdict::Tie { .. }), "{tie:?}");
    assert!(tie.tie_count > 1);
    assert_eq!(
        tie.current_type.as_deref(),
        Some("google.protobuf.DescriptorProto")
    );
    assert!(tie.best_types.len() <= prototools_findings::BEST_TYPES);

    // Budgets: one node at a time, resumed, gives the same findings.
    let mut resumed = Vec::new();
    let mut at = 0;
    loop {
        let one = sweep(
            &buf,
            &all,
            at,
            graph.graph(),
            &ScoringOpts::default(),
            Budget {
                max_nodes: 1,
                ..budget()
            },
            None,
        );
        resumed.extend(one.findings);
        match one.resume_at {
            Some(next) => at = next,
            None => break,
        }
    }
    assert_eq!(resumed, swept.findings);
}

/// Spec 0547 test plan 4: the selection by field and size, and the kind
/// filter, as the server and protolens use them.
#[test]
fn select_nodes() {
    let (pool, graph) = setup();
    let buf = fixture();
    let root = pool
        .get_message_by_name("google.protobuf.FileDescriptorProto")
        .expect("root");
    let (rendered, fqdns) = render(&buf, Some(&root)).expect("render");
    let all = nodes(&rendered.spans, &fqdns, &buf);
    let swept_paths = |ns: &[prototools_findings::Node]| -> Vec<String> {
        ns.iter()
            .filter(|n| n.swept)
            .map(|n| path_string(&n.path))
            .collect()
    };

    // Field 99 is the only payload of 8 bytes or more.
    let mut large = all.clone();
    select(&mut large, None, 8..=usize::MAX).expect("select");
    assert_eq!(
        large.len(),
        all.len(),
        "the size selects, it doesn't remove"
    );
    assert_eq!(swept_paths(&large), ["99"]);
    let one = sweep(
        &buf,
        &large,
        0,
        graph.graph(),
        &ScoringOpts::default(),
        Budget {
            max_nodes: 1,
            ..budget()
        },
        None,
    );
    assert_eq!(one.resume_at, None, "one node in the budget reaches it");
    assert_eq!(one.findings.len(), 1);
    assert_eq!(one.findings[0].path, "99");

    let mut small = all.clone();
    select(&mut small, None, 0..=3).expect("select");
    assert!(swept_paths(&small).iter().all(|p| p != "99"));

    let mut under = all.clone();
    select(&mut under, Some(&parse_path("99").unwrap()), 0..=usize::MAX).expect("select");
    assert!(under.iter().all(|n| n.path[0].number == 99));
    let mut none = all.clone();
    assert!(select(&mut none, Some(&parse_path("7").unwrap()), 0..=usize::MAX).is_err());

    let every = sweep(
        &buf,
        &all,
        0,
        graph.graph(),
        &ScoringOpts::default(),
        budget(),
        None,
    );
    let mut mismatches = every.findings.clone();
    keep_kind(&mut mismatches, Some(FindingKind::Mismatch));
    assert!(!mismatches.is_empty());
    assert!(mismatches
        .iter()
        .all(|f| matches!(f.verdict, Verdict::Mismatch { .. })));
    assert!(
        mismatches.len() < every.findings.len(),
        "the tie is dropped"
    );
    let mut kept = every.findings.clone();
    keep_kind(&mut kept, None);
    assert_eq!(kept, every.findings);
    assert_eq!(FindingKind::parse("tie"), Ok(FindingKind::Tie));
    assert!(FindingKind::parse("settled").is_err());
}
