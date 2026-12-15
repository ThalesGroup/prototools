// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Python modules' string literals (spec 0563).
//!
//! protoc's Python output keeps each file's serialized
//! `FileDescriptorProto` as a literal in the generated `_pb2.py`:
//! `AddSerializedFile(b'...')` since protobuf 3.20,
//! `serialized_pb=b'...'` or `serialized_pb=_b('...')` before. Read here:
//! a module's string literals, each decoded to its value as Python would
//! (escapes undone, adjacent literals joined), without running anything.
//! Only a lexer: no expression is evaluated, no name looked up.

/// What a buffer is, read as a Python module.
#[derive(Debug, PartialEq, Eq)]
pub enum Read {
    /// Not UTF-8 text, or a string that doesn't end: not read as Python.
    NotPython,
    /// Its literals' values, in source order, each the bytes it stands
    /// for; a text literal as Latin-1, the encoding `_b()` gave it, and
    /// one with a character past U+00FF, or an f-string, left out.
    Module(Vec<Vec<u8>>),
}

/// One literal as written: its prefix's meaning and its body.
struct Token<'a> {
    bytes: bool,
    raw: bool,
    formatted: bool,
    body: &'a str,
}

/// The literals of `data` read as Python source (S2).
pub fn read(data: &[u8]) -> Read {
    let Ok(text) = std::str::from_utf8(data) else {
        return Read::NotPython;
    };
    let mut values = Vec::new();
    // The literal being built from adjacent ones, and whether it can still
    // stand for bytes.
    let mut current: Option<Option<Vec<u8>>> = None;
    let s = text.as_bytes();
    let mut i = 0;
    let flush = |current: &mut Option<Option<Vec<u8>>>, values: &mut Vec<Vec<u8>>| {
        if let Some(Some(v)) = current.take() {
            values.push(v);
        }
    };
    while i < s.len() {
        let c = s[i];
        if c == b'#' {
            // A comment, to the line's end: adjacent literals may straddle it.
            while i < s.len() && s[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if c.is_ascii_whitespace() || (c == b'\\' && s.get(i + 1) == Some(&b'\n')) {
            i += if c == b'\\' { 2 } else { 1 };
            continue;
        }
        if let Some((token, end)) = literal(text, i) {
            let Some(token) = token else {
                return Read::NotPython;
            };
            let value = value(&token);
            current = Some(match (current.take(), value) {
                (None, v) => v,
                (Some(Some(mut a)), Some(b)) => {
                    a.extend_from_slice(&b);
                    Some(a)
                }
                (Some(_), _) => None,
            });
            i = end;
            continue;
        }
        // Anything else ends a run of adjacent literals. A name is skipped
        // whole, so that its last letters aren't read as a prefix.
        flush(&mut current, &mut values);
        if c.is_ascii_alphanumeric() || c == b'_' || c >= 0x80 {
            while i < s.len() && (s[i].is_ascii_alphanumeric() || s[i] == b'_' || s[i] >= 0x80) {
                i += 1;
            }
        } else {
            i += 1;
        }
    }
    flush(&mut current, &mut values);
    Read::Module(values)
}

/// A literal starting at `i`, if one does: its token (`None` when it
/// doesn't end) and where it ends.
fn literal(text: &str, i: usize) -> Option<(Option<Token<'_>>, usize)> {
    let s = text.as_bytes();
    let mut j = i;
    while j < s.len() && j - i < 3 && s[j].is_ascii_alphabetic() {
        j += 1;
    }
    let prefix = text[i..j].to_ascii_lowercase();
    if !matches!(
        prefix.as_str(),
        "" | "b" | "r" | "u" | "f" | "br" | "rb" | "fr" | "rf"
    ) {
        return None;
    }
    let quote = *s.get(j).filter(|&&q| q == b'\'' || q == b'"')?;
    let triple = s.get(j..j + 3) == Some(&[quote; 3][..]);
    let open = if triple { 3 } else { 1 };
    let raw = prefix.contains('r');
    let mut k = j + open;
    let end = loop {
        match s.get(k) {
            None => return Some((None, s.len())),
            Some(b'\\') => k += 2,
            Some(b'\n') if !triple => return Some((None, k)),
            Some(&q) if q == quote && (!triple || s.get(k..k + 3) == Some(&[quote; 3][..])) => {
                break k;
            }
            Some(_) => k += 1,
        }
    };
    let token = Token {
        bytes: prefix.contains('b'),
        raw,
        formatted: prefix.contains('f'),
        body: &text[j + open..end],
    };
    Some((Some(token), end + open))
}

/// A literal's value as bytes, or `None` when it can't stand for bytes.
fn value(t: &Token<'_>) -> Option<Vec<u8>> {
    if t.formatted {
        return None;
    }
    if t.raw {
        return latin1(t.body.chars());
    }
    let mut out = Vec::new();
    let mut chars = t.body.chars().peekable();
    let push = |out: &mut Vec<u8>, c: char| -> Option<()> {
        out.push(u8::try_from(u32::from(c)).ok()?);
        Some(())
    };
    while let Some(c) = chars.next() {
        if c != '\\' {
            push(&mut out, c)?;
            continue;
        }
        let Some(e) = chars.next() else {
            push(&mut out, '\\')?;
            break;
        };
        match e {
            '\n' => {}
            '\\' | '\'' | '"' => push(&mut out, e)?,
            'a' => out.push(0x07),
            'b' => out.push(0x08),
            'f' => out.push(0x0c),
            'n' => out.push(b'\n'),
            'r' => out.push(b'\r'),
            't' => out.push(b'\t'),
            'v' => out.push(0x0b),
            '0'..='7' => {
                let mut n = e.to_digit(8)?;
                for _ in 0..2 {
                    match chars.peek().and_then(|d| d.to_digit(8)) {
                        Some(d) => {
                            n = n * 8 + d;
                            chars.next();
                        }
                        None => break,
                    }
                }
                out.push(u8::try_from(n).ok()?);
            }
            'x' => {
                let h: String = [chars.next()?, chars.next()?].iter().collect();
                out.push(u8::from_str_radix(&h, 16).ok()?);
            }
            // A text literal's own escapes: kept when within Latin-1.
            'u' | 'U' if !t.bytes => {
                let n = if e == 'u' { 4 } else { 8 };
                let h: String = (0..n).map(|_| chars.next()).collect::<Option<_>>()?;
                push(&mut out, char::from_u32(u32::from_str_radix(&h, 16).ok()?)?)?;
            }
            'N' if !t.bytes => return None,
            // An unknown escape keeps its backslash, as Python does.
            other => {
                out.push(b'\\');
                push(&mut out, other)?;
            }
        }
    }
    Some(out)
}

fn latin1(chars: impl Iterator<Item = char>) -> Option<Vec<u8>> {
    chars.map(|c| u8::try_from(u32::from(c)).ok()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn values(src: &str) -> Vec<Vec<u8>> {
        match read(src.as_bytes()) {
            Read::Module(v) => v,
            Read::NotPython => panic!("not read: {src}"),
        }
    }

    #[test]
    fn both_protoc_forms() {
        let new = "_globals = globals()\nDESCRIPTOR = _descriptor_pool.Default().AddSerializedFile(b'\\n\\x0c\\x61.proto\\x12\\x01p')\n";
        assert_eq!(values(new), [b"\n\x0ca.proto\x12\x01p".to_vec()]);
        let old = "_b=sys.version_info[0]<3 and (lambda x:x) or (lambda x:x.encode('latin1'))\n\
                   DESCRIPTOR = _descriptor.FileDescriptor(\n  name='a.proto',\n  \
                   serialized_pb=_b('\\n\\x07\\x61.proto\\xff')\n)\n";
        assert_eq!(
            values(old),
            [
                b"latin1".to_vec(),
                b"a.proto".to_vec(),
                b"\n\x07a.proto\xff".to_vec()
            ]
        );
    }

    #[test]
    fn escapes_and_joins() {
        // Adjacent literals join across lines and comments; octal, raw,
        // unknown escapes, and a text literal's \u within Latin-1.
        let src = "x = (b'\\101\\0' # c\n  b\"\\q\" rb'\\n'\n)\ny = '\\u00e9'\nw = f'{x}' 'a'\nz = '\\u20ac'\n";
        assert_eq!(values(src), [b"A\0\\q\\n".to_vec(), vec![0xe9]]);
    }

    #[test]
    fn names_are_not_prefixes() {
        // `sub'...'` is no literal prefix; nor is the end of `rb` in `herb`.
        assert_eq!(values("herb'x'\nfb'y'\n"), [b"x".to_vec(), b"y".to_vec()]);
    }

    #[test]
    fn triple_quotes_and_what_is_not_python() {
        assert_eq!(values("'''a\n'b'''"), [b"a\n'b".to_vec()]);
        assert_eq!(read(b"x = 'open\n"), Read::NotPython);
        assert_eq!(read(b"\xff\xfe"), Read::NotPython);
    }
}
