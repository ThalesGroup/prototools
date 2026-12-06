# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

"""The lock only grows (spec 0545): compare a Cargo.lock with the one
before it.

Every package the base lock holds from a registry or a git source must be
in the new lock at the same version and source, and keep each of its
dependency edges. A package may gain edges (a feature another crate turned
on) and the lock may gain packages; nothing else moves. Workspace members
(no source) are exempt: their dependencies are ours to change.

Usage: lock-guard.py BASE NEW [--allow-moves]

Exit 0 when nothing moved, or when --allow-moves is given (the moves are
listed either way); 1 when something moved; 2 on a bad argument.
"""

import sys
import tomllib

USAGE = "usage: lock-guard.py BASE NEW [--allow-moves]"


def load(path):
    with open(path, "rb") as f:
        return tomllib.load(f)


def index(lock):
    """(name, version) -> package, for the packages with a source."""
    return {
        (p["name"], p["version"]): p
        for p in lock.get("package", [])
        if "source" in p
    }


def resolve(names, dep):
    """A dependency entry as (name, version): "foo 1.2.3" names its
    version; a bare "foo" is the lock's only foo."""
    parts = dep.split(" ")
    if len(parts) > 1:
        return (parts[0], parts[1])
    versions = names.get(parts[0], [])
    return (parts[0], versions[0] if len(versions) == 1 else "?")


def versions_by_name(lock):
    out = {}
    for p in lock.get("package", []):
        out.setdefault(p["name"], []).append(p["version"])
    return out


def moves(base, new):
    """What moved from `base` to `new`, one line each, and the edges
    gained, one line each."""
    old_pkgs, new_pkgs = index(base), index(new)
    old_names, new_names = versions_by_name(base), versions_by_name(new)
    moved, gained = [], []
    for key, old in sorted(old_pkgs.items()):
        name, version = key
        cur = new_pkgs.get(key)
        if cur is None:
            now = sorted(v for v in new_names.get(name, []) if v != version)
            moved.append(
                f"{name} {version}: gone from the lock"
                + (f" (now {', '.join(now)})" if now else "")
            )
            continue
        if cur.get("source") != old.get("source"):
            moved.append(f"{name} {version}: source {old.get('source')} -> {cur.get('source')}")
        if cur.get("checksum") != old.get("checksum"):
            moved.append(f"{name} {version}: checksum changed")
        old_deps = {resolve(old_names, d) for d in old.get("dependencies", [])}
        new_deps = {resolve(new_names, d) for d in cur.get("dependencies", [])}
        for dep_name, dep_version in sorted(old_deps - new_deps):
            now = sorted(v for (n, v) in new_deps if n == dep_name)
            moved.append(
                f"{name} {version} -> {dep_name}: {dep_version} in the base lock, "
                + (", ".join(now) if now else "none") + " now"
            )
        for dep_name, dep_version in sorted(new_deps - old_deps):
            if not any(n == dep_name for (n, _) in old_deps):
                gained.append(f"{name} {version} -> {dep_name} {dep_version}")
    return moved, gained


def main(argv):
    args = [a for a in argv if a != "--allow-moves"]
    allow = len(args) != len(argv)
    if len(args) != 2:
        print(USAGE, file=sys.stderr)
        return 2
    base, new = load(args[0]), load(args[1])
    moved, gained = moves(base, new)
    added = sorted(set(index(new)) - set(index(base)))
    for line in gained:
        print(f"lock-guard: gained an edge (a feature turned on): {line}")
    if added:
        print(f"lock-guard: {len(added)} package(s) added")
    if not moved:
        print("lock-guard: nothing locked moved")
        return 0
    for line in moved:
        print(f"lock-guard: moved: {line}", file=sys.stderr)
    if allow:
        print(
            f"lock-guard: {len(moved)} move(s) allowed (--allow-moves): "
            "name them in the commit and the CHANGELOG",
            file=sys.stderr,
        )
        return 0
    print(
        f"lock-guard: {len(moved)} locked package(s) moved. Pin them back "
        "(cargo update -p NAME@NEW --precise OLD); if that is impossible, "
        "the move is a bump to decide (spec 0533), allowed with "
        "scripts/check --allow-lock-moves",
        file=sys.stderr,
    )
    return 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
