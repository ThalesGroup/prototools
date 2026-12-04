# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

# nix/consumer.nix — crates of another repository built on our workspace
# (spec 0526): on our compiled artifacts, in quick and in release (spec
# 0534), none of our units compiled again, which a guard checks.
#
#   consumerArtifacts.{build,test,clippy}  (S1) our workspace, compiled
#   mkConsumer { … }                       (S3) a consumer's crates, built
#   consumerLock { … }                     (S2) the script that makes the
#                                          consumer's lock
#
# Nothing here names a consumer: what is a consumer's is an argument (G2).
#
# The overlay: our workspace source, the consumer's under
# consumers/<name>/, its crates added to our members, a [patch] for each
# of its URLs for our repository mapping our crates it names to our
# members, and its lock, made on that overlay from ours (S2). Built at
# /build/source, as ours, in three layers:
#
#   consumerArtifacts.<command>  (our workspace compiled, in either profile:
#                                 spec 0534 S1)
#     └─ the overlay, the consumer's crates dummies: its dependencies
#          └─ the overlay: its crates
#
# Each with the same cargo arguments as our layers (`--workspace
# --no-default-features`, its crates' default features asked for by name),
# so that Cargo resolves our crates' features as our build did and finds
# them fresh.

{ pkgs
, crane
, rust            # nix/rust.nix's outputs
, workspaceSrc
, cargoProfile
}:

let
  lib = pkgs.lib;

  root = lib.importTOML ../Cargo.toml;
  ourLockText = builtins.readFile ../Cargo.lock;
  ourLock = builtins.fromTOML ourLockText;

  # Our crates, by name, with their directories.
  ourDirs = builtins.listToAttrs (map (dir: {
    name  = (lib.importTOML (../. + "/${dir}/Cargo.toml")).package.name;
    value = dir;
  }) root.workspace.members);
  ourCrates = builtins.attrNames ourDirs;

  # ── S2: the lock ─────────────────────────────────────────────────────
  # Every package of our lock, in the consumer's, with the same name,
  # version, source and checksum. Dependency lines are not compared: Cargo
  # rewrites `name` to `name version` when the consumer brings a second
  # version of a crate.
  lockKey = p: "${p.name} ${p.version}";
  lockProblems = ours: theirs:
    let
      theirIndex = builtins.listToAttrs
        (map (p: { name = lockKey p; value = p; }) (theirs.package or [ ]));
      versionsOf = name: map (p: p.version)
        (builtins.filter (p: p.name == name) (theirs.package or [ ]));
      field = p: f: p.${f} or "none";
      # Spec 0533 S2: a package's dependencies, normalized to name -> the
      # versions they resolve to in `lock` (a bare `name` to the one version
      # that lock holds; cargo writes `name version` when it holds several).
      edges = lock: p:
        let
          versions = name: map (q: q.version) (builtins.filter (q: q.name == name) (lock.package or [ ]));
          resolve = entry:
            let parts = lib.splitString " " entry; name = builtins.head parts; in {
              inherit name;
              version = (if builtins.length parts > 1 then builtins.elemAt parts 1
                         else lib.concatStringsSep "|" (versions name))
                # the source, where the lock writes it (two sources, one name
                # and version: spec 0533 S2)
                + lib.optionalString (builtins.length parts > 2)
                    " ${lib.concatStringsSep " " (lib.drop 2 parts)}";
            };
        in lib.foldl' (acc: d: acc // { ${d.name} = lib.unique ((acc.${d.name} or [ ]) ++ [ d.version ]); })
             { } (map resolve (p.dependencies or [ ]));
    in lib.concatMap (p:
      let t = theirIndex.${lockKey p} or null; in
      if t == null then
        [ "${lockKey p}: missing from the consumer's lock (there: ${
            let vs = versionsOf p.name; in
            if vs == [ ] then "none" else lib.concatStringsSep ", " vs})" ]
      else lib.concatMap (f:
        lib.optional (field p f != field t f)
          "${lockKey p}: ${f} ${field t f} in the consumer's lock, ${field p f} in ours")
        [ "source" "checksum" ]
      ++ (let mine = edges ours p; theirs' = edges theirs t; in
          lib.concatMap (d:
            lib.optional ((theirs'.${d} or [ ]) != mine.${d})
              "${lockKey p} -> ${d}: ${lib.concatStringsSep ", " (theirs'.${d} or [ "none" ])} in the consumer's lock, ${lib.concatStringsSep ", " mine.${d}} in ours")
            (builtins.attrNames mine)))
      (ours.package or [ ])
    # Spec 0533 S2: the same lock format; no patch left unused.
    ++ lib.optional ((theirs.version or 0) != (ours.version or 0))
         "lock format version ${toString (theirs.version or "none")} in the consumer's lock, ${toString (ours.version or "none")} in ours"
    ++ lib.optional ((theirs.patch.unused or [ ]) != [ ])
         "the consumer's lock has [[patch.unused]] (${lib.concatMapStringsSep ", " (u: u.name or "?") theirs.patch.unused}): a [patch] to our members did not apply";

  # ── S5: the stub ─────────────────────────────────────────────────────
  # Each crate consumer-features names must have, in our lock, a dependent
  # other than the stub and workspace-hack, at the version the stub's line
  # selects.
  stubProblems = stub: lock:
    let
      apart = [ "consumer-features" "workspace-hack" ];
      # Every section (spec 0530 S5): fragments carry build and
      # per-target lines as hakari puts them.
      tables = [ (stub.dependencies or { }) (stub.build-dependencies or { }) ]
        ++ lib.concatMap (t: [ (t.dependencies or { }) (t.build-dependencies or { }) ])
             (builtins.attrValues (stub.target or { }));
      deps = builtins.removeAttrs (lib.foldl' (a: b: a // b) { } tables) [ "workspace-hack" ];
      named = lib.mapAttrsToList
        (key: spec: if builtins.isAttrs spec then spec.package or key else key) deps;
      parse = entry:
        let parts = lib.splitString " " entry; in {
          name    = builtins.head parts;
          version = if builtins.length parts > 1 then builtins.elemAt parts 1 else null;
        };
      versionsOf = name: map (p: p.version)
        (builtins.filter (p: p.name == name) lock.package);
      resolve = entry:
        let d = parse entry; vs = versionsOf d.name; in
        if d.version != null then d.version
        else if builtins.length vs == 1 then builtins.head vs
        else null;
      entriesOf = name: p: builtins.filter (e: (parse e).name == name) (p.dependencies or [ ]);
      usedBy = name: lib.unique (lib.concatMap (p: map resolve (entriesOf name p))
        (builtins.filter (p: !(builtins.elem p.name apart)) lock.package));
      stubPackage = lib.findFirst (p: p.name == "consumer-features") { } lock.package;
      stubVersion = name: lib.findFirst (_: true) null (map resolve (entriesOf name stubPackage));
    in lib.concatMap (name:
      let used = usedBy name; v = stubVersion name; in
      if used == [ ] then
        [ "${name}: no package of ours but the stub depends on it: a crate we don't use needs no line" ]
      else lib.optional (!(builtins.elem v used))
        "${name}: the stub selects ${toString v}, ours use ${lib.concatStringsSep ", " used}")
      named;

  # A check: a derivation that fails with the problems, or succeeds.
  problemsCheck = name: intro: problems: pkgs.runCommand name { } (
    if problems == [ ] then "touch $out"
    else ''
      echo ${lib.escapeShellArg intro} >&2
      ${lib.concatMapStrings (p: "echo ${lib.escapeShellArg "  ${p}"} >&2\n") problems}
      exit 1
    '');

  consumerFeaturesCheck = problemsCheck "consumer-features-check"
    "consumer-features/Cargo.toml names crates our lock does not resolve for another package of ours (spec 0526 S5):"
    (stubProblems (lib.importTOML ../consumer-features/Cargo.toml) ourLock);

  # ── Specs 0530, 0532: hakari and cargo's unit graphs ─────────────────
  # Cargo's unit graph of a command (spec 0532 S1): every unit with its
  # package, target, mode, features, profile and side, nothing compiled.
  # The flag is unstable: RUSTC_BOOTSTRAP=1 on that one command only, never
  # in a derivation's environment (build scripts probe it); the toolchain
  # is pinned, so the format moves only at a pin bump, where the graph's
  # version is checked. An explicit --target, so each unit's side shows.
  hakariTool = ./consumer-hakari.py;
  triple = pkgs.stdenv.hostPlatform.rust.rustcTarget;
  unitGraph = args: "RUSTC_BOOTSTRAP=1 cargoWithProfile ${args} --unit-graph -Z unstable-options --target ${triple}";
  # Our layers' commands, as graphs: build; the tests; clippy's check units.
  graphCommands = {
    build  = "build --no-default-features --workspace";
    test   = "test --no-run --no-default-features --workspace";
    clippy = "check --no-default-features --workspace";
  };
  graphsOf = { pname, prepare ? "" }: crane.mkCargoDerivation (rust.protocArgs // rust.profileArgs // {
    inherit pname;
    src = workspaceSrc;
    cargoArtifacts = null;
    doInstallCargoArtifacts = false;
    nativeBuildInputs = rust.protocArgs.nativeBuildInputs ++ [ pkgs.cargo-hakari ];
    buildPhaseCargoCommand = prepare + lib.concatStrings (lib.mapAttrsToList (c: args: ''
      ${unitGraph args} > $TMPDIR/${c}.json
    '') graphCommands);
    installPhaseCommand = "mkdir -p $out && cp $TMPDIR/{build,test,clippy}.json $out/";
  });
  # Ours, as our layers build (S2); the baseline, our members alone with
  # workspace-hack generated without the stub, against which fragments are
  # computed, so that a consumer's doesn't change once adopted (S3).
  ourGraphs = graphsOf { pname = "our-unit-graphs"; };
  baselineGraphs = graphsOf {
    pname = "baseline-unit-graphs";
    prepare = ''
      sed -i '/^    "consumer-features",$/d' Cargo.toml
      rm -rf consumer-features
      cargo hakari generate
    '';
  };

  # S3: the stub is the fragments' merge (scripts/consumer-features-merge):
  # this fails when the committed stub is not.
  consumerFeaturesMerged = pkgs.runCommand "consumer-features-merged" {
    nativeBuildInputs = [ pkgs.python3 ];
  } ''
    sed '/^# BEGIN FRAGMENTS/q' ${../consumer-features/Cargo.toml} > stub
    python3 -I ${hakariTool} merge ${../consumer-features/fragments}/*.toml >> stub
    if ! diff -u ${../consumer-features/Cargo.toml} stub >&2; then
      echo "consumer-features/Cargo.toml is not its fragments' merge (spec 0530 S3):" \
           "run scripts/consumer-features-merge" >&2
      exit 1
    fi
    touch $out
  '';

  # ── S1: our compiled workspace ───────────────────────────────────────
  # Those ci builds: the workspace's `cargo build`, `cargo test` (which
  # installs its target after the tests) and `cargo clippy`.
  consumerArtifacts = {
    build  = rust.workspaceArtifacts;
    test   = rust.rustTests;
    clippy = rust.rustClippy;
  };

  # Variables our build scripts and layers read: a consumer changing one
  # would have ours compiled again (S3).
  reserved = [
    "PROTOC" "PYO3_PYTHON" "PYO3_ENVIRONMENT_SIGNATURE" "LIBCLANG_PATH"
    "BINDGEN_EXTRA_CLANG_ARGS" "CARGO_PROFILE" "CARGO_BUILD_RUSTFLAGS"
    "RUSTFLAGS" "CARGO_TARGET_DIR"
  ];

  commands = {
    build  = { sub = "build"; extra = [ ]; };
    test   = { sub = "test"; extra = [ "--no-run" ]; };
    clippy = { sub = "clippy"; extra = [ ]; };
  };

  # Spec 0534 S3: crate types that need object code without running LTO
  # (cargo's lto.rs; consumer-hakari.py's `mixed`): under release's LTO, a
  # target with them gives its whole closure, ours included, a mode our
  # build doesn't have. Proc macros are host units, exempt.
  isMixed = types:
    !(builtins.elem "proc-macro" types)
    && builtins.any (t: builtins.elem t [ "bin" "staticlib" "cdylib" "dylib" ]) types
    && !(builtins.all (t: builtins.elem t [ "bin" "staticlib" "cdylib" ]) types);

  # Our invariant (docs/invariants/0004-no-mixed-library-unit.md): no mixed
  # unit in our graphs, for any command.
  noMixedLibraryUnit = pkgs.runCommand "no-mixed-library-unit" {
    nativeBuildInputs = [ pkgs.python3 ];
  } ''
    python3 -I ${hakariTool} mixed-check ${ourGraphs}/build.json ${ourGraphs}/test.json ${ourGraphs}/clippy.json
    touch $out
  '';

  # The consumer's manifests, read at evaluation: its crates, their names,
  # their default features, and the crates of ours they name by URL.
  readConsumer = { src, gitUrls }:
    let
      rootManifest = lib.importTOML (src + "/Cargo.toml");
      isWorkspace = rootManifest ? workspace;
      members =
        if !isWorkspace then [ "." ]
        else if rootManifest ? package then
          throw "mkConsumer: ${src}/Cargo.toml is both a package and a workspace; give a virtual workspace, or one crate (spec 0526 S3)"
        else if rootManifest.workspace ? dependencies || rootManifest.workspace ? package then
          throw "mkConsumer: ${src}/Cargo.toml has [workspace.dependencies] or [workspace.package], which our workspace would answer for in the overlay; write them in the crates' manifests (spec 0526 S3)"
        else map (m:
          if lib.hasInfix "*" m
          then throw "mkConsumer: ${src}/Cargo.toml: member ${m}: no globs, name each crate (spec 0526 S3)"
          else m) rootManifest.workspace.members;
      manifestOf = m: lib.importTOML (src + "/${m}/Cargo.toml");
      depTables = mf:
        [ (mf.dependencies or { }) (mf.dev-dependencies or { }) (mf.build-dependencies or { }) ]
        ++ lib.concatMap (t: [ (t.dependencies or { }) (t.dev-dependencies or { }) (t.build-dependencies or { }) ])
             (builtins.attrValues (mf.target or { }));
      viaUrl = mf: lib.concatMap (table: lib.mapAttrsToList (key: spec:
          if builtins.isAttrs spec && builtins.elem (spec.git or null) gitUrls
          then { url = spec.git; crate = spec.package or key; }
          else null) table) (depTables mf);
      named = builtins.filter (x: x != null) (lib.concatMap (m: viaUrl (manifestOf m)) members);
      packages = map (m: (manifestOf m).package.name) members;
      targetsOf = m: let mf = manifestOf m; in
        [ { target = mf.lib.name or (builtins.replaceStrings [ "-" ] [ "_" ] mf.package.name);
            types = mf.lib.crate-type or [ "lib" ]; } ]
        ++ map (e: { target = e.name or "example"; types = e.crate-type or [ "bin" ]; }) (mf.example or [ ]);
      mixed = lib.concatMap (m: map (t: "${(manifestOf m).package.name} (target ${t.target}, crate types ${builtins.toJSON t.types})")
        (builtins.filter (t: isMixed t.types) (targetsOf m))) members;
      # Spec 0527 S3: the members not naming our workspace-hack at one of
      # gitUrls, to which the overlay adds it.
      namesHack = m: builtins.any (x: x != null && x.crate == "workspace-hack")
        (viaUrl (manifestOf m));
    in
    if builtins.elem "workspace-hack" packages then
      throw "mkConsumer: ${src} has a crate of its own named workspace-hack, which ours would collide with in the overlay (spec 0527 S3)"
    else {
      inherit isWorkspace members packages;
      hackless = builtins.filter (m: !(namesHack m)) members;
      withDefault = map (m: (manifestOf m).package.name)
        (builtins.filter (m: (manifestOf m).features or { } ? default) members);
      inherit named mixed;
    };

  # A member's directory in the overlay, and the path from it back to the
  # root.
  memberDir = dir: m: if m == "." then dir else "${dir}/${m}";
  toRoot = path: lib.concatStrings (map (_: "../") (lib.splitString "/" path));

  # The overlay's source, named as our workspaceSrc is ("source"), so that
  # both build at /build/source.
  overlay = { name, consumerSrc, consumer, lockFile ? null }:
    let
      dir = "consumers/${name}";
      memberLines = lib.concatMapStrings
        (m: "    \"${memberDir dir m}\",\\n") consumer.members;
      # Spec 0527 S3: hakari's rule, every member depends on workspace-hack,
      # applied to the consumer's crates (a table appended: valid with or
      # without a [dependencies] table), so a build of one of them alone
      # resolves our crates' features as our build does.
      addHack = lib.concatMapStrings (m: let d = memberDir dir m; in ''
        cat >> $out/${d}/Cargo.toml <<'EOF'

        [dependencies.workspace-hack]
        version = "0.1"
        path = "${toRoot d}workspace-hack"
        EOF
      '') consumer.hackless;
      byUrl = lib.groupBy (x: x.url) consumer.named;
      patchText = lib.concatStrings (lib.mapAttrsToList (url: xs: ''

        [patch."${url}"]
        ${lib.concatMapStrings (crate:
          if ourDirs ? ${crate} then "${crate} = { path = \"${ourDirs.${crate}}\" }\n"
          else throw "mkConsumer: ${name} names ${crate} at ${url}, which is not a crate of our workspace")
          (lib.unique (map (x: x.crate) xs))}'') byUrl);
    in pkgs.runCommand "source" { } ''
      cp -r ${workspaceSrc} $out
      chmod -R u+w $out
      mkdir -p $out/consumers
      cp -r ${consumerSrc} $out/${dir}
      chmod -R u+w $out/${dir}
      rm -rf $out/${dir}/Cargo.lock $out/${dir}/.cargo $out/${dir}/target
      ${lib.optionalString consumer.isWorkspace "rm $out/${dir}/Cargo.toml"}
      awk -v lines=${lib.escapeShellArg memberLines} '
        { print }
        /^members = \[/ { printf "%s", lines }' $out/Cargo.toml > Cargo.toml.new
      grep -qF ${lib.escapeShellArg "\"${dir}"} Cargo.toml.new || {
        echo "mkConsumer: no 'members = [' line in our Cargo.toml" >&2; exit 1; }
      mv Cargo.toml.new $out/Cargo.toml
      cat >> $out/Cargo.toml <<'EOF'
      ${patchText}
      EOF
      ${addHack}
      ${lib.optionalString (lockFile != null) "cp ${lockFile} $out/Cargo.lock"}
    '';

  mkConsumer =
    { name
    , src
    , cargoLock ? null          # the consumer's lock, a file
    , cargoLockContents ? null  # or its text
    , gitUrls
    , command ? "build"
    , nativeBuildInputs ? [ ]
    , buildInputs ? [ ]
    , env ? { }
    , features ? [ ]            # spec 0529: "<consumer crate>/<feature>", beyond the defaults
    , allTargets ? false        # spec 0529: clippy on the consumer's tests, benches, examples
      # Tests only (spec 0532 G3, S5): build with the check skipped, or with
      # build inputs ours lacks, to show what the guard does then.
    , skipCheckForTests ? false
    , allowForeignBuildInputsForTests ? false
    }:
    let
      lockText =
        if cargoLockContents != null then cargoLockContents
        else if cargoLock != null then builtins.readFile cargoLock
        else throw "mkConsumer ${name}: give cargoLock or cargoLockContents (spec 0526 S2)";
      lock = builtins.fromTOML lockText;
      cmd = commands.${command} or
        (throw "mkConsumer ${name}: command ${command}: build, test or clippy (spec 0526 S3)");
      badEnv = builtins.filter (v: builtins.elem v reserved) (builtins.attrNames env);
      # Spec 0532 S5: our environment is the authority; a build input ours
      # lacks changes what our build scripts see.
      ourInputs = map (x: x.outPath) rust.protocArgs.buildInputs;
      foreignInputs = builtins.filter (x: !(builtins.elem x.outPath ourInputs)) buildInputs;
      consumer = readConsumer { inherit src gitUrls; };
      consumerName = name;

      lockCheck = problemsCheck "consumer-${name}-lock-check"
        "mkConsumer ${name}: the consumer's lock does not hold ours as it is (spec 0526 S2); make it again with consumerLock:"
        (lockProblems ourLock lock);

      guardArgs = pkgs.writeText "consumer-${name}-guard-args.json" (builtins.toJSON {
        ours     = ourCrates;
        urls     = gitUrls;
        consumer = consumer.packages;
        locked   = map (p: "${p.name}@${p.version}") ourLock.package;
      });

      # Spec 0529: the features asked for, "<consumer crate>/<feature>": a
      # consumer crate's only, since one of ours would compile it again.
      badFeatures = builtins.filter (f:
        let crate = builtins.head (lib.splitString "/" f); in
        !(lib.hasInfix "/" f) || !(builtins.elem crate consumer.packages)) features;

      # Our layers' arguments: the workspace, no default features, the
      # consumer's crates' defaults asked for by name, plus `features`.
      # With allTargets (spec 0529), clippy on the consumer's crates alone,
      # every target: their workspace-hack (0527 S3) has Cargo resolve our
      # crates' features as our build does, so ours stay fresh, and our own
      # tests and benches are not linted here.
      featureList = map (p: "${p}/default") consumer.withDefault ++ features;
      cargoArgs = lib.concatStringsSep " " (
        (if allTargets
         then [ "--locked" ] ++ map (p: "-p ${p}") consumer.packages ++ [ "--all-targets" ]
         else [ "--locked" "--no-default-features" "--workspace" ])
        ++ lib.optional (featureList != [ ]) "--features ${lib.concatStringsSep "," featureList}"
        ++ cmd.extra
        ++ lib.optionals (command == "clippy") [ "--" "-D" "warnings" ]);

      commonBase = rust.protocArgs // rust.profileArgs // {
        pname   = "consumer-${name}";
        version = "0";
        cargoLockContents = lockText;
        cargoVendorDir = crane.vendorCargoDeps { cargoLockContents = lockText; };
        nativeBuildInputs = rust.protocArgs.nativeBuildInputs
          ++ [ pkgs.jq ]
          ++ lib.optional (command == "clippy") pkgs.clippy
          ++ nativeBuildInputs;
        buildInputs = rust.protocArgs.buildInputs ++ buildInputs;
        env = rust.protocArgs.env // env;
        # The lock checked first, in seconds.
        inherit lockCheck;
        CONSUMER_GUARD_JQ = ./consumer-guard.jq;
      };
      # Every layer waits for the check (spec 0532 S2).
      common = if skipCheckForTests then commonBase else commonBase // { inherit hakariCheck; };

      # The graph of this call's command, as the layers run it (clippy's
      # units are check units).
      graphArgs = lib.concatStringsSep " " (
        [ (if command == "clippy" then "check" else cmd.sub) ]
        ++ (if allTargets
            then [ "--locked" ] ++ map (p: "-p ${p}") consumer.packages ++ [ "--all-targets" ]
            else [ "--locked" "--no-default-features" "--workspace" ])
        ++ lib.optional (featureList != [ ]) "--features ${lib.concatStringsSep "," featureList}"
        ++ cmd.extra);

      # Spec 0530 S1: hakari over the overlay, offline, nothing built on it.
      # The overlay's metadata first, as the layers resolve it (with the
      # committed workspace-hack); then `hakari generate`, whose manifest is
      # only read.
      hakariOverlay = crane.mkCargoDerivation (commonBase // {
        pname = "consumer-${name}-hakari";
        src = overlay { inherit name consumer; consumerSrc = src; };
        cargoArtifacts = null;
        doInstallCargoArtifacts = false;
        nativeBuildInputs = commonBase.nativeBuildInputs ++ [ pkgs.cargo-hakari ];
        buildPhaseCargoCommand = ''
          ${unitGraph graphArgs} > $TMPDIR/graph.json
          cargo hakari generate
          cp workspace-hack/Cargo.toml $TMPDIR/generated.toml
        '';
        installPhaseCommand = ''
          mkdir -p $out
          cp $TMPDIR/{generated.toml,graph.json} $out/
        '';
      });

      # S2: what the consumer sends us, by note.
      stubFragment = pkgs.runCommand "consumer-${name}-stub-fragment" {
        nativeBuildInputs = [ pkgs.python3 ];
      } "python3 -I ${hakariTool} units-fragment ${hakariOverlay}/generated.toml ${../Cargo.lock} ${triple} ${hakariOverlay}/graph.json ${baselineGraphs}/build.json ${baselineGraphs}/test.json ${baselineGraphs}/clippy.json > $out";

      # S4: our workspace-hack covers the consumer, and no feature of ours
      # is turned on that our build never has. In release too (spec 0534 S2).
      hakariCheck = pkgs.runCommand "consumer-${name}-hakari-check" {
        nativeBuildInputs = [ pkgs.python3 ];
      } ''
        if ! python3 -I ${hakariTool} units-check ${ourGraphs}/${command}.json /build/source/ \
            ${hakariOverlay}/graph.json /build/source/ ${lib.escapeShellArgs ourCrates} > units; then
          echo "mkConsumer ${name}: a unit of ours would compile again in this consumer's build (spec 0532 S2):" >&2
          cat units >&2
          if [ -s ${stubFragment} ]; then
            echo "Send us this fragment (its passthru.stubFragment), by note:" >&2
            cat ${stubFragment} >&2
          fi
          exit 1
        fi
        touch $out
      '';

      guarded = who: ''
        source ${./consumer-guard.sh}
        consumer_guard ${lib.escapeShellArg who} ${guardArgs} ${cmd.sub} ${cargoArgs}
      '';

      # Spec 0527 S1: a consumer's extension, on this consumer's layers. Our
      # crane, arguments and overlay; the guard's `cargo build` first, then
      # the consumer's steps, with consumerMaturin, consumerMaturinCheck and
      # $CONSUMER_ARTIFACTS (nix/consumer-maturin.sh); its packaging is its
      # own (N2).
      mkExtension =
        { name ? "extension"
        , steps
        , installPhase
        , nativeBuildInputs ? [ ]
        , env ? { }
        }@ext:
        let
          badExtEnv = builtins.filter (v: builtins.elem v reserved) (builtins.attrNames env);
        in
        if command != "build" then
          throw "mkExtension: on a consumer built with command build, not ${command} (spec 0527 S1)"
        else if badExtEnv != [ ] then
          throw "mkExtension ${ext.name or "extension"}: env sets ${lib.concatStringsSep ", " badExtEnv}, which our build scripts read: our crates would compile again (spec 0526 S3)"
        else crane.mkCargoDerivation (common // {
          pname = "consumer-${consumerName}-${name}";
          src = overlay { name = consumerName; inherit consumer; consumerSrc = src; };
          cargoArtifacts = deps;
          doInstallCargoArtifacts = false;
          nativeBuildInputs = common.nativeBuildInputs ++ [ pkgs.maturin pkgs.python3 ] ++ nativeBuildInputs;
          env = common.env // env;
          CONSUMER_GUARD_ARGS = guardArgs;
          CONSUMER_DIR = "consumers/${consumerName}";
          CONSUMER_MATURIN_ARGS = "${rust.maturinProfile} --offline --locked ${rust.maturinArgs}";
          # Spec 0532 S1: each maturin build's graph checked first.
          CONSUMER_OUR_GRAPH = "${ourGraphs}/build.json";
          CONSUMER_HAKARI_TOOL = hakariTool;
          CONSUMER_TRIPLE = triple;
          buildPhaseCargoCommand = ''
            ${guarded "${consumerName}'s ${name}"}
            export CONSUMER_ARTIFACTS=$TMPDIR/consumer-artifacts
            source ${./consumer-maturin.sh}
            ${steps}
          '';
          installPhaseCommand = installPhase;
        });

      deps = crane.mkCargoDerivation (common // {
        pname = "consumer-${name}-deps";
        src = overlay {
          inherit name consumer;
          consumerSrc = crane.mkDummySrc { src = src; };
        };
        cargoArtifacts = consumerArtifacts.${command};
        buildPhaseCargoCommand = guarded "${name}'s dependencies";
        doInstallCargoArtifacts = true;
      });

      crates = crane.mkCargoDerivation (common // {
        src = overlay { inherit name consumer; consumerSrc = src; };
        # The layers below, and the lock check: the guard stops whichever
        # layer compiles a unit of ours again, the dependencies' first.
        passthru = { inherit deps lockCheck mkExtension hakariCheck stubFragment; };
        cargoArtifacts = deps;
        doInstallCargoArtifacts = false;
        buildPhaseCargoCommand = guarded "${name}'s crates";
        installPhaseCommand =
          if command == "build" then ''
            mkdir -p $out/bin $out/lib
            while read -r test package path; do
              [ "$test" = false ] && cp "$path" $out/bin/
            done < "$TMPDIR/consumer-execs"
            # Spec 0527 S2: the consumer's cdylibs (the guard lists the
            # consumer's packages' files only, never ours).
            while read -r kinds package path; do
              case ",$kinds," in
                *,cdylib,*) case $path in *.so|*.dylib|*.dll) cp "$path" $out/lib/ ;; esac ;;
              esac
            done < "$TMPDIR/consumer-artifacts"
          ''
          else if command == "test" then ''
            # The consumer's test binaries, each in its crate's directory, as
            # cargo test runs them. (Its doctests are not run: `cargo test
            # --doc` would select our crates' too.)
            mkdir -p $out
            while read -r test package path; do
              [ "$test" = true ] || continue
              dir=$(jq -r --arg p "$package" \
                '.packages[] | select(.name == $p) | .manifest_path' \
                <(cargo metadata --offline --no-deps --format-version 1) | xargs dirname)
              echo "running $path" | tee -a $out/tests.log
              (cd "$dir" && "$path") 2>&1 | tee -a $out/tests.log
            done < "$TMPDIR/consumer-execs"
          ''
          # clippy: what was linted, the consumer's files (spec 0529).
          else "cp $TMPDIR/consumer-artifacts $out";
      });
    in
    if consumer.mixed != [ ] && !skipCheckForTests then
      throw ("mkConsumer ${name}: ${lib.concatStringsSep "; " consumer.mixed}: a library that needs object code without running LTO, which in release gives its whole closure, our crates included, a mode our build doesn't have: they would all compile again (spec 0534 S3). "
        + "Make the library rlib-only, and have maturin add the cdylib (mkExtension, our form since spec 0477). Dropping rlib alone would leave the crate unusable from Rust (its tests, its binaries, other crates).")
    else if badFeatures != [ ] then
      throw "mkConsumer ${name}: features ${lib.concatStringsSep ", " badFeatures}: give \"<crate>/<feature>\" for crates of the consumer's, not ours (spec 0529)"
    else if allTargets && command != "clippy" then
      throw "mkConsumer ${name}: allTargets is for command clippy (spec 0529)"
    else if foreignInputs != [ ] && !allowForeignBuildInputsForTests then
      throw "mkConsumer ${name}: buildInputs ${lib.concatMapStringsSep ", " (x: x.name or "?") foreignInputs}, which ours lack, change what our build scripts see (PKG_CONFIG_PATH, NIX_CFLAGS_COMPILE, NIX_LDFLAGS): ask us to add them to ours (spec 0532 S5)"
    else if badEnv != [ ] then
      throw "mkConsumer ${name}: env sets ${lib.concatStringsSep ", " badEnv}, which our build scripts read: our crates would compile again (spec 0526 S3)"
    else crates;

  # S2: a script that writes the consumer's lock, made on the same overlay
  # from ours. Run outside the sandbox: Cargo completes the lock from the
  # registry. It leaves our entries as they are, which mkConsumer's lock
  # check verifies.
  # Spec 0533: one resolution for us and our consumers, run outside the
  # sandbox (cargo reads the registry) by nix/consumer-lock.py.
  lockTool = ./consumer-lock.py;
  lockScript = { scriptName, name, src, gitUrls, usage, run }:
    let consumer = readConsumer { inherit src gitUrls; }; in
    pkgs.writeShellApplication {
      name = scriptName;
      runtimeInputs = [ pkgs.cargo pkgs.rustc pkgs.python3 ];
      text = ''
        out=''${1:?usage: ${scriptName} ${usage}}
        work=$(mktemp -d)
        trap 'rm -rf "$work"' EXIT
        cp -r ${overlay { inherit name consumer; consumerSrc = src; }} "$work/overlay"
        cp -r ${workspaceSrc} "$work/ours"
        chmod -R u+w "$work/overlay" "$work/ours"
        ${run}
      '';
    };

  # S1: the consumer's lock, ours verbatim plus its additions; fails when
  # a dependency of its needs one of ours to move.
  consumerLock = args: lockScript (args // {
    scriptName = "consumer-lock";
    usage = "<path of the lock to write>";
    run = ''python3 -I ${lockTool} consumer ${../Cargo.lock} "$work/overlay" "$out"'';
  });

  # S3: the joint determination, for when consumerLock asks for it: the
  # consumer's lock, our part and the moved set, in a directory.
  jointLock = args: lockScript (args // {
    scriptName = "joint-lock";
    usage = "<directory to write the consumer's lock, our part and moved.txt into>";
    run = ''python3 -I ${lockTool} joint ${../Cargo.lock} "$work/overlay" "$work/ours" "$out"'';
  });

in {
  inherit consumerArtifacts mkConsumer consumerLock jointLock consumerFeaturesCheck
    isMixed noMixedLibraryUnit
    consumerFeaturesMerged
    ourGraphs
    lockProblems stubProblems;
}
