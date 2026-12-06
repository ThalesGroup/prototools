# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

# nix/shells.nix — user-shell and dev-shell definitions.
#
# user-shell: plain shell with prototext, protolens, protoback, protoscan,
#             which its hook builds at low parallelism (spec 0489 S1).
#             Activated by `nix-shell` (via shell.nix).
#
# dev-shell:  full development environment with Cargo, Rust tools, Python
#             tools, and a structured shellHook.  Activated by
#             `nix-shell dev-shell.nix`.
#
#             The shellHook is structured as named Bash functions called in
#             order, each printing a one-line recap:
#
#               _hook_env        — exports NIXSHELL_REPO, PROTOTEXT_DESCRIPTOR_SET,
#                                  PROTOTEXT_WKT_SET, PYO3_PYTHON,
#                                  PYO3_ENVIRONMENT_SIGNATURE, PATH, PYTHONPATH
#               _hook_python     — writes python.env, pyrightconfig.json, ruff.toml
#               _hook_rust       — writes rust-toolchain.toml; rustup toolchain
#                                  install
#               _hook_cargo      — cargo build --profile quick -p prototext /
#                                  -p protolens / -p protoscan (guarded; the
#                                  quick world, spec 0490 S3); runs after _hook_rust
#               _hook_man        — generates man pages into man/man1/
#               _hook_nvim       — writes .nvim/nvim/init.lua (desert + proto
#                                  LSP via buf); exports XDG_CONFIG_HOME, and
#                                  EDITOR=nvim when unset (spec 0420 S8)
#               _hook_completions — sources bash completions

{ pkgs
, protoc            # nix/protobuf.nix: the one protobuf release (spec 0460)
, pythonPkgs
, pythonBin
, pythonExecutable
, pyo3EnvironmentSignature  # nix/rust.nix: maturin's (spec 0477 S3)
, repoRoot          # toString ./.  — used for NIXSHELL_REPO and PATH
, rustcVersion      # pkgs.rustc.unwrapped.version
, prototext
, protolens
, protoback
, lintDeps          # nix/python.nix: what the repository's Python imports
, lintSettings      # the Python linters' settings (nix/python.nix)
, protoscan
, wktDb             # well-known-types schema DB; carries the PROTOTEXT_DESCRIPTOR_SET setup-hook
, buf               # narrow-pinned buf (newer than the main nixpkgs pin's 1.59.0; see default.nix)
, userShellTools    # the user shell's tools, which its hook realises (spec 0489 S1)
}:

let
  # Python packages the dev shell wants and no derivation does.
  #
  # `pyte` is a terminal emulator: a pty harness feeds protolens' escape
  # sequences to it and reads the resulting *screen* back, which is what
  # makes "what did that keystroke actually draw?" a question answerable
  # without recompiling the Rust test binary.
  devOnlyPyDeps = [ pythonPkgs.pyte ];
in

{
  # ---------------------------------------------------------------------------
  # User shell — plain shell with prototext and protoback installed.
  # ---------------------------------------------------------------------------
  user-shell = pkgs.mkShell {
    name = "prototools-user";

    # The tools are not inputs: the hook realises them itself, with Nix's
    # flags, at low parallelism unless PROTOTOOLS_BUILD_FLAGS says otherwise
    # (spec 0489 S1); Nix reads its own --max-jobs and --cores before any
    # expression, so only a command line can lower them. The derivation is
    # `nix-build -A user-shell-tools`'s: either reuses what the other built.
    # Its paths are given to the hook as text, their context discarded, so
    # that nix-shell itself builds nothing, and the hook evaluates nothing
    # (`nix-store --realise`): one evaluation, as before.
    shellHook = let
      drv = builtins.unsafeDiscardStringContext userShellTools.drvPath;
      out = builtins.unsafeDiscardStringContext userShellTools.outPath;
    in ''
      old_opts=$(set +o)
      set -uo pipefail

      export NIXSHELL_REPO="${repoRoot}"
      _prototools_tools() {
        local drv="${drv}" out="${out}" nix_store="" d
        local -a flags
        # The system's Nix, which `nix-shell --pure` leaves off PATH, before
        # the pinned one.
        for d in "$(dirname "$(command -v nix-store 2>/dev/null || echo /none/x)")" \
            /run/current-system/sw/bin "$HOME/.nix-profile/bin" /nix/var/nix/profiles/default/bin; do
          if [ -x "$d/nix-store" ]; then nix_store="$d/nix-store"; break; fi
        done
        nix_store=''${nix_store:-${pkgs.nix}/bin/nix-store}
        read -ra flags <<< "''${PROTOTOOLS_BUILD_FLAGS:---max-jobs 1 --cores 2}"
        # The root at the checkout's root, as `nix-build -o` makes one, so
        # that a garbage collection keeps the tools and the checkout shows
        # what holds them (deleting the checkout frees them); the log of a
        # build beside it. Both ignored by git (`/result-*`).
        local root="$NIXSHELL_REPO/result-user-shell" log="$NIXSHELL_REPO/result-user-shell.log"
        if [ ! -d "$out" ]; then
          echo "prototools: building the shell's tools (''${flags[*]}): the first entry takes a while." >&2
          echo "prototools: log: $log" >&2
        fi
        if ! "$nix_store" --realise "$drv" --add-root "$root" "''${flags[@]}" \
            > /dev/null 2> >(tee "$log" >&2) || [ ! -d "$out" ]; then
          echo "prototools: the tools did not build (log: $log); the shell has none. Retry with:" >&2
          echo "  nix-build $NIXSHELL_REPO -A user-shell-tools -o $root ''${flags[*]}" >&2
          return
        fi
        export PATH="$out/bin:$PATH"
        export MANPATH="$out/share/man:''${MANPATH:-}"
        # The database's own path, as its setup-hook gave it: its sidecars
        # beside it.
        PROTOTEXT_DESCRIPTOR_SET=$(readlink -f "$out/share/prototools/wkt.desc")
        export PROTOTEXT_DESCRIPTOR_SET
        local c
        for c in "$out"/share/bash-completion/completions/*.bash; do
          source "$c"
        done
      }
      _prototools_tools
      unset -f _prototools_tools

      [[ "$old_opts" == *"set -o errexit"*  ]] && set -e || set +e
      [[ "$old_opts" == *"set -o nounset"*  ]] && set -u || set +u
      [[ "$old_opts" == *"set -o pipefail"* ]] && set -o pipefail || set +o pipefail
    '';
  };

  # ---------------------------------------------------------------------------
  # Development shell
  # ---------------------------------------------------------------------------
  dev-shell = pkgs.mkShell {
    name = "prototools-dev";

    # seriation's exact minimum links HiGHS (spec 0516 S13).
    buildInputs = [ pkgs.highs ];

    # Allow cargo to write build artifacts to target/ (outside /nix/store).
    NIX_ENFORCE_PURITY = 0;

    # Override the system-wide NIX_PATH, which on this machine contains
    # "nixpkgs=flake:nixpkgs:…" (the system uses /etc/nixos/flake.nix).
    # Without this, a nested nix-shell invocation (run from within the
    # dev-shell) fails with "experimental Nix feature 'flakes' is disabled"
    # because nix-shell looks up `(import <nixpkgs> {}).bashInteractive` and
    # <nixpkgs> resolves via the flake: URI scheme.
    NIX_PATH = "nixpkgs=${pkgs.path}";

    nativeBuildInputs = (with pkgs; [
      cargo
      rustc
      rustfmt
      clippy
      reuse
      # The staged nixpkgs recipes' formatter, which scripts/check's preflight
      # runs as nixpkgs-staging-check does (spec 0485 S6).
      nixfmt
      gh
      # Spec 0460's protoc (nix/protobuf.nix), not the pin's.
      protoc
      # workspace-hack, refreshed as hakari-check says (cargo hakari generate).
      cargo-hakari
      # seriation links nixpkgs' HiGHS (spec 0516 S13): found by pkg-config,
      # its headers read by bindgen with libclang.
      pkg-config
      rustPlatform.bindgenHook
      # Google's wire-format inspector — a second, independent opinion on
      # what a blob's bytes say, for cross-checking prototext/protolens.
      protoscope
      neovim
      mandoc
      zola
      pythonPkgs.pytest
      pythonPkgs."pytest-xdist"
      pythonPkgs.ruff
      pythonPkgs.twine
      pkgs.pyright
      # Arithmetic in shell one-liners (benchmark and allocation-count math).
      bc

      # ── Performance audit toolchain ──────────────────────────────────────
      # This machine's benchmark noise floor is target-dependent and can be
      # large (`prototext-graph --bench score` measured a +15.9% same-binary
      # delta on one row), which puts many real effects below the resolution
      # of a wall clock. The tools below exist so that a question about
      # instructions, allocations or cache behaviour can be answered with a
      # deterministic counter instead of a timer — the approach that settled
      # spec 0179 when ~20 minutes of Criterion could not.
      #
      # valgrind — callgrind (exact per-function instruction counts and a
      #   call graph), cachegrind (cache/branch simulation), DHAT (heap
      #   access profile) and massif (heap over time), plus the
      #   `callgrind_annotate` / `cg_annotate` / `ms_print` reporters. It
      #   simulates rather than samples, so it needs no kernel permission
      #   and works under the default `perf_event_paranoid = 2`. Roughly
      #   50x slowdown, which the corpus replay can afford.
      valgrind
      # hyperfine — whole-command wall clock with warmup, and min/median
      #   rather than mean (`--export-json` for the record). Replaces
      #   hand-rolled `time` loops for end-to-end binary measurements.
      hyperfine
      # perf — the only tool here that reads real hardware counters at full
      #   speed. Requires `/proc/sys/kernel/perf_event_paranoid <= 1`; the
      #   default on this VM is 2, so it is present but inert until that
      #   sysctl is lowered. Kept in the shell so enabling it is a one-line
      #   root change rather than another shell rebuild.
      perf
      # gprof2dot + graphviz — render a callgrind profile as a call graph.
      #   `chafa` above displays the result inline in the terminal, so a
      #   headless VM is not a limitation.
      gprof2dot
      graphviz
      # Demo / ASCII-art utilities (not part of the released package)
      figlet
      toilet
      imagemagick
      chafa
      tree
      bat
      # readline — libreadline is needed by the teleprompt Python server,
      # which uses ctypes to access rl_add_funmap_entry and readline() directly
      # for proper multi-line buffer support.
      readline
      # The demos' tools (wireshark-cli, fortune, the life binaries, the
      # grpconf stage) live in their own shells (spec 0394).
    ]) ++ [ buf ];

    shellHook = ''
      old_opts=$(set +o)
      set -euo pipefail

      # ── Named hook functions ───────────────────────────────────────────────

      _hook_env() {
        echo "[hook] env: NIXSHELL_REPO, PROTOTEXT_{DESCRIPTOR,WKT}_SET, PROTOTEXT_ANOMALIES_BLOB, PYO3_PYTHON, PYO3_ENVIRONMENT_SIGNATURE, PROTOTOOLS_CARGO_PROFILE, PATH, PYTHONPATH, TELEPROMPT_LIBREADLINE; check"
        # Detected by ~/.claude/hooks/claude-hook-post-edit-lint to confirm
        # that the active nix-shell belongs to this repo.
        export NIXSHELL_REPO="${repoRoot}"

        # Path to libreadline, used by bin/teleprompt's Python server
        # to access rl_add_funmap_entry and readline() via ctypes.
        export TELEPROMPT_LIBREADLINE="${pkgs.readline}/lib/libreadline.so"

        # The toolset builds its binaries from source here, so wktDb is not
        # a build input and its setup-hook never fires (spec 0228 S6).
        # Export the same value explicitly, so `nix-shell` and
        # `nix-shell dev-shell.nix` agree.
        export PROTOTEXT_DESCRIPTOR_SET="${wktDb}/share/prototools/wkt.desc"

        # PROTOTEXT_WKT_SET is the same path as the default above, named so
        # that a script asking for the WKTs says so rather than relying on
        # what the default happens to be today. It is `<stub>.desc` beside a
        # `<stub>/` holding hopcroft.rkyv, index.rkyv and the decompiled
        # proto/ tree.
        #
        # The googleapis database is not here (spec 0394): it is a corpus
        # fetch, a whole-corpus protoc run and a protoback pass. The grpconf2026
        # demo shell exports it, and bin/profile builds it on demand.
        export PROTOTEXT_WKT_SET="${wktDb}/share/prototools/wkt.desc"

        # The spec-0226 fixture: one example of every annotation prototext can
        # emit, as `#@` prototext text under a `.pb` name.  It is a test
        # fixture of prototext-core and protolens first — hence
        # tests/fixtures/ rather than grpconf/, which must contribute nothing
        # to the Rust build — but it is also the one blob that shows the whole
        # vocabulary at once, so a demo beat may want to reach for it.  Named
        # here so that such a beat never has to spell a repo-relative path.
        #
        # A source path, not a store path, unlike the set above: the
        # fixture is committed, and it is edited by hand.  Its `.script`
        # sidecar is found *beside the blob* by protolens' script discovery,
        # which the source tree satisfies for free.
        export PROTOTEXT_ANOMALIES_BLOB="${repoRoot}/tests/fixtures/anomalies.pb"

        export PYO3_PYTHON="${pythonExecutable}"
        # As maturin sets it, so that a cargo build and maturin share
        # pyo3's crates (spec 0477 S3).
        export PYO3_ENVIRONMENT_SIGNATURE="${pyo3EnvironmentSignature}"
        # The quick world (spec 0490 S3): the working tree's builds in
        # target/quick/, which bin/'s wrappers run.
        export PROTOTOOLS_CARGO_PROFILE=quick
        export PATH="${repoRoot}/bin:${pythonBin}/bin:${repoRoot}/target/quick:$PATH"
        # `devOnlyPyDeps` is appended rather than folded into lintDeps:
        # that list is also what pythonLint runs with, and nothing that runs
        # under `ci` needs a terminal emulator. The pyo3 extensions the
        # working tree deploys (scripts/deploy-extensions, spec 0490 S5)
        # first: one not deployed falls through to Nix's build.
        export PYTHONPATH="${repoRoot}/target/python:${pythonPkgs.makePythonPath (lintDeps ++ devOnlyPyDeps)}:$PYTHONPATH"
        # The modest setting (spec 0490 S6), off by default here, the
        # development cycle fast: PROTOTOOLS_MODEST=1 bounds cargo's builds,
        # this hook's and scripts/check's.
        if [ "''${PROTOTOOLS_MODEST:-}" = 1 ]; then
          export CARGO_BUILD_JOBS=2
        fi
        # `check`, `check --nix`, `check --release` (spec 0490 S4).
        check() { "${repoRoot}/scripts/check" "$@"; }
      }

      _hook_python() {
        echo "[hook] python: python.env, pyrightconfig.json, ruff.toml"
        # Write python.env so VS Code / Pylance picks up the interpreter and
        # PYTHONPATH.  Named python.env (not .env) for visibility, consistent
        # with ruff.toml and rust-toolchain.toml.
        printf '# Auto-generated by nix/shells.nix — do not edit by hand.\n' > python.env
        echo "PYTHON_INTERPRETER=${pythonExecutable}" >> python.env
        echo "PYTHONPATH=$PYTHONPATH" >> python.env

        # pyrightconfig.json and ruff.toml from lintSettings (nix/python.nix),
        # which CI's checks use too; pyright's extraPaths from $PYTHONPATH,
        # so the pyright CLI and Pylance stay in sync with default.nix.
        python3 -c "
import json, os
cfg = json.load(open('${lintSettings.pyrightBase}'))
cfg['extraPaths'] = [p for p in os.environ['PYTHONPATH'].split(':') if p]
with open('pyrightconfig.json', 'w') as f:
    f.write('// ${lintSettings.header}' + chr(10))
    json.dump(cfg, f, indent=2)
    f.write(chr(10))
"
        install -m 644 ${lintSettings.ruffToml} ruff.toml
        export PROTOTOOLS_LINT_OUTSIDE="${builtins.concatStringsSep " " lintSettings.outside}"
      }

      _hook_cargo() {
        # Build prototext only when the binary is absent or sources are newer.
        # Cargo's own incremental logic handles finer-grained staleness within
        # the working tree; this guard avoids the ~23s invocation overhead on
        # warm nix-shell entries when nothing has changed.
        #
        # Watches prototext/src plus its path dependencies (prototext-core,
        # prototext-graph) and their Cargo.toml/Cargo.lock, since editing a
        # dependency crate must also trigger a rebuild. Uses `find -newer`
        # (not `-nt` on the directory itself) so content edits to existing
        # files are detected, not just files being added/removed.
        local bin="$PWD/target/quick/prototext"
        local watch=(prototext/src prototext-core/src prototext-graph/src prototext-upb/src
                     prototext-schema/src prototext/Cargo.toml prototext-core/Cargo.toml
                     prototext-graph/Cargo.toml prototext-upb/Cargo.toml Cargo.lock)
        local stale=0
        if [[ ! -f "$bin" ]]; then
          stale=1
        else
          for p in "''${watch[@]}"; do
            if [[ -e "$p" && -n "$(find "$p" -newer "$bin" -print -quit 2>/dev/null)" ]]; then
              stale=1
              break
            fi
          done
        fi
        if [[ "$stale" -eq 1 ]]; then
          echo "[hook] cargo: cargo build --profile quick -p prototext"
          cargo build --profile quick --locked -p prototext
        else
          echo "[hook] cargo: prototext binary up to date — skipping"
        fi

        # Same staleness guard for protolens (depends on prototext-core and
        # prototext-graph, but not on prototext itself). Skipped if it is
        # ever out of the workspace again, as it was while prototext moved to
        # upb alone (specs 0415 N1, 0417 S2).
        if cargo metadata --offline --no-deps --format-version 1 2>/dev/null \
            | grep -c '"name":"prototext-lens"' >/dev/null; then
          local bin2="$PWD/target/quick/protolens"
          local watch2=(protolens/src prototext-core/src prototext-graph/src prototext-upb/src
                        prototools-affinity/src
                        protolens/Cargo.toml prototext-core/Cargo.toml prototext-graph/Cargo.toml
                        prototext-upb/Cargo.toml prototools-affinity/Cargo.toml Cargo.lock)
          local stale2=0
          if [[ ! -f "$bin2" ]]; then
            stale2=1
          else
            for p in "''${watch2[@]}"; do
              if [[ -e "$p" && -n "$(find "$p" -newer "$bin2" -print -quit 2>/dev/null)" ]]; then
                stale2=1
                break
              fi
            done
          fi
          if [[ "$stale2" -eq 1 ]]; then
            echo "[hook] cargo: cargo build --profile quick -p prototext-lens"
            cargo build --profile quick --locked -p prototext-lens
          else
            echo "[hook] cargo: protolens binary up to date — skipping"
          fi
        else
          echo "[hook] cargo: protolens is not a workspace member — skipping"
        fi

        # Same staleness guard for protoscan (spec 0407): its scanner,
        # fdp-scan, scores against prototext's embedded graph.
        local bin3="$PWD/target/quick/protoscan"
        local watch3=(protoscan/src fdp-scan/src prototext/src prototext-core/src
                      prototext-graph/src prototext-upb/src prototools-complete/src
                      prototools-members/src
                      protoscan/Cargo.toml fdp-scan/Cargo.toml Cargo.lock)
        local stale3=0
        if [[ ! -f "$bin3" ]]; then
          stale3=1
        else
          for p in "''${watch3[@]}"; do
            if [[ -e "$p" && -n "$(find "$p" -newer "$bin3" -print -quit 2>/dev/null)" ]]; then
              stale3=1
              break
            fi
          done
        fi
        if [[ "$stale3" -eq 1 ]]; then
          echo "[hook] cargo: cargo build --profile quick -p protoscan"
          cargo build --profile quick --locked -p protoscan
        else
          echo "[hook] cargo: protoscan binary up to date — skipping"
        fi
      }

      _hook_rust() {
        echo "[hook] rust: rust-toolchain.toml, rustup install"
        # No RUSTFLAGS: libpython is linked per target by the pyo3 crates'
        # build.rs (spec 0402 S6), in the shell as in the Nix build. No
        # TREE_SITTER_TEXTPROTO_* either: protolens's build.rs compiles the
        # committed grammar itself (spec 0408 S5).

        # Generate rust-toolchain.toml so rust-analyzer uses the same rustc
        # version as the nix-shell build.  Only written when the content
        # changes to avoid invalidating Cargo fingerprints on every entry.
        _toolchain_content="# Auto-generated by nix/shells.nix — do not edit by hand.
[toolchain]
channel = \"${rustcVersion}\"
components = [\"rust-src\", \"rustfmt\", \"clippy\"]"
        if [[ "$(cat rust-toolchain.toml 2>/dev/null)" != "$_toolchain_content" ]]; then
          rustup toolchain install ${rustcVersion} \
            --component rust-src --no-self-update 2>/dev/null || true
          printf '%s\n' "$_toolchain_content" > rust-toolchain.toml
        fi
        unset _toolchain_content
      }

      _hook_man() {
        echo "[hook] man: generating man pages into man/man1/"
        mkdir -p man/man1
        if command -v prototext &>/dev/null; then
          PROTOTEXT_GEN_MAN=man/man1 prototext
        fi
        if command -v protolens &>/dev/null; then
          PROTOLENS_GEN_MAN=man/man1 protolens
        fi
        if command -v protoback &>/dev/null; then
          PROTOBACK_GEN_MAN=man/man1 protoback
        fi
        if command -v protoscan &>/dev/null; then
          PROTOSCAN_GEN_MAN=man/man1 protoscan
        fi
        export MANPATH="$PWD/man:''${MANPATH:-}"
        makewhatis "$PWD/man" 2>/dev/null || true
      }

      _hook_nvim() {
        # Write a repo-local Neovim config and point XDG_CONFIG_HOME at it, so
        # the demo's `nvim` session is colourful and proto-aware without
        # touching the user's own ~/.config/nvim.
        #
        # Layout:  $PWD/.nvim/nvim/init.lua
        #          XDG_CONFIG_HOME=$PWD/.nvim
        # Neovim resolves its config as $XDG_CONFIG_HOME/nvim/init.lua.
        #
        # The config does three things:
        #   1. Aesthetics — desert colorscheme, syntax, line numbers,
        #      h/l/arrow wrap-around keybindings (matching ~/.vimrc).
        #   2. Proto filetype + minimal syntax highlighting (as the demos'
        #      nix/demo-nvim/init.lua, spec 0145).
        #   3. buf LSP client wired to `buf lsp serve` for gd/gr/K
        #      navigation (likewise).
        #
        # protolens's `v` opens $EDITOR (spec 0420), so EDITOR=nvim makes it
        # open this Neovim, unless the developer already chose an editor.
        local cfg="$PWD/.nvim/nvim/init.lua"
        local marker="-- generated by nix/shells.nix _hook_nvim"
        if [[ -f "$cfg" ]] && head -1 "$cfg" | grep -qF -- "$marker"; then
          echo "[hook] nvim: init.lua up to date — skipping"
        else
          echo "[hook] nvim: writing .nvim/nvim/init.lua"
          mkdir -p "$PWD/.nvim/nvim"
          cat > "$cfg" <<'LUAEOF'
-- generated by nix/shells.nix _hook_nvim — do not edit by hand.
-- SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
-- SPDX-License-Identifier: MIT

-- ── 1. Aesthetics ────────────────────────────────────────────────────────────

vim.cmd("syntax on")
vim.cmd("colorscheme desert")
vim.opt.number     = true
vim.opt.whichwrap  = vim.opt.whichwrap + "<,>,h,l"

-- h / Left  — move to end of previous line when at column 1
vim.keymap.set("n", "h",     function()
  return vim.fn.col(".") == 1 and "k$" or "h"
end, { expr = true, silent = true })
vim.keymap.set("n", "<Left>", function()
  return vim.fn.col(".") == 1 and "k$" or "h"
end, { expr = true, silent = true })

-- l / Right — move to start of next line when at last column
vim.keymap.set("n", "l",      function()
  return vim.fn.col(".") == vim.fn.col("$") and "j0" or "l"
end, { expr = true, silent = true })
vim.keymap.set("n", "<Right>", function()
  return vim.fn.col(".") == vim.fn.col("$") and "j0" or "l"
end, { expr = true, silent = true })

-- ── 2. Proto filetype + syntax highlighting (spec 0145) ──────────────────────

vim.filetype.add({
  extension = {
    proto     = "proto",
    textproto = "textproto",
    pbtxt     = "textproto",
  },
})

vim.api.nvim_create_autocmd("FileType", {
  pattern  = "proto",
  callback = function(args)
    vim.bo[args.buf].commentstring = "// %s"
    vim.cmd([[
      syntax match  protoComment "//.*$"
      syntax region protoComment start="/\*" end="\*/"
      syntax region protoString  start=+"+ end=+"+
      syntax keyword protoKeyword syntax package import option message enum
            \ service rpc returns repeated optional required reserved oneof
            \ map extend extensions group stream
      highlight default link protoComment Comment
      highlight default link protoString  String
      highlight default link protoKeyword Keyword
    ]])

    -- ── 3. buf LSP client (spec 0145) ──────────────────────────────────────
    local root = vim.fs.root(args.buf, { "buf.yaml", "buf.work.yaml", ".git" })
        or vim.env.PROTOTEXT_PROTO_ROOT

    vim.lsp.start({
      name     = "buf",
      cmd      = { "buf", "lsp", "serve" },
      root_dir = root,
    })
  end,
})

vim.api.nvim_create_autocmd("FileType", {
  pattern  = "textproto",
  callback = function()
    vim.bo.commentstring = "# %s"
    vim.cmd([=[
      syntax match  tpComment   "#.*$"
      syntax region tpString    start=+"+ end=+"+ skip=+\\"+
      syntax region tpString    start=+'+ end=+'+ skip=+\\'+
      syntax match  tpNumber    "\<-\?\d\+\(\.\d*\)\?\([eE][+-]\?\d\+\)\?\>"
      syntax match  tpNumber    "\<0[xX][0-9a-fA-F]\+\>"
      syntax keyword tpBool     true false True False
      syntax match  tpField     "^\s*\zs[a-zA-Z_][a-zA-Z0-9_]*\ze\s*[:{<\[]"
      syntax match  tpFieldExt  "^\s*\zs\[[^\]]*\]\ze\s*[:{<\[]"
      syntax match  tpDelim     "[{}<>\[\]]"
      highlight default link tpComment  Comment
      highlight default link tpString   String
      highlight default link tpNumber   Number
      highlight default link tpBool     Boolean
      highlight default link tpField    Identifier
      highlight default link tpFieldExt PreProc
      highlight default link tpDelim    Delimiter
    ]=])
  end,
})

vim.api.nvim_create_autocmd("LspAttach", {
  callback = function(args)
    local opts = { buffer = args.buf, silent = true }
    vim.keymap.set("n", "gd", vim.lsp.buf.definition, opts)
    vim.keymap.set("n", "gr", vim.lsp.buf.references, opts)
    vim.keymap.set("n", "K",  vim.lsp.buf.hover,      opts)
  end,
})
LUAEOF
        fi
        export XDG_CONFIG_HOME="$PWD/.nvim"
        echo "[hook] nvim: XDG_CONFIG_HOME=$XDG_CONFIG_HOME"
        if [[ -z "''${EDITOR:-}" ]]; then
          export EDITOR=nvim
          echo "[hook] nvim: EDITOR=nvim"
        fi
      }

      _hook_completions() {
        echo "[hook] completions: prototext, protolens, protoback, protoscan"
        # bash completion for prototext
        if command -v prototext &>/dev/null; then
          # As printed: the binary's own bash script (spec 0406), unpatched.
          source <(PROTOTEXT_COMPLETE=bash prototext)
        fi

        # bash completion for protolens
        if command -v protolens &>/dev/null; then
          source <(PROTOLENS_COMPLETE=bash protolens)
        fi

        # bash completion for protoback
        if command -v protoback &>/dev/null; then
          source <(PROTOBACK_COMPLETE=bash protoback)
        fi

        # bash completion for protoscan
        if command -v protoscan &>/dev/null; then
          source <(PROTOSCAN_COMPLETE=bash protoscan)
        fi
      }

      # ── Run all hook steps in order ────────────────────────────────────────
      _hook_env
      _hook_python
      _hook_rust
      _hook_cargo
      _hook_man
      _hook_nvim
      _hook_completions

      unset shellHook

      [[ "$old_opts" == *"set -o errexit"*  ]] && set -e || set +e
      [[ "$old_opts" == *"set -o nounset"*  ]] && set -u || set +u
      [[ "$old_opts" == *"set -o pipefail"* ]] && set -o pipefail || set +o pipefail
    '';
  };
}
