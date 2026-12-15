#!/usr/bin/env python3

# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

"""Check the manual's links between its pages (spec 0561).

Every relative link of every Markdown file under MANUAL_DIR, outside
code, must name a file that exists; a link with `#ANCHOR` into a Markdown
file must name one of its headings, as GitHub makes anchors: lowercase,
punctuation and code marks dropped, spaces as hyphens, a repeated heading
suffixed `-1`, `-2`. Links with a scheme (`https:`, `mailto:`) are not
followed.

A page installed alone (STANDALONE, spec 0558) must hold no relative
link: nothing beside it would resolve one.

Usage: manual-links.py MANUAL_DIR
Exit 0 when every link resolves, 1 otherwise (each broken one printed).
"""

import re
import sys
from pathlib import Path

FENCE = re.compile(r"^```.*?^```[^\n]*$", re.S | re.M)
CODE = re.compile(r"`[^`\n]*`")
USAGE = "usage: manual-links.py MANUAL_DIR"
STANDALONE = {"installing-the-server.md"}
HEADING = re.compile(r"^#{1,6} +(.*?) *#*$", re.M)
LINK = re.compile(r"\]\(([^)\s]+)(?: \"[^\"]*\")?\)")
SCHEME = re.compile(r"^[a-zA-Z][a-zA-Z0-9+.-]*:")


def prose(text):
    """The text outside fenced blocks."""
    return FENCE.sub("", text)


def slug(heading):
    s = re.sub(r"[`*_]", "", heading.strip().lower())
    s = re.sub(r"[^\w\- ]", "", s)
    return s.replace(" ", "-")


def anchors(text):
    seen = {}
    out = set()
    for h in HEADING.findall(prose(text)):
        s = slug(h)
        n = seen.get(s, 0)
        out.add(s if n == 0 else f"{s}-{n}")
        seen[s] = n + 1
    return out


def main():
    if len(sys.argv) != 2:
        print(USAGE, file=sys.stderr)
        return 2
    root = Path(sys.argv[1])
    pages = sorted(root.rglob("*.md"))
    known = {p.resolve(): anchors(p.read_text()) for p in pages}
    links = broken = 0
    for page in pages:
        text = CODE.sub("", prose(page.read_text()))
        for target in LINK.findall(text):
            if SCHEME.match(target):
                continue
            links += 1
            if page.name in STANDALONE and page.parent == root:
                print(
                    f"{page}: {target}: a page installed alone links nowhere",
                    file=sys.stderr,
                )
                broken += 1
                continue
            path, _, frag = target.partition("#")
            dest = (page.parent / path).resolve() if path else page.resolve()
            if not dest.exists():
                print(f"{page}: {target}: no such file", file=sys.stderr)
                broken += 1
            elif frag and dest.suffix == ".md" and frag not in known.get(dest, set()):
                print(f"{page}: {target}: no such heading", file=sys.stderr)
                broken += 1
    print(f"manual-links: {links} link(s), {broken} broken")
    return 1 if broken else 0


if __name__ == "__main__":
    sys.exit(main())
