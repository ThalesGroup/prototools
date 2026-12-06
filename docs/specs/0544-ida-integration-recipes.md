<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0544 — integrations/ida: IDA Pro 9.5, idalib and MCP servers, for Nix

Status: implemented
Implemented in: 2026-12-06
App: integrations/ida (new), default.nix
Refs: docs/specs/0543-mcp-server-for-agents.md (`prototools-mcp`, which
        agents run beside IDA's own MCP server; `address_range`, the
        bridge between the two); docs/specs/0478-the-main-nixpkgs-pin-in-a-file.md (the main nixpkgs
        pin, `nix/nixpkgs.json`)

## Background

Agents reverse-engineering binaries run IDA Pro headless (idalib) behind
an MCP server, and our tools beside it. prototools packaged IDA Pro 9.5
for Nix on nixpkgs' `ida-free` recipe, and handed the recipes over, to be
provided here, self-contained, on our own pin (2026-12-06). The rest of
their setup (a sandbox, a signatures helper, client configurations) stays
with them: it is a user's policy, not the tools'.

IDA is proprietary. Its installer sits behind Hex-Rays' login, and
running it needs a license.

## Goals

- **G1.** `nix-build integrations/ida -A <name>` gives IDA Pro 9.5, Python
  with idalib, and two MCP servers for IDA, from the installer the user adds
  to the store.
- **G2.** IDA Free 9.3, nixpkgs' own, beside it for users without Pro.
- **G3.** Self-contained: our main pin, nothing of another setup.
- **G4.** Checked as far as we can: every recipe evaluates, in `ci`.

## Non-goals

- **N1.** Providing IDA: never fetched, never in a cache of ours. The
  license never enters the store (world-readable).
- **N2.** Building or running IDA in our checks: no installer, no
  license. prototools builds and smoke-tests each revision that changes
  these recipes.
- **N3.** A sandbox, client configurations, signature helpers.
- **N4.** Platforms other than x86_64 Linux, the installer's.

## Specification

- **S1. Layout.** `integrations/ida/`:
  - `default.nix` takes `pkgs` (default: the main pin, with unfree
    packages allowed, IDA's license being unfree). It returns `ida-pro`,
    `idadir`, `idalib-python`, `idalib-mcp`, `idapro-py`,
    `hexrays-ida-mcp`, `ida-free` and `python`;
  - `ida-pro.nix` (prototools' `ida-pro-packages.nix`);
  - `hexrays-ida-mcp.nix`;
  - `README.md`.
  The two recipes keep their copyright line as handed over; ours is added
  only to what we change later.
- **S2. `ida-pro`.** nixpkgs' `ida-free` recipe, overridden:
  - **source:** the Pro installer through `requireFile`, with its hash and
    Hex-Rays' download URL;
  - **dependencies:** Python and libXtst added;
  - **front ends:** `idat` and `idapyswitch` exposed;
  - **two load-time fixes,** each explained in the recipe:
    - libraries with code right after their ELF headers are kept
      unpatched (patchelf would break them);
    - the GUI preloads libGL and libxkbcommon.
- **S3. `idalib-python`.** Python with `idapro`, Hex-Rays' wheel shipped
  inside IDA, `IDADIR` set. `idapro-py` is that wheel as a Python
  package.
- **S4. Two MCP servers,** both headless through idalib, over stdio.
  prototools' agents use the community one; they asked for both, the
  community one as the default (2026-12-06). Hex-Rays recommends one
  server per agent session, so the README presents them as a choice, the
  default first.
  - **`idalib-mcp`, the default:** the community `ida-pro-mcp` (MIT),
    built from a pinned commit (its last release predates IDA 9.5), run
    by its supervisor from a Python environment that holds it (it starts
    one worker per database with that interpreter). Debugger tools stay
    off without `--unsafe`.
  - **`hexrays-ida-mcp`:** Hex-Rays' official `ida-mcp` (MIT) and its
    pure-Python dependencies, each a pinned PyPI wheel
    (`IDA_NEXUS_IDALIB_ONLY=1`).
- **S5. `ida-free`.** nixpkgs' `ida-free` as it is. `idalib-python` and
  the MCP server are built on IDA Pro's idalib; what Free supports for
  agents is for prototools' test to tell (test plan 2). The MCP servers
  need Pro for the same reason.
- **S6. The check.** `idaRecipesEval`, a `ci` member on x86_64 Linux:
  every attribute of S1 is instantiated (its derivation computed, nothing
  built), so a pin bump that breaks a recipe fails in `ci`.

## Alternatives considered

- **Building in CI from a private copy of the installer:** a proprietary
  binary in our CI's storage, and a license there to run anything.
- **Our own derivation instead of overriding `ida-free`:** it would
  duplicate what nixpkgs maintains (the unattended install, autoPatchelf)
  and drift from it.
- **A pin of its own:** two nixpkgs in one checkout for one directory,
  and a second bump to follow.

## Test plan

1. `idaRecipesEval` (ci) — S6.
2. By prototools, on each revision changing these recipes:
   - `nix-build -A ida-pro` with their installer, and IDA opening a
     database;
   - `idalib-python -c "import idapro"`;
   - each MCP server answering `tools/list`;
   - what IDA Free 9.3 supports for agents.

## Measured outcome

`ci` evaluates with `idaRecipesEval` in it (both servers included), and its derivations are those
`nix-instantiate integrations/ida -A NAME` gives. Nothing built here (N2):
the build and smoke test are prototools' (test plan 2). The Python of our
pin is 3.13, where the recipes' fixes were developed on 3.14.

Test plan 2, by prototools on 7d02011e (2026-12-06):
- `ida-pro`, `idalib-python`, `idalib-mcp` and `hexrays-ida-mcp` built;
  idalib opened a small ELF (2,613 functions) under Python 3.13; the
  community server listed 66 tools, Hex-Rays' 6. No difference from 3.14
  was found.
- `ida-free` built from an installer added by hand. Against IDA Pro's
  tree it lacks idalib, IDAPython (`python/`, `idapyswitch`) and `idat`:
  GUI only, so nothing for agents (S5 holds). Checked again here on the
  built trees.
- Neither installer is a garbage-collector root: the README says how to
  root one.
