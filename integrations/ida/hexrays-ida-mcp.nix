# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

# The official Hex-Rays IDA MCP server (github.com/HexRaysSA/ida-mcp, MIT),
# packaged for offline use (spec 0544 S4). Upstream installs it at run time
# (`uvx ida-mcp`, `hcli mcp install`); here every piece is a pinned PyPI
# wheel, so it runs without network.
#
# Dependencies, all pure Python and MIT:
#   ida-mcp -> ida-nexus (sessions, workers) -> ida-domain (high-level IDA API)
#           -> idapro (Hex-Rays' wheel shipped with IDA, from ./ida-pro.nix)
#   ida-mcp -> zeromcp (MCP protocol), packaging
#
# Headless only: the IDA GUI plugin of the project is not installed, and
# IDA_NEXUS_IDALIB_ONLY=1 keeps workers in this Python environment (upstream
# README, "Manual installation").
#
# Hex-Rays recommends a single IDA MCP server per agent session.
{ pkgs, ida }:

let
  inherit (ida) python;

  wheel = { pname, version, url, hash, dependencies ? [ ], imports ? [ ] }:
    python.pkgs.buildPythonPackage {
      inherit pname version dependencies;
      format = "wheel";
      src = pkgs.fetchurl { inherit url hash; };
      pythonImportsCheck = imports;
    };

  zeromcp = wheel {
    pname = "zeromcp";
    version = "1.10.3";
    url = "https://files.pythonhosted.org/packages/c4/a4/a4e551d50cf7c8070077ec84cf076fc920e31bfa35e6d7f6a297204cf8d3/zeromcp-1.10.3-py3-none-any.whl";
    hash = "sha256-p+a/mqDX6LEjUFHhluQpeuaJq55Lx0455ktyF7gnL+c=";
    imports = [ "zeromcp" ];
  };

  # ida-domain and above import idapro, which starts the IDA kernel (needs the
  # license): no import checks at build time.
  ida-domain = wheel {
    pname = "ida-domain";
    version = "0.6.0";
    url = "https://files.pythonhosted.org/packages/ed/d7/a8af0f545341ffb5beae497b9c343eb6b6d2f026c1acc1b247266de810a7/ida_domain-0.6.0-py3-none-any.whl";
    hash = "sha256-tbVi63B8CP9ca3GKyXCv3nFelEl5QtvpipyFInz2qEo=";
    dependencies = [ ida.idapro-py python.pkgs.packaging python.pkgs.typing-extensions ];
  };

  ida-nexus = wheel {
    pname = "ida-nexus";
    version = "0.14.3";
    url = "https://files.pythonhosted.org/packages/28/fc/b5327af69500022d87159afc52322e99a584e08904f82d814cc0fd7bb080/ida_nexus-0.14.3-py3-none-any.whl";
    hash = "sha256-yXhAnfeaU7DMdlbehi2iktgrgp5Ed4P8VNL0GPXmrA0=";
    dependencies = [ ida-domain ];
  };

  ida-mcp = wheel {
    pname = "ida-mcp";
    version = "20261204.0.1";
    url = "https://files.pythonhosted.org/packages/f2/e7/8ccc931b794ae355ac376470fee048ab0b5eb1e92068fbe4cb64341029b8/ida_mcp-20261204.0.1-py3-none-any.whl";
    hash = "sha256-Fpm3U6brknsp8tZAblBSz7oz5BSWwQO07azRykBdfMs=";
    dependencies = [ ida-nexus zeromcp python.pkgs.packaging ];
  };

  # Workers are started with this environment's interpreter, so the server
  # must run from a python.withPackages environment (as for idalib-mcp).
  env = python.withPackages (_: [ ida-mcp ]);
in
# `hexrays-ida-mcp stdio --agent=NAME`: the server, headless, IDA preset.
pkgs.writeShellScriptBin "hexrays-ida-mcp" ''
  export IDADIR=${ida.idadir}
  export IDA_NEXUS_IDALIB_ONLY=1
  exec ${env}/bin/ida-mcp "$@"
''
