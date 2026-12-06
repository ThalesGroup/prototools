// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Raw Snappy blocks (spec 0548 S9), read here rather than with a crate: a
//! raw block records its decompressed length but not its compressed one,
//! so where it ends is known only by decoding until that length is
//! reached, which a decoder handed the exact block (as the `snap` crate's
//! is) can't say. The format is Snappy's `format_description.txt`: a
//! varint length, then literals and copies, each led by a tag byte.

use crate::Decoded;

/// The raw Snappy block at the start of `input`, into `out`.
pub fn snappy(input: &[u8], out: &mut Vec<u8>, budget: &mut dyn FnMut(usize) -> bool) -> Decoded {
    let Some((len, mut pos)) = varint(input) else {
        return Decoded::Failed;
    };
    let Ok(len) = usize::try_from(len) else {
        return Decoded::Failed;
    };
    let start = out.len();
    while out.len() - start < len {
        let Some(&tag) = input.get(pos) else {
            return Decoded::Failed;
        };
        pos += 1;
        let before = out.len();
        match tag & 3 {
            // A literal: its length, minus one, in the tag's upper six bits,
            // or in the 1 to 4 bytes after it when those say 60 to 63.
            0 => {
                let mut n = usize::from(tag >> 2);
                if n >= 60 {
                    let width = n - 59;
                    let Some(bytes) = input.get(pos..pos + width) else {
                        return Decoded::Failed;
                    };
                    n = bytes
                        .iter()
                        .rev()
                        .fold(0usize, |acc, &b| (acc << 8) | usize::from(b));
                    pos += width;
                }
                let n = n + 1;
                let Some(bytes) = input.get(pos..pos + n) else {
                    return Decoded::Failed;
                };
                out.extend_from_slice(bytes);
                pos += n;
            }
            // Copies: a length and an offset back into what is written.
            kind => {
                let (n, offset) = match kind {
                    1 => {
                        let Some(&low) = input.get(pos) else {
                            return Decoded::Failed;
                        };
                        pos += 1;
                        (
                            4 + usize::from((tag >> 2) & 7),
                            (usize::from(tag >> 5) << 8) | usize::from(low),
                        )
                    }
                    2 => {
                        let Some(b) = input.get(pos..pos + 2) else {
                            return Decoded::Failed;
                        };
                        pos += 2;
                        (
                            usize::from(tag >> 2) + 1,
                            usize::from(u16::from_le_bytes([b[0], b[1]])),
                        )
                    }
                    _ => {
                        let Some(b) = input.get(pos..pos + 4) else {
                            return Decoded::Failed;
                        };
                        pos += 4;
                        (
                            usize::from(tag >> 2) + 1,
                            u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize,
                        )
                    }
                };
                if offset == 0 || offset > out.len() - start {
                    return Decoded::Failed;
                }
                // Byte by byte: a copy may overlap what it writes.
                let from = out.len() - offset;
                for i in 0..n {
                    let b = out[from + i];
                    out.push(b);
                }
            }
        }
        if out.len() - start > len {
            return Decoded::Failed;
        }
        if !budget(out.len() - before) {
            return Decoded::Limit;
        }
    }
    Decoded::Done {
        consumed: pos,
        size: len as u64,
        crc: 0,
    }
}

fn varint(input: &[u8]) -> Option<(u64, usize)> {
    let mut v = 0u64;
    for (i, &b) in input.iter().enumerate().take(10) {
        v |= u64::from(b & 0x7f) << (7 * i);
        if b & 0x80 == 0 {
            return Some((v, i + 1));
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block written by hand from the format description: 11 bytes,
    /// "abcd" as a literal, then a 1-byte-offset copy of 4 at offset 4
    /// ("abcd"), then a literal "xyz"; then trailing bytes not read.
    #[test]
    fn a_block_and_its_end() {
        let block = [
            11, // the decompressed length
            0b0000_1100,
            b'a',
            b'b',
            b'c',
            b'd', // literal, 3 + 1
            0b0000_0001,
            4, // copy, 4 + 0, offset 4
            0b0000_1000,
            b'x',
            b'y',
            b'z', // literal, 2 + 1
            0xff,
            0xff, // trailing
        ];
        let mut out = Vec::new();
        let d = snappy(&block, &mut out, &mut |_| true);
        assert_eq!(
            d,
            Decoded::Done {
                consumed: block.len() - 2,
                size: 11,
                crc: 0
            }
        );
        assert_eq!(out, b"abcdabcdxyz");
    }

    #[test]
    fn an_overlapping_copy() {
        // "ab", then a copy of 6 at offset 2: "abababab".
        let block = [8, 0b0000_0100, b'a', b'b', 0b0000_1001, 2];
        let mut out = Vec::new();
        assert!(matches!(
            snappy(&block, &mut out, &mut |_| true),
            Decoded::Done { .. }
        ));
        assert_eq!(out, b"abababab");
    }

    #[test]
    fn bad_blocks() {
        let mut out = Vec::new();
        // A copy before anything was written.
        assert_eq!(
            snappy(&[4, 0b0000_0001, 1], &mut out, &mut |_| true),
            Decoded::Failed
        );
        // Cut short.
        assert_eq!(
            snappy(&[5, 0b0001_0000, b'a'], &mut out, &mut |_| true),
            Decoded::Failed
        );
        // Past its length.
        out.clear();
        assert_eq!(
            snappy(&[1, 0b0000_0100, b'a', b'b'], &mut out, &mut |_| true),
            Decoded::Failed
        );
    }
}
