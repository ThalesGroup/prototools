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
    /// The server's reply to `initialize`.
    init: Value,
}

impl Client {
    fn start(dir: &Dir, extra: &[&str]) -> Client {
        Client::start_in(dir, extra, &std::env::temp_dir())
    }

    /// The server started with `cwd` as its working directory.
    fn start_in(dir: &Dir, extra: &[&str], cwd: &Path) -> Client {
        let mut args = vec![
            "--db".to_string(),
            dir.path("db.desc"),
            "--root".to_string(),
            dir.path(""),
        ];
        args.extend(extra.iter().map(|a| a.to_string()));
        Client::start_with(&args, cwd, &[])
    }

    /// The server started with these arguments alone, and these variables.
    fn start_with(args: &[String], cwd: &Path, env: &[(&str, &str)]) -> Client {
        let mut child = server(args, cwd, env)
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
            init: Value::Null,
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
        c.init = init;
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

/// The server's command, with no database or catalog from the test's
/// environment.
fn server(args: &[String], cwd: &Path, env: &[(&str, &str)]) -> Command {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_prototools-mcp"));
    cmd.current_dir(cwd)
        .args(args)
        .env_remove("PROTOTOOLS_DB")
        .env_remove("PROTOTEXT_DESCRIPTOR_SET")
        .env_remove("PROTOTOOLS_CATALOG")
        .env_remove("PROTOTOOLS_GUIDE_DIR")
        .envs(env.iter().copied());
    cmd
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
            "about",
            "address_range",
            "decode",
            "findings",
            "guess_type",
            "guide",
            "hints",
            "is_canonical",
            "scan",
            "score_type",
            "show_type",
            "use_db"
        ]
    );
    // Spec 0555 D2: the store tools with --stores only.
    let mut all = Client::start(&dir, &["--stores"]);
    let list = all.request("tools/list", json!({}));
    let stores: Vec<&str> = list["result"]["tools"]
        .as_array()
        .expect("tools")
        .iter()
        .map(|t| t["name"].as_str().unwrap())
        .filter(|n| n.starts_with("store_"))
        .collect();
    assert_eq!(stores.len(), 14, "{stores:?}");
    assert_eq!(
        list["result"]["tools"].as_array().unwrap().len(),
        26,
        "{list}"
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

/// Spec 0562 test plan 3: the guide's list, a page, a section, a page cut
/// and continued with its cursor, and what it refuses.
#[test]
fn guide_tool() {
    let dir = Dir::new("guide-tool");
    let mut c = Client::start(&dir, &[]);
    let list = c.ok("guide", json!({}));
    let pages: Vec<&str> = list["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["page"].as_str().unwrap())
        .collect();
    assert_eq!(pages, ["agents", "recipes", "concepts", "glossary"]);
    assert_eq!(list["version"], env!("CARGO_PKG_VERSION"));
    let recipes = &list["pages"][1];
    assert_eq!(recipes["title"], "Recipes");
    assert!(
        recipes["sections"]
            .as_array()
            .unwrap()
            .iter()
            .any(|s| s["section"] == "7-narrowing-a-guess-further"),
        "{recipes}"
    );

    let whole = c.ok("guide", json!({"page": "recipes"}));
    assert_eq!(whole["truncated"], false, "{whole}");
    let text = whole["text"].as_str().unwrap();
    assert!(text.starts_with("# Recipes\n"), "{text}");

    // A section, by `section` and as a link: up to the next heading of its
    // level, its subsections included.
    let seven = c.ok(
        "guide",
        json!({"page": "recipes", "section": "7-narrowing-a-guess-further"}),
    );
    let by_link = c.ok(
        "guide",
        json!({"page": "guide:recipes#7-narrowing-a-guess-further"}),
    );
    assert_eq!(seven["text"], by_link["text"]);
    let seven = seven["text"].as_str().unwrap();
    assert!(
        seven.starts_with("## 7. Narrowing a guess further\n"),
        "{seven}"
    );
    assert!(!seven.contains("## 8."), "{seven}");
    assert!(text.contains(seven));

    // Cut to fit a small result, then continued: the pieces make the page.
    let mut small = Client::start(&dir, &["--max-result", "4096"]);
    let mut joined = String::new();
    let mut cursor: Option<String> = None;
    let mut calls = 0;
    loop {
        let mut args = json!({"page": "recipes"});
        if let Some(cur) = &cursor {
            args["cursor"] = json!(cur);
        }
        let part = small.ok("guide", args);
        let piece = part["text"].as_str().unwrap();
        assert!(piece.len() <= 4096, "{} bytes", piece.len());
        joined.push_str(piece);
        calls += 1;
        match part["cursor"].as_str() {
            Some(next) => {
                assert_eq!(part["truncated"], true);
                cursor = Some(next.to_string());
            }
            None => break,
        }
    }
    assert!(calls > 4, "{calls} calls");
    assert_eq!(joined, text);
    let other = small.call(
        "guide",
        json!({"page": "agents", "cursor": cursor.unwrap_or_default()}),
    );
    assert!(other.is_err(), "{other:?}");

    let e = c.call("guide", json!({"page": "tutorial"})).unwrap_err();
    assert!(e.contains("agents, recipes, concepts, glossary"), "{e}");
    let e = c
        .call("guide", json!({"page": "recipes", "section": "no-such"}))
        .unwrap_err();
    assert!(e.contains("7-narrowing-a-guess-further"), "{e}");
    let e = c.call("guide", json!({"section": "places"})).unwrap_err();
    assert!(e.contains("needs a `page`"), "{e}");
}

/// Spec 0562 test plan 4 and S5: the pages as resources, and the
/// instructions pointing at `guide`.
#[test]
fn guide_resources() {
    let dir = Dir::new("guide-resources");
    let mut c = Client::start(&dir, &[]);
    let list = c.request("resources/list", json!({}));
    let uris: Vec<&str> = list["result"]["resources"]
        .as_array()
        .unwrap_or_else(|| panic!("{list}"))
        .iter()
        .map(|r| r["uri"].as_str().unwrap())
        .collect();
    assert_eq!(
        uris,
        [
            "prototools-mcp://guide/agents",
            "prototools-mcp://guide/recipes",
            "prototools-mcp://guide/concepts",
            "prototools-mcp://guide/glossary"
        ]
    );
    let read = c.request(
        "resources/read",
        json!({"uri": "prototools-mcp://guide/concepts"}),
    );
    let content = &read["result"]["contents"][0];
    assert_eq!(content["mimeType"], "text/markdown", "{read}");
    let page = c.ok("guide", json!({"page": "concepts"}));
    assert_eq!(content["text"], page["text"]);
    let missing = c.request("resources/read", json!({"uri": "prototools-mcp://guide/x"}));
    assert!(missing["error"].is_object(), "{missing}");

    let instructions = c.init["result"]["instructions"].as_str().unwrap_or("");
    assert!(
        instructions.starts_with("Call `guide` for how to use these tools"),
        "{}",
        c.init
    );
    assert!(c.init["result"]["capabilities"]["resources"].is_object());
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

    // No type, and a root no type wins: swept all the same, no type at the
    // root, as protolens does, the verdict saying why (spec 0557 F7).
    let untyped = c.ok("findings", json!({"blob": {"hex": hex(&name_only(b"M"))}}));
    assert_eq!(untyped["verdict"], "ambiguous", "{untyped}");
    assert_eq!(untyped["type"], Value::Null, "{untyped}");
    assert_eq!(untyped["swept"], 1, "{untyped}");
    assert_eq!(untyped["findings"][0]["path"], "1", "{untyped}");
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
            "data/none.bin ({}, relative to the root {})",
            root.join("data/none.bin").display(),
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
    // Every tool, the store tools included (spec 0555 D2).
    let mut c = Client::start(&dir, &["--stores"]);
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

/// The server's tools for a reader (spec 0556 S8), from `tools/list`: each
/// tool's description and its parameters, in prose; the hand-written part
/// is the server's own reference page.
#[test]
fn tools_reference() {
    use prototools_complete::inventory::one_line;
    use std::fmt::Write as _;

    let dir = Dir::new("tools-reference");
    let mut c = Client::start(&dir, &["--stores"]);
    let list = c.request("tools/list", json!({}));
    let tools = list["result"]["tools"].as_array().expect("tools").clone();
    let mut out = String::from(
        "# The server's tools\n\n\
         Generated from `tools/list` by the server's reference test (spec 0556 \
         S8); do not edit. `PROTOTOOLS_INVENTORY_UPDATE=1` rewrites it. How the \
         server is started, its roots and its catalog: \
         [`prototools-mcp`](prototools-mcp.md). Which tool to call for what: \
         [the agents' chapter](../agents.md).\n\n\
         The store tools are listed only when the server is started with \
         `--stores`.\n\n",
    );
    // Every parameter tells the model what it is (spec 0557): a comment
    // on a type alias, for one, doesn't reach the schema.
    let mut undescribed = Vec::new();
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
        if props.is_empty() {
            continue;
        }
        let _ = writeln!(out, "Parameters:\n");
        for (p, s) in props {
            let mut notes = vec![schema_type(s)];
            if required.contains(&p.as_str()) {
                notes.push("required".to_string());
            }
            if let Some(d) = s.get("default") {
                notes.push(format!("default `{d}`"));
            }
            let help = one_line(s["description"].as_str().unwrap_or(""));
            if help.is_empty() {
                undescribed.push(format!("{name}.{p}"));
            }
            let _ = writeln!(out, "- `{p}` ({}): {help}", notes.join(", "));
        }
        if let Some(defs) = schema["$defs"].as_object() {
            for (d, s) in defs {
                let fields = s["properties"]
                    .as_object()
                    .map(|p| {
                        p.iter()
                            .map(|(k, v)| {
                                let help = one_line(v["description"].as_str().unwrap_or(""));
                                if help.is_empty() {
                                    undescribed.push(format!("{name}.{d}.{k}"));
                                }
                                format!("  - `{k}` ({}): {help}", schema_type(v))
                            })
                            .collect::<Vec<_>>()
                            .join("\n")
                    })
                    .unwrap_or_default();
                let help = one_line(s["description"].as_str().unwrap_or(""));
                if fields.is_empty() {
                    let _ = writeln!(out, "- `{d}`: {help}");
                } else {
                    let _ = writeln!(out, "- `{d}`: {help}\n{fields}");
                }
            }
        }
        let _ = writeln!(out);
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    assert!(
        undescribed.is_empty(),
        "parameters with no description: {undescribed:?}"
    );
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../docs/manual/reference/prototools-mcp-tools.md");
    prototools_complete::manual::check(&out, &path);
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

// ── Spec 0554: the catalog, the session default, loud choices ───────────

/// A catalog in the fixtures' directory: `wkt` (with its graph), `ext`
/// (without), and `gone`, missing.
fn with_catalog(dir: &Dir) -> String {
    std::fs::write(
        dir.0.join("catalog.toml"),
        "[db.wkt]\npath = \"db.desc\"\ndescription = \"descriptor.proto's types\"\n\
         [db.ext]\npath = \"ext.desc\"\n\
         [db.gone]\npath = \"nowhere.desc\"\n",
    )
    .expect("write");
    dir.path("catalog.toml")
}

/// The server on the fixtures' directory with `args`, no `--db`.
fn start_bare(dir: &Dir, args: &[&str], env: &[(&str, &str)]) -> Client {
    let mut all = vec!["--root".to_string(), dir.path("")];
    all.extend(args.iter().map(|a| a.to_string()));
    Client::start_with(&all, &std::env::temp_dir(), env)
}

/// Test plan 1.
#[test]
fn catalog_entries_are_checked_at_start() {
    let dir = Dir::new("catalog-start");
    let catalog = with_catalog(&dir);
    let mut c = start_bare(&dir, &["--catalog", &catalog], &[]);
    let about = c.ok("about", json!({}));
    let entries = about["catalog"]["entries"].as_array().expect("entries");
    let entry = |n: &str| entries.iter().find(|e| e["name"] == n).expect(n).clone();
    assert_eq!(entry("wkt")["status"], "available", "{about}");
    assert_eq!(entry("wkt")["graph"], true);
    assert_eq!(entry("wkt")["description"], "descriptor.proto's types");
    assert_eq!(entry("ext")["graph"], false);
    let gone = entry("gone");
    assert_eq!(gone["status"], "missing");
    assert!(
        gone["reason"].as_str().unwrap().contains("nowhere.desc"),
        "{gone}"
    );
    assert_eq!(about["default"]["source"], "none", "{about}");
    assert_eq!(about["loaded"], json!([]), "{about}");
    assert_eq!(about["version"], env!("CARGO_PKG_VERSION"));
}

/// Test plan 2.
#[test]
fn a_bad_catalog_stops_the_server() {
    let dir = Dir::new("catalog-bad");
    for (text, says) in [
        ("[db.a\n", "line 1"),
        ("[db.a]\npath = \"db.desc\"\nsize = 3\n", "size"),
        ("[db.\"a/b\"]\npath = \"db.desc\"\n", "a name is"),
    ] {
        std::fs::write(dir.0.join("bad.toml"), text).expect("write");
        let out = server(
            &["--catalog".to_string(), dir.path("bad.toml")],
            &std::env::temp_dir(),
            &[],
        )
        .stdin(Stdio::null())
        .output()
        .expect("run");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{text:?}: {err}");
        assert!(
            err.contains("bad.toml") && err.contains(says),
            "{text:?}: {err}"
        );
    }
}

/// Test plan 3.
#[test]
fn catalog_name_or_path() {
    let dir = Dir::new("catalog-name");
    let catalog = with_catalog(&dir);
    let mut c = start_bare(&dir, &["--catalog", &catalog], &[]);
    let named = c.ok("show_type", json!({"type": "Label", "db": "wkt"}));
    assert_eq!(named["database"]["catalog_name"], "wkt", "{named}");
    // The same file by path is the same database, named the same.
    let by_path = c.ok("show_type", json!({"type": "Label", "db": "./db.desc"}));
    assert_eq!(by_path["database"], named["database"]);
    // A name that is also a file under the first root.
    std::fs::write(dir.0.join("ext"), b"").expect("write");
    let both = c
        .call("show_type", json!({"type": "Label", "db": "ext"}))
        .expect_err("both a name and a path");
    assert!(both.contains("both a catalog entry"), "{both}");
}

/// Test plan 4: each step of S4 made the one that answers.
#[test]
fn order_of_choice() {
    let dir = Dir::new("catalog-order");
    let catalog = with_catalog(&dir);
    let db = dir.path("db.desc");
    let ext = dir.path("ext.desc");
    let label = json!({"type": "Label"});
    let path_of = |r: &Value| r["database"]["path"].as_str().unwrap().to_string();
    let canonical = |p: &str| Path::new(p).canonicalize().unwrap().display().to_string();

    // 3: the operator's --db, then PROTOTOOLS_DB, then the former variable.
    for (args, env, source) in [
        (vec!["--db", &db], vec![], "--db"),
        (
            vec![],
            vec![("PROTOTOOLS_DB", db.as_str())],
            "PROTOTOOLS_DB",
        ),
        (
            vec![],
            vec![("PROTOTEXT_DESCRIPTOR_SET", db.as_str())],
            "PROTOTEXT_DESCRIPTOR_SET",
        ),
    ] {
        let mut c = start_bare(&dir, &args, &env);
        assert_eq!(c.ok("about", json!({}))["default"]["source"], source);
        assert_eq!(path_of(&c.ok("show_type", label.clone())), canonical(&db));
        // 2: use_db wins over it; 1: a call's db over both.
        c.ok("use_db", json!({"db": ext}));
        assert_eq!(path_of(&c.ok("show_type", label.clone())), canonical(&ext));
        let one = c.ok("show_type", json!({"type": "Label", "db": db}));
        assert_eq!(path_of(&one), canonical(&db));
        assert_eq!(path_of(&c.ok("show_type", label.clone())), canonical(&ext));
        assert_eq!(c.ok("about", json!({}))["default"]["source"], "use_db");
    }
    // The operator's --db as a catalog name.
    let mut c = start_bare(&dir, &["--catalog", &catalog, "--db", "ext"], &[]);
    let r = c.ok("show_type", label.clone());
    assert_eq!(r["database"]["catalog_name"], "ext", "{r}");
    // 4: a catalog and no default (test plan 5).
    let mut c = start_bare(&dir, &["--catalog", &catalog], &[]);
    let none = c.call("show_type", label.clone()).expect_err("no default");
    assert!(
        none.contains("no database chosen")
            && none.contains("wkt: available")
            && none.contains("gone: missing"),
        "{none}"
    );
    // 5: no catalog and no default: the built-in types.
    let mut c = start_bare(&dir, &[], &[]);
    assert_eq!(c.ok("about", json!({}))["default"]["source"], "built-in");
    assert!(c.ok("show_type", label).get("database").is_some());
}

/// Test plan 6.
#[test]
fn use_db_sets_and_a_failure_keeps() {
    let dir = Dir::new("catalog-use");
    let catalog = with_catalog(&dir);
    let mut c = start_bare(&dir, &["--catalog", &catalog], &[]);
    let chosen = c.ok("use_db", json!({"db": "wkt"}));
    assert_eq!(chosen["database"]["catalog_name"], "wkt", "{chosen}");
    assert_eq!(chosen["replaced"]["source"], "none", "{chosen}");
    let failed = c
        .call("use_db", json!({"db": "gone"}))
        .expect_err("missing");
    assert!(failed.contains("nowhere.desc"), "{failed}");
    let about = c.ok("about", json!({}));
    assert_eq!(about["default"], json!({"db": "wkt", "source": "use_db"}));
    c.ok("show_type", json!({"type": "Label"}));
}

/// Test plan 7.
#[test]
fn choosing_fails_loudly() {
    let dir = Dir::new("catalog-loud");
    let mut c = start_bare(&dir, &[], &[]);
    let root = dir.0.canonicalize().unwrap();
    for (tool, args) in [
        ("use_db", json!({"db": "dbs/missing.desc"})),
        (
            "show_type",
            json!({"type": "Label", "db": "dbs/missing.desc"}),
        ),
    ] {
        let e = c.call(tool, args).expect_err("missing");
        assert!(
            e.contains(&format!(
                "dbs/missing.desc ({}, relative to the root {})",
                root.join("dbs/missing.desc").display(),
                root.display()
            )),
            "{tool}: {e}"
        );
    }
    // A directory without db.desc.
    std::fs::create_dir_all(dir.0.join("empty")).expect("mkdir");
    let e = c
        .call("use_db", json!({"db": "empty"}))
        .expect_err("no db.desc");
    assert!(e.contains("db.desc"), "{e}");
    // The operator's --db stops the server at start.
    let out = server(
        &["--db".to_string(), "missing.desc".to_string()],
        &dir.0,
        &[],
    )
    .stdin(Stdio::null())
    .output()
    .expect("run");
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(1), "{err}");
    assert!(
        err.contains("--db: missing.desc (")
            && err.contains(&root.join("missing.desc").display().to_string())
            && err.contains("resolved against"),
        "{err}"
    );
}

/// Test plan 8.
#[test]
fn a_database_without_its_graph() {
    let dir = Dir::new("catalog-graph");
    let mut c = start_bare(&dir, &[], &[]);
    let chosen = c.ok("use_db", json!({"db": "ext.desc"}));
    assert_eq!(chosen["database"]["graph"], false, "{chosen}");
    c.ok("show_type", json!({"type": "Label"}));
    let e = c
        .call("guess_type", json!({"blob": {"hex": hex(&field_proto())}}))
        .expect_err("no graph");
    assert!(e.contains("hopcroft.rkyv"), "{e}");
}

/// Test plan 9.
#[test]
fn relative_root_is_the_working_directory() {
    let dir = Dir::new("catalog-relroot");
    let parent = dir.0.parent().expect("parent").to_path_buf();
    let name = dir.0.file_name().unwrap().to_str().unwrap().to_string();
    let mut c = Client::start_with(&["--root".to_string(), name], &parent, &[]);
    let about = c.ok("about", json!({}));
    assert_eq!(
        about["roots"],
        json!([{"path": dir.0.canonicalize().unwrap().display().to_string(), "source": "--root"}]),
        "{about}"
    );
    c.ok("use_db", json!({"db": "db.desc"}));
}

// ── Spec 0555: the read-only parity ─────────────────────────────────────

/// A clean `FileDescriptorProto`: `name`, and a message type per name.
fn clean_file(name: &str, types: &[&str]) -> Vec<u8> {
    let mut file = Vec::new();
    len_field(1, name.as_bytes(), &mut file);
    for t in types {
        len_field(4, &name_only(t.as_bytes()), &mut file);
    }
    file
}

/// Test plan 1, 2: scan finds what fdp-scan finds, as protoscan prints
/// it, and each place feeds back; with inflate, inside a member too.
#[test]
fn scan_finds_and_feeds_back() {
    use std::io::Write as _;
    let dir = Dir::new("scan");
    let fdp = clean_file("a.proto", &["A", "B"]);
    let mut plain = b"NOISE".to_vec();
    plain.extend_from_slice(&fdp);
    plain.extend_from_slice(b"TAIL");
    std::fs::write(dir.0.join("plain.bin"), &plain).unwrap();
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    gz.write_all(&fdp).unwrap();
    let mut packed = b"abc".to_vec();
    packed.extend(gz.finish().unwrap());
    std::fs::write(dir.0.join("gz.bin"), &packed).unwrap();
    // Over --max-blob: scan reads it all the same (S9).
    let mut c = Client::start(&dir, &["--max-blob", "8"]);

    let found = c.ok("scan", json!({"path": "plain.bin"}));
    let expected: Vec<String> = fdp_scan::scan(&plain)
        .iter()
        .map(|(s, e)| format!("plain.bin@{s}..{e}"))
        .collect();
    assert_eq!(expected.len(), 1, "{expected:?}");
    assert_eq!(found["found"], 1, "{found}");
    assert_eq!(found["descriptors"][0]["name"], "a.proto", "{found}");
    assert_eq!(found["descriptors"][0]["place"], expected[0], "{found}");
    assert!(found.get("members").is_none(), "{found}");

    let inflated = c.ok("scan", json!({"path": "gz.bin", "inflate": true}));
    assert_eq!(inflated["members"]["gzip"], 1, "{inflated}");
    let place = inflated["descriptors"][0]["place"].as_str().unwrap();
    assert_eq!(place, format!("gz.bin@gzip@3!0..{}", fdp.len()));
    // Without inflate, nothing: the descriptor is compressed.
    assert_eq!(c.ok("scan", json!({"path": "gz.bin"}))["found"], 0);

    // The place is a blob for the other tools (under a --max-blob that
    // fits it).
    let mut d = Client::start(&dir, &[]);
    let decoded = d.ok(
        "decode",
        json!({"blob": {"path": place}, "type": "google.protobuf.FileDescriptorProto"}),
    );
    assert_eq!(decoded["fields"][0]["value"], "a.proto", "{decoded}");

    let e = c.call("scan", json!({})).expect_err("nothing given");
    assert!(e.contains("exactly one of"), "{e}");
    // A file that exists outside the root (the Nix sandbox has no /etc).
    let outside = Dir::new("scan-outside");
    let e = c
        .call("scan", json!({"path": outside.path("blob.pb")}))
        .expect_err("outside");
    assert!(e.contains("outside the server's roots"), "{e}");
}

/// Test plan 1: scan pages its list with a cursor.
#[test]
fn scan_pages() {
    let dir = Dir::new("scan-pages");
    let mut data = Vec::new();
    for n in 0..3 {
        data.extend_from_slice(b"NOISE");
        data.extend_from_slice(&clean_file(&format!("f{n}.proto"), &["A"]));
    }
    std::fs::write(dir.0.join("three.bin"), &data).unwrap();
    let mut c = Client::start(&dir, &[]);
    let first = c.ok("scan", json!({"path": "three.bin", "limit": 2}));
    assert_eq!(first["found"], 3, "{first}");
    assert_eq!(first["descriptors"].as_array().unwrap().len(), 2);
    let cursor = first["cursor"].as_str().unwrap();
    let rest = c.ok(
        "scan",
        json!({"path": "three.bin", "limit": 2, "cursor": cursor}),
    );
    assert_eq!(rest["descriptors"][0]["name"], "f2.proto", "{rest}");
    assert!(rest.get("cursor").is_none(), "{rest}");
    let e = c
        .call(
            "scan",
            json!({"path": "three.bin", "inflate": true, "cursor": cursor}),
        )
        .expect_err("another call's cursor");
    assert!(e.contains("other arguments"), "{e}");
}

/// Test plan 1, 3: score_type answers as guess_type scores that type;
/// is_canonical counts an overhanging varint.
#[test]
fn score_type_and_is_canonical() {
    let dir = Dir::new("score-canon");
    let mut c = Client::start(&dir, &[]);
    let fdp = clean_file("a.proto", &["A"]);
    let t = "google.protobuf.FileDescriptorProto";
    let scored = c.ok("score_type", json!({"blob": {"hex": hex(&fdp)}, "type": t}));
    assert_eq!(scored["vetoed"], false, "{scored}");
    let guessed = c.ok("guess_type", json!({"blob": {"hex": hex(&fdp)}, "top": 50}));
    let same = guessed["candidates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["type"] == format!(".{t}") || x["type"] == t)
        .unwrap_or_else(|| panic!("{guessed}"));
    assert_eq!(same["score"], scored["score"], "{same} {scored}");
    let e = c
        .call(
            "score_type",
            json!({"blob": {"hex": hex(&fdp)}, "type": "no.Such"}),
        )
        .expect_err("no such type");
    assert!(e.contains("no.Such"), "{e}");

    let canonical = c.ok(
        "is_canonical",
        json!({"blob": {"hex": hex(&fdp)}, "type": t}),
    );
    assert_eq!(canonical["canonical"], true, "{canonical}");
    assert_eq!(canonical["anomalies"], json!([]), "{canonical}");
    // Field 10 (public_dependency), a varint 1 written in two bytes.
    let mut over = fdp.clone();
    over.extend_from_slice(&[0x50, 0x81, 0x00]);
    let anomalous = c.ok(
        "is_canonical",
        json!({"blob": {"hex": hex(&over)}, "type": t}),
    );
    assert_eq!(anomalous["canonical"], false, "{anomalous}");
    assert_eq!(
        anomalous["anomalies"][0],
        json!({"kind": "overhanging bytes in values", "count": 1}),
        "{anomalous}"
    );
}

/// Test plan 1: hints reads an executable, of any size, under the roots.
#[test]
fn hints_reads_executables() {
    let dir = Dir::new("hints");
    let mut c = Client::start(&dir, &["--max-blob", "8"]);
    let h = c.ok("hints", json!({"paths": ["elf"]}));
    assert_eq!(h["files"][0]["file"], "elf", "{h}");
    assert_eq!(h["files"][0]["go"], Value::Null, "{h}");
    let e = c
        .call("hints", json!({"paths": ["missing"]}))
        .expect_err("missing");
    assert!(e.contains("missing ("), "{e}");
}

/// A store as `git seriate-fdp` lays one out: three snapshots of one
/// file, two settled into `main`, the third not yet; s1 stated in lineage
/// `other`.
fn store(dir: &Dir) -> PathBuf {
    use git_seriate::format::Source;
    use git_seriate::store::{self, Item, NewSnapshot};
    let path = dir.0.join("store.git");
    gix::init_bare(&path).expect("init");
    let config = path.join("config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("[user]\n\tname = Settler\n\temail = settler@example.com\n");
    std::fs::write(&config, text).unwrap();
    let repo = gix::open(&path).expect("open");
    let kit = git_seriate_fdp::kit(&repo).expect("kit");
    let snapshot = |id: &str, n: i64, types: &[&str]| NewSnapshot {
        source: Source {
            identity: id.into(),
            build_time: 1_700_000_000 + n * 86_400,
            order_hint: None,
            group: None,
            metadata: Vec::new(),
        },
        items: vec![Item {
            path: "a.pb".into(),
            bytes: clean_file("a.proto", types),
            record: Vec::new(),
            origin: None,
            registrant: None,
        }],
        rejected: Vec::new(),
        record: Vec::new(),
        builds: Default::default(),
    };
    store::add(&repo, snapshot("s0", 0, &["A"])).expect("add");
    store::add(&repo, snapshot("s1", 1, &["A", "B"])).expect("add");
    let mut settle = git_seriate::commands::SettleOptions::default();
    settle.into = Some("main".into());
    git_seriate::commands::settle(&repo, &kit, &settle).expect("settle");
    let mut set = git_seriate::commands::SetOptions::default();
    set.statements = vec![("s1".into(), "other".into())];
    git_seriate::commands::lineage_set(&repo, &kit, &set).expect("lineage set");
    store::add(&repo, snapshot("s2", 2, &["A", "B", "C"])).expect("add");
    path
}

/// Every file under `dir`, by relative path, with its bytes.
fn digest(dir: &Path) -> std::collections::BTreeMap<PathBuf, Vec<u8>> {
    let mut out = std::collections::BTreeMap::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(d) = stack.pop() {
        for e in std::fs::read_dir(&d).unwrap() {
            let p = e.unwrap().path();
            if p.is_dir() {
                stack.push(p);
            } else {
                out.insert(
                    p.strip_prefix(dir).unwrap().to_path_buf(),
                    std::fs::read(&p).unwrap(),
                );
            }
        }
    }
    out
}

/// Test plan 1, 4, 5 (invariant 0006): each store tool answers on a store
/// built by the tests, and the store is the same, byte for byte, after
/// all of them.
#[test]
fn store_tools_answer_and_write_nothing() {
    let dir = Dir::new("stores");
    let path = store(&dir);
    let before = digest(&path);
    let mut c = Client::start(&dir, &["--stores"]);
    let st = json!("store.git");

    let list = c.ok("store_list", json!({"store": st}));
    assert_eq!(list["snapshots"], json!(["s0", "s1", "s2"]), "{list}");
    let stated = c.ok("store_lineage_list", json!({"store": st}));
    assert_eq!(
        stated["statements"],
        json!([{"identity": "s1", "lineage": "other"}]),
        "{stated}"
    );
    let scored = c.ok("store_score", json!({"store": st, "into": "main"}));
    assert!(!scored["scored"].as_array().unwrap().is_empty(), "{scored}");
    let retention = c.ok("store_retention", json!({"store": st}));
    assert_eq!(
        retention["verdicts"].as_array().unwrap().len(),
        3,
        "{retention}"
    );
    let advice = c.ok("store_advise", json!({"store": st, "into": "main"}));
    assert!(advice["advice"].is_object(), "{advice}");
    let roots = c.ok("store_roots", json!({"store": st, "into": "main"}));
    assert_eq!(roots["lineages"], json!(["default"]), "{roots}");

    let settled = c.ok("store_settle", json!({"store": st, "into": "main"}));
    assert_eq!(settled["dry_run"], true, "{settled}");
    let written: Vec<Value> = settled["lineages"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|l| l["written"].as_array().unwrap().clone())
        .collect();
    assert!(written.contains(&json!("s2")), "{settled}");
    assert!(
        !settled["lines"].as_array().unwrap().is_empty(),
        "{settled}"
    );
    let forgot = c.ok(
        "store_forget",
        json!({"store": st, "into": "main", "identities": ["s0"], "reason": "test"}),
    );
    assert_eq!(forgot["forgotten"], json!(["s0"]), "{forgot}");
    let pruned = c.ok("store_prune", json!({"store": st, "glob": "s2"}));
    assert_eq!(pruned["deleted"][0]["identity"], "s2", "{pruned}");
    assert_eq!(pruned["deleted"][0]["held"], false, "{pruned}");
    let e = c
        .call("store_prune", json!({"store": st}))
        .expect_err("neither glob nor all");
    assert!(e.contains("glob, or all"), "{e}");
    let e = c
        .call(
            "store_accept",
            json!({"store": st, "identities": ["s9"], "reason": "x"}),
        )
        .expect_err("nothing undecided");
    assert!(e.contains("s9"), "{e}");
    c.ok(
        "store_compact",
        json!({"store": st, "into": "main", "cutoff": "2030-01-01"}),
    );
    let set = c.ok(
        "store_lineage_set",
        json!({"store": st, "lineage": "other", "identities": ["s2"]}),
    );
    assert_eq!(
        set["changed"],
        json!([{"identity": "s2", "from": "default", "to": "other"}]),
        "{set}"
    );
    let unset = c.ok(
        "store_lineage_unset",
        json!({"store": st, "identities": ["s1"]}),
    );
    assert_eq!(unset["changed"][0]["identity"], "s1", "{unset}");
    let migrated = c.ok("store_migrate", json!({"store": st}));
    assert_eq!(migrated["snapshots_moved"], json!([]), "{migrated}");

    let e = c
        .call("store_list", json!({"store": "nowhere"}))
        .expect_err("no store");
    assert!(e.contains("nowhere ("), "{e}");
    assert_eq!(digest(&path), before, "a store tool wrote");
}

/// Spec 0564: a directory of the operator's pages, written under `dir`.
fn operator_dir(dir: &Dir, name: &str, pages: &[(&str, &[u8])]) -> String {
    let d = dir.0.join(name);
    std::fs::create_dir_all(&d).expect("mkdir");
    for (file, text) in pages {
        std::fs::write(d.join(file), text).expect("write");
    }
    d.to_str().expect("UTF-8").to_string()
}

/// Spec 0564 test plan 1: the operator's pages listed beside the server's,
/// read by page, section and link, as resources, in the instructions and
/// in `about`.
#[test]
fn guide_dir() {
    let dir = Dir::new("guide-dir");
    let ours = operator_dir(
        &dir,
        "ours",
        &[
            (
                "data.md",
                b"# Our data\n\n## What the big database lacks\n\nSee [narrowing](guide:recipes#7-narrowing-a-guess-further) and [tools](guide:tools).\n",
            ),
            ("notes.txt", b"not a page"),
        ],
    );
    let more = operator_dir(
        &dir,
        "more",
        &[(
            "tools.md",
            b"# Our tools\n\nBack to [data](guide:data#what-the-big-database-lacks).\n",
        )],
    );
    let args: Vec<String> = [
        "--root",
        &dir.path(""),
        "--guide-dir",
        &ours,
        "--guide-dir",
        &more,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut c = Client::start_with(&args, &std::env::temp_dir(), &[]);

    let list = c.ok("guide", json!({}));
    let pages: Vec<(&str, &str)> = list["pages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| (p["page"].as_str().unwrap(), p["source"].as_str().unwrap()))
        .collect();
    assert_eq!(
        pages,
        [
            ("agents", "server"),
            ("recipes", "server"),
            ("concepts", "server"),
            ("glossary", "server"),
            ("data", "operator"),
            ("tools", "operator")
        ]
    );
    assert_eq!(list["pages"][4]["dir"], json!(ours));
    assert_eq!(
        list["pages"][4]["sections"][0]["section"],
        "what-the-big-database-lacks"
    );

    let section = c.ok(
        "guide",
        json!({"page": "guide:data#what-the-big-database-lacks"}),
    );
    assert!(
        section["text"]
            .as_str()
            .unwrap()
            .starts_with("## What the big database lacks"),
        "{section}"
    );
    // A link from an operator's page into the server's, and back.
    let theirs = c.ok(
        "guide",
        json!({"page": "guide:recipes#7-narrowing-a-guess-further"}),
    );
    assert_eq!(theirs["truncated"], false);
    let back = c.ok("guide", json!({"page": "tools"}));
    assert!(
        back["text"].as_str().unwrap().contains("guide:data#"),
        "{back}"
    );

    let listed = c.request("resources/list", json!({}));
    let names: Vec<&str> = listed["result"]["resources"]
        .as_array()
        .unwrap()
        .iter()
        .map(|r| r["name"].as_str().unwrap())
        .collect();
    assert_eq!(names.len(), 6, "{listed}");
    let read = c.request(
        "resources/read",
        json!({"uri": "prototools-mcp://guide/data"}),
    );
    assert!(read["result"]["contents"][0]["text"]
        .as_str()
        .unwrap()
        .starts_with("# Our data"));

    let instructions = c.init["result"]["instructions"].as_str().unwrap();
    assert!(
        instructions.contains("This installation adds pages: data, tools (`guide` lists them)."),
        "{instructions}"
    );
    let about = c.ok("about", json!({}));
    assert_eq!(
        about["guide_dirs"],
        json!([{"path": ours, "pages": ["data"]}, {"path": more, "pages": ["tools"]}])
    );
}

/// Spec 0564 test plan 2: what stops the server at start, naming the file.
#[test]
fn guide_dir_refused() {
    let dir = Dir::new("guide-dir-refused");
    let big = vec![b'a'; (256 << 10) + 1];
    let cases: Vec<(Vec<String>, &str)> = vec![
        (
            vec![operator_dir(&dir, "clash", &[("agents.md", b"# Mine\n")])],
            "is the server's own",
        ),
        (
            vec![
                operator_dir(&dir, "one", &[("data.md", b"# One\n")]),
                operator_dir(&dir, "two", &[("data.md", b"# Two\n")]),
            ],
            "is also",
        ),
        (
            vec![operator_dir(&dir, "bin", &[("bad.md", b"\xff\xfe")])],
            "not UTF-8",
        ),
        (
            vec![operator_dir(&dir, "big", &[("big.md", &big)])],
            "past a page's",
        ),
        (vec![dir.path("no-such-dir")], "--guide-dir"),
    ];
    for (dirs, expected) in cases {
        let mut args = vec!["--root".to_string(), dir.path("")];
        for d in &dirs {
            args.push("--guide-dir".to_string());
            args.push(d.clone());
        }
        let out = server(&args, &std::env::temp_dir(), &[])
            .stdin(Stdio::null())
            .output()
            .expect("run the server");
        let err = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.code(), Some(1), "{dirs:?}: {err}");
        assert!(err.contains(expected), "{dirs:?}: {err}");
    }
}

/// Spec 0564 test plan 3: an empty directory and a broken link only warn.
#[test]
fn guide_dir_warns() {
    let dir = Dir::new("guide-dir-warns");
    let empty = operator_dir(&dir, "empty", &[]);
    let linked = operator_dir(
        &dir,
        "linked",
        &[(
            "data.md",
            b"# Data\n\nSee [x](guide:nowhere) and [y](guide:recipes#no-such).\n",
        )],
    );
    let args: Vec<String> = [
        "--root",
        &dir.path(""),
        "--guide-dir",
        &empty,
        "--guide-dir",
        &linked,
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    let mut child = server(&args, &std::env::temp_dir(), &[])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("start the server");
    // Closing stdin ends the session: the server started, then exits.
    drop(child.stdin.take());
    let out = child.wait_with_output().expect("wait");
    let err = String::from_utf8_lossy(&out.stderr);
    assert!(err.contains("no *.md page in it"), "{err}");
    assert!(err.contains("page data: guide:nowhere: no page"), "{err}");
    assert!(
        err.contains("page data: guide:recipes#no-such: no section"),
        "{err}"
    );
}
