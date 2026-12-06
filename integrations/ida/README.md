<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# IDA for Nix

IDA Pro 9.5 (x86_64 Linux) with idalib, and two MCP servers for IDA, for
agents that reverse-engineer binaries with IDA beside `prototools-mcp`.
Spec: `docs/specs/0544-ida-integration-recipes.md`.

**IDA is not provided.** IDA Pro is proprietary software by Hex-Rays.
Its installer sits behind your Hex-Rays account, and running it needs
your license. These recipes only package what you bring.

## IDA Pro

1. Download the installer `ida-pro_95_x64linux.run` from
   <https://my.hex-rays.com/dashboard/download-center/installers/release/9.5/ida-pro>.
2. Add it to the Nix store, then keep it there (see [Keeping the
   installer](#keeping-the-installer)):

       nix-store --add-fixed sha256 ida-pro_95_x64linux.run

3. Build:

       nix-build integrations/ida -A ida-pro           # ida, idat, idapyswitch
       nix-build integrations/ida -A idalib-python     # Python with `import idapro`
       nix-build integrations/ida -A idalib-mcp        # MCP server, the default
       nix-build integrations/ida -A hexrays-ida-mcp   # MCP server, Hex-Rays'

4. Put your license file (`*.hexlic`) in `~/.idapro/`. It never goes into
   the store, which every user of the machine can read.

## The MCP servers

Both run headless, through idalib, over stdio. Hex-Rays recommends one
IDA MCP server per agent session, so pick one:

- **`idalib-mcp --stdio`**, the default: the community server
  [ida-pro-mcp](https://github.com/mrexodia/ida-pro-mcp) (about 66 tools),
  pinned to a commit, since its last release predates IDA 9.5. Its
  debugger tools stay off unless you pass `--unsafe`.
- **`hexrays-ida-mcp stdio --agent=NAME`**: Hex-Rays' official server
  [ida-mcp](https://github.com/HexRaysSA/ida-mcp) (a handful of tools),
  from pinned PyPI wheels.

## IDA Free

**IDA Free is GUI only, for people. Agents need IDA Pro.** IDA Free 9.3
has neither idalib nor IDAPython nor `idat`, so it runs no MCP server, no
script and nothing headless: only the `ida` GUI.

This is nixpkgs' `ida-free` (9.3), as it is. nixpkgs doesn't download its
installer either: it sits behind your Hex-Rays account too. Download
`ida-free-pc_93_x64linux.run`, then add it and build:

    nix-store --add-fixed sha256 ida-free-pc_93_x64linux.run
    nix-build integrations/ida -A ida-free

## Keeping the installer

An installer added with `nix-store --add-fixed` is not a garbage-collector
root: `nix-collect-garbage` deletes it, and the next build stops at
`requireFile` again. Root it, with the store path `--add-fixed` printed:

    nix-store --add-root ~/.local/state/ida-installer -r /nix/store/...-ida-pro_95_x64linux.run

The root is a symlink. Removing it lets the installer be collected again.

## What is checked

Our checks only evaluate these recipes; nothing is built, since we have
neither the installer nor a license. Each revision that changes them is
built and smoke-tested by a user with an IDA Pro license: on 7d02011e,
every attribute built, idalib opened a database, and both MCP servers
answered `tools/list`; IDA Free built, without idalib, IDAPython or `idat`.
