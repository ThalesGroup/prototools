// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The command line, under reproto's spellings (spec 0428 S9).
//!
//! Every option of reproto's is parsed, with its arguments. Those phases 1
//! to 6 read are used; the others act after phase 6: under `--dump-graph`
//! they are ignored, so that the harness's flag sets run unchanged, and
//! without it protoback refuses them, naming the step that brings them.

use std::path::PathBuf;

use clap::{ArgAction, Parser, ValueEnum};
use clap_complete::engine::ArgValueCompleter;

/// The well-known types `--use-variant` can supply, and `all`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
#[value(rename_all = "snake_case")]
pub enum UseVariant {
    Any,
    Empty,
    Timestamp,
    Duration,
    Struct,
    Wrappers,
    Descriptor,
    SourceContext,
    FieldMask,
    Type,
    Api,
    All,
}

impl UseVariant {
    /// The well-known types, in the order reproto loads their fallbacks:
    /// leaves before the files importing them. `descriptor` comes first,
    /// apart: its file is the variant's.
    pub const WELL_KNOWN: &'static [UseVariant] = &[
        UseVariant::Any,
        UseVariant::Empty,
        UseVariant::Timestamp,
        UseVariant::Duration,
        UseVariant::Struct,
        UseVariant::Wrappers,
        UseVariant::SourceContext,
        UseVariant::FieldMask,
        UseVariant::Type,
        UseVariant::Api,
    ];

    /// Its spelling, which is also its well-known file's stem.
    pub fn name(self) -> String {
        self.to_possible_value()
            .map(|v| v.get_name().to_string())
            .unwrap_or_default()
    }
}

/// `--target` (spec 0447 S3): what reads the output.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Target {
    Keep,
    Protoc,
    Portable,
}

/// `--editions` (spec 0447 S7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum Editions {
    Keep,
    Proto2,
}

/// protoback's subcommands (spec 0553 C1). Without one, protoback builds
/// from DESCRIPTOR_FILES, as before.
#[derive(Debug, clap::Subcommand)]
pub enum Sub {
    /// Generate pseudo-random binary protobuf instances of message types.
    Instantiate(crate::instantiate::Cli),
}

#[derive(Debug, Parser)]
#[command(
    name = "protoback",
    version,
    args_conflicts_with_subcommands = true,
    about = "Parse DESCRIPTOR_FILES and generate output based on the options given.",
    after_long_help = "Examples:

  # Decompile a descriptor to .proto source
  protoback -O out/ schema.desc

  # Build a database from a descriptor slice, all of it in slice/
  # (prototext --db slice/ reads it)
  protoback --db-out slice/ \\
      --include desc:.com.example.MyMessage schema.desc

  # Read the descriptors embedded in a blob, writing the database and
  # the .proto files to db/
  protoback --db-out db/ -I some/blob

  # Decompile all types reachable from a root, excluding a noisy package
  protoback -O out/ \\
      --include desc:.com.example.Root \\
      --exclude file:google/protobuf/struct.proto \\
      schema.desc

  # Score and visualise the graph (advanced)
  protoback --db-out db/ \\
      --scoring-html-out out.html \\
      schema.desc"
)]
pub struct Cli {
    /// A subcommand, else a build. Its options are its own: protoback's are
    /// not global to it (spec 0553 C1).
    #[command(subcommand)]
    pub command: Option<Sub>,

    /// Descriptor files and directories, relative to the -I roots. A first
    /// argument spelled `instantiate` is the subcommand: write
    /// `./instantiate` for a file of that name.
    #[arg(value_name = "DESCRIPTOR_FILES", add = ArgValueCompleter::new(crate::complete::complete_descriptor_files))]
    pub pb_files: Vec<PathBuf>,

    #[arg(short = 'I', long = "import-root", action = ArgAction::Append, help = "Root for resolving relative DESCRIPTOR_FILES paths and for locating imports (repeatable; like protoc -I). A directory is read as-is; a file is read as a blob, standing for the descriptors embedded in it, one member per FileDescriptorProto found (what protoscan would have extracted). Defaults to the current directory.", help_heading = "Input", value_name = "PATH")]
    pub pb_path: Vec<PathBuf>,
    #[arg(long = "desc-root", hide = true, action = ArgAction::Append, value_name = "PATH")]
    pub desc_root_old: Vec<PathBuf>,
    #[arg(long = "pb-path", hide = true, action = ArgAction::Append, help = "Deprecated alias for --desc-root.", value_name = "DIRECTORY")]
    pub pb_path_deprecated: Vec<PathBuf>,

    #[arg(
        short = 'O',
        long = "out-dir",
        add = ArgValueCompleter::new(crate::complete::complete_dir_path),
        help = "Output directory for generated .proto files (created if absent). Not required when using --db-out, --schema-db-out, --scoring-html-out, or --dry-run. Defaults to the database's 'proto' directory when one of those is given; --no-proto-out suppresses that default. With --schema-db-out, DIR may not be inside its stub directory unless DIR is that stub's immediate 'proto' child.",
        help_heading = "Output",
        value_name = "DIR"
    )]
    pub proto_out: Option<PathBuf>,
    #[arg(long = "proto-out", hide = true, value_name = "DIR")]
    pub proto_out_old: Option<PathBuf>,
    #[arg(
        hide_short_help = true,
        long = "no-proto-out",
        help = "Do not write .proto files. Suppresses the -O directory that --schema-db-out otherwise implies; an error if -O is also given.",
        help_heading = "Output"
    )]
    pub no_proto_out: bool,
    #[arg(
        long = "output-root",
        hide = true,
        help = "Deprecated alias for --proto-out.",
        value_name = "DIRECTORY"
    )]
    pub output_root_deprecated: Option<PathBuf>,
    #[arg(
        hide_short_help = true,
        short = 'b',
        long = "emit-binary",
        help = "Also write binary descriptor files (.pb) alongside .proto output",
        help_heading = "Output"
    )]
    pub emit_binary: bool,
    #[arg(
        hide_short_help = true,
        long = "source-info",
        overrides_with = "no_source_info",
        help = "Embed a SourceCodeInfo synthesized from the reconstructed .proto text in binary descriptor output (-b, --schema-db-out). On by default.",
        help_heading = "Output"
    )]
    pub source_info: bool,
    #[arg(
        hide_short_help = true,
        long = "no-source-info",
        help = "The negation of --source-info.",
        help_heading = "Output"
    )]
    pub no_source_info: bool,
    #[arg(
        long = "dry-run",
        help = "Do not actually create .proto files",
        help_heading = "Output"
    )]
    pub dry_run: bool,

    /// Removed: refused, naming what replaces it.
    #[arg(long = "proto-variant", hide = true, value_name = "FILE")]
    pub proto_variant: Option<PathBuf>,
    #[arg(long = "use-variant", value_enum, action = ArgAction::Append, hide = true)]
    pub use_variant: Vec<UseVariant>,
    #[arg(hide_short_help = true, long = "builtin", value_enum, action = ArgAction::Append, help = "Use the built-in copy of a well-known file, or of descriptor.proto, even when the input has one; `all` for every one. Repeatable. Without it, a built-in copy only fills in a file the input lacks.", help_heading = "Variant / Schema", value_name = "NAME")]
    pub builtin: Vec<UseVariant>,
    #[arg(
        hide_short_help = true,
        long = "descriptor-proto",
        help = "The descriptor.proto the input was compiled against, by its name as imports write it. Without it, inferred from what the input's custom options extend: protoc's, unless they extend another package's.",
        help_heading = "Variant / Schema",
        value_name = "NAME"
    )]
    pub descriptor: Option<String>,
    #[arg(long = "descriptor", hide = true, value_name = "NAME")]
    pub descriptor_old: Option<String>,
    #[arg(
        long = "profile",
        action = ArgAction::Append,
        help = "A saved set of options: looked up as a path (.yaml optional), then in $PROTOBACK_PROFILE_PATH's folders, then among the built-in profiles (prost). Repeatable, applied in order; options given on the command line override them.",
        help_heading = "Variant / Schema",
        value_name = "NAME"
    )]
    pub profile: Vec<String>,
    #[arg(
        long = "target",
        value_enum,
        default_value = "keep",
        help = "What reads the output: keep, the input's names and paths, nothing added (default); protoc, the vendor descriptor written as google/protobuf/descriptor.proto; portable, for a compiler that knows only its own descriptor.",
        help_heading = "Variant / Schema"
    )]
    pub target: Target,
    #[arg(
        hide_short_help = true,
        long = "import-descriptor",
        help = "Under --target keep, import the descriptor in each file setting a built-in option only that descriptor declares (for a protoc that knows it only once loaded).",
        help_heading = "Variant / Schema"
    )]
    pub import_descriptor: bool,
    #[arg(
        hide_short_help = true,
        long = "editions",
        value_enum,
        default_value = "keep",
        help = "keep (default), or proto2: editions files written as proto2, as --force-proto2-for-editions does.",
        help_heading = "Rendering"
    )]
    pub editions: Editions,
    #[arg(
        hide_short_help = true,
        long = "export-used",
        help = "Write export each message or enum its file leaves local and another written file uses, so that protoc compiles them: each commented, and reported (W31).",
        help_heading = "Rendering"
    )]
    pub export_used: bool,
    #[arg(
        hide_short_help = true,
        long = "repair-skew",
        help = "Make the output compile despite version skew: add the import of the one written file defining a type used, comment out a field or method whose type no written file defines and an extension out of its extendee's ranges; each commented, and reported (W33 to W36).",
        help_heading = "Rendering"
    )]
    pub repair_skew: bool,
    #[arg(
        hide_short_help = true,
        long = "assume-feature",
        value_name = "[EDITION:]FEATURE=VALUE",
        help = "Where a file written as editions lacks the source-only feature FEATURE (one a compiler strips from what it embeds), write it with VALUE, in every edition where it exists or in EDITION alone (2024, 2026), marked `// assumed` and reported (W38); a feature the descriptor holds is kept. Repeatable. Meant to make the output compile: the most permissive values (enforce_naming_style=STYLE_LEGACY, default_symbol_visibility=EXPORT_ALL) lift the checks. A file that lacked the feature may then compile back with an empty file-level `features` its input had not, and an assumed visibility can make it more permissive than its source; without the option, the output compiles back to the input. The assumption is visible in the output, and nowhere after it.",
        help_heading = "Rendering"
    )]
    pub assume_feature: Vec<String>,
    #[arg(
        hide_short_help = true,
        long = "no-builtin",
        help = "Do not fill in, from built-in copies, the well-known files and the descriptor.proto the input lacks.",
        help_heading = "Variant / Schema"
    )]
    pub no_builtin: bool,
    #[arg(long = "keep-descriptor-path", hide = true)]
    pub keep_descriptor_path: bool,
    #[arg(
        hide_short_help = true,
        long = "emit-descriptor",
        overrides_with = "no_emit_descriptor",
        help = "Write descriptor.proto to the output directory (default: on)",
        help_heading = "Variant / Schema"
    )]
    pub emit_descriptor: bool,
    #[arg(
        hide_short_help = true,
        long = "no-emit-descriptor",
        help = "The negation of --emit-descriptor.",
        help_heading = "Variant / Schema"
    )]
    pub no_emit_descriptor: bool,

    #[arg(long = "include", action = ArgAction::Append, help = "FQDN or path pattern to treat as an output root. A name, with its kind as prefix: file:foo.proto (the file named foo.proto), desc:my.pkg.MyMsg (a message), enum:, serv: (a service), meth: (a method) or fdsc: (a field), the leading dot optional. Path (bare, or path: prefix): foo.pb (every FDP in that physical file), matched against the -I-relative path. Glob (either form): one *.proto (one level), vendor/** (recursive).", help_heading = "Filtering", value_name = "PATTERN")]
    pub seeds: Vec<String>,
    #[arg(short = 's', long = "seed", hide = true, action = ArgAction::Append, value_name = "PATTERN")]
    pub seeds_old: Vec<String>,
    #[arg(long = "exclude", action = ArgAction::Append, help = "FQDN or path pattern to exclude from output. A name, with its kind as prefix: file:foo.proto (the file named foo.proto), desc:my.pkg.MyMsg (a message), enum:, serv: (a service), meth: (a method) or fdsc: (a field), the leading dot optional. Path (bare, or path: prefix): foo.pb (that physical file, never loaded), matched against the -I-relative path. Glob (either form): one *.proto (one level), vendor/** (recursive).", help_heading = "Filtering", value_name = "PATTERN")]
    pub stumps: Vec<String>,
    #[arg(short = 'p', long = "prune", hide = true, action = ArgAction::Append, value_name = "PATTERN")]
    pub stumps_old: Vec<String>,
    #[arg(
        short = 'f',
        long = "filter-config",
        help = "Path to a YAML file with \"seed:\"/\"prune:\" lists of FQDNs or path patterns (same syntax as --include and --exclude). Merged with any --include/--exclude given on the command line.",
        help_heading = "Filtering",
        value_name = "FILE"
    )]
    pub filter_config: Option<PathBuf>,
    #[arg(short = 'C', hide = true, value_name = "FILE")]
    pub filter_config_old: Option<PathBuf>,
    #[arg(hide_short_help = true, long = "move",
        action = ArgAction::Append,
        help = "A file moved to one or several others: every import of OLD becomes imports of the TARGETs, and OLD is pruned. Repeatable; also a filter file's move: list (OLD: TARGET or OLD: [TARGET, ...]).",
        help_heading = "Filtering",
        value_name = "OLD=TARGET[,TARGET...]"
    )]
    pub moves: Vec<String>,
    #[arg(
        long = "report-out",
        help = "Write a JSON report of the run to FILE: every warning, unsquashed and whatever -q shows, with its fields; every prune and move done; every directive that did not apply; the run itself. Written through a rename; a previous FILE is removed as the run starts, and a run that fails writes what it knows, \"complete\": false.",
        help_heading = "Output",
        value_name = "FILE"
    )]
    pub report_out: Option<PathBuf>,

    #[arg(
        hide_short_help = true,
        long = "force-proto2-output",
        help = "Force all output to proto2 syntax, regardless of the input syntax. Without this flag, output syntax matches the input (polyglot mode).",
        help_heading = "Rendering"
    )]
    pub force_proto2_output: bool,
    #[arg(
        hide_short_help = true,
        long = "force-proto2-for-editions",
        help = "Translate editions-syntax files to proto2 in output and binary descriptors, the schema DB included. Symmetric with --force-proto2-output but limited to editions files only. Use this for readers that do not support editions, such as prost-reflect.",
        help_heading = "Rendering"
    )]
    pub force_proto2_for_editions: bool,
    #[arg(
        long = "prost-workaround",
        hide = true,
        help = "Alias for --force-proto2-for-editions."
    )]
    pub prost_workaround: bool,
    #[arg(
        hide_short_help = true,
        long = "redact-comments",
        help = "Redact comments from reconstructed .proto files",
        help_heading = "Rendering"
    )]
    pub redact_comments: bool,
    #[arg(
        hide_short_help = true,
        long = "redact-orphans",
        help = "Redact orphans from reconstructed .proto files",
        help_heading = "Rendering"
    )]
    pub redact_orphans: bool,
    #[arg(
        hide_short_help = true,
        long = "go-root",
        help = "Force go_package option in reconstructed .proto files",
        help_heading = "Rendering",
        value_name = "TEXT"
    )]
    pub go_root: Option<String>,

    #[arg(
        long = "db-out",
        conflicts_with = "build_schema_db",
        help = "Write the database inside DIR: DIR/db.desc (a FileDescriptorSet of all loaded files), DIR/hopcroft.rkyv (the scoring graph), DIR/index.rkyv (the lazy-loading index), and the .proto files under DIR/proto unless -O says otherwise. --db DIR reads it.",
        help_heading = "Output",
        value_name = "DIR"
    )]
    pub db_out: Option<PathBuf>,
    #[arg(
        hide_short_help = true,
        long = "schema-db-out",
        help = "Write the schema DB to FILE (must end in .desc). Writes FILE (FileDescriptorSet of all loaded FDPs), FILE-stem/hopcroft.rkyv (compiled scoring graph), and FILE-stem/index.rkyv (lazy-loading FDS index). If -O is also given, it may not be inside FILE-stem unless it is exactly FILE-stem/proto.",
        help_heading = "Advanced",
        value_name = "FILE"
    )]
    pub build_schema_db: Option<PathBuf>,
    #[arg(
        long = "build-schema-db",
        hide = true,
        help = "Deprecated alias for --schema-db-out.",
        value_name = "FILE"
    )]
    pub build_schema_db_deprecated: Option<PathBuf>,
    #[arg(
        hide_short_help = true,
        long = "emit-scoring-yaml",
        help = "Write per-file scoring-graph YAML files alongside .proto output under --proto-out",
        help_heading = "Advanced"
    )]
    pub emit_scoring_yaml: bool,
    #[arg(
        hide_short_help = true,
        long = "emit-extension-ranges",
        help = "Record each message's extension ranges in the scoring graph, so that an unknown field number inside a declared range is not counted against the type",
        help_heading = "Advanced"
    )]
    pub emit_extension_ranges: bool,
    #[arg(
        long = "emit-scoring-graphs",
        hide = true,
        help = "Deprecated alias for --emit-scoring-yaml."
    )]
    pub emit_scoring_graphs: bool,
    #[arg(
        hide_short_help = true,
        long = "scoring-html-out",
        help = "Write scoring-graph HTML visualisations to FILE; requires --schema-db-out",
        help_heading = "Advanced",
        value_name = "FILE"
    )]
    pub emit_scoring_html: Option<PathBuf>,
    #[arg(
        long = "emit-scoring-html",
        hide = true,
        help = "Deprecated alias for --scoring-html-out.",
        value_name = "FILE"
    )]
    pub emit_scoring_html_deprecated: Option<PathBuf>,
    #[arg(
        long = "emit-pyvis",
        hide = true,
        help = "Deprecated alias for --scoring-html-out.",
        value_name = "FILE"
    )]
    pub emit_pyvis: Option<PathBuf>,
    #[arg(
        hide_short_help = true,
        long = "with-leaf-nodes",
        help = "Include leaf (wire-type sink) nodes in --scoring-html-out graphs (hidden by default)",
        help_heading = "Advanced"
    )]
    pub with_leaf_nodes: bool,
    #[arg(hide_short_help = true, long = "hide", action = ArgAction::Append, help = "FQDN or glob pattern to hide from --scoring-html-out graphs (same syntax as --prune). Matched nodes and their incident edges are dropped from the HTML; no effect on the schema DB.", help_heading = "Advanced", value_name = "TEXT")]
    pub pyvis_hide: Vec<String>,

    #[arg(
        hide_short_help = true,
        long = "debug",
        help = "Print detailed debug information (development only)",
        help_heading = "Advanced"
    )]
    pub debug: bool,
    #[arg(hide_short_help = true, long = "fdp-plugin",
        add = ArgValueCompleter::new(crate::complete::complete_py_path),
        help = "Python file executed as a transformation hook on every FileDescriptorProto protoback reads, before anything reads it. Must define fdp_plugin(fdp), which mutates fdp in place. Called more than once per input file, so it must be deterministic; it must not read protoback's state.",
        help_heading = "Advanced",
        value_name = "PATH"
    )]
    pub fdp_plugin: Option<PathBuf>,
    #[arg(
        long = "phase2-plugin",
        add = ArgValueCompleter::new(crate::complete::complete_py_path),
        hide = true,
        help = "Deprecated alias for --fdp-plugin; entry point phase2_plugin(ctx, fdp).",
        value_name = "PATH"
    )]
    pub phase2_plugin_deprecated: Option<PathBuf>,
    #[arg(
        hide_short_help = true,
        long = "fdp-plugin-cmd",
        value_name = "CMD",
        help = "A plugin in any language: the shell command line run once, spoken to in frames on its stdin and stdout.",
        help_heading = "Advanced"
    )]
    pub fdp_plugin_cmd: Option<String>,
    #[arg(
        short = 'j',
        long = "jobs",
        value_name = "N",
        help = "The threads files render on; all cores by default. Any count writes the same bytes.",
        help_heading = "Advanced"
    )]
    pub jobs: Option<usize>,
    #[arg(
        hide_short_help = true,
        long = "keep-duplicates",
        help = "Do not prune files whose symbols conflict with already-loaded files (legacy behaviour; by default conflicting files are silently pruned and a warning is emitted).",
        help_heading = "Advanced"
    )]
    pub keep_duplicates: bool,
    #[arg(
        hide_short_help = true,
        long = "detailed-warnings",
        help = "Print every warning occurrence immediately as it is emitted (default: squash repeated warnings and show a count summary at the end).",
        help_heading = "Diagnostics"
    )]
    pub detailed_warnings: bool,
    #[arg(
        long = "fail-on",
        value_name = "CODE",
        help = "Make the warnings of CODE (shown as \"Warning [CODE]:\") fail the run: it completes, then exits with status 3. Repeatable.",
        help_heading = "Diagnostics"
    )]
    pub fail_on: Vec<String>,
    #[arg(
        short = 'q',
        long = "quiet",
        help = "Say less on stderr: no progress, notes or warnings. Errors, the warnings --fail-on turns into the failure, and deprecation lines are always printed; --report-out keeps every warning.",
        help_heading = "Diagnostics"
    )]
    pub quiet: bool,
    #[arg(
        long = "dump-resolved-features",
        hide = true,
        help = "(diagnostic) Dump resolved FeatureSet YAML for the named proto file and exit",
        value_name = "TEXT"
    )]
    pub dump_resolved_features: Option<String>,
    #[arg(
        long = "dump-graph",
        hide = true,
        help = "(diagnostic) Write what phases 1 to 6 decided to the given file, and stop",
        value_name = "TEXT"
    )]
    pub dump_graph: Option<PathBuf>,
    #[arg(
        hide_short_help = true,
        long = "debug-fqdn",
        help = "Print detailed information about FQDNs (development only)",
        help_heading = "Diagnostics"
    )]
    pub debug_fqdn: bool,
}
