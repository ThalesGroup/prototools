# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

# IDA for Nix (spec 0544): IDA Pro 9.5 from the installer you add to the
# store, Python with idalib, two MCP servers (the community one, the
# default, and Hex-Rays'), and nixpkgs' IDA Free.
# IDA is not provided: see ./README.md.
#
#   nix-build integrations/ida -A ida-pro
#   nix-build integrations/ida -A idalib-python
#   nix-build integrations/ida -A idalib-mcp
#   nix-build integrations/ida -A hexrays-ida-mcp
#   nix-build integrations/ida -A ida-free
{
  # The main pin (nix/nixpkgs.json, spec 0478), unfree packages allowed:
  # IDA's license is unfree. Passed in, it must allow them too.
  pkgs ?
    let
      pin = builtins.fromJSON (builtins.readFile ../../nix/nixpkgs.json);
    in
    import (fetchTarball {
      url = "https://github.com/NixOS/nixpkgs/archive/${pin.rev}.tar.gz";
      inherit (pin) sha256;
    }) { config.allowUnfree = true; },
}:

let
  ida = import ./ida-pro.nix { inherit pkgs; inherit (pkgs) lib; };
in
{
  inherit (ida)
    ida-pro
    idadir
    idalib-python
    idalib-mcp
    idapro-py
    python
    ;
  hexrays-ida-mcp = import ./hexrays-ida-mcp.nix { inherit pkgs ida; };
  # nixpkgs' own, as it is (spec 0544 S5): no idalib, so no MCP server.
  inherit (pkgs) ida-free;
}
