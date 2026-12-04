# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

# nix/consumer-hakari.py — hakari's output over a consumer's overlay, read
# against what our build resolves (spec 0530). Python's standard library
# only; run with `python3 -I`.
#
#   check <generated workspace-hack> <our metadata.json> <our Cargo.lock>
#       every generated line on a crate of our lock turns on only features
#       our build resolves (S4); prints the others, exits 1 if any
#   fragment <generated workspace-hack> <baseline metadata.json> <our Cargo.lock>
#       the generated lines on crates of our lock that turn on a feature the
#       baseline never resolves, as TOML (S2)
#   features <overlay metadata.json> <our metadata.json> <our crate>…
#       our crates' features in the overlay are among those of our build
#       (S4); prints the others, exits 1 if any
#   merge <fragment>…
#       the stub's dependency tables (S3): per crate and section, the union
#       of features; default-features off only if off in every fragment
#
# A line's features: its `features`, and `default` unless it says
# `default-features = false`. A line matches the resolved versions of its
# crate that its version requirement admits ("1" admits 1.x.y, "0.3"
# admits 0.3.z).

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


def wanted(spec):
    spec = spec_of(spec)
    return set(spec.get("features", [])) | ({"default"} if spec.get("default-features", True) else set())


def admits(req, version):
    req_parts, parts = req.split("."), version.split(".")
    return parts[:len(req_parts)] == req_parts


def locked(lock_path):
    return {p["name"] for p in load(lock_path)["package"]}


def resolved(metadata_path):
    """crate -> {version: features}, from cargo metadata's resolve."""
    meta = json.load(open(metadata_path))
    packages = {p["id"]: (p["name"], p["version"]) for p in meta["packages"]}
    out = {}
    for node in meta["resolve"]["nodes"]:
        name, version = packages[node["id"]]
        out.setdefault(name, {})[version] = set(node.get("features", []))
    return out


def beyond(generated, metadata, lock):
    """(section, key, spec, missing features) for each generated line on a
    crate of our lock turning on a feature the metadata never resolves."""
    names, have = locked(lock), resolved(metadata)
    out = []
    for section, table in sections(load(generated)):
        for key, spec in sorted(table.items()):
            name = crate(key, spec)
            if name not in names or name == "workspace-hack":
                continue
            want = wanted(spec)
            versions = [f for v, f in have.get(name, {}).items() if admits(spec_of(spec)["version"], v)]
            if not any(want <= f for f in versions):
                missing = min((want - f for f in versions), key=len, default=want)
                out.append((section, key, spec, sorted(missing)))
    return out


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


def check(generated, metadata, lock):
    problems = beyond(generated, metadata, lock)
    for section, key, spec, missing in problems:
        print(f"  [{section}] {key} = {inline(spec)}: turns on {', '.join(missing)}, which our build never does")
    return 1 if problems else 0


def fragment(generated, baseline, lock):
    tables = {}
    for section, key, spec, _ in beyond(generated, baseline, lock):
        tables.setdefault(section, {})[key] = spec_of(spec)
    sys.stdout.write(render(tables) if tables else "")


def features(overlay, ours, crates):
    here, alone = resolved(overlay), resolved(ours)
    problems = []
    for name in crates:
        for version, feats in here.get(name, {}).items():
            extra = feats - alone.get(name, {}).get(version, set())
            if extra:
                problems.append(f"  {name} {version}: {', '.join(sorted(extra))} turned on here, never in our build")
    for p in problems:
        print(p)
    return 1 if problems else 0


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


if __name__ == "__main__":
    command, args = sys.argv[1], sys.argv[2:]
    if command == "check":
        sys.exit(check(*args))
    elif command == "fragment":
        fragment(*args)
    elif command == "features":
        sys.exit(features(args[0], args[1], args[2:]))
    elif command == "merge":
        merge(args)
    else:
        sys.exit(f"consumer-hakari: unknown command {command}")
