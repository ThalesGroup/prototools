// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! prototools-mcp: an MCP server for agents (spec 0543), over stdio.
//!
//! The protocol is rmcp's (G5). The work is the engine's, on a thread of
//! its own that owns the databases; a call is handed to it and awaited
//! with a deadline (S9), so the protocol side stays responsive.

mod args;
mod engine;

use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::mpsc;
use std::time::Duration;

use clap::{CommandFactory, FromArgMatches, Parser};
use rmcp::handler::server::router::tool::ToolRouter;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ContentBlock, Implementation, ServerCapabilities, ServerConfig};
use rmcp::{tool, tool_handler, tool_router, ErrorData, ServerHandler, ServiceExt};
use serde_json::Value;
use tokio::sync::oneshot;

use crate::args::*;
use crate::engine::{Config, Engine};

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

    /// Seconds a call may take.
    #[arg(long = "deadline", value_name = "SECONDS", default_value_t = 10)]
    deadline: u64,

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
    About,
}

type Job = (Call, oneshot::Sender<Result<Value, String>>);

#[derive(Clone)]
struct Server {
    jobs: mpsc::Sender<Job>,
    deadline: Duration,
    max_result: usize,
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
}

impl Server {
    /// Hands `call` to the engine and waits for it, at most the deadline.
    async fn call(&self, tool: &str, call: Call) -> CallToolResult {
        let (tx, rx) = oneshot::channel();
        if self.jobs.send((call, tx)).is_err() {
            return failed("the engine has stopped".to_string());
        }
        match tokio::time::timeout(self.deadline, rx).await {
            Ok(Ok(Ok(value))) => CallToolResult::success(vec![ContentBlock::text(
                bounded(value, self.max_result).to_string(),
            )]),
            Ok(Ok(Err(e))) => failed(format!("{tool}: {e}")),
            Ok(Err(_)) => failed(format!("{tool}: the engine stopped during the call")),
            Err(_) => failed(format!(
                "{tool}: past the deadline of {} s; the server finishes it before the next call",
                self.deadline.as_secs()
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
        ServerConfig::new(ServerCapabilities::builder().enable_tools().build())
            .with_server_info(Implementation::new(
                env!("CARGO_PKG_NAME"),
                env!("CARGO_PKG_VERSION"),
            ))
            .with_instructions(INSTRUCTIONS.to_string())
    }
}

/// The engine's loop: one call at a time, a panic reported as a failed
/// call (S10), the server kept running.
fn serve_calls(mut engine: Engine, jobs: mpsc::Receiver<Job>) {
    for (call, reply) in jobs {
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| match call {
            Call::GuessType(a) => engine.guess_type(a),
            Call::Decode(a) => engine.decode(a),
            Call::ShowType(a) => engine.show_type(a),
            Call::AddressRange(a) => engine.address_range(a),
            Call::Findings(a) => engine.findings(a),
            Call::UseDb(a) => engine.use_db(a),
            Call::About => Ok(engine.about()),
        }))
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

/// What every tool's result means (spec 0553 F45, F46), said once for all
/// tools, whose descriptions keep to three sentences (spec 0543 S11).
const INSTRUCTIONS: &str = "Paths are relative to the server's first root. A call \
    without `db` uses the session's database: the one use_db chose, else the \
    operator's; with a catalog and neither, it fails, listing the catalog, and \
    `about` shows which it is. `db` (a catalog entry's name, or a path) names \
    another for one call. A call fails (isError) when \
    it can't answer the question asked: a path outside the roots, no such type, \
    one address that doesn't map. A partial answer is a result that says what \
    is missing: `omitted`, `cut`, a `cursor` to continue, a verdict `none`, or, \
    in a batch, an `error` in that entry's place. A call past the server's \
    deadline fails, but its work still finishes before the next call starts.";

fn main() -> ExitCode {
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
    let engine = match Engine::new(Config {
        default,
        catalog,
        roots,
        roots_source,
        max_blob: cli.max_blob,
        max_result: cli.max_result,
        deadline: Duration::from_secs(cli.deadline),
        threads,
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
        deadline: Duration::from_secs(cli.deadline),
        max_result: cli.max_result,
        tool_router: Server::tool_router(),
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
