# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

# nix/consumer-lock.py — one resolution for us and our consumers (spec
# 0533), driving cargo on an overlay: our workspace with the consumer's
# crates among its members. Python's standard library only; run with
# `python3 -I`. Cargo reads the registry: outside the sandbox, or offline on
# a fixture registry (CARGO_NET_OFFLINE).
#
#   consumer <our Cargo.lock> <overlay> <out lock>
#       the consumer's lock: ours plus its additions (S1). Exit 2: a
#       dependency of the consumer's needs one of ours to move (reach out to
#       us); exit 3: its own dependencies conflict.
#   joint <our Cargo.lock> <overlay> <our workspace> <out dir>
#         [--start-unpinned NAME,...]
#       the joint determination (S3): <out dir>/Cargo.lock (the consumer's),
#       <out dir>/ours.lock (our part), <out dir>/moved.txt

import os
import re
import shutil
import subprocess
import sys
import tempfile
import tomllib

PINS = "consumer-pins"


# ── Locks as text ───────────────────────────────────────────────────────

def blocks(text):
    """A lock's header, its package entries' text by (name, version,
    source), and its trailing `[[patch.unused]]` tables, kept as they are."""
    cut = text.find("\n[[patch.unused]]")
    body, patch = (text, "") if cut < 0 else (text[:cut], text[cut + 1:])
    parts = body.split("\n[[package]]\n")
    head, entries = parts[0], {}
    for part in parts[1:]:
        block = "[[package]]\n" + part.rstrip("\n") + "\n"
        p = tomllib.loads(block)["package"][0]
        entries[(p["name"], p["version"], p.get("source", ""))] = block
    return head, entries, patch


def packages(text):
    return tomllib.loads(text).get("package", [])


def version_key(version):
    """A version as cargo orders them (semver): numbers as numbers, a
    pre-release before its release; "0.9.6" before "0.10.3"."""
    core, _, pre = version.partition("+")[0].partition("-")
    nums = [int(x) if x.isdigit() else 0 for x in core.split(".")]
    return (nums, pre == "", pre)


def entry_key(key):
    """A package entry's place in a lock: name, then version, then source,
    as cargo writes them."""
    name, version, source = key
    return (name, version_key(version), source)


def write_lock(head, entries, patch):
    out = head.rstrip("\n") + "\n"
    for k in sorted(entries, key=entry_key):
        out += "\n" + entries[k]
    if patch:
        out += "\n" + patch.rstrip("\n") + "\n"
    return out


def resolve_dep(entry, pkgs):
    """A dependency line, `name`, `name version` or `name version (source)`,
    to (name, version, source) in the lock holding `pkgs`."""
    m = re.match(r"^(\S+)(?: (\S+))?(?: \((.+)\))?$", entry)
    if m is None:
        sys.exit(f"consumer-lock: a dependency line cargo wouldn't write: {entry!r}")
    name, version, source = m.group(1), m.group(2), m.group(3)
    cands = [p for p in pkgs if p["name"] == name and (version is None or p["version"] == version)
             and (source is None or p.get("source", "") == source)]
    if len(cands) != 1:
        return (name, version or "?", source or "?")
    return (name, cands[0]["version"], cands[0].get("source", ""))


def written(dep, pkgs):
    """(name, version, source) as a lock holding `pkgs` writes it."""
    name, version, source = dep
    same_name = [p for p in pkgs if p["name"] == name]
    if len(same_name) <= 1:
        return name
    same_version = [p for p in same_name if p["version"] == version]
    if len(same_version) > 1:
        return f"{name} {version} ({source})"
    return f"{name} {version}"


def restore(ours_text, theirs_text, moved=frozenset()):
    """Our packages' entries in the consumer's lock, as ours, their
    dependency lines written in the consumer's lock's form (S1.3); a
    dependency on a package of `moved` (a joint determination's) keeps
    cargo's line. An edge cargo gives one of our packages to a crate it
    has none to in ours (a feature of the consumer's turned on, spec 0546)
    is kept, and reported. Returns the new text, our packages it lacks, and
    the edges kept."""
    ours, theirs = packages(ours_text), packages(theirs_text)
    head, entries, patch = blocks(theirs_text)
    _, our_entries, _ = blocks(ours_text)
    gone, gained = [], []
    for p in ours:
        key = (p["name"], p["version"], p.get("source", ""))
        if key not in entries:
            gone.append(key)
            continue
        current = tomllib.loads(entries[key])["package"][0].get("dependencies", [])
        deps = []
        for d in p.get("dependencies", []):
            dep = resolve_dep(d, ours)
            if dep[0] in moved:
                deps += [c for c in current if resolve_dep(c, theirs)[0] == dep[0] and c not in deps]
            else:
                deps.append(written(dep, theirs))
        ours_named = {resolve_dep(d, ours)[0] for d in p.get("dependencies", [])}
        added = [c for c in current
                 if resolve_dep(c, theirs)[0] not in ours_named and c not in deps]
        if added:
            gained += [f"{p['name']} {p['version']} -> {' '.join(resolve_dep(c, theirs)[:2])}"
                       for c in added]
            # Cargo writes dependency lines sorted: by name, then version.
            deps = sorted(deps + added, key=lambda d: (
                resolve_dep(d, theirs)[0], version_key(resolve_dep(d, theirs)[1])))
        block = our_entries[key]
        if deps:
            lines = "dependencies = [\n" + "".join(f' "{d}",\n' for d in deps) + "]\n"
            if "dependencies = [" in block:
                block = re.sub(r"dependencies = \[\n(?:.*\n)*?\]\n", lambda _: lines, block)
            else:
                # Cargo writes the list last, after the checksum.
                block = block.rstrip("\n") + "\n" + lines
        entries[key] = block
    return write_lock(head, entries, patch), gone, gained


# ── Cargo on the overlay ────────────────────────────────────────────────

def cargo(overlay, *args):
    r = subprocess.run(["cargo", "metadata", "--format-version", "1", *args],
                       cwd=overlay, capture_output=True, text=True)
    return r.returncode == 0, r.stderr


def set_members(overlay, add):
    path = os.path.join(overlay, "Cargo.toml")
    text = open(path).read()
    line = f'    "{PINS}",\n'
    text = text.replace(line, "")
    if add:
        text = text.replace("members = [\n", "members = [\n" + line, 1)
    open(path, "w").write(text)


def pin(overlay, ours_text, unpinned):
    """The pin crate: every registry package of ours at its exact version,
    those named in `unpinned` left out (S1.2)."""
    lines = []
    for i, p in enumerate(packages(ours_text)):
        source = p.get("source", "")
        if not source:
            continue  # our workspace members
        if not source.startswith("registry+"):
            sys.exit(f"consumer-lock: {p['name']} {p['version']} of ours comes from {source}: "
                     f"only registry packages can be pinned (spec 0533 S1)")
        if p["name"] in unpinned:
            continue
        lines.append(f'pin{i} = {{ package = "{p["name"]}", version = "={p["version"]}", '
                     f'default-features = false }}')
    d = os.path.join(overlay, PINS)
    os.makedirs(os.path.join(d, "src"), exist_ok=True)
    open(os.path.join(d, "src", "lib.rs"), "w").write("")
    open(os.path.join(d, "Cargo.toml"), "w").write(
        f'[package]\nname = "{PINS}"\nversion = "0.0.0"\nedition = "2021"\npublish = false\n\n'
        "[dependencies]\n" + "\n".join(lines) + "\n")
    set_members(overlay, True)


def unpin(overlay):
    set_members(overlay, False)
    shutil.rmtree(os.path.join(overlay, PINS), ignore_errors=True)


def resolve(overlay, ours_text, pinned=True, unpinned=()):
    """Cargo's resolution from our lock, pinned or not; (ok, error, lock)."""
    open(os.path.join(overlay, "Cargo.lock"), "w").write(ours_text)
    if pinned:
        pin(overlay, ours_text, set(unpinned))
    ok, err = cargo(overlay)
    lock = open(os.path.join(overlay, "Cargo.lock")).read() if ok else ""
    if pinned:
        unpin(overlay)
        if ok:
            ok, err = cargo(overlay)  # settle the lock without the pin crate
            lock = open(os.path.join(overlay, "Cargo.lock")).read() if ok else ""
    return ok, err, lock


def translate(err):
    """Cargo's message, the pin crate named as what it stands for."""
    return re.sub(rf"`{PINS}[^`]*`", "our lock (its pinned versions)", err)


def named_pin(err, names):
    """The first package of ours cargo's message names in backticks; None
    when it names none (the message is not an interface: S3.1)."""
    for token in re.findall(r"`([A-Za-z0-9_-]+)(?:[ `=])", err):
        if token in names:
            return token
    return None


def finish(overlay, ours_text, lock, moved=frozenset()):
    """Our entries restored in the lock's form, then cargo's --locked check."""
    text, gone, gained = restore(ours_text, lock, moved)
    open(os.path.join(overlay, "Cargo.lock"), "w").write(text)
    ok, err = cargo(overlay, "--locked")
    return ok, err, text, gone, gained


# ── The two commands ────────────────────────────────────────────────────

def consumer(ours_path, overlay, out):
    ours_text = open(ours_path).read()
    ours_names = {p["name"] for p in packages(ours_text)}
    ok, err, free = resolve(overlay, ours_text, pinned=False)
    if not ok:
        print("consumer-lock: the consumer's own dependencies conflict, even with ours free to "
              "move: not a matter for oss-prototools (spec 0533 S1.1). Cargo says:\n" + err,
              file=sys.stderr)
        return 3
    ok, err, lock = resolve(overlay, ours_text, pinned=True)
    if not ok:
        print("consumer-lock: a dependency of yours needs one of our versions to move. Reach out "
              "to oss-prototools for a joint determination (jointLock, spec 0533 S3). Cargo "
              "says:\n" + translate(err), file=sys.stderr)
        return 2
    ok, err, text, gone, gained = finish(overlay, ours_text, lock)
    if gone or not ok:
        print(f"consumer-lock: our entries can't be kept: {gone} {err}", file=sys.stderr)
        return 1
    # Spec 0546: features of the consumer's on crates we lock.
    for g in gained:
        print(f"consumer-lock: your features give our {g}: a feature our build lacks")
    if gained:
        print("consumer-lock: kept in your lock. Build your consumer's passthru.stubFragment "
              "and send it to oss-prototools (spec 0530 S2); once merged, our lock has these "
              "edges, and your next consumer-lock finds them ours")
    # S1.4: the consumer's additions held back by the pins.
    ours_keys = {(p["name"], p["version"]) for p in packages(ours_text)}
    free_versions = {}
    for p in packages(free):
        free_versions.setdefault(p["name"], set()).add(p["version"])
    for p in packages(text):
        if (p["name"], p["version"]) in ours_keys or p["name"] in ours_names or "source" not in p:
            continue
        newer = sorted(free_versions.get(p["name"], set()) - {p["version"]})
        if newer:
            print(f"consumer-lock: held back: {p['name']} {p['version']} "
                  f"({', '.join(newer)} without our pins): accept, or ask oss-prototools for a "
                  f"joint determination (spec 0533 S1.4)")
    open(out, "w").write(text)
    print(f"consumer-lock: wrote {out}: ours, verbatim, plus your additions")
    return 0


def joint(ours_path, overlay, workspace, outdir, start_unpinned=()):
    ours_text = open(ours_path).read()
    names = {p["name"] for p in packages(ours_text) if p.get("source")}
    unpinned = list(start_unpinned)
    # S3.1: unpin what cargo names, one at a time.
    while True:
        ok, err, lock = resolve(overlay, ours_text, pinned=True, unpinned=unpinned)
        if ok:
            break
        name = named_pin(err, names - set(unpinned))
        if name is None:
            print("joint-lock: cargo's message names no package of ours left to unpin; stopping "
                  "(spec 0533 S3.1). Cargo says:\n" + err, file=sys.stderr)
            return 1
        print(f"joint-lock: unpinning {name}")
        unpinned.append(name)
    # S3.2: the pin-back pass.
    for name in list(unpinned):
        trial = [n for n in unpinned if n != name]
        ok, _, trial_lock = resolve(overlay, ours_text, pinned=True, unpinned=trial)
        if ok:
            print(f"joint-lock: {name} pinned back")
            unpinned, lock = trial, trial_lock
    ok, _, lock = resolve(overlay, ours_text, pinned=True, unpinned=unpinned)
    # Unmoved entries of ours restored; the moved ones are cargo's.
    moved_names = frozenset(unpinned)
    ok, err, text, gone, _ = finish(overlay, ours_text, lock, moved_names)
    gone = [g for g in gone if g[0] not in moved_names]
    if gone or not ok:
        print(f"joint-lock: the joint lock can't keep our unmoved entries: {gone} {err}",
              file=sys.stderr)
        return 1
    os.makedirs(outdir, exist_ok=True)
    open(os.path.join(outdir, "Cargo.lock"), "w").write(text)
    # S3.3: our part, the joint lock pruned to our workspace by cargo.
    with tempfile.TemporaryDirectory() as tmp:
        ws = os.path.join(tmp, "ws")
        shutil.copytree(workspace, ws, symlinks=True)
        open(os.path.join(ws, "Cargo.lock"), "w").write(text)
        ok, err = cargo(ws)
        if not ok:
            print("joint-lock: our workspace refuses the joint lock: " + err, file=sys.stderr)
            return 1
        part = open(os.path.join(ws, "Cargo.lock")).read()
    # 0526 G2: no crate of the consumer's (a path package outside our
    # workspace) in our part.
    ours_paths = {p["name"] for p in packages(ours_text) if "source" not in p}
    leaked = [p["name"] for p in packages(part) if "source" not in p and p["name"] not in ours_paths]
    if leaked:
        print(f"joint-lock: our part names the consumer's crates {leaked} (0526 G2)", file=sys.stderr)
        return 1
    open(os.path.join(outdir, "ours.lock"), "w").write(part)
    before = {}
    for p in packages(ours_text):
        before.setdefault(p["name"], set()).add(p["version"])
    after = {}
    for p in packages(part):
        after.setdefault(p["name"], set()).add(p["version"])
    moved = [f"{n} {', '.join(sorted(before[n]))} -> {', '.join(sorted(after.get(n, set())))}"
             for n in sorted(before) if before[n] != after.get(n, set())]
    open(os.path.join(outdir, "moved.txt"), "w").write("".join(m + "\n" for m in moved))
    for m in moved:
        print(f"joint-lock: moved: {m}")
    return 0


if __name__ == "__main__":
    command, args = sys.argv[1], sys.argv[2:]
    if command == "consumer":
        sys.exit(consumer(*args))
    elif command == "joint":
        start = ()
        if "--start-unpinned" in args:
            i = args.index("--start-unpinned")
            start = tuple(args[i + 1].split(","))
            args = args[:i] + args[i + 2:]
        sys.exit(joint(*args, start_unpinned=start))
    else:
        sys.exit(f"consumer-lock: unknown command {command}")
