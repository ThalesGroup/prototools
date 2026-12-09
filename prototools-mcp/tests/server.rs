// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! prototools-mcp over a pipe (spec 0543 test plan 1-8, 11, 15): the
//! server as an MCP client starts it, on descriptor.proto's own types.

use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

use serde_json::{json, Value};

// ── Fixtures ────────────────────────────────────────────────────────────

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

/// A `FieldDescriptorProto`: name `f`, number 7, optional, string.
fn field_proto() -> Vec<u8> {
    let mut field = Vec::new();
    len_field(1, b"f", &mut field);
    varint_field(3, 7, &mut field);
    varint_field(4, 1, &mut field);
    varint_field(5, 9, &mut field);
    len_field(10, b"f", &mut field);
    field
}

/// A `DescriptorProto` holding only a name, which every type with a
/// string field 1 fits as well.
fn name_only(name: &[u8]) -> Vec<u8> {
    let mut m = Vec::new();
    len_field(1, name, &mut m);
    m
}

/// A `FileDescriptorProto`: `name` (unless `without_name`), three
/// `message_type`s named A, B and C, and field 99, which it doesn't
/// declare, holding a `FieldDescriptorProto`.
fn file_proto(without_name: bool) -> Vec<u8> {
    let mut file = Vec::new();
    if !without_name {
        len_field(1, b"a.proto", &mut file);
    }
    for name in [b"A", b"B", b"C"] {
        len_field(4, &name_only(name), &mut file);
    }
    len_field(99, &field_proto(), &mut file);
    file
}

/// A file declaring an extension of `FieldOptions`, for `show_type`.
fn extension_file() -> Vec<u8> {
    let mut ext = Vec::new();
    len_field(1, b"mark", &mut ext);
    varint_field(3, 50000, &mut ext);
    varint_field(4, 1, &mut ext);
    varint_field(5, 8, &mut ext);
    len_field(2, b".google.protobuf.FieldOptions", &mut ext);
    let mut file = Vec::new();
    len_field(1, b"t/ext.proto", &mut file);
    len_field(2, b"t", &mut file);
    len_field(3, b"google/protobuf/descriptor.proto", &mut file);
    len_field(7, &ext, &mut file);
    file
}

/// A 64-bit little-endian ELF: one `PT_LOAD` segment, file 0x100..0x200
/// at 0x400100, holding `data` at its start.
fn elf_with(data: &[u8]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(b"\x7fELF\x02\x01\x01");
    b.resize(16, 0);
    let h = |b: &mut Vec<u8>, v: u16| b.extend_from_slice(&v.to_le_bytes());
    let w = |b: &mut Vec<u8>, v: u32| b.extend_from_slice(&v.to_le_bytes());
    let q = |b: &mut Vec<u8>, v: u64| b.extend_from_slice(&v.to_le_bytes());
    h(&mut b, 2);
    h(&mut b, 62);
    w(&mut b, 1);
    q(&mut b, 0x400100);
    q(&mut b, 64); // phoff
    q(&mut b, 0); // shoff
    w(&mut b, 0);
    h(&mut b, 64);
    h(&mut b, 56);
    h(&mut b, 1);
    h(&mut b, 64);
    h(&mut b, 0);
    h(&mut b, 0);
    w(&mut b, 1); // PT_LOAD
    w(&mut b, 5);
    q(&mut b, 0x100);
    q(&mut b, 0x400100);
    q(&mut b, 0x400100);
    q(&mut b, 0x100);
    q(&mut b, 0x100);
    q(&mut b, 0x1000);
    b.resize(0x100, 0);
    b.extend_from_slice(data);
    b.resize(0x200, 0);
    b
}

/// A directory with the fixtures, removed on drop.
struct Dir(PathBuf);

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

impl Dir {
    fn new(name: &str) -> Dir {
        let dir =
            std::env::temp_dir().join(format!("prototools-mcp-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("db")).expect("mkdir");
        // descriptor.proto's types with their scoring graph, as reproto
        // lays a database out: db.desc and db/hopcroft.rkyv.
        std::fs::write(dir.join("db.desc"), prototext::EMBEDDED_DESCRIPTOR).expect("write");
        std::fs::write(dir.join("db/hopcroft.rkyv"), prototext::WKT_GRAPH).expect("write");
        // The same, plus a file with an extension, without a graph.
        let mut ext = prototext::EMBEDDED_DESCRIPTOR.to_vec();
        len_field(1, &extension_file(), &mut ext);
        std::fs::write(dir.join("ext.desc"), ext).expect("write");
        let mut blob = b"NOISE".to_vec();
        blob.extend_from_slice(&file_proto(false));
        std::fs::write(dir.join("blob.pb"), &blob).expect("write");
        std::fs::write(dir.join("elf"), elf_with(&field_proto())).expect("write");
        Dir(dir)
    }

    fn path(&self, name: &str) -> String {
        self.0.join(name).to_str().expect("UTF-8").to_string()
    }

    /// `blob.pb@5..END`: the file proto past its noise.
    fn file_range(&self) -> String {
        format!(
            "{}@5..{}",
            self.path("blob.pb"),
            5 + file_proto(false).len()
        )
    }
}

// ── A client ────────────────────────────────────────────────────────────

struct Client {
    child: Child,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    id: u64,
}

impl Client {
    fn start(dir: &Dir, extra: &[&str]) -> Client {
        Client::start_in(dir, extra, &std::env::temp_dir())
    }

    /// The server started with `cwd` as its working directory.
    fn start_in(dir: &Dir, extra: &[&str], cwd: &Path) -> Client {
        let mut child = Command::new(env!("CARGO_BIN_EXE_prototools-mcp"))
            .current_dir(cwd)
            .arg("--db")
            .arg(dir.0.join("db.desc"))
            .arg("--root")
            .arg(&dir.0)
            .args(extra)
            .env_remove("PROTOTOOLS_DB")
            .env_remove("PROTOTEXT_DESCRIPTOR_SET")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start the server");
        let stdin = child.stdin.take().expect("stdin");
        let stdout = BufReader::new(child.stdout.take().expect("stdout"));
        let mut c = Client {
            child,
            stdin,
            stdout,
            id: 0,
        };
        let init = c.request(
            "initialize",
            json!({"protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": {"name": "test", "version": "0"}}),
        );
        assert_eq!(
            init["result"]["serverInfo"]["name"], "prototools-mcp",
            "{init}"
        );
        c.send(json!({"jsonrpc": "2.0", "method": "notifications/initialized"}));
        c
    }

    fn send(&mut self, message: Value) {
        writeln!(self.stdin, "{message}").expect("write");
        self.stdin.flush().expect("flush");
    }

    fn request(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        let id = self.id;
        self.send(json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}));
        loop {
            let mut line = String::new();
            self.stdout.read_line(&mut line).expect("read");
            assert!(!line.is_empty(), "the server closed stdout");
            let v: Value = serde_json::from_str(&line).expect("a JSON-RPC message");
            if v["id"] == id {
                return v;
            }
        }
    }

    /// A tool's result: `Ok` its JSON, `Err` its error message.
    fn call(&mut self, tool: &str, arguments: Value) -> Result<Value, String> {
        let r = self.request("tools/call", json!({"name": tool, "arguments": arguments}));
        let result = &r["result"];
        let text = result["content"][0]["text"]
            .as_str()
            .unwrap_or_else(|| panic!("{r}"))
            .to_string();
        if result["isError"] == true {
            Err(text)
        } else {
            Ok(serde_json::from_str(&text).expect("JSON"))
        }
    }

    fn ok(&mut self, tool: &str, arguments: Value) -> Value {
        self.call(tool, arguments)
            .unwrap_or_else(|e| panic!("{tool}: {e}"))
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

// ── Tests ───────────────────────────────────────────────────────────────

#[test]
fn handshake() {
    let dir = Dir::new("handshake");
    let mut c = Client::start(&dir, &[]);
    let list = c.request("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().expect("tools");
    let mut names: Vec<&str> = tools.iter().map(|t| t["name"].as_str().unwrap()).collect();
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "address_range",
            "decode",
            "findings",
            "guess_type",
            "show_type"
        ]
    );
    for t in tools {
        assert_eq!(t["inputSchema"]["type"], "object", "{t}");
        // S11: at most three sentences.
        let d = t["description"].as_str().unwrap();
        let sentences = d.matches(". ").count() + 1;
        assert!(sentences <= 3, "{sentences} sentences: {d}");
    }
    let unknown = c.request("no/such/method", json!({}));
    assert_eq!(unknown["error"]["code"], -32601, "{unknown}");
}

#[test]
fn guess_type_verdicts() {
    let dir = Dir::new("guess");
    let mut c = Client::start(&dir, &[]);
    let clear = c.ok("guess_type", json!({"blob": {"hex": hex(&field_proto())}}));
    assert_eq!(clear["verdict"], "clear", "{clear}");
    assert_eq!(
        clear["candidates"][0]["type"],
        "google.protobuf.FieldDescriptorProto"
    );
    assert!(clear["margin"].as_i64().unwrap() > 0);

    let tie = c.ok(
        "guess_type",
        json!({"blob": {"hex": hex(&name_only(b"M"))}, "top": 2}),
    );
    assert_eq!(tie["verdict"], "ambiguous", "{tie}");
    assert!(
        tie["tied"].as_u64().unwrap() > 2,
        "every tied type counted past top"
    );
    assert_eq!(tie["candidates"].as_array().unwrap().len(), 2);

    // Bytes no type reads: a varint that never ends.
    let none = c.ok(
        "guess_type",
        json!({"blob": {"hex": "08ffffffffffffffffffff"}}),
    );
    assert_eq!(none["verdict"], "none", "{none}");
}

#[test]
fn decode_budgets_and_cursor() {
    let dir = Dir::new("budgets");
    let mut c = Client::start(&dir, &[]);
    let args = |more: Value| {
        let mut a = json!({"blob": {"path": dir.file_range()}, "type": "google.protobuf.FileDescriptorProto"});
        a.as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        a
    };
    let whole = c.ok("decode", args(json!({})));
    assert_eq!(whole["truncated"], false);
    let all: Vec<Value> = whole["fields"].as_array().unwrap().clone();

    let shallow = c.ok("decode", args(json!({"max_depth": 1})));
    let cut = shallow["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == "99")
        .expect("99");
    assert_eq!(cut["cut"], true, "{cut}");
    assert!(!shallow["fields"]
        .as_array()
        .unwrap()
        .iter()
        .any(|f| f["path"] == "99/1"));

    let mut pieces = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut a = args(json!({"max_fields": 2}));
        if let Some(cur) = &cursor {
            a["cursor"] = Value::String(cur.clone());
        }
        let part = c.ok("decode", a);
        pieces.extend(part["fields"].as_array().unwrap().clone());
        match part["cursor"].as_str() {
            Some(cur) => cursor = Some(cur.to_string()),
            None => break,
        }
    }
    assert_eq!(pieces, all, "the cursors give the whole message once");

    let first = c.ok("decode", args(json!({"max_fields": 2})));
    let mut changed = args(json!({"max_fields": 2, "max_depth": 2}));
    changed["cursor"] = first["cursor"].clone();
    let refused = c
        .call("decode", changed)
        .expect_err("a cursor with other arguments");
    assert!(refused.contains("other arguments"), "{refused}");
}

#[test]
fn decode_field_by_number() {
    let dir = Dir::new("field");
    let mut c = Client::start(&dir, &[]);
    for without_name in [false, true] {
        let pick = c.ok(
            "decode",
            json!({"blob": {"hex": hex(&file_proto(without_name))}, "type": "google.protobuf.FileDescriptorProto", "field": "4[2]/1"}),
        );
        let fields = pick["fields"].as_array().unwrap();
        assert_eq!(fields.len(), 1, "{pick}");
        assert_eq!(
            fields[0]["value"], "C",
            "the third message's name, name field present or not"
        );
        assert_eq!(fields[0]["path"], "4[2]/1");
    }
}

#[test]
fn decode_payload_feeds_back() {
    let dir = Dir::new("payload");
    let mut c = Client::start(&dir, &[]);
    let whole = c.ok(
        "decode",
        json!({"blob": {"path": dir.file_range()}, "type": "google.protobuf.FileDescriptorProto"}),
    );
    let unknown = whole["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == "99")
        .expect("99");
    let payload = unknown["payload"].as_str().expect("a payload range");
    let back = c.ok("decode", json!({"blob": {"path": payload}}));
    assert_eq!(
        back["type"], "google.protobuf.FieldDescriptorProto",
        "guessed: {back}"
    );
    assert_eq!(back["verdict"], "clear");
    assert_eq!(back["fields"][0]["name"], "name");
    assert_eq!(back["fields"][0]["value"], "f");
}

#[test]
fn show_type_short_name() {
    let dir = Dir::new("show");
    let mut c = Client::start(&dir, &[]);
    let one = c.ok("show_type", json!({"type": "FieldDescriptorProto"}));
    assert_eq!(one["type"], "google.protobuf.FieldDescriptorProto");
    let referenced: Vec<&str> = one["references"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["type"].as_str().unwrap())
        .collect();
    assert!(
        referenced.contains(&"google.protobuf.FieldOptions"),
        "{referenced:?}"
    );

    let several = c.ok("show_type", json!({"type": "Type"}));
    assert!(several["count"].as_u64().unwrap() >= 2, "{several}");

    let ext = c.ok(
        "show_type",
        json!({"type": "google.protobuf.FieldOptions", "depth": 0, "db": dir.path("ext.desc")}),
    );
    let exts = ext["extensions"].as_array().unwrap();
    assert!(
        exts.iter()
            .any(|e| e["name"] == "t.mark" && e["number"] == 50000),
        "{ext}"
    );
}

/// Spec 0551 test plan 6: beyond the first level, referenced types are
/// summarized: counted, not listed.
#[test]
fn show_type_summarizes_beyond_the_first_level() {
    let dir = Dir::new("show-depth");
    let mut c = Client::start(&dir, &[]);
    let deep = c.ok(
        "show_type",
        json!({"type": "google.protobuf.FileDescriptorProto", "depth": 2}),
    );
    let refs = deep["references"].as_array().unwrap();
    let find = |name: &str| refs.iter().find(|r| r["type"] == name).cloned();
    // DescriptorProto is used by FileDescriptorProto: in full.
    let first = find("google.protobuf.DescriptorProto").expect("first level");
    assert!(first["fields"].is_array(), "{first}");
    // ExtensionRange is used by DescriptorProto only: summarized.
    let second = find("google.protobuf.DescriptorProto.ExtensionRange").expect("second level");
    assert_eq!(second["fields"], 3, "start, end, options: {second}");
    assert_eq!(second["kind"], "message");
    assert!(second.get("nested").is_none(), "{second}");
}

#[test]
fn roots_and_limits() {
    let dir = Dir::new("roots");
    let mut c = Client::start(&dir, &["--max-blob", "64", "--max-result", "700"]);
    let outside = c
        .call(
            "guess_type",
            json!({"blob": {"path": format!("{}/../{}", dir.path("db"), "../../etc/passwd")}}),
        )
        .expect_err("outside");
    assert!(
        outside.contains("outside") || outside.contains("No such file"),
        "{outside}"
    );
    #[cfg(unix)]
    {
        // A file that exists, beside the root and outside it (the Nix
        // sandbox has no /etc to point at).
        let outside = Dir::new("roots-outside");
        std::fs::write(outside.0.join("secret"), b"x").expect("write");
        std::os::unix::fs::symlink(outside.0.join("secret"), dir.0.join("link")).expect("symlink");
        let link = c
            .call("guess_type", json!({"blob": {"path": dir.path("link")}}))
            .expect_err("a symlink out");
        assert!(link.contains("outside"), "{link}");
    }
    let big = c
        .call("guess_type", json!({"blob": {"hex": "00".repeat(65)}}))
        .expect_err("over --max-blob");
    assert!(big.contains("65 bytes") && big.contains("64"), "{big}");

    let cut = c.ok(
        "show_type",
        json!({"type": "FieldDescriptorProto", "depth": 0}),
    );
    assert!(cut["fields_omitted"].as_u64().unwrap() > 0, "{cut}");
    assert!(cut.to_string().len() <= 700);
}

#[test]
fn database_named() {
    let dir = Dir::new("database");
    let mut c = Client::start(&dir, &[]);
    let blob = json!({"hex": hex(&field_proto())});
    let default_db = dir.0.join("db.desc").canonicalize().unwrap();
    for (tool, args) in [
        ("guess_type", json!({"blob": blob})),
        ("decode", json!({"blob": blob})),
        ("findings", json!({"blob": blob})),
        ("show_type", json!({"type": "Label"})),
    ] {
        let r = c.ok(tool, args);
        assert_eq!(
            r["database"]["path"],
            default_db.to_str().unwrap(),
            "{tool}: {r}"
        );
        assert!(r["database"]["types"].as_u64().unwrap() > 0);
    }
    let other = c.ok(
        "show_type",
        json!({"type": "Label", "db": dir.path("ext.desc")}),
    );
    assert_eq!(
        other["database"]["path"],
        Path::new(&dir.path("ext.desc"))
            .canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
    );
}

#[test]
fn address_range_feeds_decode() {
    let dir = Dir::new("elf");
    let mut c = Client::start(&dir, &[]);
    let len = field_proto().len();
    let mapped = c.ok(
        "address_range",
        json!({"path": dir.path("elf"), "vaddr": "0x400100", "len": len}),
    );
    let range = mapped["range"].as_str().unwrap();
    assert!(range.ends_with(&format!("@256..{}", 256 + len)), "{mapped}");
    let decoded = c.ok(
        "decode",
        json!({"blob": {"path": range}, "type": "google.protobuf.FieldDescriptorProto"}),
    );
    assert_eq!(decoded["fields"][0]["value"], "f");

    let unmapped = c
        .call(
            "address_range",
            json!({"path": dir.path("elf"), "vaddr": 0x500000, "len": 4}),
        )
        .expect_err("unmapped");
    assert!(unmapped.contains("no loadable segment"), "{unmapped}");
    let not_elf = c
        .call(
            "address_range",
            json!({"path": dir.path("blob.pb"), "vaddr": 0, "len": 1}),
        )
        .expect_err("not an ELF");
    assert!(not_elf.contains("not an ELF"), "{not_elf}");
}

#[test]
fn findings_budgets() {
    let dir = Dir::new("findings");
    let mut c = Client::start(&dir, &[]);
    let args =
        json!({"blob": {"path": dir.file_range()}, "type": "google.protobuf.FileDescriptorProto"});
    let all = c.ok("findings", args.clone());
    assert!(all.get("cursor").is_none());
    let findings = all["findings"].as_array().unwrap().clone();
    assert!(
        findings
            .iter()
            .any(|f| f["path"] == "99" && f["kind"] == "mismatch"),
        "{all}"
    );
    assert!(
        findings
            .iter()
            .any(|f| f["path"] == "4[0]" && f["kind"] == "tie"),
        "{all}"
    );

    let mut paced = Vec::new();
    let mut cursor: Option<String> = None;
    loop {
        let mut a = args.clone();
        a["max_nodes"] = json!(1);
        if let Some(cur) = &cursor {
            a["cursor"] = Value::String(cur.clone());
        }
        let part = c.ok("findings", a);
        paced.extend(part["findings"].as_array().unwrap().clone());
        match part["cursor"].as_str() {
            Some(cur) => cursor = Some(cur.to_string()),
            None => break,
        }
    }
    assert_eq!(
        paced, findings,
        "one node at a time gives every finding once"
    );

    // No type, and a root no type wins: nothing swept.
    let untyped = c.ok("findings", json!({"blob": {"hex": hex(&name_only(b"M"))}}));
    assert_eq!(untyped["verdict"], "ambiguous", "{untyped}");
    assert_eq!(untyped["swept"], 0);
}

/// Spec 0547 test plan 1 and 2: paths in calls are relative to the
/// first root, wherever the server was started; an error says so.
#[test]
fn relative_paths_are_from_the_root() {
    let dir = Dir::new("relative");
    let elsewhere = Dir::new("relative-cwd");
    let mut c = Client::start_in(&dir, &[], &elsewhere.0);
    let len = file_proto(false).len();
    let guessed = c.ok(
        "guess_type",
        json!({"blob": {"path": format!("blob.pb@5..{}", 5 + len)}, "db": "db.desc"}),
    );
    assert_eq!(guessed["blob"]["len"], len, "{guessed}");
    assert_eq!(
        guessed["database"]["path"],
        dir.0
            .join("db.desc")
            .canonicalize()
            .unwrap()
            .to_str()
            .unwrap()
    );
    let mapped = c.ok(
        "address_range",
        json!({"path": "elf", "vaddr": "0x400100", "len": 4}),
    );
    let root = dir.0.canonicalize().unwrap();
    assert!(
        mapped["range"]
            .as_str()
            .unwrap()
            .starts_with(root.join("elf").to_str().unwrap()),
        "{mapped}"
    );

    let missing = c
        .call("guess_type", json!({"blob": {"path": "data/none.bin"}}))
        .expect_err("missing");
    assert!(
        missing.contains(&format!(
            "data/none.bin (relative to the root {})",
            root.display()
        )),
        "{missing}"
    );
}

/// Spec 0547 test plan 3: `min_len` spends the budget on the large node;
/// `kind` drops ties from the answer, not from the sweep.
#[test]
fn findings_by_size_and_kind() {
    let dir = Dir::new("findings-size");
    let mut c = Client::start(&dir, &[]);
    let args =
        json!({"blob": {"path": dir.file_range()}, "type": "google.protobuf.FileDescriptorProto"});
    let mut large = args.clone();
    large["min_len"] = json!(8);
    large["max_nodes"] = json!(1);
    let r = c.ok("findings", large);
    assert!(r.get("cursor").is_none(), "one node reaches field 99: {r}");
    assert_eq!(r["swept"], 1);
    assert_eq!(r["findings"][0]["path"], "99", "{r}");

    let every = c.ok("findings", args.clone());
    let mut mismatch = args.clone();
    mismatch["kind"] = json!("mismatch");
    let only = c.ok("findings", mismatch);
    assert_eq!(only["swept"], every["swept"], "every node is still scored");
    let kinds: Vec<&Value> = only["findings"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| &f["kind"])
        .collect();
    assert!(
        !kinds.is_empty() && kinds.iter().all(|k| *k == "mismatch"),
        "{only}"
    );
    assert!(
        only["findings"].as_array().unwrap().len() < every["findings"].as_array().unwrap().len()
    );

    let mut bad = args.clone();
    bad["kind"] = json!("settled");
    let e = c.call("findings", bad).expect_err("not a kind");
    assert!(e.contains("mismatch or tie"), "{e}");
}

/// Spec 0551 test plan 2: the nodes under untyped field 99 are collapsed
/// by default, expanded one level by `field`, and all by `expand_unknown`.
#[test]
fn findings_collapse_and_expand() {
    let dir = Dir::new("findings-collapse");
    let mut c = Client::start(&dir, &[]);
    let args =
        json!({"blob": {"path": dir.file_range()}, "type": "google.protobuf.FileDescriptorProto"});
    let collapsed = c.ok("findings", args.clone());
    let at_99: Vec<&Value> = collapsed["findings"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f["path"] == "99")
        .collect();
    assert_eq!(at_99.len(), 1, "{collapsed}");
    assert_eq!(at_99[0]["collapsed"], 2, "its fields 1 and 10: {collapsed}");
    assert_eq!(collapsed["collapsed"], 2, "{collapsed}");

    let mut expand = args.clone();
    expand["expand_unknown"] = json!(true);
    let expanded = c.ok("findings", expand);
    assert_eq!(
        expanded["swept"].as_u64().unwrap(),
        collapsed["swept"].as_u64().unwrap() + 2,
        "{expanded}"
    );
    assert!(expanded.get("collapsed").is_none(), "{expanded}");

    let mut under = args.clone();
    under["field"] = json!("99");
    let one_level = c.ok("findings", under);
    assert_eq!(one_level["swept"], 3, "99 and its two fields: {one_level}");
}

/// Spec 0547 test plan 6: many addresses, the file read once, a failing
/// entry reported in its place.
#[test]
fn address_range_in_batch() {
    let dir = Dir::new("elf-batch");
    let mut c = Client::start(&dir, &[]);
    let r = c.ok(
        "address_range",
        json!({"path": dir.path("elf"), "ranges": [
            {"vaddr": "0x400100", "len": 4},
            {"vaddr": 0x500000, "len": 4},
            {"vaddr": 0x400102, "len": "2"},
        ]}),
    );
    let ranges = r["ranges"].as_array().unwrap();
    assert_eq!(ranges.len(), 3, "{r}");
    assert!(
        ranges[0]["range"].as_str().unwrap().ends_with("@256..260"),
        "{r}"
    );
    assert_eq!(ranges[1]["vaddr"], 0x500000);
    assert!(
        ranges[1]["error"]
            .as_str()
            .unwrap()
            .contains("no loadable segment"),
        "{r}"
    );
    assert!(
        ranges[2]["range"].as_str().unwrap().ends_with("@258..260"),
        "{r}"
    );
    assert!(r["note"].is_string());

    let both = c
        .call(
            "address_range",
            json!({"path": dir.path("elf"), "vaddr": 0, "len": 1, "ranges": []}),
        )
        .expect_err("both forms");
    assert!(both.contains("vaddr and len, or ranges"), "{both}");
}

/// Spec 0548 test plan 3: candidates in guess_type, decode and findings;
/// the result says it was restricted.
#[test]
fn server_candidates() {
    let dir = Dir::new("candidates");
    let mut c = Client::start(&dir, &[]);
    let blob = json!({"hex": hex(&name_only(b"M"))});
    let all = c.ok("guess_type", json!({"blob": blob}));
    assert_eq!(all["verdict"], "ambiguous", "{all}");
    assert!(all.get("restricted_to").is_none());

    let only = c.ok(
        "guess_type",
        json!({"blob": blob, "candidates": ["google.protobuf.DescriptorProto"]}),
    );
    assert_eq!(only["verdict"], "clear", "{only}");
    assert_eq!(
        only["candidates"][0]["type"],
        "google.protobuf.DescriptorProto"
    );
    assert_eq!(
        only["restricted_to"],
        json!({"patterns": ["google.protobuf.DescriptorProto"], "types": 1})
    );

    let by_file = c.ok(
        "guess_type",
        json!({"blob": blob, "candidate_files": ["google/protobuf/descriptor.proto"]}),
    );
    assert!(
        by_file["restricted_to"]["types"].as_u64().unwrap() > 1,
        "{by_file}"
    );

    let decoded = c.ok(
        "decode",
        json!({"blob": blob, "candidates": ["google.protobuf.DescriptorProto"]}),
    );
    assert_eq!(
        decoded["type"], "google.protobuf.DescriptorProto",
        "{decoded}"
    );

    let none = c
        .call(
            "guess_type",
            json!({"blob": blob, "candidates": ["no.such.*"]}),
        )
        .expect_err("matches nothing");
    // Spec 0551 S9: the error names the database.
    let db = dir.0.join("db.desc");
    assert!(
        none.contains(&format!(
            "no candidate type matches no.such.* in {}",
            db.display()
        )),
        "{none}"
    );

    // findings: field 4's name-only message ties with every type that has
    // a string field 1; among two candidates, with those two only. Field
    // 99 is still a mismatch, FieldDescriptorProto fitting it.
    let args = json!({
        "blob": {"path": dir.file_range()},
        "type": "google.protobuf.FileDescriptorProto",
    });
    let every = c.ok("findings", args.clone());
    let tie = |r: &Value| {
        r["findings"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["path"] == "4[0]")
            .cloned()
            .unwrap_or_else(|| panic!("{r}"))
    };
    assert!(tie(&every)["tie_count"].as_u64().unwrap() > 2, "{every}");
    let mut among = args.clone();
    among["candidates"] = json!([
        "google.protobuf.DescriptorProto",
        "google.protobuf.FieldDescriptorProto"
    ]);
    let found = c.ok("findings", among);
    assert_eq!(tie(&found)["tie_count"], 2, "{found}");
    assert!(
        found["findings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|f| f["path"] == "99" && f["kind"] == "mismatch"),
        "{found}"
    );
    assert_eq!(found["restricted_to"]["types"], 2);
}

/// Spec 0548 test plan 6, the server's part: a blob inside a gzip member,
/// by the origin protoscan prints, and a payload in it, given as a chain
/// that feeds back.
#[test]
fn members_read_back() {
    use std::io::Write as _;
    let dir = Dir::new("members");
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&file_proto(false)).unwrap();
    let mut data = b"abc".to_vec();
    data.extend(gz.finish().unwrap());
    std::fs::write(dir.0.join("gz.bin"), &data).unwrap();
    let mut c = Client::start(&dir, &[]);

    let decoded = c.ok(
        "decode",
        json!({"blob": {"path": "gz.bin@gzip@3"}, "type": "google.protobuf.FileDescriptorProto"}),
    );
    let root = dir.0.canonicalize().unwrap();
    let whole = format!(
        "{}@gzip@3!0..{}",
        root.join("gz.bin").display(),
        file_proto(false).len()
    );
    assert_eq!(decoded["blob"]["range"], whole, "{decoded}");
    let unknown = decoded["fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["path"] == "99")
        .cloned()
        .unwrap_or_else(|| panic!("{decoded}"));
    let payload = unknown["payload"].as_str().unwrap();
    assert!(payload.contains("@gzip@3!"), "{payload}");
    let inner = c.ok(
        "decode",
        json!({"blob": {"path": payload}, "type": "google.protobuf.FieldDescriptorProto"}),
    );
    assert_eq!(inner["fields"][0]["value"], "f", "{inner}");

    let bad = c
        .call("guess_type", json!({"blob": {"path": "gz.bin@gzip@2"}}))
        .expect_err("no member there");
    assert!(bad.contains("gzip@2: no gzip header there"), "{bad}");
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// The server's tools, as `tools/list` gives them, against their committed
/// inventory (spec 0552 S1): each tool's description, and each parameter
/// with its type, whether it is required, its default and its bounds.
#[test]
fn tools_inventory() {
    use prototools_complete::inventory::{cell, check_text, one_line};
    use std::fmt::Write as _;

    let dir = Dir::new("inventory");
    let mut c = Client::start(&dir, &[]);
    let list = c.request("tools/list", json!({}));
    let mut tools = list["result"]["tools"].as_array().expect("tools").clone();
    tools.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    let mut out = String::from(
        "# `prototools-mcp`: the server's tools\n\n\
         Generated from `tools/list` by the server's inventory test (spec 0552 \
         S1); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it. The \
         server's own options are in `prototools-mcp.md`.\n\n",
    );
    for t in &tools {
        let name = t["name"].as_str().expect("name");
        let _ = writeln!(out, "## `{name}`\n");
        let _ = writeln!(
            out,
            "{}\n",
            one_line(t["description"].as_str().unwrap_or(""))
        );
        let schema = &t["inputSchema"];
        let required: Vec<&str> = schema["required"]
            .as_array()
            .map(|r| r.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let Some(props) = schema["properties"].as_object() else {
            continue;
        };
        let _ = writeln!(
            out,
            "| parameter | type | required | default | bounds | help |"
        );
        let _ = writeln!(out, "|---|---|---|---|---|---|");
        for (p, s) in props {
            let ty = schema_type(s);
            let mut bounds = Vec::new();
            for k in ["minimum", "maximum", "minItems", "maxItems"] {
                if let Some(v) = s.get(k) {
                    bounds.push(format!("{k} {v}"));
                }
            }
            let default = s
                .get("default")
                .map(|d| format!("`{d}`"))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "| `{p}` | {} | {} | {} | {} | {} |",
                cell(&ty),
                if required.contains(&p.as_str()) {
                    "yes"
                } else {
                    ""
                },
                cell(&default),
                bounds.join(", "),
                cell(&one_line(s["description"].as_str().unwrap_or("")))
            );
        }
        let _ = writeln!(out);
        // The types parameters refer to by name (`BlobArg`, say).
        if let Some(defs) = schema["$defs"].as_object() {
            for (d, s) in defs {
                let fields = s["properties"]
                    .as_object()
                    .map(|p| {
                        p.iter()
                            .map(|(k, v)| format!("`{k}` ({})", schema_type(v)))
                            .collect::<Vec<_>>()
                            .join(", ")
                    })
                    .unwrap_or_else(|| schema_type(s));
                let help = one_line(s["description"].as_str().unwrap_or(""));
                let _ = writeln!(out, "- `{d}`: {}. {}", cell(&fields), cell(&help));
            }
            let _ = writeln!(out);
        }
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/manual/inventory/prototools-mcp-tools.md");
    check_text(&out, &path);
}

/// A parameter's JSON type, in one word or a few: `string`, `integer or
/// null`, `array of string`, or a referenced definition's name.
fn schema_type(s: &Value) -> String {
    if let Some(r) = s["$ref"].as_str() {
        return format!("`{}`", r.rsplit('/').next().unwrap_or(r));
    }
    if let Some(any) = s["anyOf"].as_array().or_else(|| s["oneOf"].as_array()) {
        return any.iter().map(schema_type).collect::<Vec<_>>().join(" or ");
    }
    let one = |t: &Value| -> String {
        match t.as_str() {
            Some("array") => format!("array of {}", schema_type(&s["items"])),
            Some(t) => t.to_string(),
            None => String::from("any"),
        }
    };
    match &s["type"] {
        Value::Array(ts) => ts.iter().map(one).collect::<Vec<_>>().join(" or "),
        Value::Null => String::from("any"),
        t => one(t),
    }
}

/// Spec 0553 C8: the former names, `descriptor_set` and `show_type`'s
/// `name`, are still accepted, and absent from the schemas; a former name
/// given with its new one is refused.
#[test]
fn former_parameter_names() {
    let dir = Dir::new("former");
    let mut c = Client::start(&dir, &[]);
    let list = c.request("tools/list", json!({}));
    let schemas = list["result"]["tools"].to_string();
    assert!(!schemas.contains("descriptor_set"), "{schemas}");
    let old = c.ok(
        "show_type",
        json!({"name": "Label", "descriptor_set": dir.path("ext.desc")}),
    );
    let new = c.ok(
        "show_type",
        json!({"type": "Label", "db": dir.path("ext.desc")}),
    );
    assert_eq!(old, new);
    let both = c.request(
        "tools/call",
        json!({"name": "show_type", "arguments": {"type": "Label", "name": "Label"}}),
    );
    let refused = both.get("error").is_some() || both["result"]["isError"] == true;
    assert!(refused, "{both}");
}
