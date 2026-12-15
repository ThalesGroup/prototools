// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Members inside binaries, and where they are (specs 0480, 0481, 0548).
//!
//! A member is a buffer another one holds compressed or archived: a zip or
//! gzip member, a zstd frame, a brotli or Snappy stream, a Java class
//! file's string constants. Its place is an [`Origin`], the chain of
//! layers from the file inward, written as `protoscan --origin` prints it
//! (`gzip@16!0..12`, spec 0480 S6). Here: the layers' formats, read the
//! same way by fdp-scan's walk (`--inflate`) and by every tool given an
//! origin back ([`read_chain`]).
//!
//! No scanning here, and no protobuf: this crate sits below prototext, so
//! that prototext, protolens and the server can read origins.

pub mod class;
pub mod python;
mod snappy;

use std::ops::Range;

use flate2::{Crc, Decompress, FlushDecompress, Status};
use percent_encoding::{percent_decode_str, percent_encode, AsciiSet, CONTROLS};

/// A zip local file header's signature.
pub const ZIP_LOCAL: &[u8] = b"PK\x03\x04";
/// A zip data descriptor's optional signature.
pub const ZIP_DESCRIPTOR: &[u8] = b"PK\x07\x08";
/// A gzip member's magic and its one compression method, deflate.
pub const GZIP: &[u8] = b"\x1f\x8b\x08";
/// A zstd frame's magic number, little-endian 0xFD2FB528.
pub const ZSTD: &[u8] = b"\x28\xb5\x2f\xfd";
/// General-purpose bit 0: the member is encrypted.
pub const ZIP_ENCRYPTED: u16 = 1;
/// General-purpose bit 3: crc and sizes follow the data, in a descriptor.
pub const ZIP_TRAILING_SIZES: u16 = 1 << 3;
/// A size the zip64 extra field holds instead.
pub const ZIP64_SIZE: u32 = u32::MAX;
/// What one decompression call writes at most: a scratch buffer's size.
pub const CHUNK: usize = 64 * 1024;
/// The most a member read back may decompress to (spec 0548 S8), as
/// `--inflate`'s default per member (spec 0480 S4).
pub const MAX_MEMBER: usize = 256 << 20;

// ── Origins ───────────────────────────────────────────────────────────────

/// What kind of container a member is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MemberKind {
    /// A zip member, by the name its local header gives: its bytes as
    /// they are, which need not be UTF-8 (spec 0560).
    Zip { name: Vec<u8> },
    /// A gzip member.
    Gzip,
    /// A Java class file's string constants, decoded (spec 0481 S4): a
    /// transform of the whole enclosing buffer, written without an offset.
    Class,
    /// A Python module's string literals, decoded (spec 0563): a transform
    /// of the whole enclosing buffer, written without an offset.
    Python,
    /// A zstd frame (spec 0548 S9).
    Zstd,
    /// A brotli stream, which has no magic: read only where named.
    Brotli,
    /// A raw Snappy block, likewise.
    Snappy,
}

/// One container of an [`Origin`]'s chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    /// The offset of its header in the enclosing buffer: a zip member's
    /// local header (its `P`), a gzip member's `1f 8b`, where a zstd frame,
    /// a brotli or Snappy stream starts (spec 0480 S6). 0, and not written,
    /// for a transform of the whole buffer (`Class`).
    pub at: usize,
    pub kind: MemberKind,
}

/// Where a buffer is: the chain of containers from the input inward, empty
/// for the input itself.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Origin {
    pub layers: Vec<Layer>,
}

impl Origin {
    /// The chain as text (spec 0480 S6), headed by the caller's `prefix`:
    /// `zip@7340032!assets/api.binpb`, `""` for the input with no prefix.
    pub fn chain(&self, prefix: Option<&str>) -> String {
        let mut parts: Vec<String> = prefix.map(str::to_string).into_iter().collect();
        for layer in &self.layers {
            parts.push(match &layer.kind {
                MemberKind::Zip { name } => format!("zip@{}!{}", layer.at, escape(name)),
                MemberKind::Gzip => format!("gzip@{}", layer.at),
                MemberKind::Class => "class".into(),
                MemberKind::Python => "py".into(),
                MemberKind::Zstd => format!("zstd@{}", layer.at),
                MemberKind::Brotli => format!("brotli@{}", layer.at),
                MemberKind::Snappy => format!("snappy@{}", layer.at),
            });
        }
        parts.join("!")
    }

    /// A range of this buffer as text (spec 0480 S6): the chain, then
    /// `start..end`.
    pub fn text(&self, prefix: Option<&str>, start: usize, end: usize) -> String {
        match self.chain(prefix) {
            chain if chain.is_empty() => format!("{start}..{end}"),
            chain => format!("{chain}!{start}..{end}"),
        }
    }

    /// The layers of a chain as [`Origin::chain`] writes it, without a
    /// prefix (spec 0548 S8): `gzip@16`, `zip@7!a.jar!class`; `""` for
    /// none. The range after the chain is the caller's to read.
    pub fn parse_chain(text: &str) -> Result<Origin, String> {
        let mut layers = Vec::new();
        if text.is_empty() {
            return Ok(Origin { layers });
        }
        let mut parts = text.split('!');
        while let Some(part) = parts.next() {
            if part == "class" || part == "py" {
                layers.push(Layer {
                    at: 0,
                    kind: if part == "class" {
                        MemberKind::Class
                    } else {
                        MemberKind::Python
                    },
                });
                continue;
            }
            let (kind, at) = part
                .split_once('@')
                .ok_or_else(|| format!("not a layer: {part:?}"))?;
            let at: usize = at.parse().map_err(|_| format!("not an offset: {part:?}"))?;
            let kind =
                match kind {
                    "zip" => MemberKind::Zip {
                        name: unescape(parts.next().ok_or_else(|| {
                            format!("{part}: a zip layer needs its member's name")
                        })?)?,
                    },
                    "gzip" => MemberKind::Gzip,
                    "zstd" => MemberKind::Zstd,
                    "brotli" => MemberKind::Brotli,
                    "snappy" => MemberKind::Snappy,
                    _ => return Err(format!("not a layer: {part:?}")),
                };
            layers.push(Layer { at, kind });
        }
        Ok(Origin { layers })
    }
}

/// What [`escape`] percent-encodes besides every byte outside printable
/// ASCII: `%` itself, `!`, which always separates layers, and `;`, which
/// separates the origins a record joins (spec 0480 S6, S8).
const ESCAPED: &AsciiSet = &CONTROLS.add(b'%').add(b'!').add(b';');

/// Bytes read from a scanned file, as a place or a report writes them
/// (spec 0560): percent-encoded as RFC 3986 does it, every control byte
/// and every byte ≥ 0x80 as `%XX`, and `%`, `!` and `;`. What it gives is
/// printable ASCII with no separator, so that one line of a report is one
/// event whatever the file holds, and [`unescape`] gives the bytes back.
pub fn escape(bytes: &[u8]) -> String {
    percent_encode(bytes, ESCAPED).to_string()
}

/// [`escape`] undone: every `%XX` decoded, whichever byte it is. A `%` not
/// followed by two hexadecimal digits is refused, never kept as it is.
pub fn unescape(text: &str) -> Result<Vec<u8>, String> {
    let bytes = text.as_bytes();
    for (i, _) in text.match_indices('%') {
        if !bytes
            .get(i + 1..i + 3)
            .is_some_and(|h| h.iter().all(u8::is_ascii_hexdigit))
        {
            return Err(format!(
                "{text}: a % not followed by two hexadecimal digits"
            ));
        }
    }
    Ok(percent_decode_str(text).collect())
}

/// Whether the zip format defines compression method `m` (APPNOTE 6.3.10,
/// 4.4.5): 0 to 20, and 93 to 99. A header naming another is not a zip
/// header but bytes that happen to start with its signature (spec 0560).
fn zip_method_defined(m: u16) -> bool {
    matches!(m, 0..=20 | 93..=99)
}

// ── Headers ───────────────────────────────────────────────────────────────

/// A zip local file header, parsed.
#[derive(Debug, Clone)]
pub struct ZipHeader {
    /// The name's bytes as the header holds them.
    pub name: Vec<u8>,
    pub flags: u16,
    pub method: u16,
    pub crc: u32,
    pub compressed: u64,
    pub uncompressed: u64,
    /// Where its data starts.
    pub data: usize,
}

impl ZipHeader {
    /// Where its data ends, when the header gives the size.
    pub fn end(&self, len: usize) -> Option<usize> {
        if self.flags & ZIP_TRAILING_SIZES != 0 {
            return None;
        }
        let end = self
            .data
            .checked_add(usize::try_from(self.compressed).ok()?)?;
        (end <= len).then_some(end)
    }
}

/// The zip local file header at `at`, if it reads as one: a known version, a
/// compression method the zip format defines, a name and an extra field
/// that fit, no NUL in the name.
pub fn zip_header(data: &[u8], at: usize) -> Option<ZipHeader> {
    if data.get(at..at + 4)? != ZIP_LOCAL {
        return None;
    }
    let version = read_u16(data, at + 4)?;
    let flags = read_u16(data, at + 6)?;
    let method = read_u16(data, at + 8)?;
    let crc = read_u32(data, at + 14)?;
    let compressed = read_u32(data, at + 18)?;
    let uncompressed = read_u32(data, at + 22)?;
    let name_len = usize::from(read_u16(data, at + 26)?);
    let extra_len = usize::from(read_u16(data, at + 28)?);
    // Versions needed to extract go up to 6.3 (63).
    if version & 0xff > 63 || name_len == 0 || !zip_method_defined(method) {
        return None;
    }
    let name = data.get(at + 30..at + 30 + name_len)?;
    let extra = data.get(at + 30 + name_len..at + 30 + name_len + extra_len)?;
    if name.contains(&0) {
        return None;
    }
    let (mut compressed, mut uncompressed) = (u64::from(compressed), u64::from(uncompressed));
    if compressed == u64::from(ZIP64_SIZE) || uncompressed == u64::from(ZIP64_SIZE) {
        (uncompressed, compressed) = zip64_sizes(extra, uncompressed, compressed)?;
    }
    Some(ZipHeader {
        name: name.to_vec(),
        flags,
        method,
        crc,
        compressed,
        uncompressed,
        data: at + 30 + name_len + extra_len,
    })
}

/// The sizes a zip64 extra field (id 1) holds: each one the header gives as
/// `0xffffffff`, uncompressed first.
fn zip64_sizes(mut extra: &[u8], uncompressed: u64, compressed: u64) -> Option<(u64, u64)> {
    while extra.len() >= 4 {
        let id = read_u16(extra, 0)?;
        let len = usize::from(read_u16(extra, 2)?);
        let body = extra.get(4..4 + len)?;
        if id == 1 {
            let mut fields = body
                .chunks_exact(8)
                .map(|c| u64::from_le_bytes(c.try_into().unwrap()));
            let mut pick = |given: u64| {
                if given == u64::from(ZIP64_SIZE) {
                    fields.next()
                } else {
                    Some(given)
                }
            };
            let uncompressed = pick(uncompressed)?;
            return Some((uncompressed, pick(compressed)?));
        }
        extra = &extra[4 + len..];
    }
    None
}

/// Where the deflate data of the gzip member at `at` starts, if its header
/// reads as one: reserved flags clear, a known extra-flags value and
/// operating system, optional fields that fit.
pub fn gzip_header(data: &[u8], at: usize) -> Option<usize> {
    if data.get(at..at + 3)? != GZIP {
        return None;
    }
    let flags = *data.get(at + 3)?;
    let extra_flags = *data.get(at + 8)?;
    let os = *data.get(at + 9)?;
    if flags & 0xe0 != 0 || !matches!(extra_flags, 0 | 2 | 4) || !(os <= 13 || os == 255) {
        return None;
    }
    let mut pos = at + 10;
    if flags & 0x04 != 0 {
        pos += 2 + usize::from(read_u16(data, pos)?);
    }
    for bit in [0x08, 0x10] {
        if flags & bit != 0 {
            pos += memchr::memchr(0, data.get(pos..)?)? + 1;
        }
    }
    if flags & 0x02 != 0 {
        pos += 2;
    }
    (pos < data.len()).then_some(pos)
}

/// Where a zip member whose data starts at `h.data` ends, its deflate data
/// `consumed` bytes long and inflating to `size` bytes of crc `sum`; `None`
/// when its checks fail.
pub fn zip_check(
    data: &[u8],
    h: &ZipHeader,
    consumed: usize,
    sum: u32,
    size: u64,
) -> Option<usize> {
    let end = h.data + consumed;
    if h.flags & ZIP_TRAILING_SIZES == 0 {
        let size_ok = h.uncompressed == u64::from(ZIP64_SIZE) || h.uncompressed == size;
        return (sum == h.crc && size_ok).then_some(end);
    }
    // The descriptor: an optional signature, then the crc.
    let at = if data.get(end..end + 4) == Some(ZIP_DESCRIPTOR) {
        end + 4
    } else {
        end
    };
    (read_u32(data, at)? == sum).then_some(at + 12)
}

/// Where a gzip member whose deflate data starts at `body` ends, likewise:
/// its trailer gives the crc and the size, modulo 2^32.
pub fn gzip_check(data: &[u8], body: usize, consumed: usize, sum: u32, size: u64) -> Option<usize> {
    let end = body + consumed;
    let ok = read_u32(data, end)? == sum && read_u32(data, end + 4)? == size as u32;
    ok.then_some(end + 8)
}

pub fn crc32(bytes: &[u8]) -> u32 {
    let mut crc = Crc::new();
    crc.update(bytes);
    crc.sum()
}

pub fn read_u16(data: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_le_bytes(data.get(at..at + 2)?.try_into().ok()?))
}

pub fn read_u32(data: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(at..at + 4)?.try_into().ok()?))
}

// ── Decompression ─────────────────────────────────────────────────────────

/// How a decompression ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Decoded {
    /// The stream ended: `consumed` bytes of input, `size` bytes out, of
    /// crc `crc` (deflate only; 0 for the others).
    Done {
        consumed: usize,
        size: u64,
        crc: u32,
    },
    /// Not a stream of that format, or one cut short.
    Failed,
    /// The budget said stop, after the bytes it was given.
    Limit,
}

/// Inflates the raw deflate stream at the start of `input` into `out` (or
/// nowhere), `scratch` being the chunk each call writes, `budget` told of
/// every chunk and answering whether to go on.
pub fn inflate(
    input: &[u8],
    mut out: Option<&mut Vec<u8>>,
    scratch: &mut [u8],
    budget: &mut dyn FnMut(usize) -> bool,
) -> Decoded {
    let mut stream = Decompress::new(false);
    let mut crc = Crc::new();
    let mut size = 0u64;
    loop {
        let (read, written) = (stream.total_in(), stream.total_out());
        let Ok(status) = stream.decompress(&input[read as usize..], scratch, FlushDecompress::None)
        else {
            return Decoded::Failed;
        };
        let n = (stream.total_out() - written) as usize;
        crc.update(&scratch[..n]);
        if let Some(out) = out.as_mut() {
            out.extend_from_slice(&scratch[..n]);
        }
        size += n as u64;
        if !budget(n) {
            return Decoded::Limit;
        }
        if status == Status::StreamEnd {
            return Decoded::Done {
                consumed: stream.total_in() as usize,
                size,
                crc: crc.sum(),
            };
        }
        if n == 0 && stream.total_in() == read {
            // No progress: the input ended before the stream did.
            return Decoded::Failed;
        }
    }
}

/// The zstd frame at the start of `input` (spec 0548 S9), into `out`.
pub fn zstd(input: &[u8], out: &mut Vec<u8>, budget: &mut dyn FnMut(usize) -> bool) -> Decoded {
    use std::io::Read;
    let mut rest = input;
    let Ok(mut decoder) = ruzstd::decoding::StreamingDecoder::new(&mut rest) else {
        return Decoded::Failed;
    };
    let mut scratch = vec![0u8; CHUNK];
    loop {
        match decoder.read(&mut scratch) {
            Ok(0) => break,
            Ok(n) => {
                out.extend_from_slice(&scratch[..n]);
                if !budget(n) {
                    return Decoded::Limit;
                }
            }
            Err(_) => return Decoded::Failed,
        }
    }
    // A frame that carries a checksum (its content checksum flag) is
    // checked: the decoder computes it but does not compare.
    let frame = &decoder.decoder;
    if let Some(expected) = frame.get_checksum_from_data() {
        if frame.get_calculated_checksum() != Some(expected) {
            return Decoded::Failed;
        }
    }
    drop(decoder);
    Decoded::Done {
        consumed: input.len() - rest.len(),
        size: out.len() as u64,
        crc: 0,
    }
}

/// The brotli stream at the start of `input` (spec 0548 S9), into `out`.
pub fn brotli(input: &[u8], out: &mut Vec<u8>, budget: &mut dyn FnMut(usize) -> bool) -> Decoded {
    use brotli_decompressor::{BrotliDecompressStream, BrotliResult, BrotliState, StandardAlloc};
    let mut state = BrotliState::new(
        StandardAlloc::default(),
        StandardAlloc::default(),
        StandardAlloc::default(),
    );
    let mut scratch = vec![0u8; CHUNK];
    let (mut available_in, mut input_offset, mut total_out) = (input.len(), 0usize, 0usize);
    loop {
        let (mut available_out, mut output_offset) = (scratch.len(), 0usize);
        let result = BrotliDecompressStream(
            &mut available_in,
            &mut input_offset,
            input,
            &mut available_out,
            &mut output_offset,
            &mut scratch,
            &mut total_out,
            &mut state,
        );
        out.extend_from_slice(&scratch[..output_offset]);
        if !budget(output_offset) {
            return Decoded::Limit;
        }
        match result {
            BrotliResult::ResultSuccess => {
                return Decoded::Done {
                    consumed: input_offset,
                    size: out.len() as u64,
                    crc: 0,
                }
            }
            BrotliResult::NeedsMoreOutput => {}
            BrotliResult::NeedsMoreInput | BrotliResult::ResultFailure => return Decoded::Failed,
        }
    }
}

pub use snappy::snappy;

// ── Reading origins back ──────────────────────────────────────────────────

/// The buffer `layer` names inside `data`, decompressed or decoded, at most
/// `max` bytes (spec 0548 S8): read as `--inflate` reads it, its checks
/// included.
pub fn read_layer(data: &[u8], layer: &Layer, max: usize) -> Result<Vec<u8>, String> {
    let at = layer.at;
    let place = Origin {
        layers: vec![layer.clone()],
    }
    .chain(None);
    let mut spent = 0usize;
    let mut budget = |n: usize| {
        spent += n;
        spent <= max
    };
    let mut out = Vec::new();
    let failed = |why: &str| format!("{place}: {why}");
    let done = |d: Decoded, out: Vec<u8>, check: &dyn Fn(usize, u32, u64) -> bool| match d {
        Decoded::Done {
            consumed,
            size,
            crc,
        } if check(consumed, crc, size) => Ok(out),
        Decoded::Done { .. } => Err(failed("its checksum or size does not match")),
        Decoded::Failed => Err(failed("does not decompress")),
        Decoded::Limit => Err(failed(&format!("decompresses past {max} bytes"))),
    };
    match &layer.kind {
        MemberKind::Zip { name } => {
            let h = zip_header(data, at).ok_or_else(|| failed("no zip member header there"))?;
            if &h.name != name {
                return Err(failed(&format!(
                    "the member there is named {}",
                    escape(&h.name)
                )));
            }
            if h.flags & ZIP_ENCRYPTED != 0 {
                return Err(failed("encrypted"));
            }
            match h.method {
                0 => {
                    let end = h
                        .end(data.len())
                        .ok_or_else(|| failed("stored, size unknown"))?;
                    let bytes = &data[h.data..end];
                    if crc32(bytes) != h.crc {
                        return Err(failed("its checksum does not match"));
                    }
                    Ok(bytes.to_vec())
                }
                8 => {
                    let mut scratch = vec![0u8; CHUNK];
                    let d = inflate(&data[h.data..], Some(&mut out), &mut scratch, &mut budget);
                    done(d, out, &|consumed, crc, size| {
                        zip_check(data, &h, consumed, crc, size).is_some()
                    })
                }
                m => Err(failed(&format!("compression method {m}"))),
            }
        }
        MemberKind::Gzip => {
            let body = gzip_header(data, at).ok_or_else(|| failed("no gzip header there"))?;
            let mut scratch = vec![0u8; CHUNK];
            let d = inflate(&data[body..], Some(&mut out), &mut scratch, &mut budget);
            done(d, out, &|consumed, crc, size| {
                gzip_check(data, body, consumed, crc, size).is_some()
            })
        }
        MemberKind::Class => match class::read(data) {
            class::Read::Class(strings) => Ok(strings.concat()),
            _ => Err(failed("not a class file with string constants")),
        },
        MemberKind::Python => match python::read(data) {
            python::Read::Module(literals) => Ok(literals.concat()),
            python::Read::NotPython => Err(failed("not a Python module")),
        },
        MemberKind::Zstd => {
            let input = data.get(at..).ok_or_else(|| failed("past the end"))?;
            if !input.starts_with(ZSTD) {
                return Err(failed("no zstd frame there"));
            }
            let d = zstd(input, &mut out, &mut budget);
            done(d, out, &|_, _, _| true)
        }
        MemberKind::Brotli => {
            let input = data.get(at..).ok_or_else(|| failed("past the end"))?;
            let d = brotli(input, &mut out, &mut budget);
            done(d, out, &|_, _, _| true)
        }
        MemberKind::Snappy => {
            let input = data.get(at..).ok_or_else(|| failed("past the end"))?;
            let d = snappy(input, &mut out, &mut budget);
            done(d, out, &|_, _, _| true)
        }
    }
}

/// The innermost buffer of `origin` inside `data`, each layer read in turn
/// with [`read_layer`].
pub fn read_chain(data: &[u8], origin: &Origin, max: usize) -> Result<Vec<u8>, String> {
    let mut buffer: Option<Vec<u8>> = None;
    for layer in &origin.layers {
        let inner = read_layer(buffer.as_deref().unwrap_or(data), layer, max)?;
        buffer = Some(inner);
    }
    Ok(buffer.unwrap_or_else(|| data.to_vec()))
}

/// `range` of `buffer`, checked: an error saying how long the buffer is.
pub fn slice(buffer: &[u8], range: Range<usize>) -> Result<&[u8], String> {
    if range.start > range.end {
        return Err(format!("START {} is past END {}", range.start, range.end));
    }
    buffer.get(range.clone()).ok_or_else(|| {
        format!(
            "END {} is past the end of the member ({} bytes)",
            range.end,
            buffer.len()
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_text() {
        let origin = Origin {
            layers: vec![
                Layer {
                    at: 7,
                    kind: MemberKind::Zip {
                        name: "a!b%c;d.jar".into(),
                    },
                },
                Layer {
                    at: 0,
                    kind: MemberKind::Gzip,
                },
            ],
        };
        assert_eq!(
            origin.text(None, 1, 2),
            "zip@7!a%21b%25c%3Bd.jar!gzip@0!1..2"
        );
        assert_eq!(
            origin.text(Some("f/m"), 1, 2),
            "f/m!zip@7!a%21b%25c%3Bd.jar!gzip@0!1..2"
        );
        assert_eq!(Origin::default().text(None, 3, 4), "3..4");
        assert_eq!(Origin::default().text(Some("f"), 3, 4), "f!3..4");
        assert_eq!(
            Origin::parse_chain(&origin.chain(None)).unwrap(),
            origin,
            "a chain parses back"
        );
    }

    #[test]
    fn chains_parse() {
        let o = Origin::parse_chain("zstd@3!brotli@0!snappy@2!zip@9!x.class!class").unwrap();
        let kinds: Vec<_> = o.layers.iter().map(|l| (l.at, l.kind.clone())).collect();
        assert_eq!(
            kinds,
            [
                (3, MemberKind::Zstd),
                (0, MemberKind::Brotli),
                (2, MemberKind::Snappy),
                (
                    9,
                    MemberKind::Zip {
                        name: "x.class".into()
                    }
                ),
                (0, MemberKind::Class),
            ]
        );
        assert!(Origin::parse_chain("lz4@0").is_err());
        assert!(Origin::parse_chain("gzip@x").is_err());
        assert!(Origin::parse_chain("zip@3").is_err());
        assert!(Origin::parse_chain("zip@3!a%4").is_err());
        assert!(Origin::parse_chain("zip@3!a%zz").is_err());
    }

    /// Spec 0560, invariant 0007: a name holding a line break, a tab, an
    /// invalid UTF-8 byte or a separator is written as printable ASCII with
    /// none of them, and reads back to its bytes.
    #[test]
    fn names_escape_to_one_printable_line() {
        let name = b"\x01\xef\xbf\xbd\n\x11 a\tb\xff%!;\x7f/c.pb".to_vec();
        let origin = Origin {
            layers: vec![Layer {
                at: 9,
                kind: MemberKind::Zip { name: name.clone() },
            }],
        };
        let text = origin.text(None, 0, 1);
        assert_eq!(
            text,
            "zip@9!%01%EF%BF%BD%0A%11 a%09b%FF%25%21%3B%7F/c.pb!0..1"
        );
        assert!(text.bytes().all(|b| (b' '..=b'~').contains(&b)));
        assert_eq!(Origin::parse_chain(&origin.chain(None)).unwrap(), origin);
        // Any escape reads back, not only those written: a place typed by
        // hand may encode more than it needs to.
        assert_eq!(unescape("a%41%c3%a9").unwrap(), b"aA\xc3\xa9");
    }

    /// Spec 0560: bytes that start with a zip signature but name a
    /// compression method the format doesn't define are no header.
    #[test]
    fn an_undefined_method_is_no_zip_header() {
        let header = |method: u16| {
            let mut b = ZIP_LOCAL.to_vec();
            b.extend_from_slice(&[20, 0, 0, 0]);
            b.extend_from_slice(&method.to_le_bytes());
            b.extend_from_slice(&[0; 16]);
            b.extend_from_slice(&[1, 0, 0, 0]); // name length 1, no extra
            b.push(b'a');
            b
        };
        for m in [0, 8, 12, 20, 93, 99] {
            assert!(zip_header(&header(m), 0).is_some(), "method {m}");
        }
        for m in [21, 92, 100, 44043] {
            assert!(zip_header(&header(m), 0).is_none(), "method {m}");
        }
    }
}
