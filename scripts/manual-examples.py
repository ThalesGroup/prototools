#!/usr/bin/env python3

# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT
"""Run the manual's examples and compare their output (spec 0556 S9, S10).

Every ```console and ```mcp block of the Markdown files under the manual
runs, file by file, each file in a fresh copy of the fixtures, built by
their own `build` script. The tools are those on PATH.

A console block holds commands (`$ ` lines; a trailing `\\` continues one)
and, after each, its expected standard output. `console stderr` appends
standard error; `console exit=N` expects every command of the block to
exit N (0 otherwise).

An mcp block starts the server with its first line (`$ prototools-mcp
...`), then holds calls, `> TOOL {JSON arguments}`, each followed by its
expected result as indented JSON, or `error: MESSAGE` for a failed call.

Before comparing, both sides are normalized (D4): the fixture directory
reads `.`, a duration reads `DURATION`, and a `...` line of the expected
output matches any run of lines.

The smoke test: every command and subcommand the inventories list, and
every server tool, must be run by an example, or named in the fixtures'
`not-run.tsv` with its reason.

Usage: manual-examples.py MANUAL_DIR [--update] [FILE...]
  --update   rewrite each failing block's expected output with what ran
             (a block with `...` is reported instead).
"""

import json
import os
import re
import shlex
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

BLOCK = re.compile(r"^```(console|mcp)([^\n]*)\n(.*?)^```\s*$", re.S | re.M)
DURATION = re.compile(r"\b\d+(?:\.\d+)?\s?(?:ns|µs|us|ms|s|min)\b")


def normalize(text, root):
    for r in {str(root), os.path.realpath(root)}:
        text = text.replace(r + "/", "./").replace(r, ".")
    return DURATION.sub("DURATION", text)


def matches(expected, actual):
    """Line by line; `...` matches any run of lines, none included."""
    exp, act = expected.splitlines(), actual.splitlines()

    def at(i, j):
        if i == len(exp):
            return j == len(act)
        if exp[i] == "...":
            return any(at(i + 1, k) for k in range(j, len(act) + 1))
        return j < len(act) and exp[i] == act[j] and at(i + 1, j + 1)

    return at(0, 0)


def environment(root):
    env = {
        "PATH": os.environ["PATH"],
        "HOME": str(root),
        "LC_ALL": "C.UTF-8",
        "TZ": "UTC",
        "GIT_CONFIG_NOSYSTEM": "1",
        "GIT_COMMITTER_NAME": "Manual",
        "GIT_COMMITTER_EMAIL": "manual@example.com",
        "GIT_AUTHOR_NAME": "Manual",
        "GIT_AUTHOR_EMAIL": "manual@example.com",
    }
    return env


def console_commands(body):
    """[(line number in the block, command, expected output)]."""
    out, cmd, start, expected = [], None, 0, []
    lines = body.split("\n")
    i = 0
    while i < len(lines):
        line = lines[i]
        if line.startswith("$ "):
            if cmd is not None:
                out.append((start, cmd, "\n".join(expected).rstrip("\n")))
            start, cmd, expected = i, line[2:], []
            while cmd.endswith("\\") and i + 1 < len(lines):
                i += 1
                cmd = cmd[:-1] + "\n" + lines[i]
        elif cmd is not None:
            expected.append(line)
        i += 1
    if cmd is not None:
        out.append((start, cmd, "\n".join(expected).rstrip("\n")))
    return out


def run_console(info, body, root):
    """[(offset, command, expected, actual)]."""
    exit_code = 0
    m = re.search(r"exit=(\d+)", info)
    if m:
        exit_code = int(m.group(1))
    results = []
    for offset, cmd, expected in console_commands(body):
        p = subprocess.run(["bash", "-c", cmd], cwd=root, env=environment(root),
                           capture_output=True, text=True)
        actual = p.stdout
        if "stderr" in info:
            actual += p.stderr
        actual = normalize(actual.rstrip("\n"), root)
        if p.returncode != exit_code:
            actual += f"\n[exit {p.returncode}, expected {exit_code}]\n{p.stderr}"
            # Never a block's expected output: --update reports it.
            expected += "\n[exit status]"
        results.append((offset, cmd, expected, actual))
    return results


class Server:
    def __init__(self, argv, root):
        self.err = tempfile.TemporaryFile(mode="w+")
        self.p = subprocess.Popen(argv, cwd=root, env=environment(root), text=True,
                                  stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                  stderr=self.err)
        if self.p.stdin is None or self.p.stdout is None:
            raise RuntimeError("the server's pipes were not opened")
        self.stdin, self.stdout = self.p.stdin, self.p.stdout
        self.id = 0
        self.request("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                    "clientInfo": {"name": "manual", "version": "0"}})
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})

    def send(self, m):
        self.stdin.write(json.dumps(m) + "\n")
        self.stdin.flush()

    def request(self, method, params):
        self.id += 1
        self.send({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params})
        while True:
            line = self.stdout.readline()
            if not line:
                self.err.seek(0)
                raise RuntimeError("the server closed its output:\n" + self.err.read())
            r = json.loads(line)
            if r.get("id") == self.id:
                return r

    def call(self, tool, arguments):
        r = self.request("tools/call", {"name": tool, "arguments": arguments})
        if "error" in r:
            return "error: " + r["error"].get("message", "")
        res = r["result"]
        text = res["content"][0]["text"]
        if res.get("isError"):
            return "error: " + text
        return json.dumps(json.loads(text), indent=2, ensure_ascii=False)

    def close(self):
        self.p.kill()
        self.p.wait()
        self.err.close()


def run_mcp(body, root):
    lines = body.rstrip("\n").split("\n")
    if not lines or not lines[0].startswith("$ "):
        return [(0, "", "", "an mcp block starts with `$ prototools-mcp ...`")]
    results = []
    try:
        server = Server(shlex.split(lines[0][2:]), root)
    except RuntimeError as e:
        return [(0, lines[0], "", str(e))]
    try:
        i = 1
        while i < len(lines):
            line = lines[i]
            if not line.startswith("> "):
                i += 1
                continue
            start = i
            tool, _, args = line[2:].partition(" ")
            i += 1
            expected = []
            while i < len(lines) and not lines[i].startswith("> "):
                expected.append(lines[i])
                i += 1
            actual = normalize(server.call(tool, json.loads(args or "{}")), root)
            results.append((start, line, "\n".join(expected).rstrip("\n"), actual))
    finally:
        server.close()
    return results


def commands_run(text):
    """Each command line's words, every pipeline part apart."""
    for _, body in [(b.group(1), b.group(3)) for b in BLOCK.finditer(text)]:
        for line in body.split("\n"):
            if line.startswith("$ "):
                for part in re.split(r"\|\||&&|[|;]", line[2:]):
                    try:
                        yield shlex.split(part)
                    except ValueError:
                        pass


def tools_called(text):
    for b in BLOCK.finditer(text):
        if b.group(1) == "mcp":
            for line in b.group(3).split("\n"):
                if line.startswith("> "):
                    yield line[2:].split(" ", 1)[0]


def inventory_commands(manual):
    """The visible commands the parsers list, as word lists."""
    found = []
    for f in sorted((manual / "inventory").glob("*.md")):
        if f.name == "prototools-mcp-tools.md":
            continue
        sections = re.split(r"^## ", f.read_text(), flags=re.M)[1:]
        for s in sections:
            title = s.split("\n", 1)[0].strip("`").strip()
            if "\nHidden.\n" in s:
                continue
            found.append(title.split())
    return found


def server_tools(manual):
    text = (manual / "inventory" / "prototools-mcp-tools.md").read_text()
    return re.findall(r"^## `([a-z_]+)`", text, re.M)


def without_git_options(argv):
    """`git -C DIR seriate-fdp ...` as `git seriate-fdp ...`: git's own
    options, before the command, skipped."""
    if not argv or argv[0] != "git":
        return argv
    out, i = ["git"], 1
    while i < len(argv) and argv[i].startswith("-"):
        i += 2 if argv[i] in ("-C", "-c") else 1
    return out + argv[i:]


def covered(command, runs):
    """Whether a run starts with the command's tool and holds its
    subcommand words, in order, options between."""
    tool = 2 if command[0] == "git" else 1
    for argv in runs:
        argv = without_git_options(argv)
        if argv[:tool] != command[:tool]:
            continue
        words = iter(argv[tool:])
        if all(w in words for w in command[tool:]):
            return True
    return False


def main():
    args = [a for a in sys.argv[1:] if a != "--update"]
    update = "--update" in sys.argv[1:]
    manual = Path(args[0]).resolve()
    fixtures = manual / "fixtures"
    files = [Path(a).resolve() for a in args[1:]] or sorted(
        p for p in manual.rglob("*.md")
        if not {"inventory", "reference", "fixtures"} & set(p.relative_to(manual).parts))
    failures = 0
    runs, called = [], set()
    for f in files:
        text = f.read_text()
        blocks = list(BLOCK.finditer(text))
        runs.extend(commands_run(text))
        called.update(tools_called(text))
        if not blocks:
            continue
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp) / "work"
            shutil.copytree(fixtures, root)
            # By bash, not its first line: the Nix sandbox has no /usr/bin/env.
            subprocess.run(["bash", str(root / "build")], cwd=root, check=True,
                           env=environment(root))
            new_text, last = [], 0
            for b in blocks:
                kind, info, body = b.group(1), b.group(2), b.group(3)
                results = (run_mcp(body, root) if kind == "mcp"
                           else run_console(info, body, root))
                block_line = text.count("\n", 0, b.start()) + 2
                body_lines = body.split("\n")
                for offset, cmd, expected, actual in results:
                    if matches(normalize(expected, root), actual):
                        continue
                    rewritable = ("..." not in expected.split("\n")
                                  and not expected.endswith("[exit status]"))
                    if update and rewritable:
                        continue
                    failures += 1
                    print(f"{f.relative_to(manual)}:{block_line + offset}: {cmd.splitlines()[0]}")
                    print("--- expected\n" + expected + "\n--- got\n" + actual + "\n")
                if update:
                    body_lines = rewrite(kind, body, results)
                    new_text.append(text[last:b.start(3)])
                    new_text.append("\n".join(body_lines))
                    last = b.end(3)
            if update:
                new_text.append(text[last:])
                f.write_text("".join(new_text))
    if not sys.argv[2:] or all(a == "--update" for a in sys.argv[2:]):
        failures += smoke(manual, runs, called)
    print(f"manual-examples: {failures} failure(s)")
    return 1 if failures else 0


def rewrite(kind, body, results):
    """The block's lines, each command's or call's expected output replaced
    with what ran, unless it holds `...`."""
    lines = body.rstrip("\n").split("\n")
    marker = "> " if kind == "mcp" else "$ "
    out, i = [], 0
    by_start = {start: actual for start, _, _, actual in results}
    keep = {start for start, _, expected, _ in results
            if "..." in expected.split("\n") or expected.endswith("[exit status]")}
    while i < len(lines):
        line = lines[i]
        out.append(line)
        if line.startswith(marker) and i in by_start:
            j = i
            while kind == "console" and lines[j].endswith("\\") and j + 1 < len(lines):
                j += 1
                out.append(lines[j])
            k = j + 1
            while k < len(lines) and not lines[k].startswith(marker):
                k += 1
            if i in keep:
                out.extend(lines[j + 1:k])
                i = k
                continue
            elif by_start[i]:
                out.extend(by_start[i].split("\n"))
            i = k
            continue
        i += 1
    return out + [""]


def smoke(manual, runs, called):
    exceptions = {}
    listed = manual / "fixtures" / "not-run.tsv"
    if listed.exists():
        for line in listed.read_text().splitlines():
            if line and not line.startswith("#"):
                what, _, why = line.partition("\t")
                exceptions[what] = why
    failures = 0
    for command in inventory_commands(manual):
        name = " ".join(command)
        wildcard = any(e.endswith(" *") and (name.startswith(e[:-1]) or name == e[:-2])
                       for e in exceptions)
        if covered(command, runs) or name in exceptions or wildcard:
            continue
        print(f"smoke: no example runs `{name}`, and not-run.tsv doesn't name it")
        failures += 1
    for tool in server_tools(manual):
        if tool in called or f"server {tool}" in exceptions:
            continue
        print(f"smoke: no example calls the server's `{tool}`, and not-run.tsv doesn't name it")
        failures += 1
    return failures


if __name__ == "__main__":
    sys.exit(main())
