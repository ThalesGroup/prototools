# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

# nix/consumer-hakari.py — a consumer's build against ours (specs 0530,
# 0532): cargo's unit graphs compared, hakari's output filtered into a
# fragment, fragments merged into the stub. Python's standard library only;
# run with `python3 -I`.
#
#   merge <fragment>…
#       the stub's dependency tables (S3): per crate and section, the union
#       of features; default-features off only if off in every fragment
#
# A line's features: its `features`, and `default` unless it says
# `default-features = false`. A line matches the resolved versions of its
# crate that its version requirement admits ("1" admits 1.x.y, "0.3"
# admits 0.3.z).

import hashlib
import json
import sys
import tomllib

SECTIONS = ("dependencies", "build-dependencies", "dev-dependencies")


def load(path):
    with open(path, "rb") as f:
        return tomllib.load(f)


def sections(manifest):
    """Every dependency table of a manifest: (section name, table)."""
    for name in SECTIONS:
        if name in manifest:
            yield name, manifest[name]
    for target, tables in sorted(manifest.get("target", {}).items()):
        for name in SECTIONS:
            if name in tables:
                yield f"target.{quote(target)}.{name}", tables[name]


def quote(target):
    return f"'{target}'" if any(c in target for c in "()., =\"") else target


def spec_of(spec):
    return {"version": spec} if isinstance(spec, str) else dict(spec)


def crate(key, spec):
    return spec_of(spec).get("package", key)


def admits(req, version):
    req_parts, parts = req.split("."), version.split(".")
    return parts[:len(req_parts)] == req_parts


def locked(lock_path):
    return {p["name"] for p in load(lock_path)["package"]}


def inline(spec):
    spec = spec_of(spec)
    parts = []
    for k in ("package", "version", "path", "default-features", "features"):
        if k in spec:
            v = spec[k]
            if isinstance(v, bool):
                parts.append(f"{k} = {'true' if v else 'false'}")
            elif isinstance(v, list):
                parts.append(f"{k} = [" + ", ".join(json.dumps(x) for x in sorted(v)) + "]")
            else:
                parts.append(f"{k} = {json.dumps(v)}")
    return "{ " + ", ".join(parts) + " }"


def render(tables, head=None):
    """TOML for section -> {key: spec}; `head` lines first in
    [dependencies]."""
    lines = []
    order = sorted(tables, key=lambda s: (s.startswith("target."), s))
    if head and "dependencies" not in tables:
        order = ["dependencies"] + order
    for section in order:
        if lines:
            lines.append("")
        lines.append(f"[{section}]")
        if section == "dependencies" and head:
            lines.extend(head)
        for key in sorted(tables.get(section, {})):
            lines.append(f"{key} = {inline(tables[section][key])}")
    return "\n".join(lines) + "\n"


def merge(paths):
    merged = {}
    for path in paths:
        for section, table in sections(load(path)):
            into = merged.setdefault(section, {})
            for key, spec in table.items():
                spec = spec_of(spec)
                if key not in into:
                    into[key] = spec
                    continue
                have = into[key]
                if have.get("package") != spec.get("package") or have.get("version") != spec.get("version"):
                    sys.exit(f"consumer-features merge: [{section}] {key}: {inline(have)} and {inline(spec)} name different crates")
                feats = set(have.get("features", [])) | set(spec.get("features", []))
                if feats:
                    have["features"] = sorted(feats)
                if have.get("default-features", True) is False and spec.get("default-features", True) is not False:
                    del have["default-features"]
    head = ['workspace-hack = { version = "0.1", path = "../workspace-hack" }']
    sys.stdout.write(render(merged, head=head))


# ── Spec 0532: cargo's unit graphs ─────────────────────────────────────
#
#   units-check <ours.json> <root> <theirs.json> <root> <our crate>…
#       the units of our crates in theirs, with their dependency closure,
#       each equal to a unit of ours, as cargo prints it, paths normalized
#       (S2), LTO mode included (spec 0534 S2); refuses a mixed unit (spec
#       0534 S3) whose closure meets theirs; prints the first problem,
#       exits 1
#   mixed-check <graph.json>…
#       our invariant (docs/invariants/0004-no-mixed-library-unit.md): no
#       mixed unit in our graphs
#   lto-modes <graph.json>
#       each unit's LTO mode, as cargo derives it (spec 0534 S2)
#   units-fragment <generated workspace-hack> <our Cargo.lock> <triple>
#                  <theirs.json> <baseline.json>…
#       hakari's lines on crates of our lock whose units in theirs, on the
#       line's side, turn on features beyond every baseline unit of the same
#       version on that side (S3), as TOML


def package(pkg_id):
    """(name, version, source) of a package id: path+file:///<path>#…,
    registry+<url>#name@version, git+<url>#…; the name is the url's last
    segment when the fragment holds a version alone."""
    url, _, frag = pkg_id.partition("#")
    if "@" in frag:
        name, version = frag.split("@", 1)
    else:
        name, version = url.split("?")[0].rstrip("/").split("/")[-1], frag
    return name, version, url


def whole(path):
    g = json.load(open(path))
    if g.get("version") != 1:
        sys.exit(f"unit graph {path}: version {g.get('version')}, not 1: cargo's format changed (spec 0532 S1)")
    return g


def graph(path):
    return whole(path)["units"]


# Spec 0534 S2: the LTO mode cargo derives for each unit, which enters the
# unit's identity but not the unit graph. A transcription of cargo's
# core/compiler/lto.rs (cargo 0.96: `generate`, `calculate`, the merge),
# with crate_type.rs's `can_lto` (LINKED) and `is_dynamic` (DYNAMIC).
LINKED = {"bin", "staticlib", "cdylib"}
DYNAMIC = {"dylib", "cdylib", "proc-macro"}


def for_host(target):
    return "proc-macro" in target.get("crate_types", []) or "custom-build" in target.get("kind", [])


def needs_object(types):
    return any(t in LINKED or t in DYNAMIC for t in types)


def when_needs_object(types):
    return "object-only" if all(t == "dylib" for t in types) else "object-and-bitcode"


def profile_lto(unit):
    """The profile's lto as cargo prints it: "false", "off", "true" or a
    name; "run" for the last two."""
    return {"false": "object-only", "off": "off"}.get(str(unit["profile"]["lto"]), "run")


def mixed(unit):
    """A target-side unit that needs object code and doesn't run LTO: it
    gives its dependencies its own mode (spec 0534 S3)."""
    types = unit["target"].get("crate_types", [])
    return (not for_host(unit["target"]) and unit.get("mode") not in ("test", "doctest")
            and needs_object(types) and not all(t in LINKED for t in types))


def lto_modes(g):
    units, modes = g["units"], {}

    def calculate(i, parent):
        u = units[i]
        types = ["bin"] if u.get("mode") in ("test", "doctest") else u["target"].get("crate_types", [])
        if for_host(u["target"]):
            lto = "object-only"
        elif all(t in LINKED for t in types):
            lto = profile_lto(u)
        else:
            obj = needs_object(types)
            if parent == "run" and not obj:
                lto = "bitcode-only"
            elif obj and parent in ("run", "bitcode-only"):
                lto = when_needs_object(types)
            elif parent == "off":
                lto = "off"
            else:
                lto = parent
        old = modes.get(i)
        if old is not None:
            pair = {lto, old}
            lto = (lto if len(pair) == 1 else "run" if "run" in pair else "off" if "off" in pair
                   else "object-and-bitcode")
            if lto == old:
                return
        modes[i] = lto
        for d in u.get("dependencies", []):
            calculate(d["index"], lto)

    for r in g["roots"]:
        u = units[r]
        types = u["target"].get("crate_types", [])
        p = profile_lto(u)
        if p in ("object-only", "off"):
            root = p
        elif for_host(u["target"]):
            root = "object-only"
        elif needs_object(types):
            root = when_needs_object(types)
        else:
            root = "bitcode-only"
        calculate(r, root)
    return [modes.get(i) for i in range(len(units))]


def source(url, root):
    """A package's source, its path relative to the workspace root."""
    if url.startswith("path+file://"):
        path = url[len("path+file://"):]
        return "path:" + (path[len(root):] if path.startswith(root) else path)
    return url.split("?")[0]


def keyed(units, root, modes):
    """Each unit's canonical key, a digest of the unit as cargo prints it,
    paths normalized, its dependencies by their own keys (S2), and its LTO
    mode (spec 0534 S2)."""
    keys: list[str | None] = [None] * len(units)

    def key(i: int) -> str:
        cached = keys[i]
        if cached is not None:
            return cached
        u = units[i]
        name, version, url = package(u["pkg_id"])
        target = {k: v for k, v in u["target"].items() if k != "src_path"}
        if url.startswith("path+file://"):
            src = u["target"].get("src_path", "")
            target["src_path"] = src[len(root):] if src.startswith(root) else src
        body = {k: v for k, v in u.items() if k not in ("pkg_id", "target", "dependencies", "features")}
        body.update(
            package=[name, version, source(url, root)],
            target=target,
            features=sorted(u.get("features", [])),
            lto_mode=modes[i],
            dependencies=sorted(
                [d.get("extern_crate_name", ""), key(d["index"])] for d in u.get("dependencies", [])
            ),
        )
        k = hashlib.sha256(json.dumps(body, sort_keys=True).encode()).hexdigest()
        keys[i] = k
        return k

    return [key(i) for i in range(len(units))]


def ident(u, root):
    name, version, url = package(u["pkg_id"])
    t = u["target"]
    return (name, version, t.get("name"), tuple(t.get("kind", [])), u.get("mode"), u.get("platform"))


def closure(units, c):
    """Unit c's dependencies, transitively, c excluded."""
    stack, seen = [d["index"] for d in units[c].get("dependencies", [])], set()
    while stack:
        k = stack.pop()
        if k in seen:
            continue
        seen.add(k)
        stack.extend(d["index"] for d in units[k].get("dependencies", []))
    return seen


def causes(units, i):
    """The mixed units (spec 0534 S3) whose dependency closure holds unit i."""
    return [c for c, u in enumerate(units) if mixed(u) and i in closure(units, c)]


def mixed_check(*paths):
    """Spec 0534 S3, our invariant: no mixed unit in our graphs."""
    bad = sorted({(package(u["pkg_id"])[0], u["target"].get("name"), tuple(u["target"].get("crate_types", [])))
                  for p in paths for u in graph(p) if mixed(u)})
    for name, target, types in bad:
        print(f"  {name}, target {target}, crate types {list(types)}: a library that needs object code "
              "without running LTO (docs/invariants/0004-no-mixed-library-unit.md)")
    return 1 if bad else 0


def units_check(ours_path, ours_root, theirs_path, theirs_root, crates):
    ours_g, theirs_g = whole(ours_path), whole(theirs_path)
    ours, theirs = ours_g["units"], theirs_g["units"]
    our_modes, their_modes = lto_modes(ours_g), lto_modes(theirs_g)
    our_keys = set(keyed(ours, ours_root, our_modes))
    their_keys = keyed(theirs, theirs_root, their_modes)
    mine = {ident(u, ours_root): j for j, u in enumerate(ours)}
    crates = set(crates)
    problems = []
    # Ours must come from our members, not from git or the consumer's tree.
    start = []
    for i, u in enumerate(theirs):
        name, version, url = package(u["pkg_id"])
        if name not in crates:
            continue
        path = url[len("path+file://"):] if url.startswith("path+file://") else None
        if path is None or not path.startswith(theirs_root) or path[len(theirs_root):].startswith("consumers/"):
            problems.append(f"  {name} {version} comes from {url.split('?')[0]}, not from our member: a [patch] that no longer applies (spec 0532 S2)")
        start.append(i)
    if problems:
        print("\n".join(problems))
        return 1
    # The closure, dependencies first: the first unit that differs is the cause.
    order, seen = [], set()

    def visit(i):
        if i in seen:
            return
        seen.add(i)
        for d in theirs[i].get("dependencies", []):
            visit(d["index"])
        order.append(i)

    for i in start:
        visit(i)
    # Spec 0534 S3: a mixed unit whose closure meets ours, in either profile
    # (in quick, where every unit is object only, it would bite at the
    # first release build).
    for c, u in enumerate(theirs):
        if not mixed(u):
            continue
        # Only target-side units take its mode; host ones are object only.
        shared = sorted({package(theirs[k]["pkg_id"])[0] for k in closure(theirs, c) & seen
                         if theirs[k].get("platform") and not for_host(theirs[k]["target"])})
        if shared:
            name, version, _ = package(u["pkg_id"])
            print(f"  {name} {version}, target {u['target'].get('name')}, crate types "
                  f"{u['target'].get('crate_types')}: a library that needs object code without running "
                  f"LTO, whose dependencies include {', '.join(shared[:5])} of our build: in release, "
                  "they and every unit of ours above them would compile again (spec 0534 S3)")
            print("  A crate of yours: make its library rlib-only and have maturin add the cdylib "
                  "(mkExtension, our form since spec 0477); dropping rlib alone would leave the "
                  "crate unusable from Rust. A third-party crate: tell us, by note.")
            return 1
    for i in order:
        if their_keys[i] in our_keys:
            continue
        u = theirs[i]
        name, version, _ = package(u["pkg_id"])
        side = u.get("platform") or "host"
        what = f"{name} {version} ({u['target'].get('name')}, {','.join(u['target'].get('kind', []))}, {u.get('mode')}, {side})"
        j = mine.get(ident(u, theirs_root))
        if j is None:
            print(f"  {what}: no such unit in our build (spec 0532 S2)")
            return 1
        twin = ours[j]
        if their_modes[i] != our_modes[j] and u.get("features") == twin.get("features") \
                and u.get("profile") == twin.get("profile"):
            print(f"  {what}: LTO mode {their_modes[i]} here, {our_modes[j]} in ours (spec 0534 S2)")
            for c in causes(theirs, i):
                cu = theirs[c]
                n, v, _ = package(cu["pkg_id"])
                print(f"  from {n} {v}, target {cu['target'].get('name')}, crate types "
                      f"{cu['target'].get('crate_types')}: it needs object code without running LTO, "
                      "and gives that to its dependencies")
        else:
            a, b = set(u.get("features", [])), set(twin.get("features", []))
            diffs = []
            if a != b:
                diffs.append("features " + ", ".join([f"+{f}" for f in sorted(a - b)] + [f"-{f}" for f in sorted(b - a)]))
            if u.get("profile") != twin.get("profile"):
                diffs.append("profile")
            if not diffs:
                def by_extern(unit, units):
                    out = {}
                    for d in unit.get("dependencies", []):
                        n, v, _ = package(units[d["index"]]["pkg_id"])
                        out[d.get("extern_crate_name", n)] = (n, v)
                    return out
                here, there = by_extern(u, theirs), by_extern(twin, ours)
                moved = [f"{here[e][0]} {here[e][1]} here, {there[e][1]} in ours"
                         for e in sorted(here) if e in there and here[e] != there[e]]
                diffs.append("dependency " + "; ".join(moved) if moved else "its dependencies or another field")
            print(f"  {what}: {'; '.join(diffs)}, where our build has {sorted(b) or 'no features'}")
            if name in crates and a != b:
                print("  a crate of ours: no stub line fixes this; ours to decide whether our build turns it on (spec 0532 S2)")
        return 1
    return 0


def units_fragment(generated, lock, triple, theirs_path, *baselines):
    names = locked(lock)
    theirs = graph(theirs_path)
    base = []
    for b in baselines:
        base.extend(graph(b))

    def features(units, name, req, side):
        out = {}
        for u in units:
            n, v, _ = package(u["pkg_id"])
            if n == name and admits(req, v) and (u.get("platform") or None) == side:
                out.setdefault(v, []).append(set(u.get("features", [])))
        return out

    tables = {}
    manifest = load(generated)
    for section, table in sections(manifest):
        if section.startswith("target."):
            t = section.split(".", 1)[1].rsplit(".", 1)[0].strip("'")
            if t != triple:
                continue  # another platform's line: dropped (S3)
        side = None if section.endswith("build-dependencies") else triple
        for key, spec in sorted(table.items()):
            name = crate(key, spec)
            if name not in names or name == "workspace-hack":
                continue
            req = spec_of(spec)["version"]
            mine = features(base, name, req, side)
            for version, sets in features(theirs, name, req, side).items():
                # No baseline unit there: the stub's own lines may bring it
                # into our build (a crate one line pulls in, another's
                # features on it), so it counts as none of its features on.
                baseline = mine.get(version, [set()])
                if any(all(not f <= b for b in baseline) for f in sets):
                    tables.setdefault(section, {})[key] = spec_of(spec)
    sys.stdout.write(render(tables) if tables else "")


if __name__ == "__main__":
    command, args = sys.argv[1], sys.argv[2:]
    if command == "merge":
        merge(args)
    elif command == "units-check":
        sys.exit(units_check(args[0], args[1], args[2], args[3], args[4:]))
    elif command == "lto-modes":
        g = whole(args[0])
        for name, target, mode in sorted({(package(u["pkg_id"])[0], u["target"].get("name"), m)
                                          for u, m in zip(g["units"], lto_modes(g))}):
            print(name, target, mode)
    elif command == "mixed-check":
        sys.exit(mixed_check(*args))
    elif command == "units-fragment":
        units_fragment(*args)
    else:
        sys.exit(f"consumer-hakari: unknown command {command}")
