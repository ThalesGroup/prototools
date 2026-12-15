# SPDX-FileCopyrightText: 2025-2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
# SPDX-FileCopyrightText: 2025-2026 THALES CLOUD SECURISE SAS
#
# SPDX-License-Identifier: MIT

# default.nix — thin entry point.
#
# All build logic lives in nix/rust.nix, nix/python.nix, nix/shells.nix.
# This file:
#   1. Pins nixpkgs and crane.
#   2. Defines shared inputs (depsSrc, workspaceSrc, pythonBin).
#   3. Imports the three sub-files and wires their outputs together.
#   4. Assembles the ci and full-tests targets.
#   5. Exposes all public attributes.

{ # The main pin, nixos-26.05, in nix/nixpkgs.json (spec 0478): a file, so
  # that downstream can read it (its rev and sha256) with builtins alone.
  pkgs ? (let pin = builtins.fromJSON (builtins.readFile ./nix/nixpkgs.json); in
    import (fetchTarball {
      url    = "https://github.com/NixOS/nixpkgs/archive/${pin.rev}.tar.gz";
      inherit (pin) sha256;
    }) {})
, # The Python package set. Left out, `pkgs`' Python with spec 0460's
  # Python protobuf (protobufRelease.pythonPkgs, below); passed in, it
  # must have that protobuf (spec 0461 S3).
  pythonPkgs ? null
# buf from the main pin (spec 0402 S2): 26.05's is 1.73.0, past the two
# fixes protolens's Neovim integration needs (spec 0145/0146) — v1.60.0's
# `buf lsp serve` --timeout default of 0, and v1.61.0's fix for the
# SIGSEGV in buflsp.(*file).RefreshIR on a locally-materialized WKT file —
# which a separate nixpkgs-unstable pin supplied until then.
, buf ? pkgs.buf
# The commit an image is built from, for its org.opencontainers.image.revision
# label (spec 0374 S5). CI passes `--argstr gitRevision "$GITHUB_SHA"`; a local
# build leaves it out, and the image has no revision label.
, gitRevision ? null
# The Cargo profile the tools are built in (spec 0485): "release", what
# ships, or "quick" (no LTO, 16 codegen units), for development and
# low-memory builds: --argstr cargoProfile quick. The tests build in quick
# either way; releases, crates.io, PyPI and nixpkgs stay on release.
, cargoProfile ? "release"
# Whether an evaluation of an output prints how to bound the build (spec
# 0489 S2). A downstream that imports this file for its tools passes false:
# the hint names this repository's attribute and README, not its own. The
# derivations are the same either way; the trace is evaluation only.
, boundHint ? true
# The nixpkgs the staged recipes are also checked against, as the nixpkgs
# PRs build (spec 0423 S4): the nixos-unstable pin of nix/unstable.json,
# moved by scripts/update-unstable-pin. The weekly check passes the
# channel's current tarball instead (S7).
, unstable ? (let pin = builtins.fromJSON (builtins.readFile ./nix/unstable.json); in
    fetchTarball {
      url = "https://github.com/NixOS/nixpkgs/archive/${pin.rev}.tar.gz";
      inherit (pin) sha256;
    })
}@args:

assert builtins.elem cargoProfile [ "release" "quick" ]
  || throw "cargoProfile: \"release\" or \"quick\", not \"${cargoProfile}\" (spec 0485 N2)";

let
  # Sources hold tracked files only, in a git checkout (spec 0479).
  trackedSource = (import ./nix/tracked.nix { inherit (pkgs) lib; }).toSource;

  # The one protobuf release (spec 0460): protoc, and the version every
  # copy of descriptor.proto is checked against. Exported, for downstream
  # builds (spec 0461 S1).
  protobufRelease = import ./nix/protobuf.nix { inherit pkgs unstablePkgs; };
  protoc = protobufRelease.protoc;

  # Spec 0461 S2, S3: the argument, if passed, with the release's Python
  # protobuf; else the release's own set.
  pythonPkgs =
    let
      given = args.pythonPkgs or null;
      want = "7.${protobufRelease.release}";
    in
    if given == null then protobufRelease.pythonPkgs
    else assert pkgs.lib.assertMsg (given.protobuf.version == want)
      "pythonPkgs has Python protobuf ${given.protobuf.version}; this build needs ${want} (spec 0460): pass (import <this repository> { inherit pkgs; }).protobufRelease.pythonPkgs, or leave pythonPkgs out";
      given;

  # Fetched at evaluation time, not built (spec 0402 S1): a `fetchgit`
  # derivation imported by `callPackage` is import-from-derivation, which
  # nixpkgs forbids and which stalls evaluation on a build. CI evaluates
  # `ci` with IFD disallowed so it cannot come back.
  crane = pkgs.callPackage (builtins.fetchTarball {
    # v0.21.3: from v0.21.0 on, no broken-string-indentation warning on
    # recent Nix. Not 0.22: it needs Nix 2.31.2 or later.
    url    = "https://github.com/ipetkov/crane/archive/2b3a5a88d852575758e1eb6ac9ee677fcd633fc1.tar.gz";
    sha256 = "1a27r58apm5arxyydn78j9yz0aa7d20v4ai688d23lbivfs0jaa5";
  }) { inherit pkgs; };

  # ---------------------------------------------------------------------------
  # Shared inputs — defined here because they are used by multiple sub-files.
  # ---------------------------------------------------------------------------

  # ---------------------------------------------------------------------------
  # Source sets — one per granularity level, all using lib.fileset so that
  # target/ build artefacts are naturally excluded (fileset operates on files,
  # not directory nodes, so target/ is never in scope for mkCrateSrc).
  #
  # workspaceSrc still needs explicit target/ subtraction because
  # crane.fileset.commonCargoSources ./.  admits .rs/.toml files found inside
  # target/ (verified: 59 such files on a local build).
  # ---------------------------------------------------------------------------

  # depsSrc — manifest files only.
  # NOTE: not currently used for depsCache — Crane's cargoArtifacts fingerprint
  # matching requires depsCache to use the same src as consuming derivations
  # (workspaceSrc).  Kept for reference / future experimentation.
  depsSrc = trackedSource {
    root   = ./.;
    fileset = crane.fileset.cargoTomlAndLock ./.;
  };

  # fixtureFilter — admits only files the Rust tests actually need from fixture
  # directories: .pb, .proto, .textpb, .yaml, .script, .license, Cargo.lock.
  # .textpb is a FileDescriptorSet as protoc prints it, which protoback reads
  # as text (spec 0488, `rewrite_collisions/user.textpb`).  Excludes
  # .md, .py, .pyc, .gitignore, __pycache__ and other non-Rust artefacts that
  # would otherwise pollute the hash.  .script is spec 0271's guided walk —
  # `protolens/tests/batch_script.rs` runs tests/fixtures/anomalies.script over
  # tests/fixtures/anomalies.pb, so the test cannot pass without it.
  fixtureFilter = dir: pkgs.lib.fileset.fileFilter
    (f: f.hasExt "pb" || f.hasExt "proto" || f.hasExt "textpb" || f.hasExt "yaml"
        || f.hasExt "script" || f.hasExt "license")
    dir;

  # A Python package's sources, without the __pycache__ a working tree has.
  pythonPackageFilter = dir: pkgs.lib.fileset.fileFilter
    (f: f.hasExt "py" || f.hasExt "pyi")
    dir;

  # workspaceSrc — all workspace crate sources + filtered fixture dirs, minus
  # target/ artefact trees.  Used by rustFmt, rustClippy, rustTests.
  # The fileset, apart from the source: trackedSource gives a store path
  # (spec 0520), which lib.fileset cannot take back, so cratesIoSrc and
  # stagingSrc extend this instead.
  workspaceFileset = pkgs.lib.fileset.difference
      (pkgs.lib.fileset.unions [
        (crane.fileset.commonCargoSources ./.)
        # cargo-hakari's settings, which rust.hakariCheck reads.
        ./.config/hakari.toml
        # The textproto grammar's committed parser and highlights query,
        # which its crate compiles and carries for protolens (specs 0408 S5,
        # 0414 S2).
        ./tree-sitter-textproto/src
        ./tree-sitter-textproto/highlights.scm
        # What the grammar's crate packages besides (spec 0414 S1): its
        # license notices, and the grammar the parser is generated from.
        ./tree-sitter-textproto/LICENSE
        ./tree-sitter-textproto/grammar.js
        # The extensions' Python packages, __init__.py and committed stub:
        # maturin packs them into the wheels, and workspaceBuild compares
        # the stub generator's output with the committed stubs (spec 0409).
        (pythonPackageFilter ./prototext-pyo3/prototext_codec_lib)
        (pythonPackageFilter ./fdp-scan-pyo3/fdp_scan_lib)
        (pythonPackageFilter ./prototext-graph-pyo3/prototext_graph_lib)
        # What drops the stub generator's ruff header before that
        # comparison (spec 0409 S2).
        ./scripts/strip-stub-header
        # protoback's built-in variant (spec 0428 S7) and profiles (spec
        # 0447 S6), which it embeds.
        ./protoback/data/variants/google-protobuf.yaml
        (pkgs.lib.fileset.fileFilter (f: f.hasExt "pb")
          ./protoback/data/variants/google-protobuf)
        (pkgs.lib.fileset.fileFilter (f: f.hasExt "yaml")
          ./protoback/data/profiles)
        # pyvis's page, which protoback embeds to write (as reproto did) its
        # --scoring-html-out byte for byte (spec 0430 S8).
        ./protoback/src/scoring/html
        # The adapter protoback runs Python plugins through (spec 0431 S3).
        ./protoback/src/plugin/adapter.py
        # The command lines' and the server's committed inventories, which
        # each tool's inventory test compares its parser with (spec 0552 S1).
        (pkgs.lib.fileset.fileFilter (f: f.hasExt "md") ./docs/manual/inventory)
        # Each tool's man page extras, which its binary embeds, and the
        # manual's reference pages, which each tool's test compares the
        # parser and the extras with (spec 0556 S5-S7).
        ./prototext/man
        ./protoscan/man
        ./protolens/man
        ./protoback/man
        ./git-seriate/man
        ./git-seriate-fdp/man
        ./prototools-mcp/man
        (pkgs.lib.fileset.fileFilter (f: f.hasExt "md") ./docs/manual/reference)
        # The agents' guide the server embeds (spec 0562 S2), and the
        # manual's pages it is made from, which its test compares it with.
        ./prototools-mcp/guide
        # The entry templates and the operator's page, which the server's
        # package installs and its tests read (spec 0558 S1, S4).
        ./prototools-mcp/agents
        ./docs/manual/installing-the-server.md
        ./docs/manual/agents.md
        ./docs/manual/recipes.md
        ./docs/manual/concepts.md
        ./docs/manual/glossary.md
        (fixtureFilter ./prototext/fixtures)
        # The fixtures protoback's tests compile with protoc (spec 0488 S4),
        # which customDb compiles too.
        (fixtureFilter ./protoback/tests/fixtures)
        (fixtureFilter ./prototext-graph/tests/fixtures)
        (fixtureFilter ./tests/fixtures)
        # fdp-scan's regression corpus (spec 0448 S8): the layouts and their
        # truth, which `fdp-scan/tests/corpus.rs` reads. Not the generator,
        # which only fdpScanCorpusCheck runs.
        (pkgs.lib.fileset.fileFilter (f: f.hasExt "bin" || f.hasExt "json")
          ./fdp-scan/tests/corpus)
        # protoc's Python modules, which fdp-scan/tests/inflate.rs reads
        # through the py layer (spec 0563).
        ./fdp-scan/tests/python
        # seriation's corpora (spec 0451 S5, S6): the generator's parameters
        # and the expected orders, which `seriation/tests/corpora.rs` reads;
        # the corpora themselves it regenerates.
        (pkgs.lib.fileset.fileFilter (f: f.hasExt "args" || f.hasExt "txt")
          ./seriation/tests/corpora)
        # The existing implementation's histories of those corpora, which
        # `git-seriate/tests/settle.rs` compares its own with (spec 0452 S9).
        (pkgs.lib.fileset.fileFilter (f: f.hasExt "tsv")
          ./git-seriate/tests/histories)
        # The FDP renderer's text, which `git-seriate-fdp/tests/rendering.rs`
        # holds its version to (spec 0464 S5).
        (pkgs.lib.fileset.fileFilter (f: f.hasExt "txt")
          ./git-seriate-fdp/tests/rendering)
        # prototext-core/fixtures is taken wholesale rather than through
        # fixtureFilter: `benches/codec.rs` include_bytes! the .txtpb protoc
        # rendering, an extension fixtureFilter deliberately drops.  The
        # directory holds nothing else — just descriptor.pb, that .txtpb, and
        # their two .license sidecars.  Omitting it broke `nix-build`
        # outright, since the spec-0163 test in
        # `prototext-core/src/serialize/render_text/mod.rs` include_bytes!
        # descriptor.pb and so cannot even compile without it.
        ./prototext-core/fixtures
        # grpconf2026/ is deliberately absent, and must stay that way.  It is
        # the live demo: it *uses* the tools and has no business invalidating
        # their build.  It was in here for `anomalies.pb` and
        # `anomalies.script`, which are not demo artefacts at all but shared
        # test fixtures of prototext-core and protolens; they now live under
        # ./tests/fixtures, admitted above like every other fixture.
        #
        # What that cost while it lasted: grpconf2026/bob/ is gitignored
        # scratch, populated from the grpconf-demo derivation and then written
        # to by the demo itself (beat 6 lands the schema DBs, beat 11 the
        # export).  It carries the unpacked googleapis proto/ tree, which
        # fixtureFilter admits — 134 MB across 23 317 files of workspaceSrc's
        # 140 MB.  Every stage repopulation and every rehearsal rebuilt the
        # entire Rust world.
        # prototext/wkt/prebuilt/*.rkyv — the git-committed WKT scoring
        # graph, which `prototext/build.rs` always copies (specs 0239 S2,
        # 0405 S2). Taken wholesale: fixtureFilter admits only
        # .pb/.proto/.yaml/.license, not .rkyv.
        ./prototext/wkt
        # upb's vendored single-file build and the shim compiled with it,
        # which are C, not Cargo sources (spec 0415 S1, S2), and the
        # editions fixtures its tests load.
        ./prototext-upb/vendor
        ./prototext-upb/src/shim.c
        # tree-sitter-highlight, vendored for its crate types (spec 0534
        # S3), taken wholesale: its lib.rs include_str!s its README.md.
        ./vendor/tree-sitter-highlight
        (fixtureFilter ./prototext-upb/tests/fixtures)
        # The text forms of two of those sets, as protoc --decode prints
        # them, which the text-format tests parse (spec 0424 S5).
        (pkgs.lib.fileset.fileFilter (f: f.hasExt "txtpb") ./prototext-upb/tests/fixtures)
        # Not README.md, which the crates' manifests name for their
        # crates.io packages: a README edit would rebuild everything.
        # cratesIoSrc adds it (spec 0485 S9).
      ])
      (pkgs.lib.fileset.unions [
        (pkgs.lib.fileset.maybeMissing ./target)
        (pkgs.lib.fileset.maybeMissing ./prototext-graph/target)
        # demo/bobapp is an excluded Cargo project (spec 0241 S1/S2), but
        # `[workspace] exclude` does not reach crane: commonCargoSources
        # admits any .rs/.toml it finds.  Without this subtraction every edit
        # to bobapp would change workspaceSrc's hash and rebuild the whole
        # Rust world for a demo that ci does not even compile from here.
        (pkgs.lib.fileset.maybeMissing ./demo/bobapp)
        # grehack2026/game, the GreHack 2026 game of life, likewise (spec
        # 0375 S1): its own Cargo project, built by its own derivation.
        (pkgs.lib.fileset.maybeMissing ./grehack2026/game)
        # The consumers ci-quick builds on the workspace (spec 0526): Cargo
        # projects of their own, which mkConsumer takes apart.
        ./tests/consumer
      ]);

  workspaceSrc = trackedSource {
    root    = ./.;
    fileset = workspaceFileset;
  };

  # NOTE: per-crate src isolation is not feasible with a single Cargo workspace
  # because Cargo validates all member source entry points (src/lib.rs etc.)
  # even for unused members.  Per-crate isolation would require splitting the
  # Cargo workspace.  See spec 0078 for details.

  # prototext's four test descriptors, compiled with the pinned protoc. They
  # are committed under prototext/fixtures/prebuilt/ (spec 0405 S1), so no
  # build runs protoc for them; prototextFixturesCheck fails `ci` when the
  # committed copies no longer match what this produces (a nixpkgs bump
  # changes descriptor.pb as it changes the WKT graph).
  prototextFixtures = pkgs.runCommand "prototext-fixtures" {
    strictDeps = true;
    nativeBuildInputs = [ protoc ];
  } ''
    mkdir -p $out
    protoc \
      --descriptor_set_out=$out/descriptor.pb \
      --include_imports \
      ${pkgs.lib.concatStringsSep " \\\n      " wktSources}
    for name in knife enum_collision message_set; do
      protoc \
        --descriptor_set_out=$out/$name.pb \
        --proto_path=${./prototext/fixtures/schemas} \
        $name.proto
    done
  '';

  prototextFixturesCheck = pkgs.runCommand "prototext-fixtures-check" { } ''
    stale=0
    for f in descriptor knife enum_collision message_set; do
      cmp -s ${prototextFixtures}/$f.pb ${./prototext/fixtures/prebuilt}/$f.pb || stale=1
    done
    if [ "$stale" = 1 ]; then
      echo "prototext/fixtures/prebuilt/ is stale. Refresh it with:" >&2
      echo "  cp \$(nix-build -A prototext-fixtures)/*.pb prototext/fixtures/prebuilt/" >&2
      exit 1
    fi
    touch $out
  '';

  # fdp-scan's regression corpus regenerated with the pinned Python
  # protobuf (spec 0448 S8). The layouts are the well-known types' own
  # serialized descriptors, so they move with that version; committed as
  # generated so that the corpus's contributor and we score the same bytes.
  fdpScanCorpus = pkgs.runCommand "fdp-scan-corpus" {
    strictDeps = true;
    nativeBuildInputs = [ (pythonPkgs.python.withPackages (ps: [ ps.protobuf ])) ];
  } ''
    python3 -I ${./fdp-scan/tests/corpus/generate.py} public $out
  '';

  fdpScanCorpusCheck = pkgs.runCommand "fdp-scan-corpus-check" { } ''
    committed=${trackedSource {
      root = ./fdp-scan/tests/corpus;
      fileset = pkgs.lib.fileset.fileFilter (f: f.hasExt "bin" || f.hasExt "json")
        ./fdp-scan/tests/corpus;
    }}
    if ! diff -r ${fdpScanCorpus} "$committed" >/dev/null; then
      echo "fdp-scan/tests/corpus/ is stale. Refresh it with:" >&2
      echo "  cp \$(nix-build -A fdp-scan-corpus)/* fdp-scan/tests/corpus/" >&2
      exit 1
    fi
    touch $out
  '';

  # ---------------------------------------------------------------------------
  # Python interpreter.
  # ---------------------------------------------------------------------------
  pythonBin        = pythonPkgs.python;
  pythonExecutable = "${pythonBin}/bin/python";

  # No RUSTFLAGS for libpython (spec 0402 S6): each pyo3 crate's build.rs
  # links it into its own stub generator and tests only, so the Python
  # extensions themselves never link it. PYO3_PYTHON (nix/rust.nix) is all
  # those build scripts need to find it.

  # ---------------------------------------------------------------------------
  # protoback's well-known types (spec 0409 S4; reproto's until spec 0487).
  #
  # protoback embeds the WKTs' descriptors in its built-in variant
  # (protoback/data/variants/google-protobuf/), for the descriptor sets
  # that leave them implicit. They are committed, so protoback builds from
  # its source as it stands:
  #
  # wktVariantGenerated — compile-wkt.sh run with the pinned protobuf:
  #   its .proto files, compiled by its protoc. Input only to the check.
  # wktVariantCheck — fails `ci`, with the diff and the refresh command,
  #   when the committed .pb differ from what the pinned protobuf compiles.
  # ---------------------------------------------------------------------------

  wktVariantGenerated = pkgs.runCommand "wkt-variant-generated" {
    strictDeps = true;
    nativeBuildInputs = [ protoc ];
  } ''
    bash ${pkgs.lib.fileset.toSource {
      root = ./protoback/data;
      fileset = pkgs.lib.fileset.unions [
        ./protoback/data/compile-wkt.sh ./protoback/data/lib_proto_helpers.sh
      ];
    }}/compile-wkt.sh ${protoc}/include $out
  '';

  wktVariantCheck = pkgs.runCommand "wkt-variant-check" { } ''
    committed=${./protoback/data/variants/google-protobuf/google}
    if ! diff -r $committed ${wktVariantGenerated}/google >&2; then
      echo "protoback/data/variants/google-protobuf/google/ is stale (diff above). Refresh it with:" >&2
      echo "  cp -r \$(nix-build -A wkt-variant-generated)/google/. protoback/data/variants/google-protobuf/google/ && chmod -R u+w protoback/data/variants/google-protobuf/google" >&2
      exit 1
    fi
    touch $out
  '';

  # The vendored upb is of the release (spec 0460 S2): its VERSION's tag,
  # and its descriptor.proto byte for byte that release's.
  upbReleaseCheck = pkgs.runCommand "upb-release-check" { } ''
    version=${./prototext-upb/vendor/VERSION}
    tag=$(sed -n '1s/^protobuf v\([^ ]*\) .*/\1/p' "$version")
    if [ "$tag" != "${protobufRelease.release}" ]; then
      echo "prototext-upb/vendor is protobuf v$tag; the release is ${protobufRelease.release} (nix/protobuf.nix). Refresh it with:" >&2
      echo "  scripts/update-upb <google-protobuf crate version> v${protobufRelease.release}" >&2
      exit 1
    fi
    if ! cmp ${./prototext-upb/vendor/descriptor.proto} ${protoc}/include/google/protobuf/descriptor.proto >&2; then
      echo "prototext-upb/vendor/descriptor.proto is not protobuf ${protobufRelease.release}'s. Refresh it with:" >&2
      echo "  scripts/update-upb <google-protobuf crate version> v${protobufRelease.release}" >&2
      exit 1
    fi
    touch $out
  '';

  # The copies agree with each other (spec 0460 S4): the variant's
  # descriptor.pb is the vendored one without its source info.
  descriptorCopiesCheck = pkgs.runCommand "descriptor-copies-check" {
    nativeBuildInputs = [ (pythonPkgs.python.withPackages (ps: [ ps.protobuf ])) ];
  } ''
    python3 -I - ${./prototext-upb/vendor/descriptor.pb} \
      ${./protoback/data/variants/google-protobuf/google/protobuf/descriptor.pb} <<'EOF'
    import sys
    from google.protobuf import descriptor_pb2
    def file(path):
        s = descriptor_pb2.FileDescriptorSet()
        s.ParseFromString(open(path, "rb").read())
        (f,) = [f for f in s.file if f.name == "google/protobuf/descriptor.proto"]
        f.ClearField("source_code_info")
        return f.SerializeToString(deterministic=True)
    if file(sys.argv[1]) != file(sys.argv[2]):
        sys.exit("the variant's descriptor.pb is not prototext-upb/vendor/descriptor.pb "
                 "without its source info: refresh both from one release (spec 0460)")
    EOF
    touch $out
  '';

  # ---------------------------------------------------------------------------
  # tree-sitter-textproto — the textproto grammar (spec 0408).
  #
  # The generated parser (tree-sitter-textproto/src/) is committed,
  # so each consumer builds it with a C compiler alone: the Python
  # module through its setuptools package (nix/python.nix), protolens through
  # its build.rs (the cc crate). Nothing here feeds a build any more:
  #
  # treeSitterTextprotoGenerated — the pinned `tree-sitter generate` run on
  #   our vendored, locally modified grammar.js (spec 0121). Input only to
  #   the check below.
  # treeSitterTextprotoCheck — fails `ci`, with the diff and the refresh
  #   command, when the committed src/ differs from what the pinned
  #   generator writes. A build never refreshes the committed copy.
  # treeSitterTextprotoHighlightTest — `tree-sitter test` on the committed
  #   parser and highlights.scm (spec 0116).
  # ---------------------------------------------------------------------------

  treeSitterTextprotoGenerated = pkgs.runCommand "tree-sitter-textproto-generated" {
    strictDeps = true;
    nativeBuildInputs = [ pkgs.tree-sitter pkgs.nodejs ];
  } ''
    export HOME="$TMPDIR"
    cp ${./tree-sitter-textproto/grammar.js} grammar.js
    tree-sitter generate
    mkdir -p $out
    cp -r src $out/src
  '';

  treeSitterTextprotoCheck = pkgs.runCommand "tree-sitter-textproto-check" { } ''
    if ! diff -ru ${./tree-sitter-textproto/src} ${treeSitterTextprotoGenerated}/src >&2; then
      echo "tree-sitter-textproto/src/ is stale (diff above). Refresh it with:" >&2
      echo "  cp -r \$(nix-build -A tree-sitter-textproto-generated)/src/. tree-sitter-textproto/src/ && chmod -R u+w tree-sitter-textproto/src" >&2
      exit 1
    fi
    touch $out
  '';

  # `tree-sitter test` reads queries/highlights.scm and test/highlight/
  # relative to its own cwd, so this assembles a minimal grammar directory
  # (the committed parser, highlights.scm and test file, and a
  # tree-sitter.json) and runs `tree-sitter test` in it (no
  # parser-directories discovery config needed for `test`, unlike
  # `tree-sitter highlight`).
  treeSitterTextprotoHighlightTest = pkgs.runCommand "tree-sitter-textproto-highlight-test" {
    nativeBuildInputs = [ pkgs.tree-sitter pkgs.nodejs pkgs.stdenv.cc ];
  } ''
    set -euo pipefail
    export HOME="$TMPDIR"
    mkdir -p work/queries work/test/highlight
    cd work
    cp ${./tree-sitter-textproto/grammar.js} grammar.js
    cp ${./tree-sitter-textproto/highlights.scm} queries/highlights.scm
    cp ${./tree-sitter-textproto/test/highlight/textproto.txt} test/highlight/textproto.txt
    # The committed parser (spec 0408 S3): the one the tools ship.
    cp -r ${./tree-sitter-textproto/src} src
    chmod -R u+w src
    cat > tree-sitter.json <<'JSON'
    {
      "grammars": [
        {
          "name": "textproto",
          "camelcase": "Textproto",
          "scope": "source.textproto",
          "file-types": ["textproto", "txt"],
          "highlights": "queries/highlights.scm"
        }
      ],
      "metadata": { "version": "0.0.0", "license": "ISC" }
    }
    JSON
    tree-sitter test
    touch $out
  '';

  # ---------------------------------------------------------------------------
  # WKT proto list — read from the committed SOURCES file at eval time so
  # default.nix never needs updating when the list changes.
  # ---------------------------------------------------------------------------
  wktSources =
    let
      raw  = builtins.readFile ./prototext/wkt/SOURCES;
      lines = pkgs.lib.splitString "\n" raw;
    in
      builtins.filter (l: l != "") lines;

  # ---------------------------------------------------------------------------
  # Sub-file imports
  #
  # rust    — a single Crane workspace: one release build (workspaceBuild)
  #           that every binary and extension is copied out of. All of it
  #           embeds the WKT graph committed under prototext/wkt/prebuilt/
  #           (spec 0401 S1, S2), so nothing waits for the graph below.
  # python  — the grammar's Python module, the full tests, on the rust
  #           extensions.
  # wktRkyv — the graph regenerated by protoback: a leaf, which only
  #           wktDb's schema DB and wkt-prebuilt-check read.
  #
  # All shared Crane artefacts (depsCache, rustTests, etc.) come from the
  # single rust import — Rust sources are compiled exactly once.
  # ---------------------------------------------------------------------------

  rust = import ./nix/rust.nix {
    inherit pkgs protoc crane pythonPkgs pythonBin pythonExecutable
            depsSrc workspaceSrc buf cargoProfile;
  };

  # Crates of another repository built on our workspace (spec 0526).
  consumer = import ./nix/consumer.nix {
    inherit pkgs crane rust workspaceSrc cargoProfile;
  };

  # The consumers ci-quick builds on the workspace (spec 0526, test plan),
  # under tests/consumer/: their locks are ours with their own entries
  # appended (Cargo compares locks parsed under --locked, so the order does
  # not matter), and their URL for us is our public one.
  # The consumers' tests: `quick` in ci-quick (evaluation, recorded graphs,
  # and builds on the quick workspace), `release` in the release ci, which
  # `check --release` runs (spec 0534, test plan 4, 5).
  consumerTests = consumerTestSets.quick;
  consumerReleaseTests = consumerTestSets.release;
  consumerTestSets =
    let
      lib = pkgs.lib;
      url = "https://github.com/ThalesGroup/prototools.git";
      fixtureSrc = dir: trackedSource {
        root    = ./tests/consumer + "/${dir}";
        fileset = ./tests/consumer + "/${dir}";
      };
      lockWith = entry: builtins.readFile ./Cargo.lock + "\n" + entry;
      fixture = command: fixtureWith { inherit command; };
      fixtureWith = extra: consumer.mkConsumer ({
        name = "fixture";
        src  = fixtureSrc "fixture";
        gitUrls = [ url ];
        cargoLockContents = lockWith ''
          [[package]]
          name = "consumer-fixture-app"
          version = "0.1.0"
          dependencies = [
           "fdp_scan_lib",
           "prototext",
           "prototext-core",
           "prototext-upb",
           "tempfile",
           "workspace-hack",
          ]
        '';
      } // extra);
      driftLock = lockWith ''
        [[package]]
        name = "consumer-drift"
        version = "0.1.0"
        dependencies = [
         "prototext-core",
         "serde_json",
         "workspace-hack",
        ]
      '';
      drift = consumer.mkConsumer {
        name = "drift";
        src  = fixtureSrc "drift";
        gitUrls = [ url ];
        cargoLockContents = driftLock;
      };
      ourLock = builtins.fromTOML (builtins.readFile ./Cargo.lock);
      # An eval-time expectation, as a check.
      expect = name: ok: what: pkgs.runCommand name { } (
        if ok then "touch $out" else "echo ${lib.escapeShellArg what} >&2; exit 1");
      # Our lock with one package at another version.
      moved = ourLock // { package = map (p:
        if p.name == "serde_json" then p // { version = "1.0.0"; } else p) ourLock.package; };
      movedProblems = consumer.lockProblems ourLock moved;
      strayProblems = consumer.stubProblems
        { dependencies = { no-such-crate = "1"; workspace-hack = { path = "x"; }; }; }
        ourLock;
      # Spec 0527: a consumer's extensions, on the same layers.
      extensionLock = lockWith ''
        [[package]]
        name = "consumer-ext-stubbed"
        version = "0.1.0"
        dependencies = [
         "prototext-core",
         "pyo3",
         "pyo3-stub-gen",
         "workspace-hack",
        ]

        [[package]]
        name = "consumer-ext-wheel"
        version = "0.1.0"
        dependencies = [
         "prototext-core",
         "pyo3",
         "pyo3-stub-gen",
         "workspace-hack",
        ]
      '';
      namedLock = lockWith ''
        [[package]]
        name = "consumer-ext-wheel"
        version = "0.1.0"
        dependencies = [
         "prototext-core",
         "pyo3",
         "pyo3-stub-gen",
         "workspace-hack",
        ]
      '';
      extension = consumer.mkConsumer {
        name = "extension";
        src  = fixtureSrc "extension";
        gitUrls = [ url ];
        cargoLockContents = extensionLock;
      };
      named = consumer.mkConsumer {
        name = "named";
        src  = fixtureSrc "extension-named";
        gitUrls = [ url ];
        cargoLockContents = namedLock;
      };
      # The wheel, on S1's blocks: maturin, then its check.
      wheelOf = x: dir: x.passthru.mkExtension {
        name = "wheel";
        steps = ''
          set -o pipefail
          consumerMaturin -m $CONSUMER_DIR/${dir}Cargo.toml --out $TMPDIR/wheels 2>&1 \
            | tee $TMPDIR/maturin.log
          consumerMaturinCheck $TMPDIR/maturin.log consumer-ext-wheel
        '';
        installPhase = "mkdir -p $out && cp $TMPDIR/wheels/*.whl $out/";
      };
      imports = name: wheels: pkgs.runCommand name { } ''
        ${pythonExecutable} -m zipfile -e ${wheels}/*.whl site
        PYTHONPATH=site ${pythonExecutable} -c \
          'import consumer_ext_wheel as m; assert "RenderOpts" in m.LINKS, m.LINKS'
        touch $out
      '';
      refused = x: !(builtins.tryEval (builtins.seq x.drvPath true)).success;
      # Spec 0530: a consumer's hakari check, expected to fail with these
      # words in its log.
      hakariFails = name: x: wants: pkgs.runCommand name {
        failed = pkgs.testers.testBuildFailure x.passthru.hakariCheck;
      } ''
        for want in ${lib.escapeShellArgs wants}; do
          grep -qF "$want" $failed/testBuildFailure.log || {
            echo "${name}: the hakari check failed, but its log lacks '$want':" >&2
            cat $failed/testBuildFailure.log >&2; exit 1; }
        done
        touch $out
      '';
      # Spec 0532's fixtures.
      logFixture = extra: consumer.mkConsumer ({
        name = "log";
        src  = fixtureSrc "log";
        gitUrls = [ url ];
        cargoLockContents = lockWith ''
          [[package]]
          name = "consumer-log"
          version = "0.1.0"
          dependencies = [
           "fdp-scan",
           "log",
           "workspace-hack",
          ]
        '';
      } // extra);
      hostOnly = consumer.mkConsumer {
        name = "host-only";
        src  = fixtureSrc "host-only";
        gitUrls = [ url ];
        cargoLockContents = lockWith ''
          [[package]]
          name = "consumer-host-only"
          version = "0.1.0"
          dependencies = [
           "prototext-core",
           "rand",
           "workspace-hack",
          ]
        '';
      };
      nostub = consumer.mkConsumer {
        name = "nostub";
        src  = fixtureSrc "extension-nostub";
        gitUrls = [ url ];
        cargoLockContents = lockWith ''
          [[package]]
          name = "consumer-ext-nostub"
          version = "0.1.0"
          dependencies = [
           "prototext-core",
           "pyo3",
           "workspace-hack",
          ]
        '';
      };
      # G3: a fixture the check refuses, built with the check skipped: the
      # guard must stop its dependencies' layer.
      guardStops = name: x: pkgs.runCommand name {
        failed = pkgs.testers.testBuildFailure x.passthru.deps;
      } ''
        grep -qF "compiled again" $failed/testBuildFailure.log || {
          echo "${name}: the check refused it, but the guard let it build (spec 0532 G3):" >&2
          tail -30 $failed/testBuildFailure.log >&2; exit 1; }
        touch $out
      '';
      ownFeatureLock = lockWith ''
        [[package]]
        name = "consumer-own-feature"
        version = "0.1.0"
        dependencies = [
         "prototools-affinity",
         "workspace-hack",
        ]
      '';
      ownFeature = consumer.mkConsumer {
        name = "own-feature";
        src  = fixtureSrc "own-feature";
        gitUrls = [ url ];
        cargoLockContents = ownFeatureLock;
      };
      # Spec 0534: a library both cdylib and rlib over a crate of ours.
      mixed = extra: consumer.mkConsumer ({
        name = "mixed";
        src  = fixtureSrc "mixed";
        gitUrls = [ url ];
        cargoLockContents = lockWith ''
          [[package]]
          name = "consumer-mixed"
          version = "0.1.0"
          dependencies = [
           "prototext-core",
           "workspace-hack",
          ]
        '';
      } // extra);
      # Spec 0534: units-check on hand-written release graphs, expected to
      # pass or to fail with these words.
      ltoCase = name: graph: expected: want: pkgs.runCommand name {
        nativeBuildInputs = [ pkgs.python3 ];
      } ''
        if python3 -I ${./nix/consumer-hakari.py} units-check ${./tests/consumer/lto/ours.json} /build/source/ \
            ${./tests/consumer/lto + "/${graph}.json"} /build/source/ prototext-core > out; then got=pass; else got=fail; fi
        if [ $got != ${expected} ] || { [ -n ${lib.escapeShellArg want} ] && ! grep -qF ${lib.escapeShellArg want} out; }; then
          echo "${name}: expected ${expected} with '${want}', got $got:" >&2; cat out >&2; exit 1
        fi
        touch $out
      '';
      split = consumer.mkConsumer {
        name = "split";
        src  = fixtureSrc "split";
        gitUrls = [ url ];
        cargoLockContents = lockWith ''
          [[package]]
          name = "arrayvec"
          version = "0.7.9"
          source = "registry+https://github.com/rust-lang/crates.io-index"
          checksum = "47a64a0fd06e123e9e3cf3ad01432af17dcab8185e8023edcf184fe696f9675d"

          [[package]]
          name = "consumer-split-a"
          version = "0.1.0"
          dependencies = [
           "arrayvec",
           "prototext-core",
           "workspace-hack",
          ]

          [[package]]
          name = "consumer-split-b"
          version = "0.1.0"
          dependencies = [
           "arrayvec",
           "prototext-core",
           "workspace-hack",
          ]
        '';
      };
    in { quick = {
      # 2, 3: each command, the guard passing.
      consumer-fixture-build  = fixture "build";
      consumer-fixture-test   = fixture "test";
      consumer-fixture-clippy = fixture "clippy";
      # Spec 0529: clippy on all the consumer's targets, with a feature
      # beyond the defaults: the dev binary and the test target linted, the
      # guard passing (none of ours compiled, our tests not linted).
      consumer-fixture-clippy-all = pkgs.runCommand "consumer-fixture-clippy-all" { } ''
        linted=${fixtureWith {
          command = "clippy"; allTargets = true;
          features = [ "consumer-fixture-app/extra-bin" ];
        }}
        for want in consumer_fixture_extra links; do
          grep -q "/lib$want-[0-9a-f]*\.rmeta$\|/$want-[0-9a-f]*\.rmeta$" $linted || {
            echo "clippy did not lint $want (spec 0529):" >&2; cat $linted >&2; exit 1; }
        done
        touch $out
      '';
      # Spec 0529: a feature of ours, and allTargets beside build, refused.
      consumer-option-refusals = expect "consumer-option-refusals"
        (refused (fixtureWith { command = "build"; features = [ "prototext/wkt-db" ]; })
         && refused (fixtureWith { command = "build"; allTargets = true; }))
        "mkConsumer accepted a feature of ours, or allTargets with build (spec 0529)";
      # 2: another command refused at evaluation.
      consumer-command-refused = expect "consumer-command-refused"
        (!(builtins.tryEval (fixture "doc").drvPath).success)
        "mkConsumer accepted the command doc (spec 0526 S3)";
      # Spec 0530, test plan 1: a feature our build lacks, on a crate we
      # lock: the hakari check fails before any build, naming it and the
      # fragment to send us.
      consumer-hakari-check-drift = hakariFails "consumer-hakari-check-drift"
        drift [ "serde_json" "raw_value" "Send us this fragment" ];
      # 2: a feature of one of our crates that our build never has.
      consumer-hakari-check-own-feature = hakariFails "consumer-hakari-check-own-feature"
        ownFeature [ "prototools-affinity" "sysfs-override" "no stub line fixes" ];
      # Spec 0532, test plan 1: a log feature our build lacks, under crates of
      # ours: refused before any build.
      consumer-unit-check-log = hakariFails "consumer-unit-check-log"
        (logFixture { }) [ "log" "+max_level_debug" "Send us this fragment" ];
      # 7: its fragment holds the log line.
      consumer-unit-fragment-log = pkgs.runCommand "consumer-unit-fragment-log" { } ''
        sed -n '/^\[dependencies\]/,/^\[/p' ${(logFixture { }).passthru.stubFragment} | grep -q '^log = ' || {
          echo "the log fixture's fragment lacks the log line:" >&2
          cat ${(logFixture { }).passthru.stubFragment} >&2; exit 1; }
        touch $out
      '';
      # 2: a locked crate used on the target side where none of ours depends
      # on it: the check passes, and the layers compile none of ours.
      consumer-unit-check-host-only = hostOnly;
      # 3, G3: the check and the guard agree on the refused fixtures.
      consumer-agreement-drift = guardStops "consumer-agreement-drift"
        (consumer.mkConsumer {
          name = "drift"; src = fixtureSrc "drift"; gitUrls = [ url ];
          cargoLockContents = driftLock;
          skipCheckForTests = true; });
      consumer-agreement-log = guardStops "consumer-agreement-log"
        (logFixture { skipCheckForTests = true; });
      consumer-agreement-own-feature = guardStops "consumer-agreement-own-feature"
        (consumer.mkConsumer {
          name = "own-feature"; src = fixtureSrc "own-feature"; gitUrls = [ url ];
          cargoLockContents = ownFeatureLock;
          skipCheckForTests = true; });
      # 4: a crate of ours from git, on recorded graphs.
      consumer-units-git-source = pkgs.runCommand "consumer-units-git-source" {
        nativeBuildInputs = [ pkgs.python3 ];
      } ''
        if python3 -I ${./nix/consumer-hakari.py} units-check ${./tests/consumer/units/ours.json} /build/source/ \
            ${./tests/consumer/units/from-git.json} /build/source/ prototext-core > out; then
          echo "a crate of ours from git passed the check" >&2; exit 1
        fi
        grep -qF "comes from git+https://github.com/ThalesGroup/prototools.git" out
        touch $out
      '';
      # 5: the stub's build script carries its host-side lines into our build.
      consumer-stub-build-script = pkgs.runCommand "consumer-stub-build-script" {
        nativeBuildInputs = [ pkgs.jq ];
      } ''
        jq -e '.units as $u | [$u[] | select((.pkg_id | test("consumer-features")) and .mode == "build"
               and (.target.kind | index("custom-build")))
               | .dependencies[] | $u[.index].pkg_id | select(test("rand_chacha"))] | length > 0' \
          ${consumer.ourGraphs}/build.json > /dev/null || {
          echo "the stub's host-side lines do not reach our build (spec 0532 S4)" >&2; exit 1; }
        touch $out
      '';
      # 6: a wheel without pyo3-stub-gen: no unit of ours in its closure, so
      # the unit check passes; consumerMaturinCheck names pyo3-build-config.
      consumer-extension-nostub = pkgs.runCommand "consumer-extension-nostub" {
        failed = pkgs.testers.testBuildFailure (nostub.passthru.mkExtension {
          name = "wheel";
          steps = ''
            set -o pipefail
            consumerMaturin -m $CONSUMER_DIR/wheel/Cargo.toml --out $TMPDIR/wheels 2>&1 \
              | tee $TMPDIR/maturin.log
            consumerMaturinCheck $TMPDIR/maturin.log consumer-ext-nostub
          '';
          installPhase = "mkdir -p $out";
        });
      } ''
        log=$failed/testBuildFailure.log
        grep -qF "pyo3-build-config" $log
        if grep -qF "would compile again in maturin" $log; then
          echo "the unit check refused a wheel whose closure holds none of ours" >&2; exit 1
        fi
        touch $out
      '';
      # Spec 0533, test plan 1: one of our edges moved in a consumer's lock
      # (bindgen's itertools, as cargo moved it on 2026-12-04), named.
      consumer-lock-edge-moved = let
        edgeMoved = ourLock // { package = map (p:
          if p.name == "bindgen" then p // { dependencies = map (d:
            if d == "itertools 0.10.5" then "itertools 0.11.0" else d) p.dependencies; }
          else p) ourLock.package; };
        problems = consumer.lockProblems ourLock edgeMoved;
        # A patch that did not apply, and another lock format.
        unused = consumer.lockProblems ourLock (ourLock // { patch.unused = [ { name = "prototext-core"; version = "0.4.0"; } ]; });
        format = consumer.lockProblems ourLock (ourLock // { version = 3; });
      in expect "consumer-lock-edge-moved"
        (problems == [ "bindgen 0.72.1 -> itertools: 0.11.0 in the consumer's lock, 0.10.5 in ours" ]
         && builtins.any (lib.hasInfix "[[patch.unused]]") unused
         && builtins.any (lib.hasPrefix "lock format version 3") format)
        "lockProblems: ${builtins.toJSON [ problems unused format ]}";
      # Spec 0533, test plan 1 to 5: the resolutions, on the fixture
      # registry, offline: a whim refused, a necessary move and the joint
      # determination, the consumer's own conflict, a second version, the
      # pin-back pass.
      consumer-lock-cases = pkgs.runCommand "consumer-lock-cases" {
        nativeBuildInputs = [ pkgs.cargo pkgs.rustc pkgs.python3 ];
      } ''
        cp -r --no-preserve=mode ${./tests/consumer/registry} registry
        bash ${./tests/consumer/lock-cases.sh} ${./nix/consumer-lock.py} $PWD/registry $TMPDIR/cases
        touch $out
      '';
      # 3: the unit check names a dependency that moved, with both versions.
      consumer-units-dependency-message = pkgs.runCommand "consumer-units-dependency-message" {
        nativeBuildInputs = [ pkgs.python3 ];
      } ''
        ! python3 -I ${./nix/consumer-hakari.py} units-check ${./tests/consumer/units/dep-ours.json} /build/source/ \
            ${./tests/consumer/units/dep-theirs.json} /build/source/ prototext-core > out
        grep -qF "dependency itertools 0.11.0 here, 0.10.5 in ours" out
        ! grep -qF "no stub line fixes" out
        touch $out
      '';
      # S5: build inputs ours lacks, refused at evaluation.
      consumer-buildinputs-refused = expect "consumer-buildinputs-refused"
        (refused (fixtureWith { command = "build"; buildInputs = [ pkgs.zlib ]; }))
        "mkConsumer accepted a build input ours lacks (spec 0532 S5)";
      # 3: two consumer crates splitting a crate only they use: covered (N2),
      # and the layers compile none of ours.
      consumer-split-features = split;
      # 5: two fragments sharing crates merge to the union.
      consumer-features-merge = pkgs.runCommand "consumer-features-merge" {
        nativeBuildInputs = [ pkgs.python3 ];
      } ''
        python3 -I ${./nix/consumer-hakari.py} merge ${./tests/consumer/fragments}/a.toml \
          ${./tests/consumer/fragments}/b.toml > merged
        cat merged
        grep -qx 'flate2 = { version = "1", features = \["rust_backend", "zlib-rs"\] }' merged
        grep -qx 'sha1 = { version = "0.10", default-features = false, features = \["compress", "oid"\] }' merged
        touch $out
      '';
      # 1: the guard's clauses, on recorded messages.
      consumer-guard-clauses = pkgs.runCommand "consumer-guard-clauses" {
        nativeBuildInputs = [ pkgs.jq ];
        CONSUMER_GUARD_JQ = ./nix/consumer-guard.jq;
      } ''
        cp -r --no-preserve=mode ${./tests/consumer/guard} guard
        cd guard
        source ${./nix/consumer-guard.sh}
        check() {
          local case=$1 expected=$2 want=$3
          cargoWithProfile() { cat $case.jsonl; [ ! -f $case.stderr ] || cat $case.stderr >&2; }
          if (consumer_guard "$case" args.json build) 2> $case.err; then got=pass; else got=fail; fi
          if [ $got != $expected ] || { [ -n "$want" ] && ! grep -qF "$want" $case.err; }; then
            echo "consumer-guard $case: expected $expected with '$want', got $got:" >&2
            cat $case.err >&2; exit 1
          fi
        }
        check from-git     fail "comes from the consumer's URL"
        check patch-unused fail "was not used"
        check blind        fail "no unit fresh"
        check again        fail "compiled again workspace-hack"
        check passes       pass ""
        grep -qx "false consumer-fixture-app /build/source/target/quick/consumer-fixture-app" \
          $TMPDIR/consumer-execs
        touch $out
      '';
      # 5: a package of ours moved in the consumer's lock, named.
      consumer-lock-subset = expect "consumer-lock-subset"
        (builtins.any (p: lib.hasPrefix "serde_json 1.0.149: missing" p) movedProblems
         && consumer.lockProblems ourLock ourLock == [ ])
        "lockProblems: ${builtins.toJSON movedProblems}";
      # 6: S5's check refuses a crate we don't use.
      consumer-features-stray = expect "consumer-features-stray"
        (builtins.any (lib.hasPrefix "no-such-crate:") strayProblems)
        "stubProblems: ${builtins.toJSON strayProblems}";
      # Spec 0527, test plan 1: the cdylib in lib/, the post_build binary in
      # bin/, the guard passing.
      consumer-extension-build = pkgs.runCommand "consumer-extension-build" { } ''
        test -f ${extension}/lib/libconsumer_ext_stubbed.so
        test -x ${extension}/bin/consumer-ext-stubbed-post-build
        [ "$(ls ${extension}/lib)" = libconsumer_ext_stubbed.so ] || {
          echo "lib/ holds more than the consumer's cdylib: $(ls ${extension}/lib)" >&2; exit 1; }
        touch $out
      '';
      # 2: the wheel on mkExtension, none of ours compiled, importable.
      consumer-extension-wheel = imports "consumer-extension-wheel" (wheelOf extension "wheel/");
      # 3: the crate naming workspace-hack at our URL itself.
      consumer-extension-named-hack = imports "consumer-extension-named-hack" (wheelOf named "wheel/");
      # 4: consumerMaturinCheck on recorded maturin logs.
      consumer-maturin-check = pkgs.runCommand "consumer-maturin-check" {
        nativeBuildInputs = [ pkgs.jq ];
      } ''
        cp -r --no-preserve=mode ${./tests/consumer/maturin} m
        cd m
        export CONSUMER_GUARD_ARGS=$PWD/args.json
        source ${./nix/consumer-maturin.sh}
        check() {
          local log=$1 expected=$2 want=$3; shift 3
          if (consumerMaturinCheck $log "$@") 2> err; then got=pass; else got=fail; fi
          if [ $got != $expected ] || { [ -n "$want" ] && ! grep -qF "$want" err; }; then
            echo "consumerMaturinCheck $log $*: expected $expected with '$want', got $got:" >&2
            cat err >&2; exit 1
          fi
        }
        check passes.log      pass "" consumer-ext-wheel
        check ours.log        fail "compiled prototext-core again" consumer-ext-wheel
        check third-party.log fail "compiled serde_json again" consumer-ext-wheel
        check blind.log       fail "shows nothing compiled" consumer-ext-wheel
        check passes.log      fail "is a crate of ours" prototext-core
        touch $out
      '';
      # 5: refusals at evaluation.
      consumer-extension-refusals = expect "consumer-extension-refusals"
        (refused (extension.passthru.mkExtension {
            steps = ""; installPhase = ""; env.PROTOC = "/nowhere"; })
         && refused (consumer.mkConsumer {
            name = "collision"; src = fixtureSrc "collision"; gitUrls = [ url ];
            cargoLockContents = builtins.readFile ./Cargo.lock; }))
        "mkExtension accepted a reserved variable, or mkConsumer a crate named workspace-hack (spec 0527)";
      # Spec 0534, test plan 1: a mixed library target refused at
      # evaluation; the crate-type rule, cargo's: a dylib alone refused, a
      # staticlib alone or a cdylib alone allowed, proc macros exempt.
      consumer-mixed-refused = expect "consumer-mixed-refused"
        (refused (mixed { })
         && consumer.isMixed [ "cdylib" "rlib" ] && consumer.isMixed [ "lib" "staticlib" ]
         && consumer.isMixed [ "dylib" ]
         && !(consumer.isMixed [ "staticlib" ]) && !(consumer.isMixed [ "cdylib" ])
         && !(consumer.isMixed [ "cdylib" "staticlib" ]) && !(consumer.isMixed [ "lib" ])
         && !(consumer.isMixed [ "proc-macro" ]))
        "mkConsumer accepted a mixed library target, or isMixed departs from cargo's rule (spec 0534 S3)";
      # 2: a third-party mixed unit whose closure meets ours, refused; one
      # whose closure is its own, passing; cargo's modes on the first.
      consumer-lto-shared = ltoCase "consumer-lto-shared" "shared" "fail" "c-api 1.0.0, target c_api";
      consumer-lto-disjoint = ltoCase "consumer-lto-disjoint" "disjoint" "pass" "";
      consumer-lto-modes = pkgs.runCommand "consumer-lto-modes" {
        nativeBuildInputs = [ pkgs.python3 ];
      } ''
        python3 -I ${./nix/consumer-hakari.py} lto-modes ${./tests/consumer/lto/shared.json} \
          | diff - ${./tests/consumer/lto/shared.modes}
        touch $out
      '';
      # 3: our invariant's check, failing on a graph with a mixed unit.
      no-mixed-library-unit-fails = pkgs.runCommand "no-mixed-library-unit-fails" {
        nativeBuildInputs = [ pkgs.python3 ];
      } ''
        if python3 -I ${./nix/consumer-hakari.py} mixed-check ${./tests/consumer/lto/shared.json} > out; then
          echo "mixed-check passed a graph with a mixed unit" >&2; exit 1
        fi
        grep -qF c_api out
        touch $out
      '';
    };
    # Spec 0534, test plan 4, 5: on our release workspace.
    release = {
      # 4: each command, the guard passing: none of ours compiled.
      consumer-release-fixture-build  = fixture "build";
      consumer-release-fixture-test   = fixture "test";
      consumer-release-fixture-clippy = fixture "clippy";
      # The cdylib-alone extension and the rlib-only wheel through
      # maturin (form 1), none of ours compiled.
      consumer-release-extension-build = extension;
      consumer-release-extension-wheel = imports "consumer-release-extension-wheel" (wheelOf extension "wheel/");
      # 5: the mixed fixture, its check skipped: the guard stops it.
      consumer-release-agreement-mixed = guardStops "consumer-release-agreement-mixed"
        (mixed { skipCheckForTests = true; });
    };
    };

  python = import ./nix/python.nix {
    inherit pkgs pythonPkgs pythonBin protoc;
    inherit (rust) metaCommon pyprojectVersion;
    prototext = rust.prototext;
    inherit (rust) prototextCodec fdpScanLib prototextGraphLib protoback;
  };

  # What `cargo package` needs besides the workspace: the README the
  # crates' manifests name (`readme = "../README.md"`), left out of
  # workspaceSrc so that editing it rebuilds no tool (spec 0485 S9).
  cratesIoSrc = trackedSource {
    root    = ./.;
    fileset = pkgs.lib.fileset.unions [
      workspaceFileset
      ./README.md
    ];
  };

  cratesIo = import ./nix/crates-io.nix {
    inherit pkgs crane protoc;
    workspaceSrc = cratesIoSrc;
    inherit (rust) commonArgs;
  };

  pypi = import ./nix/pypi.nix {
    inherit pkgs pythonPkgs;
    inherit (rust) workspaceBuild;
    inherit (python) treeSitterTextprotoPkg;
  };

  # The WKT scoring graph, generated by protoback from the code as it is
  # (spec 0487 S3; reproto generated it before, byte for byte the same).
  # proto filenames are read from prototext/wkt/SOURCES at eval time.
  #
  # No shipped binary embeds this one: they all embed the copy committed
  # under prototext/wkt/prebuilt/ (spec 0401 S2), and wkt-prebuilt-check
  # below fails `ci` when the two differ (S3). wktDb takes its schema DB
  # (wkt-db.desc, proto/) from here.
  wktRkyv = pkgs.runCommand "wkt-rkyv" {
    strictDeps = true;
    nativeBuildInputs = [
      protoc
      rust.protoback
    ];
  } ''
    set -euo pipefail
    mkdir -p "$out"

    # Compile WKT .proto files (from prototext/wkt/SOURCES) into one FDS,
    # source-retention options kept: the decompiled copies users browse
    # are then the official sources (descriptor.proto's extension
    # declarations), not what generated code embeds. The scoring graph is
    # the same either way (spec 0524).
    protoc \
      --descriptor_set_out="$out/wkt.desc" \
      --include_imports \
      --retain_options \
      ${pkgs.lib.concatStringsSep " \\\n      " wktSources}

    # Build the Hopcroft scoring graph from the WKT descriptor.
    # protoback -I takes a directory of .pb files; DESCRIPTOR_FILES are positional.
    # --schema-db-out writes wkt-db.desc and wkt-db/{hopcroft,index}.rkyv.
    # We copy hopcroft.rkyv to $out/wkt.rkyv for the build.rs fast-path.
    # --emit-extension-ranges is required, not optional: protoscan scores
    # descriptors under Policy::Scan against this graph, and that policy
    # asserts the graph carries range data (spec 0238 S9, spec 0239 S2).
    #
    # -O writes the decompiled .proto sources into the stub's `proto`
    # child (spec 0228 S2), which is the one path protoback allows inside
    # the reserved stub directory and exactly where protolens's
    # --proto-root falls back to (spec 0155 G2). Emitting it here rather
    # than in a second derivation keeps the sources, the .desc and the
    # .rkyv the Rust fast path is built against from ever drifting apart.
    #
    # The stub is `wkt-db`, not `wkt`: $out/wkt.desc is already the raw
    # protoc output above, and -I hands protoback that whole directory.
    #
    protoback \
      --schema-db-out="$out/wkt-db.desc" \
      --emit-extension-ranges \
      -I "$out" \
      -O "$out/wkt-db/proto" \
      wkt.desc
    cp "$out/wkt-db/hopcroft.rkyv" "$out/wkt.rkyv"
    cp "$out/wkt-db/index.rkyv"    "$out/wkt_index.rkyv"
  '';

  # ---------------------------------------------------------------------------
  # wktDb — the well-known types as the toolset's default descriptor set
  # (spec 0228). Carries wktRkyv's schema-DB output under its user-facing
  # names, plus the setup-hook that exports PROTOTEXT_DESCRIPTOR_SET.
  #
  # The layout is load-bearing, not decorative: every consumer derives its
  # sidecars from the descriptor path with the extension stripped, so this
  # one variable delivers scoring (hopcroft.rkyv), lazy type lookup
  # (index.rkyv) and protolens's jump-to-definition (proto/) at once.
  #
  # A derivation of its own, rather than the hook on wktRkyv: wktRkyv is a
  # build input of prototext (full), so its setup-hook would fire inside
  # that build — and inside the Python test derivations below it — which is
  # exactly the leak spec 0228 S8 exists to prevent.
  # ---------------------------------------------------------------------------
  # The committed graph is what ships (spec 0401 S2); this keeps it honest
  # (S3). A stale copy fails `ci` like a failing test, and says how to fix
  # it. With nothing waiting for the tests, `nix-build -A wkt-rkyv` works
  # even across a GRAPH_VERSION bump, so the refresh is always this.
  wktPrebuiltCheck = pkgs.runCommand "wkt-prebuilt-check" { } ''
    stale=0
    for f in wkt.rkyv wkt_index.rkyv; do
      cmp -s ${wktRkyv}/$f ${./prototext/wkt/prebuilt}/$f || stale=1
    done
    if [ "$stale" = 1 ]; then
      echo "prototext/wkt/prebuilt/ is stale. Refresh it with:" >&2
      echo "  cp \$(nix-build -A wkt-rkyv)/{wkt,wkt_index}.rkyv prototext/wkt/prebuilt/" >&2
      exit 1
    fi
    touch $out
  '';

  wktDb = pkgs.runCommand "wkt-db" {
    meta = rust.metaCommon // {
      description = "Well-known protobuf types as a prototools schema database";
    };
  } ''
    set -euo pipefail
    install -Dm444 ${wktRkyv}/wkt-db.desc "$out/share/prototools/wkt.desc"
    cp -r ${wktRkyv}/wkt-db "$out/share/prototools/wkt"
    chmod -R u+w "$out/share/prototools/wkt"

    mkdir -p "$out/nix-support"
    echo "export PROTOTEXT_DESCRIPTOR_SET=$out/share/prototools/wkt.desc" \
      > "$out/nix-support/setup-hook"
  '';

  shells = import ./nix/shells.nix {
    inherit pkgs pythonPkgs pythonBin pythonExecutable buf protoc;
    inherit (rust) prototext protolens protoback;
    inherit (python) lintDeps lintSettings;
    inherit (rust) protoscan pyo3EnvironmentSignature;
    inherit wktDb userShellTools;
    # The demos' inputs — the googleapis database, the grpconf stage, the
    # life binaries — are not passed: each demo has its own shell
    # (spec 0394, demoShells below).
    repoRoot    = toString ./.;
    rustcVersion = pkgs.rustc.unwrapped.version;
  };

  # ---------------------------------------------------------------------------
  # bobappDemo — the demo binary for grpconf2026 (separate Cargo workspace,
  # spec 0241 S1).  Built from demo/bobapp/default.nix; not wired into ci or
  # full-tests.
  #
  # variant = "bobapp" matches the descriptor file bobapp.desc and the crate
  # binary name, so postInstall's rename is skipped (see demo/bobapp/default.nix).
  # nix/grpconf2026-demo.nix stages it as the deck's bob/app (spec 0404).
  # ---------------------------------------------------------------------------
  bobappDemo = import ./demo/bobapp/default.nix {
    inherit pkgs crane;
    variant    = "bobapp";
    bobappDesc = python.bobappDesc;
    extraDesc  = python.bobappExtraDesc;
  };

  # ---------------------------------------------------------------------------
  # grpconf-demo — read-only stage for the gRPConf 2026 live demo.
  #
  # Contains the demo binary and pre-minted fixtures.  beats/ is committed
  # source and is used directly from the working tree; it is not included here.
  #
  #   $out/bin/bobapp          the demo binary (Places embedded; Routes via extra pool)
  #   $out/capture             one SearchText request body (spec 0350 G5)
  #   $out/logfile             the log with four anomalies (Routes entries first)
  #
  # googleapis is not included: $PROTOTEXT_GOOGLEAPIS_SET already provides it.
  #
  # Build once:     nix-build -A grpconf-demo
  # Staged into grpconf2026/bob/ via grpconfTalk.deck (spec 0404 S1, S2).
  # ---------------------------------------------------------------------------
  grpconfDemo = pkgs.runCommand "grpconf-demo" { } ''
    set -euo pipefail
    mkdir -p "$out/bin"

    # The demo binary.
    cp ${bobappDemo}/bin/bobapp "$out/bin/bobapp"

    # Committed fixtures: the pre-minted request capture and log.
    cp ${./grpconf2026/fixtures/bobshark} "$out/capture"
    cp ${./grpconf2026/fixtures/boblog}   "$out/logfile"
  '';

  # ---------------------------------------------------------------------------
  # Convenience bundle: prototext + protolens + protoback + protoscan, and
  # git-seriate and git-seriate-fdp
  #
  # wktDb contributes no binary — it is here for its setup-hook, which
  # exports PROTOTEXT_DESCRIPTOR_SET (spec 0228 S4). It is the only path
  # with one, so the join has no conflict to resolve.
  # ---------------------------------------------------------------------------
  prototools = pkgs.symlinkJoin {
    name   = "prototools";
    paths  = [ rust.prototext rust.protolens rust.protoback rust.protoscan
               rust.gitSeriate rust.gitSeriateFdp wktDb ];
  };

  # The user shell's tools, which its hook builds itself, bounded (spec
  # 0489 S1): the derivations nix-build builds, so that either reuses the
  # other's; no more than the shell had.
  userShellTools = pkgs.symlinkJoin {
    name   = "prototools-user-shell-tools";
    paths  = [ rust.prototext rust.protolens rust.protoback rust.protoscan wktDb ];
  };

  # Spec 0489 S2: how to bound a build, said once per evaluation of an
  # output (each depends on this one expression); not by the user shell,
  # whose hook builds bounded, nor without the `boundHint` argument (a
  # downstream importing this file), nor under PROTOTOOLS_QUIET
  # (scripts/check, the workflow).
  buildHint =
    if !boundHint || builtins.getEnv "PROTOTOOLS_QUIET" != "" then null
    else builtins.trace ''
      prototools: on a machine with little memory, bound the build:
        nix-build -A prototools --max-jobs 1 --cores 2
      (README, "Building with Nix"; PROTOTOOLS_QUIET=1 hides this)'' null;
  # Outputs that do not say it: the user shell (S2), and the protobuf
  # release, which downstream builds import as data.
  unhinted = [ "user-shell" "protobufRelease" ];

  # Fails when a store path whose name contains one of `deny` enters the
  # closure of `roots` (spec 0374 S2). Names, not paths, so a leak is caught
  # whatever its hash; the log lists every offender.
  mkClosureCheck = { name, roots, deny }:
    let info = pkgs.closureInfo { rootPaths = roots; };
    in pkgs.runCommand name { } ''
      found=0
      for pattern in ${pkgs.lib.escapeShellArgs deny}; do
        if grep -F -- "$pattern" ${info}/store-paths; then found=1; fi
      done
      if [ "$found" = 1 ]; then
        echo "denied store paths in the closure (patterns: ${pkgs.lib.concatStringsSep " " deny})" >&2
        exit 1
      fi
      touch $out
    '';

  # Spec 0545, invariant 0005: the lock guard on its fixture locks. Added
  # packages and a gained edge pass; a moved edge and a moved version fail,
  # named; --allow-moves passes them.
  lockGuardCases = pkgs.runCommand "lock-guard-cases" {
    nativeBuildInputs = [ pkgs.python3 ];
  } ''
    guard="python3 -I ${./scripts/lock-guard.py}"
    cases=${./tests/lock-guard}
    $guard $cases/base.lock $cases/grown.lock > out
    grep -qF "gained an edge (a feature turned on): dep 1.0.0 -> extra 2.0.0" out
    grep -qF "nothing locked moved" out
    if $guard $cases/base.lock $cases/edge-moved.lock 2> err; then
      echo "a moved edge passed" >&2; exit 1; fi
    grep -qF "moved: dep 1.0.0 -> tool: 0.10.5 in the base lock, 0.11.0 now" err
    if $guard $cases/base.lock $cases/version-moved.lock 2> err; then
      echo "a moved version passed" >&2; exit 1; fi
    grep -qF "moved: tool 0.10.5: gone from the lock (now 0.10.6, 0.11.0)" err
    $guard --allow-moves $cases/base.lock $cases/version-moved.lock 2> err
    grep -qF "move(s) allowed" err
    touch $out
  '';

  # Spec 0561: the manual's links between its pages, and their anchors.
  # Python alone, no tool built: a broken link fails before any build.
  manualLinks = pkgs.runCommand "manual-links" {
    strictDeps = true;
    nativeBuildInputs = [ pkgs.python3 ];
    manual = trackedSource {
      root    = ./docs/manual;
      fileset = ./docs/manual;
    };
  } ''
    python3 -I ${./scripts/manual-links.py} $manual
    touch $out
  '';

  # Spec 0556 S9, S10: the manual's examples, run with the built tools and
  # their output compared; every command run by one, or named with its
  # reason in the fixtures' not-run.tsv. The fixtures are text, built into
  # their binaries by protoc and the shell (D5).
  manualExamples = pkgs.runCommand "manual-examples" {
    nativeBuildInputs = [
      pkgs.python3 pkgs.git protoc pkgs.mandoc
      rust.prototext rust.protoscan rust.protoback rust.protolens
      rust.gitSeriate rust.gitSeriateFdp rust.prototoolsMcp
    ];
    manual = trackedSource {
      root    = ./docs/manual;
      fileset = ./docs/manual;
    };
  } ''
    cp -r $manual manual
    chmod -R u+w manual
    python3 -I ${./scripts/manual-examples.py} manual
    # Test plan 2: every man page read back with no warning but two, both
    # known: the date, left empty so that a build is reproducible; and
    # clap_mangen's breaks around an option's possible values.
    mkdir man
    PROTOTEXT_GEN_MAN=man prototext
    PROTOSCAN_GEN_MAN=man protoscan
    PROTOBACK_GEN_MAN=man protoback
    PROTOLENS_GEN_MAN=man protolens
    GIT_SERIATE_GEN_MAN=man git-seriate
    GIT_SERIATE_FDP_GEN_MAN=man git-seriate-fdp
    PROTOTOOLS_MCP_GEN_MAN=man prototools-mcp
    mandoc -T lint -W warning man/*.1 2>&1 \
      | grep -vE 'missing date, using "": TH|skipping paragraph macro: br (before|after) sp' \
      > lint || true
    if [ -s lint ]; then cat lint >&2; exit 1; fi
    touch $out
  '';

  # Spec 0374 S2: the regular bundle carries no build inputs. (wl-clipboard
  # and perl are allowed here: they are the desktop clipboard feature.)
  prototoolsClosureCheck = mkClosureCheck {
    name  = "prototools-closure-check";
    roots = [ prototools ];
    deny  = [ "-deps-deps" "winapi" "cargo-package" ];
  };

  # The GreHack 2026 game of life and its tap (spec 0375): a separate Cargo
  # project, like bobapp, and not in `ci`; the workshop image's workflow
  # builds it, unit tests included, on both architectures.
  grehackLife = import ./grehack2026/game/default.nix { inherit pkgs crane protoc; };

  # What the GreHack 2026 talk needs beyond the prototools, defined once for
  # the demo shell and the workshop image (spec 0403).
  grehackDemo = import ./nix/grehack2026-demo.nix {
    inherit pkgs protoc wktDb;
    telepromptSrc = ./bin/teleprompt;
    deckSrc       = ./grehack2026;
    inherit (rust) neovimLean bufLean;
  };

  # The same for the gRPConf 2026 talk, which the image also carries as a
  # stretch goal (spec 0404).
  grpconfTalk = import ./nix/grpconf2026-demo.nix {
    inherit pkgs protoc wktDb grpconfDemo;
    inherit (grehackDemo) teleprompt;
    inherit (rust) neovimLean bufLean;
    inherit (python) googleapisDb googleapisPbs;
    deckSrc = ./grpconf2026;
  };

  # The GreHack 2026 workshop image (spec 0374).
  grehack2026 = import ./nix/grehack2026.nix {
    inherit pkgs wktDb mkClosureCheck gitRevision grehackDemo grpconfTalk;
    life = grehackLife;
    inherit (rust) prototext protolens protoback;
    inherit (python) googleapisDb googleapisPbs;
    inherit (rust) protoscan;
  };

  # One shell per demo directory (spec 0394): grehack2026/shell.nix and
  # grpconf2026/shell.nix select these. Built from Nix only, never from
  # target/release/.
  demoShells = import ./nix/demo-shells.nix {
    inherit pkgs wktDb grehackDemo grpconfTalk;
    grehackRuntime = grehack2026.runtime;
    inherit (rust) prototext protolens protoback;
    inherit (rust) protoscan;
  };

  # Both demo shells, built (spec 0565): the game, bobapp, the decks and the
  # tools they carry. Neither is a ci member; scripts/check --nix builds
  # them before every push, in the quick world (demo-shells-quick).
  demoShellsBuilt = pkgs.linkFarmFromDrvs "demo-shells" [
    demoShells.grehack2026-shell
    demoShells.grpconf2026-shell
  ];

  # ---------------------------------------------------------------------------
  # CI targets
  #
  # ci        — builds all packages and runs quick tests/linters.
  #             Use: nix-build -A ci  (also the default target).
  # full-tests — ci plus stress tests and slow integration tests.
  #             Use: nix-build -A full-tests
  # ---------------------------------------------------------------------------
  # ci's members; scripts/protobuf-release-check reads their build
  # closure (spec 0462 S3).
  ciMembers = [
    rust.rustFmt rust.rustClippy rust.rustTests rust.descriptorAccessCheck rust.hakariCheck
    rust.prototext rust.protolens
    rust.prototextCodec rust.fdpScanLib rust.prototextGraphLib
    rust.protoscan rust.gitSeriate rust.gitSeriateFdp rust.prototoolsMcp
    python.fdpScanTests python.prototextCodecTests
    python.pythonLint python.pythonRuff
    treeSitterTextprotoHighlightTest treeSitterTextprotoCheck
    wktVariantCheck upbReleaseCheck descriptorCopiesCheck
    wktDb wktPrebuiltCheck prototextFixturesCheck fdpScanCorpusCheck
    prototoolsClosureCheck lockGuardCases manualExamples manualLinks
    completionTests ciWorkflowCheck
    # nixpkgsStaging builds in its own workflow (nixpkgs-staging.yml): two
    # more full Rust builds would weigh on every CI run. The check stays.
    nixpkgsStagingCheck
    # Spec 0526: the stub's check, and prototext's build script paths (S5, S6).
    consumer.consumerFeaturesCheck consumer.consumerFeaturesMerged prototextBuildPaths
  ]
  # Spec 0534 S3: our invariant, in either profile (nothing compiled).
  ++ [ consumer.noMixedLibraryUnit ]
  # Spec 0544 S6: IDA exists on x86_64 Linux only.
  ++ pkgs.lib.optional (pkgs.stdenv.hostPlatform.system == "x86_64-linux") idaRecipesEval
  # The consumers: their quick tests in ci-quick, their release ones in the
  # release ci (spec 0534).
  ++ (if cargoProfile == "quick" then builtins.attrValues consumerTests
      else builtins.attrValues consumerReleaseTests);

  # prototext's build script names its inputs relative to its package
  # (spec 0526 S6): an absolute path would have a moved tree, or a
  # consumer's build on ours, run it and compile prototext again.
  prototextBuildPaths = pkgs.runCommand "prototext-build-paths" {
    nativeBuildInputs = [ pkgs.zstd ];
  } ''
    zstd -dc ${rust.workspaceArtifacts}/target.tar.zst | tar -x --wildcards '*/build/prototext-*/output'
    outputs=$(find . -regextype egrep -regex '.*/build/prototext-[0-9a-f]+/output')
    [ -n "$outputs" ] || { echo "prototext's build script output not found" >&2; exit 1; }
    if grep -H 'rerun-if-changed=/' $outputs >&2; then
      echo "prototext's build script prints absolute paths (spec 0526 S6)" >&2
      exit 1
    fi
    touch $out
  '';

  # Spec 0544 S6: the IDA recipes, evaluated only. Their installer sits
  # behind a login, so nothing is built: each derivation is computed
  # (instantiated), which a broken recipe fails. On the main pin's own
  # source, unfree packages allowed (IDA's license).
  idaRecipesEval =
    let
      ida = import ./integrations/ida {
        pkgs = import pkgs.path {
          inherit (pkgs) system;
          config.allowUnfree = true;
        };
      };
      drvs = map (d: builtins.unsafeDiscardStringContext d.drvPath) [
        ida.ida-pro ida.idalib-python ida.idalib-mcp ida.idapro-py ida.hexrays-ida-mcp
        ida.ida-free
      ];
    in
    pkgs.writeText "ida-recipes-eval" (builtins.concatStringsSep "\n" drvs + "\n");

  ci = pkgs.linkFarmFromDrvs "ci" ciMembers;

  # ci-no-clippy — same as ci but without rustClippy.
  # Used on platforms where clippy is known to fail (e.g. macos-15-intel).
  ci-no-clippy = pkgs.linkFarmFromDrvs "ci-no-clippy" [
    rust.rustFmt rust.rustTests rust.descriptorAccessCheck rust.hakariCheck
    rust.prototext rust.protolens
    rust.prototextCodec rust.fdpScanLib rust.prototextGraphLib
    rust.protoscan rust.gitSeriate rust.gitSeriateFdp rust.prototoolsMcp
    python.fdpScanTests python.prototextCodecTests
    python.pythonLint python.pythonRuff
    treeSitterTextprotoHighlightTest treeSitterTextprotoCheck
    wktDb wktPrebuiltCheck prototextFixturesCheck fdpScanCorpusCheck
    prototoolsClosureCheck lockGuardCases manualExamples manualLinks
    completionTests ciWorkflowCheck
    # nixpkgsStaging builds in its own workflow (nixpkgs-staging.yml): two
    # more full Rust builds would weigh on every CI run. The check stays.
    nixpkgsStagingCheck
  ];

  # ---------------------------------------------------------------------------
  # nixpkgs staging (spec 0405 S6, S7): the files under nixpkgs/ are what a
  # nixpkgs PR submits. nixpkgsStaging builds each staged recipe from the
  # local tree, as nixpkgs builds it from the tag: same callPackage, with src
  # and the vendored dependencies taken from here, so no hash needs updating
  # between releases.
  # ---------------------------------------------------------------------------
  # stagingSrc: the workspace, plus what the Python recipes build from
  # (the grammar's binding) and the extensions' test suites.
  stagingSrc =
    let
      fs = pkgs.lib.fileset;
      noPyc = dir: fs.difference dir (fs.fileFilter (f: f.hasExt "pyc") dir);
    in trackedSource {
      root    = ./.;
      fileset = fs.unions [
        workspaceFileset
        (noPyc ./tree-sitter-textproto)
        (noPyc ./prototext-pyo3/tests)
        (noPyc ./fdp-scan-pyo3/tests)
      ];
    };

  # Each staged recipe, built as nixpkgs builds it from the tag, but from a
  # local source (workspaceSrc for the Rust applications, which need nothing
  # else), with the vendored
  # dependencies of the local Cargo.lock and the version the tree carries
  # (for the version checks).
  #   prototext (PR 1), protoscan (PR 2, spec 0407 S8), protolens (PR 4,
  #   spec 0410 S4), protoback and git-seriate (spec 0486 S4): Rust
  #   applications;
  #   the four python3Packages libraries, which took reproto's source,
  #   version and vendored crates (PR 3, spec 0411 S6) until reproto was
  #   retired (spec 0487), and now fetch their own.
  stagedRust = {
    prototext = ./nixpkgs/pkgs/by-name/pr/prototext/package.nix;
    protoscan = ./nixpkgs/pkgs/by-name/pr/protoscan/package.nix;
    protolens = ./nixpkgs/pkgs/by-name/pr/protolens/package.nix;
    protoback = ./nixpkgs/pkgs/by-name/pr/protoback/package.nix;
    git-seriate = ./nixpkgs/pkgs/by-name/gi/git-seriate/package.nix;
  };
  # The four libraries, python3Packages entries in nixpkgs.
  stagedPythonLibs = pkgs.lib.genAttrs
    [ "fdp-scan" "prototext-codec" "prototext-graph" "tree-sitter-textproto" ]
    (name: ./nixpkgs/pkgs/development/python-modules + "/${name}/default.nix");

  # The staged recipes built with a given nixpkgs and Python package set:
  # the main pin's for nixpkgs-staging, the unstable pin's for
  # nixpkgs-staging-unstable (spec 0423 S5).
  mkStaging = sp: py:
    let
      stagedBuild = src: version: drv: drv.overrideAttrs (old:
        let vendored = sp.rustPlatform.importCargoLock { lockFile = ./Cargo.lock; }; in
        { inherit src version; }
        // sp.lib.optionalAttrs (old ? cargoDeps) { cargoDeps = vendored; }
        // sp.lib.optionalAttrs (old ? passthru.cargoDeps) {
          passthru = old.passthru // { cargoDeps = vendored; };
        });
      rustBuilds = builtins.mapAttrs
        (name: file: stagedBuild workspaceSrc rust.workspaceVersion (sp.callPackage file { }))
        stagedRust;
      # The Python package set, as nixpkgs passes python3Packages, with
      # the four libraries in it.
      pythonPkgs = py // builtins.mapAttrs
        (_: file: stagedBuild stagingSrc rust.workspaceVersion (py.callPackage file { }))
        stagedPythonLibs;
    in {
      inherit rustBuilds pythonPkgs;
      farm = name: sp.linkFarmFromDrvs name
        (builtins.attrValues rustBuilds
          ++ map (lib: pythonPkgs.${lib}) (builtins.attrNames stagedPythonLibs));
    };

  # As nixpkgs builds the recipes: its default Python, with its own Python
  # protobuf, not spec 0460's (spec 0462 S2).
  staging = mkStaging pkgs pkgs.python3Packages;
  stagedRustBuilds   = staging.rustBuilds;
  stagedPythonPkgs   = staging.pythonPkgs;
  nixpkgsStaging     = staging.farm "nixpkgs-staging";

  # Against the nixos-unstable pin, with its default Python, as nixpkgs
  # builds the PRs (spec 0423 S4, S5).
  unstablePkgs = import unstable { };
  stagingUnstable = mkStaging unstablePkgs unstablePkgs.python3Packages;
  nixpkgsStagingUnstable = stagingUnstable.farm "nixpkgs-staging-unstable";

  # Every staged file, and the version each declares (callPackage'd as
  # nixpkgs calls it).
  stagedFiles = builtins.attrValues stagedRust
    ++ builtins.attrValues stagedPythonLibs;
  stagedVersions =
    builtins.mapAttrs (_: file: (pkgs.callPackage file { }).version) stagedRust
    // builtins.mapAttrs
      (_: file: (pkgs.python3Packages.callPackage file { }).version) stagedPythonLibs;

  # nixfmt, and the version rule: at a release every staged version equals
  # the workspace's; between releases the workspace carries X.Y.Z-dev, and a
  # staged version is at most X.Y.Z: older for a package nixpkgs already
  # ships (prototext), equal for one waiting for its first release there.
  nextRelease = pkgs.lib.removeSuffix "-dev" rust.workspaceVersion;
  stagedVersionOk = version:
    if nextRelease != rust.workspaceVersion
    then builtins.compareVersions version nextRelease <= 0
    else version == rust.workspaceVersion;
  nixpkgsStagingCheck = pkgs.runCommand "nixpkgs-staging-check" {
    strictDeps = true;
    nativeBuildInputs = [ pkgs.nixfmt ];
  } (''
    nixfmt --check ${pkgs.lib.concatMapStringsSep " " (file: "${file}") stagedFiles}
  '' + pkgs.lib.concatStrings (pkgs.lib.mapAttrsToList (name: version:
    pkgs.lib.optionalString (!stagedVersionOk version) ''
      echo "nixpkgs/: staged ${name} is ${version}, which does not fit" \
        "the workspace's ${rust.workspaceVersion} (equal at a release, at most ${nextRelease} during development)" >&2
      exit 1
    '') stagedVersions) + ''
    touch $out
  '');

  # Spec 0406 S6: press Tab in an interactive bash, on a pseudo-terminal
  # (the sandbox provides one), and check the line, for prototext,
  # protolens, protoscan and protoback (spec 0433 S7: -I-relative paths and
  # blob members). bashInteractive: stdenv's bash has no readline.
  completionTests = pkgs.runCommand "completion-tests" {
    strictDeps = true;
    nativeBuildInputs = [ pkgs.bashInteractive pkgs.python3 ];
  } ''
    mkdir bin
    ln -s ${rust.prototext}/bin/prototext ${rust.protolens}/bin/protolens \
      ${rust.protoscan}/bin/protoscan ${rust.protoback}/bin/protoback bin/
    python3 ${./prototools-complete/tests/tab_completion.py} bin | tee $out
  '';

  # nix.yml and `scripts/check --release` run the same Nix steps in the
  # same order (specs 0485 S7, 0490 S4): the commands of nix.yml's `run:`
  # steps that name nix-build, nix-instantiate or scripts/, its matrix
  # target written CI_TARGET, against `scripts/check --list-steps`. A step
  # added to one alone fails ci.
  ciWorkflowCheck = pkgs.runCommand "ci-workflow-check" {
    strictDeps = true;
    nativeBuildInputs = [ (pkgs.python3.withPackages (ps: [ ps.pyyaml ])) ];
  } ''
    bash ${./scripts/check} --list-steps > script-steps
    python3 -I - ${./.github/workflows/nix.yml} script-steps <<'EOF'
    import re, sys, yaml
    workflow = yaml.safe_load(open(sys.argv[1]))
    ours = [l.strip() for l in open(sys.argv[2]) if l.strip()]
    theirs = []
    for job in workflow["jobs"].values():
        for step in job.get("steps", []):
            run = " ".join(str(step.get("run", "")).split())
            if re.search(r"nix-build|nix-instantiate|scripts/", run):
                theirs.append(run.replace("''${{ matrix.ci-target }}", "CI_TARGET"))
    if theirs != ours:
        print("nix.yml and scripts/check do not run the same steps (spec 0485 S7):",
              file=sys.stderr)
        for label, steps in (("nix.yml", theirs), ("scripts/check", ours)):
            print(f"  {label}:", file=sys.stderr)
            for s in steps:
                print(f"    {s}", file=sys.stderr)
        print("Add the step to both: nix.yml's steps, and nix_steps in scripts/check.",
              file=sys.stderr)
        sys.exit(1)
    EOF
    touch $out
  '';

  # The release shell (spec 0412 S2): what scripts/check-crates and
  # scripts/publish-crates need, in CI's publish workflow and locally.
  releaseShell = pkgs.mkShell {
    nativeBuildInputs = [ pkgs.cargo pkgs.rustc pkgs.curl ];
    NIXSHELL_REPO = toString ./.;
  };

  full-tests = pkgs.linkFarmFromDrvs "full-tests" [
    ci python.googleapisDb python.googleapisTests python.customDb python.customTests
  ];

in
builtins.mapAttrs
  (name: value: if builtins.elem name unhinted then value else builtins.seq buildHint value)
{
  default              = ci;
  # Spec 0461: the protobuf release, for downstream builds.
  inherit protobufRelease;
  prototools           = prototools;
  prototext            = rust.prototext;
  workspace-build      = rust.workspaceBuild;
  protolens            = rust.protolens;
  rust-fmt             = rust.rustFmt;
  rust-clippy          = rust.rustClippy;
  rust-tests           = rust.rustTests;
  descriptor-access-check = rust.descriptorAccessCheck;
  hakari-check         = rust.hakariCheck;
  prototext-codec      = rust.prototextCodec;
  wkt-rkyv             = wktRkyv;
  wkt-prebuilt-check   = wktPrebuiltCheck;
  fdp-scan-corpus      = fdpScanCorpus;
  fdp-scan-corpus-check = fdpScanCorpusCheck;
  fdp-scan-tests       = python.fdpScanTests;
  prototext-codec-tests = python.prototextCodecTests;
  python-lint          = python.pythonLint;
  python-ruff          = python.pythonRuff;
  ci                   = ci;
  ci-no-clippy         = ci-no-clippy;
  # The quick world's ci (spec 0490 S2): this file at cargoProfile =
  # "quick", the arguments it was given kept; the optimistic run before a
  # push, `scripts/check --nix`.
  ci-quick             = if cargoProfile == "quick" then ci
                         else (import ./default.nix (args // { cargoProfile = "quick"; })).ci;
  # The wheels the same way, which `scripts/check --nix` builds after
  # ci-quick: a push is decided on the quick world, ci's siblings included
  # (spec 0525).
  pypi-quick           = if cargoProfile == "quick" then pypi
                         else (import ./default.nix (args // { cargoProfile = "quick"; })).pypi;
  # Spec 0526: crates of another repository built on our workspace. The
  # compiled quick workspace (S1), the function that builds a consumer's
  # crates on it (S3), the script that makes the consumer's lock (S2).
  # In either profile (spec 0534 S1).
  consumerArtifacts    = consumer.consumerArtifacts;
  inherit (consumer) mkConsumer consumerLock jointLock;
  # What `scripts/check --nix --announce` roots (S7), and the consumers
  # ci-quick builds, one at a time: nix-build -A consumer-tests.consumer-fixture-test
  consumer-artifacts-quick = let q = if cargoProfile == "quick" then consumer.consumerArtifacts
                                     else (import ./default.nix (args // { cargoProfile = "quick"; })).consumerArtifacts;
                             in pkgs.linkFarm "consumer-artifacts" q;
  consumer-tests       = if cargoProfile == "quick" then consumerTests
                         else (import ./default.nix (args // { cargoProfile = "quick"; })).consumer-tests;
  # What `scripts/check --release` roots (spec 0534 S4), and the release
  # consumers, one at a time: nix-build -A consumer-tests-release.<name>
  consumer-artifacts-release = let r = if cargoProfile == "release" then consumer.consumerArtifacts
                                       else (import ./default.nix (args // { cargoProfile = "release"; })).consumerArtifacts;
                               in pkgs.linkFarm "consumer-artifacts-release" r;
  # Invariant 0004 (spec 0534 S3), on our graphs of this profile.
  no-mixed-library-unit = consumer.noMixedLibraryUnit;
  consumer-tests-release = if cargoProfile == "release" then consumerReleaseTests
                           else (import ./default.nix (args // { cargoProfile = "release"; })).consumer-tests-release;
  full-tests           = full-tests;
  googleapis-pbs       = python.googleapisPbs;
  googleapis-db        = python.googleapisDb;
  googleapis-tests     = python.googleapisTests;
  custom-db            = python.customDb;
  custom-tests         = python.customTests;
  bobapp-desc          = python.bobappDesc;
  bobapp-extra-desc    = python.bobappExtraDesc;
  bobapp               = bobappDemo;
  grpconf-demo         = grpconfDemo;
  inherit grehack2026;
  prototools-closure-check = prototoolsClosureCheck;
  user-shell           = shells.user-shell;
  user-shell-tools     = userShellTools;
  dev-shell            = shells.dev-shell;
  release-shell        = releaseShell;
  grehack2026-shell    = demoShells.grehack2026-shell;
  grpconf2026-shell    = demoShells.grpconf2026-shell;
  demo-shells          = demoShellsBuilt;
  # The same in the quick world, on ci-quick's tools: what scripts/check
  # --nix builds after crates-io, so that a change breaking a demo stops a
  # push (spec 0565).
  demo-shells-quick    = if cargoProfile == "quick" then demoShellsBuilt
                         else (import ./default.nix (args // { cargoProfile = "quick"; })).demo-shells;
  teleprompt           = demoShells.teleprompt;
  wkt-db               = wktDb;
  prototext-fixtures   = prototextFixtures;
  nixpkgs-staging      = nixpkgsStaging;
  # One staged Rust application at a time: nix-build -A nixpkgs-staging-rust.protoback
  nixpkgs-staging-rust = stagedRustBuilds;
  # One staged Python library at a time: nix-build -A nixpkgs-staging-python.fdp-scan
  nixpkgs-staging-python = pkgs.lib.getAttrs (builtins.attrNames stagedPythonLibs) stagedPythonPkgs;
  nixpkgs-staging-check = nixpkgsStagingCheck;
  ci-workflow-check    = ciWorkflowCheck;
  nixpkgs-staging-unstable = nixpkgsStagingUnstable;
  prototext-fixtures-check = prototextFixturesCheck;
  manual-examples      = manualExamples;
  manual-links         = manualLinks;
  protoscan            = rust.protoscan;
  prototools-mcp       = rust.prototoolsMcp;
  protoback            = rust.protoback;
  git-seriate          = rust.gitSeriate;
  git-seriate-fdp      = rust.gitSeriateFdp;
  fdp-scan-lib         = rust.fdpScanLib;
  prototext-graph-lib  = rust.prototextGraphLib;
  crates-io            = cratesIo;
  pypi                 = pypi;
  tree-sitter-textproto-highlight-test = treeSitterTextprotoHighlightTest;
  tree-sitter-textproto-generated = treeSitterTextprotoGenerated;
  tree-sitter-textproto-check = treeSitterTextprotoCheck;
  wkt-variant-generated = wktVariantGenerated;
  wkt-variant-check     = wktVariantCheck;
  upb-release-check     = upbReleaseCheck;
  descriptor-copies-check = descriptorCopiesCheck;
}
