// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The highs phase's dominance sources, end to end (spec 0517 test plan
//! 7): snapshots holding build records, settled by `git seriate-fdp`.

use std::path::{Path, PathBuf};
use std::process::Command;

use git_seriate::format::Source;
use git_seriate::store::{self, Item, NewSnapshot};

/// The stock descriptor set's first file: one descriptor every snapshot
/// holds, the same in each, so that containment says nothing.
fn one_descriptor() -> Vec<u8> {
    let set = prototext::EMBEDDED_DESCRIPTOR;
    assert_eq!(set[0], 0x0a);
    let (mut len, mut shift, mut pos) = (0usize, 0, 1);
    loop {
        let b = set[pos];
        pos += 1;
        len |= usize::from(b & 0x7f) << shift;
        shift += 7;
        if b < 0x80 {
            break;
        }
    }
    set[pos..pos + len].to_vec()
}

fn isolated(command: &mut Command, repo: &Path) {
    let home = repo.parent().unwrap();
    command
        .env("GIT_COMMITTER_NAME", "Tester")
        .env("GIT_COMMITTER_EMAIL", "tester@example.com")
        .env("GIT_AUTHOR_NAME", "Tester")
        .env("GIT_AUTHOR_EMAIL", "tester@example.com")
        .env("HOME", home)
        .env("XDG_CONFIG_HOME", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("SSH_AUTH_SOCK");
}

fn run(binary: &str, repo: &Path, args: &[&str]) -> (bool, String) {
    let mut command = Command::new(binary);
    isolated(&mut command, repo);
    let out = command.arg("-C").arg(repo).args(args).output().unwrap();
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn git(repo: &Path, args: &[&str]) -> String {
    let mut command = Command::new("git");
    isolated(&mut command, repo);
    let out = command.arg("-C").arg(repo).args(args).output().unwrap();
    assert!(out.status.success(), "git {args:?}");
    String::from_utf8_lossy(&out.stdout).into_owned()
}

/// A snapshot to add: its identity, its build's main module when given,
/// and its build's `dep` lines, `(path, version)`.
type Snapshot<'a> = (&'a str, Option<&'a str>, &'a [(&'a str, &'a str)]);

/// Snapshots `ids`, each a Go build whose `dep` lines are `deps`, a day
/// apart in that order, holding the same descriptor.
fn add(repo: &Path, snapshots: &[(&str, &[(&str, &str)])]) {
    let with_no_main: Vec<Snapshot> = snapshots
        .iter()
        .map(|&(id, deps)| (id, None, deps))
        .collect();
    add_builds(repo, &with_no_main);
}

/// As [`add`], each build with its main module when given.
fn add_builds(repo: &Path, snapshots: &[Snapshot]) {
    let r = gix::open(repo).unwrap();
    for (i, (id, main, deps)) in snapshots.iter().enumerate() {
        let deps: String = deps
            .iter()
            .map(|(p, v)| format!("- {{path: {p}, version: {v}}}\n"))
            .collect();
        let main = main.map_or_else(String::new, |m| {
            format!("main: {{path: {m}, version: v0.0.0}}\n")
        });
        let record: serde_yaml::Value =
            serde_yaml::from_str(&format!("path: example.com/app\n{main}deps:\n{deps}")).unwrap();
        store::add(
            &r,
            NewSnapshot {
                source: Source {
                    identity: id.to_string(),
                    build_time: 1_700_000_000 + i as i64 * 86_400,
                    order_hint: None,
                    group: None,
                    metadata: Vec::new(),
                },
                items: vec![Item {
                    path: "a.pb".into(),
                    bytes: one_descriptor(),
                    record: Vec::new(),
                    origin: None,
                    registrant: None,
                }],
                rejected: Vec::new(),
                record: Vec::new(),
                builds: [("bin/app".to_string(), record)].into_iter().collect(),
            },
        )
        .unwrap();
    }
}

fn order(repo: &Path) -> Vec<String> {
    git(repo, &["log", "--reverse", "--format=%s", "main/default"])
        .lines()
        .map(|s| s.trim_start_matches("Snapshot ").to_string())
        .collect()
}

fn new_repo(root: &Path) -> PathBuf {
    let repo = root.join("repo.git");
    gix::init_bare(&repo).unwrap();
    repo
}

#[test]
fn settle_by_dep_lines() {
    let tmp = tempfile::tempdir().unwrap();
    let repo = new_repo(tmp.path());
    add(
        &repo,
        &[
            (
                "r1",
                &[("example.com/a", "v1.0.0"), ("example.com/b", "v1.0.0")],
            ),
            (
                "r2",
                &[("example.com/a", "v1.1.0"), ("example.com/b", "v1.0.0")],
            ),
            (
                "r3",
                &[
                    ("example.com/a", "v1.1.0"),
                    ("example.com/b", "v2.0.0-rc.1"),
                ],
            ),
        ],
    );
    let start = tmp.path().join("start.txt");
    std::fs::write(&start, "r3\nr2\nr1\n").unwrap();
    let fdp = env!("CARGO_BIN_EXE_git-seriate-fdp");
    let (ok, err) = run(
        fdp,
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--phase",
            "highs",
            "--highs-sources",
            "deps",
            "--start",
            start.to_str().unwrap(),
            "--stats",
        ],
    );
    assert!(ok, "{err}");
    assert_eq!(order(&repo), ["r1", "r2", "r3"]);
    // r1-r2 and r2-r3 one module each; r1-r3 two.
    assert!(
        err.contains("  dominance: arrows 3 (support 1: 2, 2 to 4: 1, 5 and more: 0)"),
        "{err}"
    );
    assert!(
        err.contains("dominance states: 0 module(s) left out"),
        "{err}"
    );
    let message = git(
        &repo,
        &["log", "-1", "--format=%B", "refs/seriate/histories/main"],
    );
    assert!(message.contains(", sources deps\n"), "{message}");
}

#[test]
fn dominance_only_within_a_producer() {
    // r1 is example.com/x's; r2 and r3 example.com/y's, across a major
    // version: one producer by main-major (spec 0517 S18). Without
    // --separate-producers.
    let tmp = tempfile::tempdir().unwrap();
    let repo = new_repo(tmp.path());
    add_builds(
        &repo,
        &[
            ("r1", Some("example.com/x"), &[("example.com/a", "v1.0.0")]),
            (
                "r2",
                Some("example.com/y/v2"),
                &[("example.com/a", "v1.1.0")],
            ),
            ("r3", Some("example.com/y"), &[("example.com/a", "v1.2.0")]),
        ],
    );
    let fdp = env!("CARGO_BIN_EXE_git-seriate-fdp");
    let (ok, err) = run(
        fdp,
        &repo,
        &[
            "settle",
            "--into",
            "main",
            "--dry-run",
            "--phase",
            "highs",
            "--highs-sources",
            "deps",
            "--stats",
        ],
    );
    assert!(ok, "{err}");
    // r2-r3 alone; r1-r2 and r1-r3 not taken.
    assert!(err.contains("  dominance: arrows 1 "), "{err}");
    assert!(
        err.contains("dominance: 2 verdict(s) not taken between different producers"),
        "{err}"
    );
}

#[test]
fn inputs_disagreeing_on_a_module_are_left_out() {
    use git_seriate::format::{Block, Registrant};
    use git_seriate::plugins::Dominance;
    let record = |deps: &str| -> serde_yaml::Value {
        serde_yaml::from_str(&format!("path: example.com/app\ndeps:\n{deps}")).unwrap()
    };
    let block = Block {
        source: Source {
            identity: "x".into(),
            build_time: 0,
            order_hint: None,
            group: None,
            metadata: Vec::new(),
        },
        contents: None,
        evidence: Default::default(),
        // Two copies pinning one module at two versions; one more.
        pins: [
            ("a.pb", "example.com/p@v1.0.0"),
            ("b.pb", "example.com/p@v1.1.0"),
            ("c.pb", "example.com/q@v0.3.0"),
        ]
        .into_iter()
        .map(|(path, pin)| {
            (
                path.to_string(),
                Registrant {
                    by: "go:example.com/x".into(),
                    module: None,
                    pin: Some(pin.into()),
                },
            )
        })
        .collect(),
        // Two inputs: module a at two versions, module b at one.
        builds: [
            (
                "bin/one".to_string(),
                record("- {path: example.com/a, version: v1.0.0}\n- {path: example.com/b, version: v2.0.0}\n"),
            ),
            ("bin/two".to_string(), record("- {path: example.com/a, version: v1.2.0}\n")),
        ]
        .into_iter()
        .collect(),
        rejected: Vec::new(),
        record: Vec::new(),
        canon_rules: Vec::new(),
        renderer: Vec::new(),
        reduced: false,
    };
    let states = git_seriate_fdp::GoDominance.states(&block);
    assert_eq!(
        states.deps.into_iter().collect::<Vec<_>>(),
        [("example.com/b".to_string(), "v2.0.0".to_string())]
    );
    assert_eq!(
        states.pins.into_iter().collect::<Vec<_>>(),
        [("example.com/q".to_string(), "v0.3.0".to_string())]
    );
    assert_eq!(states.left_out, 2);
}

/// Where the child's run starts and ends, on each stream.
const BEGIN: &str = "<<spec 0536: begin>>";
const END: &str = "<<spec 0536: end>>";

/// Spec 0536 test plan 4: the library functions write nothing to the
/// process's streams, the cores, the dominance plugin and the highs
/// phase's solver included. Run in a child process (this test, again),
/// whose real stdout and stderr are read: a buffer the functions were
/// given could not see a write made directly, by Rust or by C++.
#[test]
fn nothing_on_the_process_s_streams() {
    use std::io::Write as _;
    if let Some(repo) = std::env::var_os("SPEC_0536_CHILD") {
        let repo = PathBuf::from(repo);
        let r = gix::open(&repo).unwrap();
        let kit = git_seriate_fdp::kit(&r).unwrap();
        let mut settle = git_seriate::commands::SettleOptions::default();
        settle.into = Some("main".into());
        settle.stats = true;
        settle.research.phases = Some(vec![seriation::Step::Exact]);
        settle.research.highs_sources = Some(seriation::Sources {
            containment: true,
            deps: true,
            pins: false,
        });
        let mut set = git_seriate::commands::SetOptions::default();
        set.statements = vec![("r2".into(), "other".into())];
        let mut roots = git_seriate::commands::RootsOptions::default();
        roots.into = Some("main".into());
        roots.out = repo.parent().unwrap().join("roots");
        println!("{BEGIN}");
        eprintln!("{BEGIN}");
        std::io::stdout().flush().unwrap();
        let settled = git_seriate::commands::settle(&r, &kit, &settle).unwrap();
        git_seriate::commands::lineage_set(&r, &kit, &set).unwrap();
        git_seriate::commands::lineage_list(&r, &kit, &Default::default()).unwrap();
        git_seriate::commands::roots(&r, &kit, &roots).unwrap();
        // Spec 0537's seven.
        use git_seriate::commands as c;
        let mut score = c::ScoreOptions::default();
        score.into = Some("main".into());
        c::score(&r, &kit, &score).unwrap();
        c::list(&r, &kit, &Default::default()).unwrap();
        let mut forget = c::ForgetOptions::default();
        forget.into = Some("main".into());
        forget.dry_run = true;
        c::forget(&r, &kit, &["r1".into()], "test", &forget).unwrap();
        let mut compact = c::CompactOptions::default();
        compact.into = Some("main".into());
        compact.dry_run = true;
        c::compact(&r, &kit, 1_700_000_000, &compact).unwrap();
        c::prune(
            &r,
            &kit,
            c::Prune::Glob("none-*".into()),
            &Default::default(),
        )
        .unwrap();
        let empty = repo.parent().unwrap().join("empty.git");
        gix::init_bare(&empty).unwrap();
        c::import(&r, &kit, &[empty], &Default::default()).unwrap();
        std::io::stdout().flush().unwrap();
        println!("{END}");
        eprintln!("{END}");
        // The solver ran: the highs phase's report is there.
        assert!(
            settled.settled.lineages[0]
                .phases
                .iter()
                .any(|p| p.exact.is_some()),
            "{settled:?}"
        );
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let repo = new_repo(tmp.path());
    add(
        &repo,
        &[
            ("r1", &[("example.com/a", "v1.0.0")]),
            ("r2", &[("example.com/a", "v1.1.0")]),
            ("r3", &[("example.com/a", "v1.2.0")]),
        ],
    );
    let mut child = Command::new(std::env::current_exe().unwrap());
    isolated(&mut child, &repo);
    let out = child
        .args([
            "nothing_on_the_process_s_streams",
            "--exact",
            "--nocapture",
            "--test-threads=1",
        ])
        .env("SPEC_0536_CHILD", &repo)
        .output()
        .unwrap();
    let (stdout, stderr) = (
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr),
    );
    assert!(out.status.success(), "{stdout}\n{stderr}");
    for stream in [&stdout, &stderr] {
        let between = stream
            .split_once(&format!("{BEGIN}\n"))
            .and_then(|(_, rest)| rest.split_once(END))
            .map(|(between, _)| between)
            .unwrap_or_else(|| panic!("no markers in {stream:?}"));
        assert_eq!(between, "", "written directly: {stream}");
    }
}
