// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! `hints`: what an executable tells about where its descriptors come from,
//! beyond the descriptors (spec 0492; experimental, S4), read cheaply: strings
//! found by offset or by a byte search, nothing decoded.
//!
//! Go, from the runtime's function table (`pclntab`), which survives
//! stripping:
//! - the generated `.pb.go` source paths, which name the module and its
//!   version from the module cache (`…/pubsub@v1.33.0/apiv1/pubsubpb/x.pb.go`);
//! - the current generator's `file_<path>_proto_init` functions, with the Go
//!   package that registers each `.proto`;
//! - the generated messages' `ProtoReflect` and `Descriptor` methods, with
//!   their Go package: what binds a descriptor to its package by its
//!   message names when two `.proto` share a name.
//!
//! And, from the whole file's strings, where a build keeps its symbol table:
//! the old generators' (golang/protobuf v1, gogo) descriptor variables, each
//! with its package (spec 0508).

use serde_json::{json, Value};

/// `pclntab`'s magic, little-endian, by format (Go's runtime/symtab.go).
const MAGICS: [(u32, &str); 4] = [
    (0xffff_fffb, "1.2"),
    (0xffff_fffa, "1.16"),
    (0xffff_fff0, "1.18"),
    (0xffff_fff1, "1.20"),
];

/// Where a `pclntab` is, and its string tables when its format has them.
#[derive(Debug, PartialEq, Eq)]
pub struct Pclntab<'a> {
    pub format: &'static str,
    /// Function names, then file names (1.16 on); empty for 1.2, whose
    /// names are read from the whole file instead.
    pub tables: Vec<&'a [u8]>,
}

fn word(bytes: &[u8], at: usize, size: usize) -> Option<u64> {
    let b = bytes.get(at..at.checked_add(size)?)?;
    Some(match size {
        4 => u64::from(u32::from_le_bytes(b.try_into().ok()?)),
        _ => u64::from_le_bytes(b.try_into().ok()?),
    })
}

/// The first valid `pclntab` in `bytes`: its magic, then a header whose
/// fields are plausible and whose table offsets grow within the file.
///
/// The magic's fixed bytes are searched at memory speed, each match then
/// checked by the byte before it (spec 0509 S10). They can't overlap
/// themselves, so no match is skipped.
pub fn find_pclntab(bytes: &[u8]) -> Option<Pclntab<'_>> {
    const FIXED: &[u8] = &[0xff, 0xff, 0xff, 0, 0];
    for at in memchr::memmem::find_iter(bytes, FIXED) {
        let Some(start) = at.checked_sub(1) else {
            continue;
        };
        if !matches!(bytes[start], 0xfb | 0xfa | 0xf0 | 0xf1) {
            continue;
        }
        let magic = u32::from_le_bytes(bytes[start..start + 4].try_into().ok()?);
        let format = MAGICS.iter().find(|(m, _)| *m == magic)?.1;
        let (Some(&quantum), Some(&ptr)) = (bytes.get(start + 6), bytes.get(start + 7)) else {
            continue;
        };
        if !matches!(quantum, 1 | 2 | 4) || !matches!(ptr, 4 | 8) {
            continue;
        }
        let ptr = usize::from(ptr);
        if format == "1.2" {
            return Some(Pclntab {
                format,
                tables: Vec::new(),
            });
        }
        // nfunc, nfiles, [textStart], funcnameOffset, cuOffset,
        // filetabOffset, pctabOffset, pclnOffset.
        let skip = if format == "1.16" { 2 } else { 3 };
        let field = |k: usize| word(bytes, start + 8 + k * ptr, ptr);
        let (Some(nfunc), Some(names), Some(cu), Some(files), Some(pctab)) = (
            field(0),
            field(skip),
            field(skip + 1),
            field(skip + 2),
            field(skip + 3),
        ) else {
            continue;
        };
        let rest = (bytes.len() - start) as u64;
        if nfunc == 0 || !(names < cu && cu <= files && files < pctab && pctab <= rest) {
            continue;
        }
        let table = |a: u64, b: u64| &bytes[start + a as usize..start + b as usize];
        return Some(Pclntab {
            format,
            tables: vec![table(names, cu), table(files, pctab)],
        });
    }
    None
}

/// A Go symbol's package and the rest: the package ends at the first `.`
/// after its last `/`. `%2e` in a package's last element is a `.`.
fn split_symbol(s: &str) -> Option<(String, &str)> {
    let slash = s.rfind('/').map_or(0, |i| i + 1);
    let dot = slash + s[slash..].find('.')?;
    Some((s[..dot].replace("%2e", "."), &s[dot + 1..]))
}

/// Whether `suffix`, after `fileDescriptor`, is one of the three shapes the
/// old generators give a descriptor variable (spec 0508 S2): `_` and 16
/// lowercase hex digits (the hash of the file's name); `_<name>_` and 16;
/// or digits alone.
fn descriptor_var_shape(suffix: &str) -> bool {
    let hex16 =
        |h: &str| h.len() == 16 && h.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'));
    if !suffix.is_empty() && suffix.bytes().all(|b| b.is_ascii_digit()) {
        return true;
    }
    let Some(rest) = suffix.strip_prefix('_') else {
        return false;
    };
    if hex16(rest) {
        return true;
    }
    let Some((name, hash)) = rest.len().checked_sub(17).map(|at| rest.split_at(at)) else {
        return false;
    };
    !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
        && hash.strip_prefix('_').is_some_and(hex16)
}

/// The old generators' descriptor variables (spec 0508): every string of
/// the whole file, NUL-terminated, that reads `<package>.fileDescriptor<suffix>`
/// with a suffix of one of [`descriptor_var_shape`]'s shapes, as `[package,
/// suffix]`, sorted. They are in the symbol table's strings, not in
/// `pclntab`, and gone from a stripped build. Not paired with any copy:
/// the hashed form names the copy whose file name's SHA-256 begins with
/// its 8 bytes, for a reader holding the copies.
fn descriptor_vars(bytes: &[u8]) -> Vec<Value> {
    // One pass at memory speed for the needle, then only the bytes around
    // each match (spec 0509 S9): splitting a large file at every NUL, and
    // checking each piece, cost most of the Go reading.
    const NEEDLE: &[u8] = b".fileDescriptor";
    let mut vars = std::collections::BTreeSet::new();
    for at in memchr::memmem::find_iter(bytes, NEEDLE) {
        let Some(piece) = nul_terminated_around(bytes, at) else {
            continue;
        };
        let Ok(s) = std::str::from_utf8(piece) else {
            continue;
        };
        let Some((package, rest)) = split_symbol(s) else {
            continue;
        };
        if let Some(suffix) = rest.strip_prefix("fileDescriptor") {
            if !package.is_empty() && descriptor_var_shape(suffix) {
                vars.insert((package, suffix.to_string()));
            }
        }
    }
    vars.into_iter().map(|(p, s)| json!([p, s])).collect()
}

/// The longest a symbol string is read: a piece holding a match but no NUL
/// within this many bytes on either side is not a symbol name.
const MAX_SYMBOL: usize = 64 * 1024;

/// The NUL-separated piece of `bytes` holding offset `at`, as the whole
/// file split at NUL bytes gives it: from after the NUL before it (or the
/// file's start) to the NUL after it. `None` when no NUL ends it, or when
/// it is longer than [`MAX_SYMBOL`] either way.
fn nul_terminated_around(bytes: &[u8], at: usize) -> Option<&[u8]> {
    let lo = at.saturating_sub(MAX_SYMBOL);
    let start = match memchr::memrchr(0, &bytes[lo..at]) {
        Some(i) => lo + i + 1,
        None if lo == 0 => 0,
        None => return None,
    };
    let hi = bytes.len().min(at + MAX_SYMBOL);
    let end = at + memchr::memchr(0, &bytes[at..hi])?;
    Some(&bytes[start..end])
}

/// The Go hints of one executable, or `None` if it has no `pclntab`.
pub fn go_hints(bytes: &[u8]) -> Option<Value> {
    let tab = find_pclntab(bytes)?;
    let regions: Vec<&[u8]> = if tab.tables.is_empty() {
        vec![bytes]
    } else {
        tab.tables.clone()
    };
    let mut pb_go = Vec::new();
    let mut inits = Vec::new();
    let mut types = std::collections::BTreeMap::<(String, String), Vec<&str>>::new();
    for region in regions {
        for s in region.split(|&b| b == 0) {
            let Ok(s) = std::str::from_utf8(s) else {
                continue;
            };
            if s.ends_with(".pb.go") {
                pb_go.push(s.to_string());
            } else if let Some(stem) = s.strip_suffix("_proto_init") {
                if let Some((package, f)) = split_symbol(stem) {
                    if let Some(name) = f.strip_prefix("file_") {
                        inits.push(json!([package, name]));
                    }
                }
            } else {
                for method in ["ProtoReflect", "Descriptor"] {
                    let Some(stem) = s.strip_suffix(method).and_then(|s| s.strip_suffix(")."))
                    else {
                        continue;
                    };
                    if let Some((package, t)) = split_symbol(stem) {
                        if let Some(t) = t.strip_prefix("(*") {
                            types
                                .entry((package, t.to_string()))
                                .or_default()
                                .push(method);
                        }
                    }
                }
            }
        }
    }
    pb_go.sort();
    pb_go.dedup();
    inits.sort_by_key(|v| v.to_string());
    inits.dedup();
    let types: Vec<Value> = types
        .into_iter()
        .map(|((p, t), m)| json!([p, t, m]))
        .collect();
    Some(json!({
        "pclntab": tab.format,
        "region": if tab.tables.is_empty() { "whole file" } else { "tables" },
        "pb_go": pb_go,
        "proto_init": inits,
        "types": types,
        "descriptor_vars": descriptor_vars(bytes),
    }))
}

/// A `.proto` path from the name protobuf's C++ generator gives its
/// descriptor table, `descriptor_table_<escaped path without .proto>_2eproto`:
/// every character but a letter or a digit escaped `_XX`, its hex code
/// (`google_2fapi_2fhttp` is `google/api/http`).
fn unescape_cpp(escaped: &str) -> Option<String> {
    let mut out = String::new();
    let mut chars = escaped.chars();
    while let Some(c) = chars.next() {
        if c == '_' {
            // Exactly two hex digits, for a character a path can hold.
            let hex: String = chars.by_ref().take(2).collect();
            if hex.len() != 2 {
                return None;
            }
            let byte = u8::from_str_radix(&hex, 16).ok()?;
            if !(0x20..0x7f).contains(&byte) {
                return None;
            }
            out.push(char::from(byte));
        } else if c.is_ascii_alphanumeric() {
            out.push(c);
        } else {
            return None;
        }
    }
    Some(out)
}

/// The Bazel repository a generated file's path names:
/// `…/external/<repo>/…`, the main repository's own files having none.
fn bazel_repository(path: &str) -> Option<&str> {
    let rest = &path[path.find("external/")? + "external/".len()..];
    rest.split('/').next().filter(|r| !r.is_empty())
}

/// The C++ hints of one executable or library: what protobuf's C++
/// generator leaves in its symbols (kept by most release builds we have
/// seen) and strings, or `None` if it has none of them.
/// - the `.proto` files whose descriptor tables it holds, the registrant
///   being this binary;
/// - the generated `.pb.cc` files, from their static initializers' names
///   (`_GLOBAL__sub_I_any.pb.cc`) and paths in strings, with the Bazel
///   repository a path names.
pub fn cpp_hints(bytes: &[u8]) -> Option<Value> {
    let mut tables = std::collections::BTreeSet::new();
    let mut pb_cc = std::collections::BTreeMap::new();
    for s in bytes.split(|&b| b == 0) {
        let Ok(s) = std::str::from_utf8(s) else {
            continue;
        };
        if let Some(rest) = s.strip_prefix("descriptor_table_") {
            if let Some(stem) = rest.find("_2eproto").map(|i| &rest[..i]) {
                if let Some(path) = unescape_cpp(stem) {
                    tables.insert(format!("{path}.proto"));
                }
            }
        } else if s.ends_with(".pb.cc") {
            let name = s
                .strip_prefix("_GLOBAL__sub_I.00101_")
                .or_else(|| s.strip_prefix("_GLOBAL__sub_I_"))
                .unwrap_or(s);
            pb_cc.insert(name.to_string(), bazel_repository(name).map(str::to_string));
        }
    }
    if tables.is_empty() && pb_cc.is_empty() {
        return None;
    }
    let pb_cc: Vec<Value> = pb_cc.into_iter().map(|(p, r)| json!([p, r])).collect();
    Some(json!({ "descriptor_tables": tables, "pb_cc": pb_cc }))
}

/// All the hints of one executable's bytes.
pub fn hints(bytes: &[u8]) -> Value {
    json!({ "go": go_hints(bytes), "cpp": cpp_hints(bytes) })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1.20 `pclntab` at offset 3, 64-bit, its two tables after the header.
    fn go120(names: &[u8], files: &[u8]) -> Vec<u8> {
        let header = 8 + 8 * 8;
        let mut v = vec![0xaa; 3];
        v.extend_from_slice(&[0xf1, 0xff, 0xff, 0xff, 0, 0, 1, 8]);
        let n = names.len() as u64;
        let f = files.len() as u64;
        let h = header as u64;
        for w in [1, 1, 0, h, h + n, h + n, h + n + f, h + n + f] {
            v.extend_from_slice(&u64::to_le_bytes(w));
        }
        v.extend_from_slice(names);
        v.extend_from_slice(files);
        v
    }

    #[test]
    fn a_go120_pclntab_gives_its_two_tables() {
        let bytes = go120(b"main.main\0", b"main.go\0");
        let tab = find_pclntab(&bytes).unwrap();
        assert_eq!(tab.format, "1.20");
        assert_eq!(tab.tables, vec![&b"main.main\0"[..], &b"main.go\0"[..]]);
    }

    #[test]
    fn a_magic_with_an_implausible_header_is_not_a_pclntab() {
        let mut bytes = go120(b"main.main\0", b"main.go\0");
        bytes[3 + 7] = 5; // pointer size
        assert_eq!(find_pclntab(&bytes), None);
    }

    /// Spec 0509 S10: the magic's fixed bytes searched, the byte before
    /// them and the header checked, as the byte-by-byte search did.
    #[test]
    fn the_pclntab_is_found_by_its_fixed_bytes() {
        let valid = go120(b"main.main\0", b"main.go\0");
        let want = find_pclntab(&valid).unwrap();
        // At the file's first byte.
        let first = &valid[3..];
        assert_eq!(find_pclntab(first), Some(want));
        // The fixed bytes at the first byte, with no byte before them.
        assert_eq!(find_pclntab(&[0xff, 0xff, 0xff, 0, 0, 1, 8]), None);
        // Near-misses before a valid one: the fixed bytes after another
        // byte, and a magic whose header is implausible.
        let mut bytes = vec![0x00, 0xff, 0xff, 0xff, 0, 0, 1, 8];
        bytes.extend_from_slice(&[0xff, 0xff, 0xff, 0xff, 0, 0, 1, 8]);
        bytes.extend_from_slice(&[0xf1, 0xff, 0xff, 0xff, 0, 0, 3, 8]);
        let at = bytes.len();
        bytes.extend_from_slice(first);
        let tab = find_pclntab(&bytes).unwrap();
        assert_eq!(tab.format, "1.20");
        assert_eq!(tab.tables, vec![&b"main.main\0"[..], &b"main.go\0"[..]]);
        assert_eq!(
            tab.tables[0].as_ptr(),
            bytes[at + 8 + 8 * 8..].as_ptr(),
            "the tables are the valid one's"
        );
        // A 1.2 magic ending the file with its two header bytes, then
        // without them.
        let mut end = vec![0xaa; 4];
        end.extend_from_slice(&[0xfb, 0xff, 0xff, 0xff, 0, 0, 1, 8]);
        assert_eq!(find_pclntab(&end).map(|t| t.format), Some("1.2"));
        assert_eq!(find_pclntab(&end[..end.len() - 2]), None);
        // None at all.
        assert_eq!(find_pclntab(&[0xaa; 64]), None);
        assert_eq!(find_pclntab(&[]), None);
    }

    #[test]
    fn the_go_hints_are_read_from_the_tables() {
        let names =
            b"cloud.google.com/go/pubsub/apiv1/pubsubpb.file_google_pubsub_v1_pubsub_proto_init\0\
            cloud.google.com/go/pubsub/apiv1/pubsubpb.(*Topic).ProtoReflect\0\
            cloud.google.com/go/pubsub/apiv1/pubsubpb.(*Topic).Descriptor\0\
            gopkg.in/yaml%2ev3.(*Node).Descriptor\0main.main\0";
        let files = b"/root/go/pkg/mod/cloud.google.com/go/pubsub@v1.33.0/apiv1/pubsubpb/pubsub.pb.go\0main.go\0";
        let hints = go_hints(&go120(names, files)).unwrap();
        assert_eq!(hints["pclntab"], "1.20");
        assert_eq!(
            hints["pb_go"],
            json!([
                "/root/go/pkg/mod/cloud.google.com/go/pubsub@v1.33.0/apiv1/pubsubpb/pubsub.pb.go"
            ])
        );
        assert_eq!(
            hints["proto_init"],
            json!([[
                "cloud.google.com/go/pubsub/apiv1/pubsubpb",
                "google_pubsub_v1_pubsub"
            ]])
        );
        assert_eq!(
            hints["types"],
            json!([
                [
                    "cloud.google.com/go/pubsub/apiv1/pubsubpb",
                    "Topic",
                    ["ProtoReflect", "Descriptor"]
                ],
                ["gopkg.in/yaml.v3", "Node", ["Descriptor"]],
            ])
        );
    }

    #[test]
    fn the_cpp_hints_are_read_from_symbols_and_strings() {
        let bytes = b"\0descriptor_table_google_2fapi_2fhttp_2eproto\0\
            descriptor_table_google_2fapi_2fhttp_2eproto_once\0\
            descriptor_table_my_5fpkg_2fa_2db_2eproto_getterv\0\
            _GLOBAL__sub_I.00101_any.pb.cc\0\
            bazel-out/k8-opt/bin/external/com_google_protobuf/src/google/protobuf/any.pb.cc\0";
        let hints = cpp_hints(bytes).unwrap();
        assert_eq!(
            hints["descriptor_tables"],
            json!(["google/api/http.proto", "my_pkg/a-b.proto"])
        );
        assert_eq!(
            hints["pb_cc"],
            json!([
                ["any.pb.cc", null],
                ["bazel-out/k8-opt/bin/external/com_google_protobuf/src/google/protobuf/any.pb.cc", "com_google_protobuf"],
            ])
        );
    }

    #[test]
    fn a_malformed_escape_is_no_table() {
        assert_eq!(unescape_cpp("google_2"), None);
        assert_eq!(unescape_cpp("a.b"), None);
        assert_eq!(cpp_hints(b"\0descriptor_table_x_zz_2eproto\0"), None);
    }

    #[test]
    fn no_pclntab_no_go_hints() {
        assert_eq!(go_hints(b"\x7fELF not go at all"), None);
    }

    /// A 1.20 executable whose symbol strings, `strings`, follow its
    /// `pclntab`, outside its tables (spec 0508 S2).
    fn with_symbols(strings: &[u8]) -> Value {
        let mut bytes = go120(b"main.main\0", b"main.go\0");
        bytes.extend_from_slice(b"\0");
        bytes.extend_from_slice(strings);
        go_hints(&bytes).unwrap()["descriptor_vars"].clone()
    }

    /// Spec 0508 tests 1 and 3: the three forms, read outside `pclntab`'s
    /// tables, sorted.
    #[test]
    fn descriptor_vars_reads_the_three_forms() {
        let vars = with_symbols(
            b"a/b.fileDescriptor_grpc_broker_0123456789abcdef\0\
              a/b.fileDescriptor_0123456789abcdef\0c.fileDescriptor0\0",
        );
        assert_eq!(
            vars,
            json!([
                ["a/b", "_0123456789abcdef"],
                ["a/b", "_grpc_broker_0123456789abcdef"],
                ["c", "0"],
            ])
        );
    }

    /// Spec 0508 test 2: name-shaped suffixes, a short hash, an uppercase
    /// one, and other names are not kept.
    #[test]
    fn descriptor_vars_skips_other_names() {
        let vars = with_symbols(
            b"p.fileDescriptors\0p.fileDescriptorPlugin\0p.fileDescriptor_0123\0\
              p.fileDescriptor_0123456789ABCDEF\0p.fileDescriptor\0p.fileDescriptor__0123456789abcdef\0\
              .fileDescriptor_0123456789abcdef\0",
        );
        assert_eq!(vars, json!([]));
    }

    /// Spec 0508 test 4: a package as 0492 reads `proto_init`'s, `/vendor/`
    /// kept, `%2e` read as `.`.
    #[test]
    fn descriptor_vars_reads_packages_as_proto_init_does() {
        let vars = with_symbols(
            b"x/vendor/github.com/golang/protobuf/ptypes/any.fileDescriptor_b53526c13ae22eb4\0\
              gopkg.in/yaml%2ev3.fileDescriptor1\0",
        );
        assert_eq!(
            vars,
            json!([
                ["gopkg.in/yaml.v3", "1"],
                [
                    "x/vendor/github.com/golang/protobuf/ptypes/any",
                    "_b53526c13ae22eb4"
                ],
            ])
        );
    }

    /// Spec 0508 test 5: a Go executable with none gives `[]`.
    #[test]
    fn descriptor_vars_is_empty_not_absent() {
        let hints = go_hints(&go120(b"main.main\0", b"main.go\0")).unwrap();
        assert_eq!(hints["descriptor_vars"], json!([]));
    }

    /// Spec 0508 test 6: methods, whose package would hold a type.
    #[test]
    fn descriptor_vars_skips_methods() {
        let vars = with_symbols(b"p/q.Proc.fileDescriptors\0p/q.(*Proc).fileDescriptors\0");
        assert_eq!(vars, json!([]));
    }

    /// Spec 0508 test 7: a longer symbol, after `.` or 0xc2 (Go's `\u{b7}`,
    /// or a lone byte), is not kept.
    #[test]
    fn descriptor_vars_skips_longer_symbols() {
        let vars = with_symbols(
            b"p.fileDescriptor_0123456789abcdef.func1\0\
              p.fileDescriptor_0123456789abcdef\xc2\xb7f\0\
              p.fileDescriptor_0123456789abcdef\xc2\0",
        );
        assert_eq!(vars, json!([]));
    }

    /// Spec 0509 S9: the search around each match finds what splitting the
    /// whole file at NUL would: a match at the file's start, two in one
    /// piece, and a piece with no NUL before it within reach.
    #[test]
    fn descriptor_vars_reads_around_each_match() {
        let mut bytes = b"a.fileDescriptor0\0x".to_vec();
        bytes.extend_from_slice(b"\0p.fileDescriptor_0123456789abcdef.fileDescriptor1\0");
        bytes.extend_from_slice(b"\0q.fileDescriptor1\0");
        assert_eq!(
            json!(descriptor_vars(&bytes)),
            json!([["a", "0"], ["q", "1"]])
        );
        let mut far = vec![b'z'; MAX_SYMBOL + 10];
        far.extend_from_slice(b"r.fileDescriptor2\0");
        assert_eq!(json!(descriptor_vars(&far)), json!([]));
    }

    /// Spec 0508 test 8: a match at the very end, with no NUL after it, is
    /// not kept.
    #[test]
    fn descriptor_vars_needs_a_nul() {
        let vars = with_symbols(b"p.fileDescriptor_0123456789abcdef");
        assert_eq!(vars, json!([]));
        let vars = with_symbols(b"p.fileDescriptor_0123456789abcdef\0");
        assert_eq!(vars, json!([["p", "_0123456789abcdef"]]));
    }
}
