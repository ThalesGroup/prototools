// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The protoscan command line (spec 0407 S5): each test runs the binary on a
//! file it builds, and checks stdout, stderr, the exit status and the files
//! written. The cases are those of the former Python CLI's tests.

use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use prototext_upb::descriptor::{Encode, FileDescriptorProto};

/// A minimal serialised FileDescriptorProto.
///
/// Sets `package` as well as `name`: a record with only its name is
/// indistinguishable from a Java package option, and the scanner rejects it
/// (spec 0313 S4).
fn fdp(name: &str) -> Vec<u8> {
    FileDescriptorProto {
        name: Some(name.to_string()),
        package: Some("test".to_string()),
        ..Default::default()
    }
    .encode_to_vec()
}

/// A fresh directory for one test.
fn scratch(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("protoscan-{}-{test}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn protoscan(args: &[&Path]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_protoscan"))
        .args(args)
        .output()
        .expect("protoscan must run")
}

fn stdout(out: &Output) -> String {
    String::from_utf8_lossy(&out.stdout).into_owned()
}

fn stderr(out: &Output) -> String {
    String::from_utf8_lossy(&out.stderr).into_owned()
}

#[test]
fn an_empty_binary_prints_nothing() {
    let dir = scratch("empty");
    let bin = dir.join("empty.bin");
    std::fs::write(&bin, b"").unwrap();
    let out = protoscan(&[&bin]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "");
}

#[test]
fn a_single_descriptor_is_printed() {
    let dir = scratch("single");
    let bin = dir.join("one.bin");
    std::fs::write(&bin, fdp("foo/bar.proto")).unwrap();
    let out = protoscan(&[&bin]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(stdout(&out).contains("foo/bar.proto"), "{}", stdout(&out));
}

#[test]
fn several_descriptors_are_all_printed() {
    let dir = scratch("multiple");
    let bin = dir.join("many.bin");
    let names = ["a/one.proto", "b/two.proto", "c/three.proto"];
    let mut data = Vec::new();
    for name in names {
        data.extend(fdp(name));
        data.push(0);
    }
    std::fs::write(&bin, data).unwrap();
    let out = protoscan(&[&bin]);
    assert!(out.status.success(), "{}", stderr(&out));
    for name in names {
        assert!(
            stdout(&out).contains(name),
            "{name} missing: {}",
            stdout(&out)
        );
    }
}

#[test]
fn proto_out_writes_the_descriptor_as_pb() {
    let dir = scratch("writes");
    let bin = dir.join("one.bin");
    let payload = fdp("pkg/thing.proto");
    std::fs::write(&bin, &payload).unwrap();
    let out_dir = dir.join("out");
    let out = protoscan(&[&bin, Path::new("--out-dir"), &out_dir]);
    assert!(out.status.success(), "{}", stderr(&out));
    let expected = out_dir.join("pkg/thing.pb");
    assert_eq!(std::fs::read(&expected).unwrap(), payload);
}

#[test]
fn proto_out_creates_parent_directories() {
    let dir = scratch("parents");
    let bin = dir.join("deep.bin");
    std::fs::write(&bin, fdp("a/b/c/deep.proto")).unwrap();
    let out_dir = dir.join("out");
    let out = protoscan(&[&bin, Path::new("--out-dir"), &out_dir]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(out_dir.join("a/b/c/deep.pb").exists());
}

#[test]
fn a_descriptor_after_noise_is_found() {
    let dir = scratch("noise");
    let bin = dir.join("noisy.bin");
    let mut data = b"\x7fELF some random binary noise \x00\x01\x02".to_vec();
    data.extend(fdp("embedded/thing.proto"));
    std::fs::write(&bin, data).unwrap();
    let out = protoscan(&[&bin]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(
        stdout(&out).contains("embedded/thing.proto"),
        "{}",
        stdout(&out)
    );
}

#[test]
fn a_missing_file_is_an_error() {
    let dir = scratch("missing");
    let out = protoscan(&[&dir.join("does_not_exist.bin")]);
    assert!(!out.status.success());
    assert!(
        stderr(&out).contains("does_not_exist.bin"),
        "{}",
        stderr(&out)
    );
}

#[test]
fn proto_out_writes_every_descriptor() {
    let dir = scratch("every");
    let bin = dir.join("two.bin");
    let mut data = fdp("pkg/alpha.proto");
    data.push(0);
    data.extend(fdp("pkg/beta.proto"));
    std::fs::write(&bin, data).unwrap();
    let out_dir = dir.join("out");
    let out = protoscan(&[&bin, Path::new("--out-dir"), &out_dir]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert!(out_dir.join("pkg/alpha.pb").exists());
    assert!(out_dir.join("pkg/beta.pb").exists());
}

/// Spec 0553 C7: both former spellings still work, and each says, in the
/// stable form, what replaces it; with --out-dir, an error.
#[test]
fn the_former_spellings_still_work_and_warn() {
    let dir = scratch("deprecated");
    let bin = dir.join("one.bin");
    std::fs::write(&bin, fdp("pkg/old.proto")).unwrap();
    for old in ["--proto_out", "--proto-out"] {
        let out_dir = dir.join(old);
        let out = protoscan(&[&bin, Path::new(old), &out_dir]);
        assert!(out.status.success(), "{}", stderr(&out));
        assert!(out_dir.join("pkg/old.pb").exists());
        let line = format!("protoscan: deprecated: {old}: use -O, --out-dir\n");
        assert!(stderr(&out).starts_with(&line), "{}", stderr(&out));
        let both = protoscan(&[&bin, Path::new(old), &out_dir, Path::new("-O"), &out_dir]);
        assert_eq!(both.status.code(), Some(2), "{}", stderr(&both));
    }
}

/// Spec 0553 C5: --out-dir writes the index beside the files, one line per
/// descriptor found, the same bytes again naming the file written, and
/// still lists names until 1.0, saying so.
#[test]
fn out_dir_writes_the_index() {
    let dir = scratch("index");
    let bin = dir.join("three.bin");
    let a = fdp("pkg/a.proto");
    let mut data = a.clone();
    data.push(0);
    data.extend(&a);
    std::fs::write(&bin, &data).unwrap();
    let out_dir = dir.join("out");
    let out = protoscan(&[&bin, Path::new("-O"), &out_dir]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "pkg/a.proto\npkg/a.proto\n");
    assert!(
        stderr(&out).starts_with("protoscan: deprecated: the listing on stdout with --out-dir: "),
        "{}",
        stderr(&out)
    );
    let second = a.len() + 1;
    assert_eq!(
        std::fs::read_to_string(out_dir.join("origins.tsv")).unwrap(),
        format!(
            "pkg/a.proto\t0..{}\tpkg/a.pb\npkg/a.proto\t{second}..{}\tpkg/a.pb\n",
            a.len(),
            second + a.len()
        )
    );
}

/// Spec 0553 C5: naming the index opts in to 1.0: nothing on stdout, no
/// deprecation line.
#[test]
fn origins_out_stops_the_listing() {
    let dir = scratch("origins-out");
    let bin = dir.join("one.bin");
    std::fs::write(&bin, fdp("pkg/a.proto")).unwrap();
    let out_dir = dir.join("out");
    let index = dir.join("index.tsv");
    let out = protoscan(&[
        &bin,
        Path::new("-O"),
        &out_dir,
        Path::new("--origins-out"),
        &index,
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "");
    assert_eq!(stderr(&out), "");
    let len = fdp("pkg/a.proto").len();
    assert_eq!(
        std::fs::read_to_string(&index).unwrap(),
        format!("pkg/a.proto\t0..{len}\tpkg/a.pb\n")
    );
}

/// Spec 0553 C5: a descriptor whose file would be the index is not written;
/// the index is, and the run exits 1.
#[test]
fn a_descriptor_never_overwrites_the_index() {
    let dir = scratch("collision");
    let bin = dir.join("one.bin");
    std::fs::write(&bin, fdp("pkg/a.proto")).unwrap();
    let out_dir = dir.join("out");
    let index = out_dir.join("pkg/a.pb");
    let out = protoscan(&[
        &bin,
        Path::new("-O"),
        &out_dir,
        Path::new("--origins-out"),
        &index,
    ]);
    assert_eq!(out.status.code(), Some(1), "{}", stderr(&out));
    assert!(stderr(&out).contains("not written"), "{}", stderr(&out));
    assert!(std::fs::read_to_string(&index)
        .unwrap()
        .starts_with("pkg/a.proto\t"));
}

/// Spec 0553 C3, C4: `-` reads stdin; a file that can't be read exits 1.
#[test]
fn stdin_and_an_unreadable_file() {
    use std::io::Write;
    let mut child = std::process::Command::new(env!("CARGO_BIN_EXE_protoscan"))
        .arg("-")
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(&fdp("pkg/in.proto"))
        .unwrap();
    let out = child.wait_with_output().unwrap();
    assert_eq!(stdout(&out), "pkg/in.proto\n");
    let missing = protoscan(&[Path::new("/nonexistent/protoscan-input")]);
    assert_eq!(missing.status.code(), Some(1), "{}", stderr(&missing));
}

fn gzip(bytes: &[u8]) -> Vec<u8> {
    use std::io::Write;
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(bytes).unwrap();
    e.finish().unwrap()
}

/// A zip local header claiming an encrypted deflated member, and junk data.
fn encrypted_zip_member(name: &str) -> Vec<u8> {
    let mut b = b"PK\x03\x04".to_vec();
    b.extend_from_slice(&[20, 0, 1, 0, 8, 0, 0, 0, 0, 0]); // version, flags, method, time, date
    b.extend_from_slice(&[0; 4]); // crc
    b.extend_from_slice(&8u32.to_le_bytes());
    b.extend_from_slice(&8u32.to_le_bytes());
    b.extend_from_slice(&(name.len() as u16).to_le_bytes());
    b.extend_from_slice(&[0, 0]);
    b.extend_from_slice(name.as_bytes());
    b.extend_from_slice(&[0xa5; 8]);
    b
}

/// A zip local header: `flags`, `method`, the name's bytes, and 8 bytes of
/// junk data.
fn zip_header_bytes(flags: u16, method: u16, name: &[u8]) -> Vec<u8> {
    let mut b = b"PK\x03\x04".to_vec();
    b.extend_from_slice(&[20, 0]); // version
    b.extend_from_slice(&flags.to_le_bytes());
    b.extend_from_slice(&method.to_le_bytes());
    b.extend_from_slice(&[0; 8]); // time, date, crc
    b.extend_from_slice(&8u32.to_le_bytes());
    b.extend_from_slice(&8u32.to_le_bytes());
    b.extend_from_slice(&(name.len() as u16).to_le_bytes());
    b.extend_from_slice(&[0, 0]);
    b.extend_from_slice(name);
    b.extend_from_slice(&[0xa5; 8]);
    b
}

/// Spec 0560, invariant 0007: what protoscan prints from a scanned file
/// can't break its lines. A zip signature followed by a method the format
/// doesn't define is no member, and prints nothing; a member whose name
/// holds a line break and an invalid UTF-8 byte is one line, its name
/// percent-encoded. (A descriptor's name is escaped too, but the scanner
/// already refuses a name with a control byte, so no test can show it.)
#[test]
fn scanned_bytes_never_break_a_line() {
    let dir = scratch("raw-names");
    let bin = dir.join("names.bin");
    let mut data = vec![0u8; 16];
    data.extend(zip_header_bytes(0, 44043, b"\x01\xff\n\x11"));
    let member = data.len();
    data.extend(zip_header_bytes(1, 8, b"a\nb\xff.pb"));
    data.extend(fdp("pkg/x.proto"));
    std::fs::write(&bin, &data).unwrap();

    let out = protoscan(&[&bin, Path::new("--inflate")]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "pkg/x.proto\n");
    assert_eq!(
        stderr(&out),
        format!(
            "skipped zip@{member}!a%0Ab%FF.pb: encrypted\n\
             protoscan: members read: none; skipped: 1\n"
        )
    );
}

/// `--max-member`: a member inflating past it is skipped, `member-limit`;
/// under the default, the same member is read.
#[test]
fn max_member_bounds_what_a_member_may_inflate_to() {
    let dir = scratch("max-member");
    let bin = dir.join("big.bin");
    let mut inflated = fdp("pkg/big.proto");
    inflated.extend(vec![0u8; 2 << 20]);
    let mut data = vec![0u8; 16];
    data.extend(gzip(&inflated));
    std::fs::write(&bin, &data).unwrap();

    let read = protoscan(&[&bin, Path::new("--inflate")]);
    assert!(read.status.success(), "{}", stderr(&read));
    assert_eq!(stdout(&read), "pkg/big.proto\n");

    let bounded = protoscan(&[
        &bin,
        Path::new("--inflate"),
        Path::new("--max-member"),
        Path::new("1"),
    ]);
    assert!(bounded.status.success(), "{}", stderr(&bounded));
    assert_eq!(stdout(&bounded), "");
    assert_eq!(
        stderr(&bounded),
        "skipped gzip@16: member-limit\nprotoscan: members read: none; skipped: 1\n"
    );
}

/// Spec 0547 S11: `--inflate` closes with what it read and skipped, also
/// when there was no member; without it, nothing is added.
#[test]
fn inflate_summary() {
    let dir = scratch("inflate-summary");
    let plain = dir.join("plain.bin");
    std::fs::write(&plain, fdp("pkg/a.proto")).unwrap();
    let out = protoscan(&[&plain, Path::new("--inflate")]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "pkg/a.proto\n");
    assert_eq!(stderr(&out), "protoscan: members read: none; skipped: 0\n");
    let quiet = protoscan(&[&plain]);
    assert_eq!(stderr(&quiet), "");

    let member = dir.join("member.bin");
    let mut data = vec![0u8; 16];
    data.extend(gzip(&fdp("pkg/b.proto")));
    std::fs::write(&member, &data).unwrap();
    let out = protoscan(&[&member, Path::new("--inflate")]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(stdout(&out), "pkg/b.proto\n");
    assert_eq!(
        stderr(&out),
        "protoscan: members read: zip 0, gzip 1, zstd 0, class 0; skipped: 0\n"
    );
}

/// A stored zip member, its local header written from the zip format.
fn stored_zip_member(name: &str, payload: &[u8]) -> Vec<u8> {
    let mut crc = flate2::Crc::new();
    crc.update(payload);
    let mut b = b"PK\x03\x04".to_vec();
    b.extend_from_slice(&[20, 0, 0, 0, 0, 0, 0, 0, 0, 0]); // version, flags, method, time, date
    b.extend_from_slice(&crc.sum().to_le_bytes());
    b.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    b.extend_from_slice(&(payload.len() as u32).to_le_bytes());
    b.extend_from_slice(&(name.len() as u16).to_le_bytes());
    b.extend_from_slice(&[0, 0]);
    b.extend_from_slice(name.as_bytes());
    b.extend_from_slice(payload);
    b
}

/// Spec 0548 test plan 6: every origin `--inflate --origin` prints, given
/// back as `FILE@ORIGIN`, reads the descriptor it was printed for: a gzip
/// member, and a gzip member inside a stored zip member whose name needs
/// escaping.
#[test]
fn origins_read_back() {
    let dir = scratch("origins-read-back");
    let bin = dir.join("mixed.bin");
    let (a, b) = (fdp("pkg/a.proto"), fdp("pkg/b.proto"));
    let mut inner = vec![0u8; 8];
    inner.extend(gzip(&b));
    let mut data = vec![0u8; 16];
    data.extend(gzip(&a));
    data.extend([0u8; 16]);
    data.extend(stored_zip_member("x!y.pb", &inner));
    data.extend([0u8; 16]);
    std::fs::write(&bin, &data).unwrap();

    let out = protoscan(&[&bin, Path::new("--inflate"), Path::new("--origin")]);
    assert!(out.status.success(), "{}", stderr(&out));
    let lines = stdout(&out);
    let found: Vec<(&str, &str)> = lines
        .lines()
        .map(|l| l.split_once('\t').expect("name and origin"))
        .collect();
    assert_eq!(found.len(), 2, "{lines}");
    assert!(found[1].1.starts_with("zip@"), "{lines}");
    assert!(found[1].1.contains("x%21y.pb!gzip@8!"), "{lines}");
    for (name, origin) in found {
        let arg = format!("{}@{origin}", bin.display());
        let place = prototools_complete::range::split(&arg, Path::exists).unwrap();
        let bytes = prototools_complete::range::read(&place).unwrap();
        let expected = if name == "pkg/a.proto" { &a } else { &b };
        assert_eq!(&bytes, expected, "{arg}");
        assert_eq!(place.to_string(), arg, "it prints back as given");

        // And through prototext's command line, as a plain range is.
        use clap::Parser as _;
        let decode = |input: &str, output: &Path| {
            let args = [
                "prototext",
                "decode",
                "--raw",
                "--no-annotations",
                input,
                "-o",
            ];
            let cli = prototext::Cli::try_parse_from(
                args.iter().copied().chain([output.to_str().unwrap()]),
            )
            .unwrap();
            prototext::run::run(cli).unwrap();
            std::fs::read_to_string(output).unwrap()
        };
        let cut = dir.join("cut.pb");
        std::fs::write(&cut, expected).unwrap();
        let read = decode(&arg, &dir.join("member.txt"));
        let plain = decode(cut.to_str().unwrap(), &dir.join("plain.txt"));
        assert_eq!(read, format!("# Range: {arg}\n\n{plain}"));
    }
}

/// `--max-member` and `--max-total` bound --inflate, and need it.
#[test]
fn the_limits_require_inflate() {
    let dir = scratch("limits-require-inflate");
    let bin = dir.join("empty.bin");
    std::fs::write(&bin, b"").unwrap();
    for option in ["--max-member", "--max-total"] {
        let out = protoscan(&[&bin, Path::new(option), Path::new("1")]);
        assert!(
            !out.status.success(),
            "{option} without --inflate must be refused"
        );
    }
}

/// Spec 0480 S7: `--inflate` finds what a gzip member holds, `--origin`
/// says where, skipped members go to stderr, and a second descriptor of
/// one name is written `~2`.
#[test]
fn inflate_origin_and_variants() {
    let dir = scratch("inflate");
    let bin = dir.join("mixed.bin");
    let clear = fdp("pkg/a.proto");
    let other = FileDescriptorProto {
        name: Some("pkg/a.proto".to_string()),
        package: Some("other".to_string()),
        ..Default::default()
    }
    .encode_to_vec();
    let member = gzip(&other);
    let mut data = vec![0u8; 16];
    data.extend(&clear);
    data.extend([0u8; 16]);
    let gzip_at = data.len();
    data.extend(&member);
    data.extend([0u8; 16]);
    let zip_at = data.len();
    data.extend(encrypted_zip_member("e.pb"));
    data.extend([0u8; 16]);
    std::fs::write(&bin, &data).unwrap();

    let plain = protoscan(&[&bin, Path::new("--origin")]);
    assert!(plain.status.success(), "{}", stderr(&plain));
    assert_eq!(
        stdout(&plain),
        format!("pkg/a.proto\t16..{}\n", 16 + clear.len())
    );

    let out_dir = dir.join("out");
    let out = protoscan(&[
        &bin,
        Path::new("--inflate"),
        Path::new("--origin"),
        Path::new("--out-dir"),
        &out_dir,
    ]);
    assert!(out.status.success(), "{}", stderr(&out));
    assert_eq!(
        stdout(&out),
        format!(
            "pkg/a.proto\t16..{}\npkg/a.proto\tgzip@{gzip_at}!0..{}\n",
            16 + clear.len(),
            other.len()
        )
    );
    // The two stable forms (spec 0553 C5), after the listing's deprecation.
    assert_eq!(
        stderr(&out).lines().skip(1).collect::<Vec<_>>().join("\n"),
        format!(
            "skipped zip@{zip_at}!e.pb: encrypted\n\
             protoscan: members read: zip 0, gzip 1, zstd 0, class 0; skipped: 1"
        )
    );
    // -q hides both (spec 0553 C2).
    let quiet = protoscan(&[&bin, Path::new("--inflate"), Path::new("-q")]);
    assert_eq!(stderr(&quiet), "");
    assert_eq!(std::fs::read(out_dir.join("pkg/a.pb")).unwrap(), clear);
    assert_eq!(std::fs::read(out_dir.join("pkg/a~2.pb")).unwrap(), other);
}

/// Spec 0540 S4: a reader gone (`protoscan … | head`) stops protoscan
/// quietly, exit 0. Far more names than a pipe holds, the pipe's read end
/// closed before protoscan writes.
#[test]
fn closed_stdout_exits_zero() {
    let dir = scratch("closed-stdout");
    let bin = dir.join("many.bin");
    let mut data = Vec::new();
    for i in 0..20_000 {
        data.extend(fdp(&format!("closed/stdout/file_{i:05}.proto")));
        data.push(0);
    }
    std::fs::write(&bin, data).unwrap();
    let mut child = Command::new(env!("CARGO_BIN_EXE_protoscan"))
        .arg(&bin)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .expect("protoscan must run");
    drop(child.stdout.take());
    let out = child.wait_with_output().unwrap();
    assert_eq!(out.status.code(), Some(0), "{}", stderr(&out));
    assert_eq!(stderr(&out), "");
}

/// Spec 0542 test plan 4: what `--origin` prints, appended to the file's
/// name, is what prototext reads: each range decodes as its bytes cut out.
#[test]
fn origins_feed_prototext() {
    use clap::Parser as _;
    use prototext::run::run;
    use prototext::Cli;

    let dir = scratch("origins-feed-prototext");
    let (a, b) = (fdp("a.proto"), fdp("b.proto"));
    // Noise ahead, as in `a_descriptor_after_noise_is_found`; a 0x00 byte
    // ends each record, the terminator `fdp-scan` stops at.
    let noise = &b"\x7fELF some random binary noise \x00\x01\x02"[..];
    let data = [noise, &a, b"\x00", &b, b"\x00"].concat();
    let bin = dir.join("x.bin");
    std::fs::write(&bin, &data).unwrap();

    let out = Command::new(env!("CARGO_BIN_EXE_protoscan"))
        .arg("--origin")
        .arg(&bin)
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", stderr(&out));
    let lines = stdout(&out);
    let origins: Vec<&str> = lines.lines().filter_map(|l| l.split('\t').nth(1)).collect();
    assert_eq!(origins.len(), 2, "{lines}");

    let decode = |input: String, output: &Path| {
        let args = [
            "prototext",
            "decode",
            "--raw",
            "--no-annotations",
            &input,
            "-o",
        ];
        let cli =
            Cli::try_parse_from(args.iter().copied().chain([output.to_str().unwrap()])).unwrap();
        run(cli).unwrap();
        std::fs::read_to_string(output).unwrap()
    };
    for (origin, record) in origins.iter().zip([&a, &b]) {
        let (start, end) = origin.split_once("..").unwrap();
        let (start, end): (usize, usize) = (start.parse().unwrap(), end.parse().unwrap());
        assert_eq!(&data[start..end], &record[..], "{origin}");
        let cut = dir.join("cut.pb");
        std::fs::write(&cut, record).unwrap();
        let ranged = decode(
            format!("{}@{origin}", bin.display()),
            &dir.join("ranged.txt"),
        );
        let plain = decode(cut.display().to_string(), &dir.join("plain.txt"));
        let range_line = format!("# Range: {}@{origin}\n\n", bin.display());
        assert_eq!(ranged, format!("{range_line}{plain}"));
    }
}

/// Spec 0551 S10's descriptor, its zstd frame and its brotli stream, from
/// the reference tools: `protoc --descriptor_set_out=t.desc t.proto` on
///
/// ```proto
/// syntax = "proto3";
/// package chain;
/// message Layered { string name = 1; }
/// ```
///
/// (protoc 36.2), the set's one file cut out (its first 2 bytes, tag and
/// length, dropped) as `t.fdp`; then `zstd -q -19 -c t.fdp` (zstd 1.5.7)
/// and `brotli -c -q 11 t.fdp` (brotli 1.2.0); each through `od -An -tx1
/// -v`. Both tools store data this small rather than compress it.
const CHAIN_FDP_HEX: &str = "
    0a 07 74 2e 70 72 6f 74 6f 12 05 63 68 61 69 6e
    22 1d 0a 07 4c 61 79 65 72 65 64 12 12 0a 04 6e
    61 6d 65 18 01 20 01 28 09 52 04 6e 61 6d 65 62
    06 70 72 6f 74 6f 33";
const CHAIN_ZSTD_HEX: &str = "
    28 b5 2f fd 24 37 b9 01 00 0a 07 74 2e 70 72 6f
    74 6f 12 05 63 68 61 69 6e 22 1d 0a 07 4c 61 79
    65 72 65 64 12 12 0a 04 6e 61 6d 65 18 01 20 01
    28 09 52 04 6e 61 6d 65 62 06 70 72 6f 74 6f 33
    27 99 fc 2f";
const CHAIN_BROTLI_HEX: &str = "
    21 d8 00 04 0a 07 74 2e 70 72 6f 74 6f 12 05 63
    68 61 69 6e 22 1d 0a 07 4c 61 79 65 72 65 64 12
    12 0a 04 6e 61 6d 65 18 01 20 01 28 09 52 04 6e
    61 6d 65 62 06 70 72 6f 74 6f 33 03";

fn unhex(text: &str) -> Vec<u8> {
    text.split_whitespace()
        .map(|b| u8::from_str_radix(b, 16).unwrap())
        .collect()
}

/// Spec 0551 test plan 8: a zstd frame inside a stored zip member, found
/// by `--inflate` and read back through the chain; a brotli stream and a
/// raw Snappy block, which `--inflate` doesn't look for, read back where
/// an origin names them. Each reads the same descriptor, through
/// prototext's command line as well.
#[test]
fn chained_origins_read_back() {
    let dir = scratch("chained-origins");
    let fdp = unhex(CHAIN_FDP_HEX);
    // The Snappy block written from the format description: the length,
    // then one literal (a tag of (length - 1) << 2).
    let mut snappy = vec![fdp.len() as u8, ((fdp.len() - 1) << 2) as u8];
    snappy.extend(&fdp);

    let mut member = vec![0u8; 8];
    member.extend(unhex(CHAIN_ZSTD_HEX));
    let mut data = vec![0u8; 16];
    data.extend(stored_zip_member("frames.bin", &member));
    data.extend([0u8; 16]);
    let brotli_at = data.len();
    data.extend(unhex(CHAIN_BROTLI_HEX));
    data.extend([0u8; 16]);
    let snappy_at = data.len();
    data.extend(&snappy);
    data.extend([0u8; 16]);
    let bin = dir.join("layers.bin");
    std::fs::write(&bin, &data).unwrap();

    let out = protoscan(&[&bin, Path::new("--inflate"), Path::new("--origin")]);
    assert!(out.status.success(), "{}", stderr(&out));
    let lines = stdout(&out);
    let in_zstd = lines
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .find(|(_, origin)| origin.contains("!frames.bin!zstd@8!"))
        .map(|(_, origin)| origin.to_string())
        .unwrap_or_else(|| panic!("the frame's descriptor: {lines}"));
    assert!(
        in_zstd.ends_with(&format!("!0..{}", fdp.len())),
        "{in_zstd}"
    );
    assert!(
        stderr(&out).contains("zstd 1"),
        "the closing line counts the frame: {}",
        stderr(&out)
    );

    let len = fdp.len();
    let origins = [
        in_zstd,
        format!("brotli@{brotli_at}!0..{len}"),
        format!("snappy@{snappy_at}!0..{len}"),
    ];
    let cut = dir.join("cut.pb");
    std::fs::write(&cut, &fdp).unwrap();
    use clap::Parser as _;
    let decode = |input: &str, output: &Path| {
        let args = [
            "prototext",
            "decode",
            "--type",
            "google.protobuf.FileDescriptorProto",
            input,
            "-o",
        ];
        let cli =
            prototext::Cli::try_parse_from(args.iter().copied().chain([output.to_str().unwrap()]))
                .unwrap();
        prototext::run::run(cli).unwrap();
        std::fs::read_to_string(output).unwrap()
    };
    let plain = decode(cut.to_str().unwrap(), &dir.join("plain.txt"));
    let body = plain
        .strip_prefix("#@ prototext: protoc\n")
        .expect("the header first");
    assert!(body.contains("package: \"chain\""), "{plain}");
    for origin in origins {
        let arg = format!("{}@{origin}", bin.display());
        let place = prototools_complete::range::split(&arg, Path::exists).unwrap();
        assert_eq!(
            prototools_complete::range::read(&place).unwrap(),
            fdp,
            "{arg}"
        );
        let read = decode(&arg, &dir.join("layer.txt"));
        assert_eq!(
            read,
            format!("#@ prototext: protoc\n# Range: {arg}\n\n{body}"),
            "{arg}"
        );
    }
}
