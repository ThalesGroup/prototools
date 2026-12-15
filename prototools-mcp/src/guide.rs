// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The agents' guide, served (spec 0562): the manual's pages an agent acts
//! on, embedded at the server's revision, listed by section, read whole or
//! a section at a time, and continued with a cursor past the result limit.
//!
//! The pages under `guide/` are the manual's, made by [`tests::render`]
//! (S2): a test fails when they differ, and `PROTOTOOLS_INVENTORY_UPDATE=1`
//! rewrites them.

use serde_json::{json, Value};

use crate::args::Guide;
use crate::engine::{call_key, read_cursor, write_cursor};

/// The pages served (S1): their names, and their text.
pub(crate) const PAGES: [(&str, &str); 4] = [
    ("agents", include_str!("../guide/agents.md")),
    ("recipes", include_str!("../guide/recipes.md")),
    ("concepts", include_str!("../guide/concepts.md")),
    ("glossary", include_str!("../guide/glossary.md")),
];

/// A link to a page served, as the pages write it (S2): `guide:PAGE`, or
/// `guide:PAGE#SECTION`.
pub(crate) const SCHEME: &str = "guide:";

/// One heading of a page and the text it heads, its subsections included.
#[derive(Debug)]
pub(crate) struct Section {
    pub title: String,
    pub anchor: String,
    pub level: usize,
    /// Byte offsets of the heading line and of the section's end.
    pub start: usize,
    pub end: usize,
}

/// A heading's anchor as GitHub makes it, and as the manual's links and
/// `scripts/manual-links.py` write it: lowercase, code and emphasis marks
/// and punctuation dropped, spaces as hyphens.
pub(crate) fn slug(heading: &str) -> String {
    heading
        .trim()
        .to_lowercase()
        .chars()
        .filter(|c| !matches!(c, '`' | '*' | '_'))
        .filter(|c| c.is_alphanumeric() || matches!(c, '-' | ' '))
        .map(|c| if c == ' ' { '-' } else { c })
        .collect()
}

/// The page's headings outside code blocks, each with its extent; a
/// repeated anchor suffixed `-1`, `-2`, as GitHub does.
pub(crate) fn sections(text: &str) -> Vec<Section> {
    let mut found: Vec<(String, usize, usize)> = Vec::new();
    let mut fenced = false;
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        if line.starts_with("```") {
            fenced = !fenced;
        } else if !fenced {
            let hashes = line.bytes().take_while(|&b| b == b'#').count();
            if (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
                let title = line[hashes..].trim().trim_end_matches('#').trim();
                found.push((title.to_string(), hashes, at));
            }
        }
        at += line.len();
    }
    let mut seen = std::collections::HashMap::<String, usize>::new();
    let mut out = Vec::new();
    for (i, (title, level, start)) in found.iter().enumerate() {
        let end = found[i + 1..]
            .iter()
            .find(|(_, l, _)| l <= level)
            .map_or(text.len(), |&(_, _, s)| s);
        let base = slug(title);
        let n = seen.entry(base.clone()).or_insert(0);
        let anchor = if *n == 0 { base } else { format!("{base}-{n}") };
        *n += 1;
        out.push(Section {
            title: title.clone(),
            anchor,
            level: *level,
            start: *start,
            end,
        });
    }
    out
}

fn page(name: &str) -> Result<&'static str, String> {
    PAGES
        .iter()
        .find(|(n, _)| *n == name)
        .map(|&(_, text)| text)
        .ok_or_else(|| {
            let names: Vec<&str> = PAGES.iter().map(|(n, _)| *n).collect();
            format!("no page {name:?}: the pages are {}", names.join(", "))
        })
}

/// The call's answer (S3): the list of pages, or a page or a section's
/// text, cut at a section boundary to stay under `max_result` bytes.
pub(crate) fn answer(a: &Guide, max_result: usize) -> Result<Value, String> {
    // A link as the pages write it may be passed as `page`.
    let (name, section) = match &a.page {
        None if a.section.is_some() => return Err("`section` needs a `page`".into()),
        None => return Ok(list()),
        Some(p) => {
            let p = p.strip_prefix(SCHEME).unwrap_or(p);
            match p.split_once('#') {
                Some((n, s)) if a.section.is_none() => (n.to_string(), Some(s.to_string())),
                Some(_) => return Err("a section both in `page` and in `section`".into()),
                None => (p.to_string(), a.section.clone()),
            }
        }
    };
    let text = page(&name)?;
    let all = sections(text);
    let (from, to) = match &section {
        None => (0, text.len()),
        Some(s) => {
            let found = all.iter().find(|x| &x.anchor == s).ok_or_else(|| {
                let anchors: Vec<&str> = all.iter().map(|x| x.anchor.as_str()).collect();
                format!(
                    "no section {s:?} in {name}: its sections are {}",
                    anchors.join(", ")
                )
            })?;
            (found.start, found.end)
        }
    };
    // The pieces a result may end after: each heading within the range,
    // and a piece still over the budget split at its lines.
    let budget = max_result.saturating_sub(1024).max(256);
    let mut cuts: Vec<usize> = all
        .iter()
        .map(|x| x.start)
        .filter(|&s| s > from && s < to)
        .collect();
    cuts.push(to);
    let mut pieces = Vec::new();
    let mut start = from;
    for cut in cuts {
        let mut piece_start = start;
        while cut - piece_start > budget {
            let window = &text[piece_start..piece_start + budget];
            let end = window.rfind('\n').map_or(budget, |i| i + 1);
            pieces.push(piece_start..piece_start + end);
            piece_start += end;
        }
        if cut > piece_start {
            pieces.push(piece_start..cut);
        }
        start = cut;
    }
    let key = call_key(&(name.as_str(), section.as_deref()));
    let first = match &a.cursor {
        Some(c) => read_cursor(c, key)?,
        None => 0,
    };
    if first >= pieces.len() {
        return Err("the cursor is past the end of the page".into());
    }
    let mut last = first + 1;
    let mut size = pieces[first].len();
    while last < pieces.len() && size + pieces[last].len() <= budget {
        size += pieces[last].len();
        last += 1;
    }
    let mut out = json!({
        "page": name,
        "text": &text[pieces[first].start..pieces[last - 1].end],
        "truncated": last < pieces.len(),
    });
    if let Some(s) = section {
        out["section"] = Value::String(s);
    }
    if last < pieces.len() {
        out["cursor"] = Value::String(write_cursor(last, key));
    }
    Ok(out)
}

/// The pages and their sections (S3), with how to read them.
fn list() -> Value {
    let pages: Vec<Value> = PAGES
        .iter()
        .map(|&(name, text)| {
            let all = sections(text);
            json!({
                "page": name,
                "title": all.first().map_or("", |s| s.title.as_str()),
                "sections": all
                    .iter()
                    .skip(1)
                    .map(|s| json!({"section": s.anchor, "title": s.title, "level": s.level}))
                    .collect::<Vec<_>>(),
            })
        })
        .collect();
    json!({
        "version": env!("CARGO_PKG_VERSION"),
        "pages": pages,
        "read": "guide with `page` (and `section`) returns its text; a link \
                 written guide:PAGE#SECTION may be passed as `page`",
    })
}

#[cfg(test)]
pub(crate) mod tests {
    use std::path::Path;

    use super::*;

    /// The manual's pages, from this crate's directory.
    fn manual() -> &'static Path {
        Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/manual"))
    }

    /// S2: a manual page as the server serves it: its SPDX comment
    /// dropped, its links to a page served written `guide:PAGE#SECTION`,
    /// a link to a page not served replaced by its text and the page's
    /// path in the manual. Code is left as it is.
    pub(crate) fn render(text: &str) -> String {
        let text = match text.strip_prefix("<!--") {
            Some(rest) => match rest.split_once("-->\n") {
                Some((_, body)) => body.trim_start_matches('\n'),
                None => text,
            },
            None => text,
        };
        let mut out = String::new();
        let mut fenced = false;
        let mut prose = String::new();
        for line in text.split_inclusive('\n') {
            if line.starts_with("```") {
                out.push_str(&links(&prose));
                prose.clear();
                fenced = !fenced;
                out.push_str(line);
            } else if fenced {
                out.push_str(line);
            } else {
                prose.push_str(line);
            }
        }
        out.push_str(&links(&prose));
        out
    }

    /// The links of a stretch of prose rewritten (S2); inline code kept.
    fn links(prose: &str) -> String {
        let mut out = String::new();
        let mut rest = prose;
        while let Some(open) = rest.find(['[', '`']) {
            out.push_str(&rest[..open]);
            rest = &rest[open..];
            if rest.starts_with('`') {
                let end = rest[1..].find('`').map_or(rest.len(), |i| i + 2);
                out.push_str(&rest[..end]);
                rest = &rest[end..];
                continue;
            }
            let parsed = rest[1..].find("](").and_then(|close| {
                let label = &rest[1..1 + close];
                let after = &rest[1 + close + 2..];
                let end = after.find(')')?;
                let target = &after[..end];
                (!label.contains('[') && !target.contains(char::is_whitespace)).then_some((
                    label,
                    target,
                    1 + close + 2 + end + 1,
                ))
            });
            let Some((label, target, len)) = parsed else {
                out.push('[');
                rest = &rest[1..];
                continue;
            };
            out.push_str(&link(label, target));
            rest = &rest[len..];
        }
        out.push_str(rest);
        out
    }

    fn link(label: &str, target: &str) -> String {
        if target.contains(':') {
            return format!("[{label}]({target})");
        }
        let (path, frag) = match target.split_once('#') {
            Some((p, f)) => (p, Some(f)),
            None => (target, None),
        };
        let served = PAGES
            .iter()
            .find(|(n, _)| path == format!("{n}.md"))
            .map(|(n, _)| *n);
        match (served, path.is_empty()) {
            (Some(n), _) => match frag {
                Some(f) => format!("[{label}]({SCHEME}{n}#{f})"),
                None => format!("[{label}]({SCHEME}{n})"),
            },
            (None, true) => format!("[{label}](#{})", frag.unwrap_or("")),
            (None, false) => format!("{label} (docs/manual/{path})"),
        }
    }

    /// Test plan 1: the crate's copy is the manual's pages, rendered.
    #[test]
    fn guide_copy_is_current() {
        for (name, embedded) in PAGES {
            let source = std::fs::read_to_string(manual().join(format!("{name}.md")))
                .unwrap_or_else(|e| panic!("{name}.md: {e}"));
            let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("guide/{name}.md"));
            let rendered = render(&source);
            prototools_complete::manual::check(&rendered, &path);
            // A rewritten file takes effect at the next build.
            if std::env::var_os("PROTOTOOLS_INVENTORY_UPDATE").is_none() {
                assert_eq!(rendered, embedded, "{name}: rebuild after the update");
            }
        }
    }

    /// Test plan 2: every `guide:` link names a page served, and a section
    /// of it.
    #[test]
    fn guide_links_resolve() {
        for (name, text) in PAGES {
            for (i, _) in text.match_indices(&format!("]({SCHEME}")) {
                let target = &text[i + 2 + SCHEME.len()..];
                let target = &target[..target.find(')').unwrap()];
                let (p, s) = target.split_once('#').unwrap_or((target, ""));
                let page = page(p).unwrap_or_else(|e| panic!("{name}: {e}"));
                if !s.is_empty() {
                    assert!(
                        sections(page).iter().any(|x| x.anchor == s),
                        "{name}: guide:{target}: no such section"
                    );
                }
            }
        }
    }

    #[test]
    fn render_rewrites_links_only_in_prose() {
        let page = "<!--\nSPDX\n-->\n\n# T\n\nSee [r](recipes.md#7-x), [e](reference/env.md), \
                    [w](https://a.b), `[c](recipes.md)`.\n\n```\n[k](recipes.md)\n```\n";
        assert_eq!(
            render(page),
            "# T\n\nSee [r](guide:recipes#7-x), e (docs/manual/reference/env.md), \
             [w](https://a.b), `[c](recipes.md)`.\n\n```\n[k](recipes.md)\n```\n"
        );
    }

    #[test]
    fn sections_nest_and_anchor() {
        let s = sections("# A\n\n## B `c`\n\ntext\n### D\n\n## B c\n\n```\n# not\n```\n");
        let got: Vec<(&str, usize)> = s.iter().map(|x| (x.anchor.as_str(), x.level)).collect();
        assert_eq!(got, [("a", 1), ("b-c", 2), ("d", 3), ("b-c-1", 2)]);
        // A section holds its subsections, up to the next of its level.
        assert!(s[1].end == s[3].start && s[2].end == s[3].start);
    }
}
