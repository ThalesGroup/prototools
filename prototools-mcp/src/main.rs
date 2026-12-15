// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! prototools-mcp: an MCP server for agents (spec 0543), over stdio.
//!
//! The protocol is rmcp's (G5). The work is the engines', each on a thread
//! of its own: the databases' engine, and the long tools' (spec 0555 D3);
//! a call is handed to one and awaited with its deadline (S9), so the
//! protocol side stays responsive.

mod args;
mod engine;
mod fence;
mod guide;
mod long;
mod stores;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::Duration;

use clap::{CommandFactory, FromArgMatches, Parser};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{
    CallToolResult, ContentBlock, Implementation, ListResourcesResult, PaginatedRequestParams,
    ReadResourceRequestParams, ReadResourceResponse, ReadResourceResult, Resource,
    ResourceContents, ServerCapabilities, ServerConfig,
};
use rmcp::service::RequestContext;
use rmcp::RoleServer;
use rmcp::{tool, tool_handler, tool_router, ErrorData, ServerHandler, ServiceExt};
use serde_json::Value;
use tokio::sync::oneshot;

use crate::args::*;
use crate::engine::{Config, Engine};
use crate::long::LongEngine;

/// An MCP server for agents reverse-engineering protobuf in binaries:
/// guess a blob's type, decode it, describe a type, map an ELF address to
/// file bytes, and list the nodes another type fits better. It speaks MCP
/// over stdio; an MCP client starts it.
#[derive(Parser)]
#[command(name = "prototools-mcp", version)]
struct Cli {
    /// The database a call without `db` uses until use_db chooses another:
    /// a catalog entry's name, a descriptor set with its scoring graph, as
    /// protoback builds one, or a directory as `protoback --db-out` writes
    /// it. Else PROTOTOOLS_DB, then PROTOTEXT_DESCRIPTOR_SET; without any,
    /// none when a catalog is given, else the built-in well-known types.
    #[arg(short = 'd', long = "db", env = prototools_complete::db::ENV, value_name = "FILE")]
    descriptor_set: Option<PathBuf>,

    /// The catalog of databases: a TOML file of `[db.NAME]` tables, each
    /// with a `path` (relative to the file's directory) and an optional
    /// one-line `description`. A call's `db`, use_db and --db take its
    /// names.
    #[arg(long = "catalog", env = prototools_complete::catalog::ENV, value_name = "FILE")]
    catalog: Option<PathBuf>,

    /// Former spelling of --db.
    #[arg(long = "descriptor-set", hide = true, value_name = "FILE")]
    descriptor_set_old: Option<PathBuf>,

    /// A directory the server may read files from, repeatable; the
    /// working directory when none is given. A relative one is relative to
    /// the working directory. Paths outside are refused, symlinks followed.
    #[arg(long = "root", value_name = "DIR")]
    roots: Vec<PathBuf>,

    /// The largest blob read, in bytes.
    #[arg(long = "max-blob", value_name = "BYTES", default_value_t = 64 << 20)]
    max_blob: u64,

    /// The largest result, in bytes of JSON; past it, lists are cut and
    /// say so, and decode and findings continue with a cursor.
    #[arg(long = "max-result", value_name = "BYTES", default_value_t = 64 << 10)]
    max_result: usize,

    /// Seconds a call may take, but for the long tools'.
    #[arg(long = "deadline", value_name = "SECONDS", default_value_t = 10)]
    deadline: u64,

    /// Seconds a call of scan, hints or a store tool may take. These run on
    /// a thread of their own, one at a time, so that none holds the other
    /// tools' calls.
    #[arg(long = "long-deadline", value_name = "SECONDS", default_value_t = 300)]
    long_deadline: u64,

    /// List the store tools too: read a seriation store under the roots,
    /// and preview what a command would change in it. Without it, they are
    /// not offered, and cost no context.
    #[arg(long = "stores")]
    stores: bool,

    /// A directory of the operator's pages, repeatable: every `*.md` file
    /// directly in it is a page `guide` serves beside the server's own,
    /// named after its file. Read at start; a page that can't be read, or
    /// a name taken twice, stops the server.
    #[arg(long = "guide-dir", env = "PROTOTOOLS_GUIDE_DIR", value_name = "DIR")]
    guide_dirs: Vec<PathBuf>,

    /// Threads for findings' sweep; every available CPU by default.
    #[arg(long = "jobs", short = 'j', value_name = "N")]
    jobs: Option<usize>,
}

/// One call for the engine.
enum Call {
    GuessType(GuessType),
    Decode(Decode),
    ShowType(ShowType),
    AddressRange(AddressRange),
    Findings(Findings),
    UseDb(UseDb),
    ScoreType(ScoreType),
    IsCanonical(IsCanonical),
    About,
}

/// One call for the long tools' engine (spec 0555 D3).
enum LongCall {
    Scan(Scan),
    Hints(Hints),
    StoreList(StoreList),
    StoreLineageList(StoreLineageList),
    StoreScore(StoreScore),
    StoreRetention(StoreRetention),
    StoreAdvise(StoreAdvise),
    StoreRoots(StoreRoots),
    StoreSettle(StoreSettle),
    StoreForget(StoreForget),
    StorePrune(StorePrune),
    StoreAccept(StoreAccept),
    StoreCompact(StoreCompact),
    StoreLineageSet(StoreLineageSet),
    StoreLineageUnset(StoreLineageUnset),
    StoreMigrate(StoreMigrate),
}

type Reply = oneshot::Sender<Result<Value, String>>;
type Job = (Call, Reply);
type LongJob = (LongCall, Reply);

#[derive(Clone)]
struct Server {
    jobs: mpsc::Sender<Job>,
    long_jobs: mpsc::Sender<LongJob>,
    deadline: Duration,
    long_deadline: Duration,
    max_result: usize,
    /// The pages `guide` serves (specs 0562, 0564).
    guide: std::sync::Arc<guide::Pages>,
    tool_router: ToolRouter<Server>,
}

#[tool_router]
impl Server {
    /// Spec 0543 S4.
    #[tool(
        description = "Guess a protobuf blob's message type: candidates with their scores and counters, best first. The verdict is clear (one best type), ambiguous (`tied` types share the top score) or none (nothing fits). The result names the database that answered."
    )]
    async fn guess_type(
        &self,
        Parameters(a): Parameters<GuessType>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self.call("guess_type", Call::GuessType(a)).await)
    }

    /// Spec 0543 S5.
    #[tool(
        description = "Decode a protobuf blob as a type (guessed when not given), as a flat list of fields in document order, each with its path of field numbers, name, type, byte offsets and value. A bytes value gives its first bytes in hex and, for a file, its place as FILE@START..END for another call. Large messages continue with `cursor`; `field` decodes one field only."
    )]
    async fn decode(&self, Parameters(a): Parameters<Decode>) -> Result<CallToolResult, ErrorData> {
        Ok(self.call("decode", Call::Decode(a)).await)
    }

    /// Spec 0543 S6.
    #[tool(
        description = "Describe a message or enum type of the database: its fields or values, nested types, the extensions this database knows (with their files), and the types it uses, beyond the first level by name and field count. A short name matching several types returns their full names."
    )]
    async fn show_type(
        &self,
        Parameters(a): Parameters<ShowType>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self.call("show_type", Call::ShowType(a)).await)
    }

    /// Spec 0543 S8, 0547 S8-S10.
    #[tool(
        description = "Map ELF virtual addresses (`vaddr` and `len`, or many as `ranges`) to the file bytes holding them, as FILE@START..END for guess_type, decode and findings. These are the bytes on disk, not as loaded, relocated or patched: pass those as hex instead. On disk, a pointer relocated with RELR holds its link-time address and converts as it is; a RELA slot is zero, its address being the relocation's addend."
    )]
    async fn address_range(
        &self,
        Parameters(a): Parameters<AddressRange>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self.call("address_range", Call::AddressRange(a)).await)
    }

    /// Spec 0543 S15, 0547 S4-S6.
    #[tool(
        description = "List the nodes of a decoded message that another type fits better (mismatch: an unknown field or bytes holding a message, say) or as well (tie), each with its path for decode's `field`, its bytes, and the best types. Each node is scored against every type, so this costs more than decode; `max_nodes` and `cursor` pace it. `min_len` sweeps only nodes that large, so that the budget goes to them; `kind` lists only mismatches or ties, every node still scored."
    )]
    async fn findings(
        &self,
        Parameters(a): Parameters<Findings>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self.call("findings", Call::Findings(a)).await)
    }

    /// Spec 0554 S6.
    #[tool(
        description = "Choose the database calls without `db` use from now on: a catalog entry's name, or a path under the roots. It is loaded now, so a wrong one fails here, naming the value given, the absolute path and the root, and the answer says whether its scoring graph is there. A failure keeps the previous choice."
    )]
    async fn use_db(&self, Parameters(a): Parameters<UseDb>) -> Result<CallToolResult, ErrorData> {
        Ok(self.call("use_db", Call::UseDb(a)).await)
    }

    /// Spec 0554 S7.
    #[tool(
        description = "Say what the server sees: its roots, the catalog of databases with each entry's status, the database calls without `db` use and where that choice came from, the databases loaded, and the server's version. It loads nothing."
    )]
    async fn about(&self) -> Result<CallToolResult, ErrorData> {
        Ok(self.call("about", Call::About).await)
    }

    /// Spec 0562 S3.
    #[tool(
        description = "How to use these tools, from the server's own guide, at its version: with no argument, the pages (agents: which tool for which question, outcomes, pitfalls; recipes: worked sequences of calls; concepts; glossary) and their sections; with `page`, and optionally `section`, that text in Markdown. A long page continues with `cursor`. Links in the pages read guide:PAGE#SECTION, which `page` takes as it is."
    )]
    async fn guide(&self, Parameters(a): Parameters<Guide>) -> Result<CallToolResult, ErrorData> {
        Ok(match guide::answer(&a, &self.guide, self.max_result) {
            Ok(value) => CallToolResult::success(vec![ContentBlock::text(value.to_string())]),
            Err(e) => failed(format!("guide: {e}")),
        })
    }

    /// Spec 0555 S2.
    #[tool(
        description = "Score a protobuf blob against one type, as `prototext score`: the score and its counters (matched, unknown, out of range, non-canonical, mismatches, truncated, packing), or `vetoed` when the type can't hold it. guess_type ranks every type; this answers for the one named."
    )]
    async fn score_type(
        &self,
        Parameters(a): Parameters<ScoreType>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self.call("score_type", Call::ScoreType(a)).await)
    }

    /// Spec 0555 S3.
    #[tool(
        description = "Say whether a protobuf blob is canonically encoded, as `prototext is-canonical`: `canonical`, and each kind of anomaly found with its count (overhanging bytes, out-of-range field numbers, truncation, wire and schema type mismatches, ...). The type is the one given, else a clear guess, else none: the wire anomalies need no schema."
    )]
    async fn is_canonical(
        &self,
        Parameters(a): Parameters<IsCanonical>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self.call("is_canonical", Call::IsCanonical(a)).await)
    }

    /// Spec 0555 S1.
    #[tool(
        description = "Find the protobuf descriptors (FileDescriptorProto) embedded in a binary, as protoscan: each one's file name and its place, FILE@ORIGIN, which guess_type, decode and findings take back. With `inflate`, also inside zip, gzip and zstd members, Java class files and Python modules, with the members read and those skipped. A whole file of any size; this runs beside the other tools, under the long deadline."
    )]
    async fn scan(&self, Parameters(a): Parameters<Scan>) -> Result<CallToolResult, ErrorData> {
        Ok(self.long_call("scan", LongCall::Scan(a)).await)
    }

    /// Spec 0555 S4.
    #[tool(
        description = "Say what each executable tells about where its descriptors come from, as `git seriate-fdp hints` (experimental): for Go, the generated .pb.go paths (module and version), the Go package registering each .proto, and the old generators' descriptor variables; for C++, the .proto files whose descriptor tables it holds and the generated .pb.cc files. One object per file; `go` or `cpp` is null when none is found."
    )]
    async fn hints(&self, Parameters(a): Parameters<Hints>) -> Result<CallToolResult, ErrorData> {
        Ok(self.long_call("hints", LongCall::Hints(a)).await)
    }
}

/// The store tools (spec 0555 S5-S7), listed only with `--stores` (D2).
#[tool_router(router = store_router)]
impl Server {
    /// Spec 0555 S5-S7.
    #[tool(
        description = "List a seriation store's snapshots, as `git seriate-fdp list`, or with `record_only` those whose items were dropped."
    )]
    async fn store_list(
        &self,
        Parameters(a): Parameters<StoreList>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self.long_call("store_list", LongCall::StoreList(a)).await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "List the lineage statements in force in a store, each snapshot's identity and lineage, as `git seriate-fdp lineage list`; `lineage` keeps one."
    )]
    async fn store_lineage_list(
        &self,
        Parameters(a): Parameters<StoreLineageList>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self
            .long_call("store_lineage_list", LongCall::StoreLineageList(a))
            .await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "Score a store's order, as `git seriate-fdp score`: per lineage of the history (or for the snapshots given, in that order), the edge and interleaving scores, tau, and the comparisons made. Nothing is written."
    )]
    async fn store_score(
        &self,
        Parameters(a): Parameters<StoreScore>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self.long_call("store_score", LongCall::StoreScore(a)).await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "Say which snapshots of a store keep source-only options and which strip them, as `git seriate-fdp retention --states`: each snapshot's state (keeps, strips, unknown), lineage, twins, traces and first evidence. Only `keeps` is stable as the store grows."
    )]
    async fn store_retention(
        &self,
        Parameters(a): Parameters<StoreRetention>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self
            .long_call("store_retention", LongCall::StoreRetention(a))
            .await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "Advise on a store, as `git seriate-fdp advise --json`: the problems found, the fixups proposed and the producers. With `check_dir`, say instead whether the fixups.yaml and STATUS.md there are stale."
    )]
    async fn store_advise(
        &self,
        Parameters(a): Parameters<StoreAdvise>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self
            .long_call("store_advise", LongCall::StoreAdvise(a))
            .await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "Say which lineages of a store's history `git seriate-fdp roots` would combine, in order, and which it leaves out with their tips' numbers of files. No directory is written."
    )]
    async fn store_roots(
        &self,
        Parameters(a): Parameters<StoreRoots>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self.long_call("store_roots", LongCall::StoreRoots(a)).await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "Preview `git seriate-fdp settle --dry-run` on a store: per lineage, the order the sort returns, the snapshots it would write and the commits it would replay, the moves between lineages, and the command line's report. Nothing is written; this can take minutes on a large store."
    )]
    async fn store_settle(
        &self,
        Parameters(a): Parameters<StoreSettle>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self
            .long_call("store_settle", LongCall::StoreSettle(a))
            .await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "Preview `git seriate-fdp forget --dry-run`: the snapshots it would forget, those it would delete, the lineages it would empty and rewrite, and the record keeping them. Nothing is written."
    )]
    async fn store_forget(
        &self,
        Parameters(a): Parameters<StoreForget>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self
            .long_call("store_forget", LongCall::StoreForget(a))
            .await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "Preview `git seriate-fdp prune --dry-run`: the snapshots a glob (or `all`) would delete, each said held by a history or not, and the raw forms lost. Nothing is deleted."
    )]
    async fn store_prune(
        &self,
        Parameters(a): Parameters<StorePrune>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self.long_call("store_prune", LongCall::StorePrune(a)).await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "Preview `git seriate-fdp accept --dry-run`: the undecided snapshots the identities or globs name, each with the commit that would be accepted. Nothing is recorded."
    )]
    async fn store_accept(
        &self,
        Parameters(a): Parameters<StoreAccept>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self
            .long_call("store_accept", LongCall::StoreAccept(a))
            .await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "Preview `git seriate-fdp compact --dry-run`: per lineage, the commits older than the cutoff it would drop, reduce, convert or mark, and the snapshots it would delete. Nothing is written."
    )]
    async fn store_compact(
        &self,
        Parameters(a): Parameters<StoreCompact>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self
            .long_call("store_compact", LongCall::StoreCompact(a))
            .await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "Preview `git seriate-fdp lineage set --dry-run`: which snapshots would change lineage, from what to what, and which are already stated so. Nothing is recorded."
    )]
    async fn store_lineage_set(
        &self,
        Parameters(a): Parameters<StoreLineageSet>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self
            .long_call("store_lineage_set", LongCall::StoreLineageSet(a))
            .await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "Preview `git seriate-fdp lineage unset --dry-run`: which snapshots would go back to the default lineage. Nothing is recorded."
    )]
    async fn store_lineage_unset(
        &self,
        Parameters(a): Parameters<StoreLineageUnset>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self
            .long_call("store_lineage_unset", LongCall::StoreLineageUnset(a))
            .await)
    }

    /// Spec 0555 S5-S7.
    #[tool(
        description = "Preview `git seriate-fdp migrate --dry-run`: the snapshots of the former layout it would move, and with `history`, the branch it would write. Nothing is written."
    )]
    async fn store_migrate(
        &self,
        Parameters(a): Parameters<StoreMigrate>,
    ) -> Result<CallToolResult, ErrorData> {
        Ok(self
            .long_call("store_migrate", LongCall::StoreMigrate(a))
            .await)
    }
}

impl Server {
    /// Hands `call` to the databases' engine and waits for it, at most the
    /// deadline.
    async fn call(&self, tool: &str, call: Call) -> CallToolResult {
        let (tx, rx) = oneshot::channel();
        if self.jobs.send((call, tx)).is_err() {
            return failed("the engine has stopped".to_string());
        }
        self.wait(tool, rx, self.deadline).await
    }

    /// Hands `call` to the long tools' engine (spec 0555 D3) and waits for
    /// it, at most the long deadline.
    async fn long_call(&self, tool: &str, call: LongCall) -> CallToolResult {
        let (tx, rx) = oneshot::channel();
        if self.long_jobs.send((call, tx)).is_err() {
            return failed("the engine has stopped".to_string());
        }
        self.wait(tool, rx, self.long_deadline).await
    }

    async fn wait(
        &self,
        tool: &str,
        rx: oneshot::Receiver<Result<Value, String>>,
        deadline: Duration,
    ) -> CallToolResult {
        match tokio::time::timeout(deadline, rx).await {
            Ok(Ok(Ok(value))) => CallToolResult::success(vec![ContentBlock::text(
                bounded(value, self.max_result).to_string(),
            )]),
            Ok(Ok(Err(e))) => failed(format!("{tool}: {e}")),
            Ok(Err(_)) => failed(format!("{tool}: the engine stopped during the call")),
            Err(_) => failed(format!(
                "{tool}: past the deadline of {} s; the server finishes it before the next call",
                deadline.as_secs()
            )),
        }
    }
}

fn failed(message: String) -> CallToolResult {
    CallToolResult::error(vec![ContentBlock::text(message)])
}

/// S9: a result over `max` bytes of JSON has its longest lists halved
/// until it fits, each cut saying how many it left out.
fn bounded(mut value: Value, max: usize) -> Value {
    while value.to_string().len() > max {
        let Some(obj) = value.as_object_mut() else {
            break;
        };
        let longest = obj
            .iter()
            .filter_map(|(k, v)| v.as_array().map(|a| (k.clone(), a.len())))
            .filter(|(_, n)| *n > 1)
            .max_by_key(|(_, n)| *n);
        let Some((key, n)) = longest else { break };
        let keep = n / 2;
        if let Some(Value::Array(a)) = obj.get_mut(&key) {
            a.truncate(keep);
        }
        let omitted = format!("{key}_omitted");
        let before = obj.get(&omitted).and_then(Value::as_u64).unwrap_or(0);
        obj.insert(omitted, Value::from(before + (n - keep) as u64));
    }
    value
}

#[tool_handler(router = self.tool_router)]
impl ServerHandler for Server {
    fn get_info(&self) -> ServerConfig {
        ServerConfig::new(
            ServerCapabilities::builder()
                .enable_tools()
                .enable_resources()
                .build(),
        )
        .with_server_info(Implementation::new(
            env!("CARGO_PKG_NAME"),
            env!("CARGO_PKG_VERSION"),
        ))
        .with_instructions(instructions(&self.guide))
    }

    /// Spec 0562 S4: the guide's pages, as resources.
    async fn list_resources(
        &self,
        _request: Option<PaginatedRequestParams>,
        _context: RequestContext<RoleServer>,
    ) -> Result<ListResourcesResult, ErrorData> {
        Ok(ListResourcesResult::with_all_items(
            self.guide
                .0
                .iter()
                .map(|p| {
                    let r = Resource::new(format!("{RESOURCE}{}", p.name), p.name.as_str())
                        .with_mime_type("text/markdown")
                        .with_size(p.text.len() as u64);
                    match &p.dir {
                        Some(d) => {
                            r.with_description(format!("the operator's page, from {}", d.display()))
                        }
                        None => r,
                    }
                })
                .collect(),
        ))
    }

    async fn read_resource(
        &self,
        request: ReadResourceRequestParams,
        _context: RequestContext<RoleServer>,
    ) -> Result<ReadResourceResponse, ErrorData> {
        let page = request
            .uri
            .strip_prefix(RESOURCE)
            .and_then(|name| self.guide.0.iter().find(|p| p.name == name));
        match page {
            Some(p) => Ok(ReadResourceResult::new(vec![ResourceContents::text(
                p.text.as_str(),
                request.uri.clone(),
            )
            .with_mime_type("text/markdown")])
            .into()),
            None => Err(ErrorData::resource_not_found(
                format!("no resource {}", request.uri),
                None,
            )),
        }
    }
}

/// The instructions, with the operator's pages named when there are some
/// (spec 0564 S5).
fn instructions(pages: &guide::Pages) -> String {
    let added = pages.operators();
    if added.is_empty() {
        return INSTRUCTIONS.to_string();
    }
    let (first, rest) = INSTRUCTIONS
        .split_once(". ")
        .expect("the instructions' first sentence");
    format!(
        "{first}. This installation adds pages: {} (`guide` lists them). {rest}",
        added.join(", ")
    )
}

/// The guide's pages as resources (spec 0562 S4): this, then the page's
/// name.
const RESOURCE: &str = "prototools-mcp://guide/";

/// An engine's loop: one call at a time, a panic reported as a failed
/// call (S10), the server kept running.
fn serve<C>(jobs: mpsc::Receiver<(C, Reply)>, mut run: impl FnMut(C) -> Result<Value, String>) {
    for (call, reply) in jobs {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| run(call)))
            .unwrap_or_else(|panic| {
                let what = panic
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                    .unwrap_or_default();
                Err(format!("internal error: {what}"))
            });
        // The caller may have given up at its deadline.
        let _ = reply.send(result);
    }
}

fn serve_calls(mut engine: Engine, jobs: mpsc::Receiver<Job>) {
    serve(jobs, |call| match call {
        Call::GuessType(a) => engine.guess_type(a),
        Call::Decode(a) => engine.decode(a),
        Call::ShowType(a) => engine.show_type(a),
        Call::AddressRange(a) => engine.address_range(a),
        Call::Findings(a) => engine.findings(a),
        Call::UseDb(a) => engine.use_db(a),
        Call::ScoreType(a) => engine.score_type(a),
        Call::IsCanonical(a) => engine.is_canonical(a),
        Call::About => Ok(engine.about()),
    });
}

fn serve_long_calls(engine: LongEngine, jobs: mpsc::Receiver<LongJob>) {
    serve(jobs, |call| match call {
        LongCall::Scan(a) => engine.scan(a),
        LongCall::Hints(a) => engine.hints(a),
        LongCall::StoreList(a) => engine.store_list(a),
        LongCall::StoreLineageList(a) => engine.store_lineage_list(a),
        LongCall::StoreScore(a) => engine.store_score(a),
        LongCall::StoreRetention(a) => engine.store_retention(a),
        LongCall::StoreAdvise(a) => engine.store_advise(a),
        LongCall::StoreRoots(a) => engine.store_roots(a),
        LongCall::StoreSettle(a) => engine.store_settle(a),
        LongCall::StoreForget(a) => engine.store_forget(a),
        LongCall::StorePrune(a) => engine.store_prune(a),
        LongCall::StoreAccept(a) => engine.store_accept(a),
        LongCall::StoreCompact(a) => engine.store_compact(a),
        LongCall::StoreLineageSet(a) => engine.store_lineage_set(a),
        LongCall::StoreLineageUnset(a) => engine.store_lineage_unset(a),
        LongCall::StoreMigrate(a) => engine.store_migrate(a),
    });
}

/// What every tool's result means (spec 0553 F45, F46), said once for all
/// tools, whose descriptions keep to three sentences (spec 0543 S11).
const INSTRUCTIONS: &str = "Call `guide` for how to use these tools: which tool \
    answers which question, recipes, and the traps. \
    Paths are relative to the server's first root. A call \
    without `db` uses the session's database: the one use_db chose, else the \
    operator's; with a catalog and neither, it fails, listing the catalog, and \
    `about` shows which it is. `db` (a catalog entry's name, or a path) names \
    another for one call. A call fails (isError) when \
    it can't answer the question asked: a path outside the roots, no such type, \
    one address that doesn't map. A partial answer is a result that says what \
    is missing: `omitted`, `cut`, a `cursor` to continue, a verdict `none`, or, \
    in a batch, an `error` in that entry's place. A call past the server's \
    deadline fails, but its work still finishes before the next call starts. \
    scan, hints and the store tools run beside the others, under a longer \
    deadline.";

/// The man page's extras (spec 0556 S6), which the manual's reference page
/// is made from too.
const MAN_EXTRAS: &str = include_str!("../man/prototools-mcp.md");

fn main() -> ExitCode {
    // Before the arguments are parsed, so that none is needed.
    prototools_complete::manual::generate_and_exit_if_requested("PROTOTOOLS_MCP_GEN_MAN", || {
        vec![(
            "prototools-mcp".to_string(),
            prototools_complete::manual::roff_page(Cli::command(), "prototools-mcp", MAN_EXTRAS),
        )]
    });
    let matches = Cli::command().get_matches();
    let cli = Cli::from_arg_matches(&matches).unwrap_or_else(|e| e.exit());
    let catalog = match &cli.catalog {
        Some(file) => match prototools_complete::catalog::Catalog::load(file) {
            Ok(c) => Some(c),
            Err(e) => {
                eprintln!("prototools-mcp: {e}");
                return ExitCode::FAILURE;
            }
        },
        None => None,
    };
    let default = prototools_complete::db::resolve_in(
        "prototools-mcp",
        &matches,
        "descriptor_set",
        &[("descriptor_set_old", "--descriptor-set")],
        catalog.as_ref(),
    );
    let (roots, roots_source) = if cli.roots.is_empty() {
        (vec![PathBuf::from(".")], "working directory")
    } else {
        (cli.roots, "--root")
    };
    let threads = cli.jobs.unwrap_or_else(|| {
        std::thread::available_parallelism()
            .map(|n| n.get())
            .unwrap_or(1)
    });
    let fence = match fence::Fence::new(&roots, cli.max_blob) {
        Ok(f) => f,
        Err(e) => {
            eprintln!("prototools-mcp: {e}");
            return ExitCode::FAILURE;
        }
    };
    let pages = match guide::Pages::load(&cli.guide_dirs) {
        Ok((pages, warnings)) => {
            for w in warnings {
                eprintln!("prototools-mcp: warning: {w}");
            }
            pages
        }
        Err(e) => {
            eprintln!("prototools-mcp: {e}");
            return ExitCode::FAILURE;
        }
    };
    let guide_dirs = cli
        .guide_dirs
        .iter()
        .map(|d| {
            let names = pages
                .0
                .iter()
                .filter(|p| p.dir.as_ref() == Some(d))
                .map(|p| p.name.clone())
                .collect();
            (d.clone(), names)
        })
        .collect();
    let long_engine = LongEngine {
        fence: fence.clone(),
    };
    let engine = match Engine::new(Config {
        default,
        catalog,
        fence,
        roots_source,
        stores: cli.stores,
        long_deadline: Duration::from_secs(cli.long_deadline),
        max_result: cli.max_result,
        deadline: Duration::from_secs(cli.deadline),
        threads,
        guide: guide_dirs,
    }) {
        Ok(e) => e,
        Err(e) => {
            eprintln!("prototools-mcp: {e}");
            return ExitCode::FAILURE;
        }
    };
    let (tx, rx) = mpsc::channel();
    // The engine scores on this thread too: the scoring walk's stack.
    let worker = std::thread::Builder::new()
        .name("engine".to_string())
        .stack_size(prototools_findings::SCORING_THREAD_STACK_SIZE)
        .spawn(move || serve_calls(engine, rx));
    if let Err(e) = worker {
        eprintln!("prototools-mcp: {e}");
        return ExitCode::FAILURE;
    }
    let (long_tx, long_rx) = mpsc::channel();
    let long_worker = std::thread::Builder::new()
        .name("long".to_string())
        .spawn(move || serve_long_calls(long_engine, long_rx));
    if let Err(e) = long_worker {
        eprintln!("prototools-mcp: {e}");
        return ExitCode::FAILURE;
    }

    let runtime = match tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => {
            eprintln!("prototools-mcp: {e}");
            return ExitCode::FAILURE;
        }
    };
    let server = Server {
        jobs: tx,
        long_jobs: long_tx,
        deadline: Duration::from_secs(cli.deadline),
        long_deadline: Duration::from_secs(cli.long_deadline),
        max_result: cli.max_result,
        guide: std::sync::Arc::new(pages),
        tool_router: {
            let mut router = Server::tool_router();
            if cli.stores {
                router.merge(Server::store_router());
            }
            router
        },
    };
    let served = runtime.block_on(async {
        let running = server.serve(rmcp::transport::stdio()).await?;
        running.waiting().await?;
        Ok::<(), Box<dyn std::error::Error>>(())
    });
    match served {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("prototools-mcp: {e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod inventory {

    /// The reference page against its committed copy, and the extras'
    /// examples against the parser (spec 0556 S7).
    #[test]
    fn reference() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/manual/reference/prototools-mcp.md");
        let page = prototools_complete::manual::markdown_page(
            <super::Cli as clap::CommandFactory>::command(),
            super::MAN_EXTRAS,
        );
        prototools_complete::manual::check(&page, &path);
        prototools_complete::manual::check_examples(
            <super::Cli as clap::CommandFactory>::command(),
            super::MAN_EXTRAS,
        );
    }
    /// The command line against its committed inventory (spec 0552 S1).
    #[test]
    fn inventory() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../docs/manual/inventory/prototools-mcp.md");
        prototools_complete::inventory::check(
            <super::Cli as clap::CommandFactory>::command(),
            &path,
        );
    }

    /// The help keeps spec 0553 C6.
    #[test]
    fn help_lint() {
        prototools_complete::inventory::assert_lint_clean(
            <super::Cli as clap::CommandFactory>::command(),
        );
    }
}

/// The entry templates (spec 0558): the three forms agree, and every
/// variant parses with the server's own options.
#[cfg(test)]
mod templates {
    use clap::{CommandFactory, Parser};
    use serde_json::{json, Value};

    const JSON: &str = include_str!("../agents/prototools-mcp.json");
    const JSONC: &str = include_str!("../agents/prototools-mcp.jsonc");
    const TOML: &str = include_str!("../agents/prototools-mcp.toml");

    /// A file's text without its comment lines.
    fn uncommented(text: &str, mark: &str) -> String {
        text.lines()
            .filter(|l| !l.trim_start().starts_with(mark))
            .map(|l| format!("{l}\n"))
            .collect()
    }

    fn toml_value(text: &str) -> Value {
        let t: toml::Table = text.parse().unwrap_or_else(|e| panic!("TOML: {e}"));
        serde_json::to_value(t).expect("TOML as JSON")
    }

    /// The variants of a commented form, as S2 writes them: a comment line
    /// `variant NAME: WHEN`, then the commented field on the next line.
    fn variants(text: &str, mark: &str, field: impl Fn(&str) -> Value) -> Vec<(String, Value)> {
        let lines: Vec<&str> = text.lines().collect();
        let mut out = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let Some(rest) = line.trim_start().strip_prefix(mark) else {
                continue;
            };
            let Some(head) = rest.trim().strip_prefix("variant ") else {
                continue;
            };
            let (name, when) = head.split_once(": ").expect("variant NAME: WHEN");
            assert!(!when.trim().is_empty(), "{name}: say when to use it");
            let next = lines.get(i + 1).expect("the variant's field");
            let body = next
                .trim_start()
                .strip_prefix(mark)
                .unwrap_or_else(|| panic!("{name}: its field, commented, on the next line"));
            out.push((name.to_string(), field(body.trim())));
        }
        out
    }

    fn jsonc_variants() -> Vec<(String, Value)> {
        variants(JSONC, "//", |f| {
            serde_json::from_str(&format!("{{{f}}}")).unwrap_or_else(|e| panic!("{f}: {e}"))
        })
    }

    fn toml_variants() -> Vec<(String, Value)> {
        variants(TOML, "#", toml_value)
    }

    /// Test plan 1.
    #[test]
    fn templates_agree() {
        let strict: Value = serde_json::from_str(JSON).expect("strict JSON");
        assert_eq!(
            strict,
            json!({"command": "prototools-mcp", "args": ["--root", "."]})
        );
        let commented: Value =
            serde_json::from_str(&uncommented(JSONC, "//")).expect("the commented JSON");
        assert_eq!(commented, strict);
        assert_eq!(toml_value(TOML), strict);
    }

    /// Test plan 2.
    #[test]
    fn variants_agree() {
        let jsonc = jsonc_variants();
        assert_eq!(jsonc.len(), 6, "{jsonc:?}");
        assert_eq!(jsonc, toml_variants());
    }

    /// Test plan 3.
    #[test]
    fn variants_parse() {
        let strict: Value = serde_json::from_str(JSON).unwrap();
        assert!(!strict["command"].as_str().unwrap().contains('/'));
        let read: Vec<String> = super::Cli::command()
            .get_arguments()
            .filter_map(|a| a.get_env())
            .map(|e| e.to_string_lossy().into_owned())
            .collect();
        let mut fields = vec![strict];
        fields.extend(jsonc_variants().into_iter().map(|(_, v)| v));
        for v in fields {
            if let Some(args) = v.get("args") {
                let argv = std::iter::once("prototools-mcp".to_string()).chain(
                    args.as_array()
                        .unwrap()
                        .iter()
                        .map(|a| a.as_str().unwrap().to_string()),
                );
                if let Err(e) = super::Cli::try_parse_from(argv) {
                    panic!("{args}: {e}");
                }
            }
            if let Some(env) = v.get("env") {
                for name in env.as_object().unwrap().keys() {
                    assert!(
                        read.contains(name),
                        "{name}: not read by the server ({read:?})"
                    );
                }
            }
        }
    }

    #[test]
    fn a_variant_without_its_field_is_refused() {
        let broken = "// variant x: when\n\"args\": []\n";
        let r = std::panic::catch_unwind(|| variants(broken, "//", |_| Value::Null));
        assert!(r.is_err());
    }
}
