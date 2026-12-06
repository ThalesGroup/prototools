# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

# IDA Pro 9.5 (x86_64 Linux) packages: IDA itself, idalib, and the community
# idalib MCP server (spec 0544).
#
# Reuses the nixpkgs `ida-free` recipe (autoPatchelf + unattended runfile
# install) with the IDA Pro installer as source, on the pkgs ./default.nix
# passes (the main pin, unfree allowed). The fixes below were developed on
# a nixpkgs whose Python was 3.14.
#
# The installer is proprietary and behind a login, so it is not fetched:
# download it from
#   https://my.hex-rays.com/dashboard/download-center/installers/release/9.5/ida-pro
# then add it to the store before building:
#   nix-store --add-fixed sha256 ida-pro_95_x64linux.run
#
# The license is NOT part of the build (the store is world-readable):
# put the .hexlic file in ~/.idapro/.
{ pkgs, lib }:

let
  version = "9.5";
  installer = "ida-pro_${lib.replaceStrings [ "." ] [ "" ] version}_x64linux.run";

  ida-pro = pkgs.ida-free.overrideAttrs (old: {
    pname = "ida-pro";
    inherit version;

    src = pkgs.requireFile {
      name = installer;
      url = "https://my.hex-rays.com/dashboard/download-center/installers/release/${version}/ida-pro";
      hash = "sha256-+LvHkEq3qxuGS7qmmDdDltUq+s08OUA9tt/y0M81UHU=";
    };

    # IDAPython dlopens libpython3; IDA 9.5 links libXtst.
    runtimeDependencies = old.runtimeDependencies ++ [ pkgs.python3 pkgs.libxtst ];
    buildInputs = old.buildInputs ++ [ pkgs.python3 pkgs.libxtst ];

    postInstall = (old.postInstall or "") + ''
      # Expose the text-mode front end and idapyswitch next to `ida`.
      for exe in idat idapyswitch; do
        if [ -x "$IDADIR/$exe" ]; then
          wrapProgram "$IDADIR/$exe" --prefix QT_PLUGIN_PATH : "$IDADIR/plugins/platforms"
          ln -s "$IDADIR/$exe" "$out/bin/$exe"
        fi
      done

      # Some bundled libraries (libSwiftDemangle.so, the PySide6/shiboken6
      # modules) place executable code (.init, .plt) right after the ELF
      # headers. To make room for RUNPATH, patchelf moves those sections into
      # a non-executable segment without updating DT_INIT, so the patched
      # files segfault when loaded (idat crashes opening any database).
      # Keep pristine copies and put them back after autoPatchelf: they only
      # need libstdc++ (already loaded by IDA) and $ORIGIN-relative deps.
      pristine=$TMPDIR/pristine
      while IFS= read -r -d "" f; do
        if ''${READELF:-readelf} -SW "$f" 2>/dev/null | sed 's/\[ */[/' \
            | awk '$8 ~ /X/ && strtonum("0x" $5) > 0 && strtonum("0x" $5) < 4096 { found = 1 }
                   END { exit !found }'; then
          rel=''${f#"$IDADIR"/}
          mkdir -p "$pristine/$(dirname "$rel")"
          cp -a "$f" "$pristine/$rel"
          echo "ida-pro: keeping $rel unpatched (code right after ELF headers)"
        fi
      done < <(find "$IDADIR" -type f -name '*.so*' -print0)

      # Without a RUNPATH, those PySide6 modules cannot locate the two system
      # libraries they need: libGL and libxkbcommon. Make the GUI executable
      # load them at startup (autoPatchelf adds them to its RUNPATH), so the
      # dynamic loader finds them already loaded by soname.
      patchelf --add-needed libGL.so.1 --add-needed libxkbcommon.so.0 "$IDADIR/.ida-wrapped"

      restorePristineElfs() {
        [ -d "$pristine" ] || return 0
        (cd "$pristine" && find . -type f -print0) | while IFS= read -r -d "" rel; do
          cp -a "$pristine/$rel" "$IDADIR/$rel"
        done
      }
      # Appended after autoPatchelfHook's own postFixup hook, so it runs last.
      postFixupHooks+=(restorePristineElfs)
    '';

    meta = old.meta // {
      description = "IDA Pro interactive disassembler and decompiler";
      homepage = "https://hex-rays.com/ida-pro/";
      maintainers = [ ];
    };
  });

  idadir = "${ida-pro}/opt/ida-pro-${version}";
  python = pkgs.python3;

  # idalib: IDA as a Python library. Hex-Rays ships the `idapro` module as a
  # wheel inside the installation; it locates IDA through $IDADIR.
  idapro-py = python.pkgs.buildPythonPackage {
    pname = "idapro";
    version = "0.0.11";
    format = "wheel";
    src = "${idadir}/idalib/python/idapro-0.0.11-py3-none-any.whl";
    # Importing idapro initializes the IDA kernel (needs the license): no
    # import check at build time.
  };

  # MCP server exposing IDA to agents (headless, via idalib): the community
  # one (spec 0544 S4), what agents use by default.
  # Pinned to main: the last release (1.5.0, 2025-11) predates IDA 9.5.
  ida-pro-mcp = python.pkgs.buildPythonPackage {
    pname = "ida-pro-mcp";
    version = "2.0.0-unstable-2026-12-02";
    pyproject = true;
    src = pkgs.fetchFromGitHub {
      owner = "mrexodia";
      repo = "ida-pro-mcp";
      rev = "127f4da7aaad8a5eceee98b28a82f7387d22cb4f";
      hash = "sha256-LM1nfyrmgdHfZVCoOCfFX+HVRPIIbotmSc1OVPPb20g=";
    };
    build-system = [ python.pkgs.setuptools ];
    dependencies = [ idapro-py python.pkgs.tomli-w ];
    # The supervisor deliberately does not import idapro.
    pythonImportsCheck = [ "ida_pro_mcp.idalib_supervisor" ];
  };

  # The supervisor spawns one worker per database with `sys.executable -m
  # ida_pro_mcp.idalib_server`, so it must run from a Python environment
  # that contains the package (not a buildPythonApplication wrapper).
  idalibEnv = python.withPackages (_: [ ida-pro-mcp ]);

  # `idalib-python`: Python with `import idapro` ready to use.
  idalib-python = pkgs.writeShellScriptBin "idalib-python" ''
    export IDADIR=${idadir}
    exec ${idalibEnv}/bin/python3 "$@"
  '';

  # `idalib-mcp`: headless MCP server. Unsafe (debugger) tools stay off
  # unless `--unsafe` is passed explicitly.
  idalib-mcp = pkgs.writeShellScriptBin "idalib-mcp" ''
    export IDADIR=${idadir}
    exec ${idalibEnv}/bin/python3 -m ida_pro_mcp.idalib_supervisor "$@"
  '';
in
{
  # idapro-py and python: for other idalib-based packages (./hexrays-ida-mcp.nix).
  inherit ida-pro idadir idalib-python idalib-mcp idapro-py python;
}
