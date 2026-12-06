// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Spec 0548 test plan 7: each layer kind read back by its origin.
//!
//! The zstd and brotli streams are those of the reference tools, kept as
//! text: `printf 'hello members, hello members, hello members' > m.txt`,
//! then `zstd -q -19 -c m.txt` (zstd 1.5.7) and `brotli -c -q 11 m.txt`
//! (brotli 1.2.0), each through `od -An -tx1 -v`. The Snappy block is
//! written by hand from the format description, and the gzip member by
//! flate2's encoder: none by the code under test.

use std::io::Write;

use prototools_members::{read_chain, read_layer, Layer, MemberKind, Origin, MAX_MEMBER};

const TEXT: &[u8] = b"hello members, hello members, hello members";
const ZSTD_HEX: &str = "28b52ffd242bb500008068656c6c6f206d656d626572732c20680100249c4bbccbc8b3";
const BROTLI_HEX: &str = "a15001c02f5d86c6f6a65a21a604d889d409a201";

fn unhex(text: &str) -> Vec<u8> {
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&text[i..i + 2], 16).unwrap())
        .collect()
}

/// `stream` at offset 7 of a buffer, noise around it.
fn embedded(stream: &[u8]) -> Vec<u8> {
    let mut b = b"NOISE!!".to_vec();
    b.extend_from_slice(stream);
    b.extend_from_slice(b"TRAILING");
    b
}

fn layer(kind: MemberKind) -> Layer {
    Layer { at: 7, kind }
}

#[test]
fn layers_decoded() {
    let zstd = embedded(&unhex(ZSTD_HEX));
    assert_eq!(
        read_layer(&zstd, &layer(MemberKind::Zstd), MAX_MEMBER).unwrap(),
        TEXT
    );

    let brotli = embedded(&unhex(BROTLI_HEX));
    assert_eq!(
        read_layer(&brotli, &layer(MemberKind::Brotli), MAX_MEMBER).unwrap(),
        TEXT
    );

    // "ab" then a copy of 6 at offset 2, then trailing bytes.
    let snappy = embedded(&[8, 0b0000_0100, b'a', b'b', 0b0000_1001, 2]);
    assert_eq!(
        read_layer(&snappy, &layer(MemberKind::Snappy), MAX_MEMBER).unwrap(),
        b"abababab"
    );

    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(TEXT).unwrap();
    let gzip = embedded(&gz.finish().unwrap());
    assert_eq!(
        read_layer(&gzip, &layer(MemberKind::Gzip), MAX_MEMBER).unwrap(),
        TEXT
    );
}

#[test]
fn a_bad_layer_says_which() {
    let mut zstd = unhex(ZSTD_HEX);
    let last = zstd.len() - 1;
    zstd[last] ^= 0xff; // its checksum
    let err = read_layer(&embedded(&zstd), &layer(MemberKind::Zstd), MAX_MEMBER).unwrap_err();
    assert!(err.starts_with("zstd@7: "), "{err}");

    let err = read_layer(&embedded(b"plain"), &layer(MemberKind::Gzip), MAX_MEMBER).unwrap_err();
    assert_eq!(err, "gzip@7: no gzip header there");

    let err = read_layer(&embedded(&unhex(BROTLI_HEX)), &layer(MemberKind::Brotli), 8).unwrap_err();
    assert_eq!(err, "brotli@7: decompresses past 8 bytes");
}

/// A chain: a zstd frame inside a gzip member.
#[test]
fn a_chain() {
    let inner = embedded(&unhex(ZSTD_HEX));
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&inner).unwrap();
    let mut file = b"0123".to_vec();
    file.extend(gz.finish().unwrap());
    let origin = Origin::parse_chain("gzip@4!zstd@7").unwrap();
    assert_eq!(read_chain(&file, &origin, MAX_MEMBER).unwrap(), TEXT);
}
