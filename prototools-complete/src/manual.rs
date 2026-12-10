// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! A tool's reference page and its man page, from one source (spec 0556
//! S5-S7): the parser, for the synopsis, the commands and their options;
//! and a hand-written Markdown file, the page's *extras*, for what a
//! parser doesn't hold (exit status, environment, examples, see also).
//!
//! The extras are a small Markdown subset (D2), rendered to roff for the
//! man page and kept as Markdown for the reference page:
//! - `## Heading` starts a section, `### Heading` a subsection;
//! - `- `TERM`: text` is a definition (roff `.TP`), `- text` an item;
//! - a fenced code block is shown as it is;
//! - anything else is a paragraph, blank lines between;
//! - inline, `code` and **strong** are bold, *emphasis* italic.

use std::fmt::Write as _;
use std::path::Path;

use clap::Command;

/// One block of the extras.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Block {
    Section(String),
    Subsection(String),
    Paragraph(String),
    /// A definition: its term, as written (with its backquotes), and text.
    Definition(String, String),
    Item(String),
    /// A code block: its info string and its lines.
    Code(String, String),
}

/// Reads the extras' Markdown subset. A line it can't place is part of a
/// paragraph, or of the definition or item it continues.
fn blocks(md: &str) -> Vec<Block> {
    let mut out = Vec::new();
    let mut lines = md.lines().peekable();
    while let Some(line) = lines.next() {
        if let Some(info) = line.strip_prefix("```") {
            let mut code = String::new();
            for l in lines.by_ref() {
                if l.starts_with("```") {
                    break;
                }
                code.push_str(l);
                code.push('\n');
            }
            out.push(Block::Code(info.trim().to_string(), code));
        } else if let Some(h) = line.strip_prefix("### ") {
            out.push(Block::Subsection(h.trim().to_string()));
        } else if let Some(h) = line.strip_prefix("## ") {
            out.push(Block::Section(h.trim().to_string()));
        } else if line.starts_with("# ") || line.trim().is_empty() {
            // A title (the file's own) or a blank line: nothing.
        } else if let Some(item) = line.strip_prefix("- ") {
            let mut text = item.to_string();
            while let Some(next) = lines.peek() {
                if next.starts_with("  ") && !next.trim().is_empty() {
                    text.push(' ');
                    text.push_str(next.trim());
                    lines.next();
                } else {
                    break;
                }
            }
            out.push(definition(&text).unwrap_or(Block::Item(text)));
        } else {
            let mut text = line.trim().to_string();
            while let Some(next) = lines.peek() {
                let starts_block = next.trim().is_empty()
                    || next.starts_with("#")
                    || next.starts_with("- ")
                    || next.starts_with("```");
                if starts_block {
                    break;
                }
                text.push(' ');
                text.push_str(next.trim());
                lines.next();
            }
            out.push(Block::Paragraph(text));
        }
    }
    out
}

/// `` `TERM`: text `` as a definition.
fn definition(item: &str) -> Option<Block> {
    let rest = item.strip_prefix('`')?;
    let end = rest.find("`:")?;
    Some(Block::Definition(
        format!("`{}`", &rest[..end]),
        rest[end + 2..].trim().to_string(),
    ))
}

// ── roff ────────────────────────────────────────────────────────────────

/// Text for roff: backslashes and hyphens escaped, a leading `.` or `'`
/// protected.
fn roff_escape(s: &str) -> String {
    let s = s.replace('\\', "\\e").replace('-', "\\-");
    if s.starts_with('.') || s.starts_with('\'') {
        format!("\\&{s}")
    } else {
        s
    }
}

/// Inline Markdown to roff: `code` and **strong** bold, *emphasis* italic.
fn roff_inline(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while !rest.is_empty() {
        let (marker, font) = if rest.starts_with("**") {
            ("**", "B")
        } else if rest.starts_with('`') {
            ("`", "B")
        } else if rest.starts_with('*') {
            ("*", "I")
        } else {
            let next = rest.find(['`', '*']).unwrap_or(rest.len());
            out.push_str(&roff_escape(&rest[..next]));
            rest = &rest[next..];
            continue;
        };
        let body = &rest[marker.len()..];
        match body.find(marker) {
            Some(end) => {
                let _ = write!(out, "\\f{font}{}\\fR", roff_escape(&body[..end]));
                rest = &body[end + marker.len()..];
            }
            None => {
                out.push_str(&roff_escape(marker));
                rest = body;
            }
        }
    }
    out
}

/// The extras as roff sections, for the end of a man page.
pub fn roff_extras(md: &str) -> String {
    let mut out = String::new();
    // A paragraph right after a heading needs no `.PP`: roff starts one.
    let mut after_heading = false;
    for b in blocks(md) {
        let pp = if after_heading { "" } else { ".PP\n" };
        after_heading = matches!(b, Block::Section(_) | Block::Subsection(_));
        match b {
            Block::Section(h) => {
                let _ = writeln!(out, ".SH {}", roff_escape(&h.to_uppercase()));
            }
            Block::Subsection(h) => {
                let _ = writeln!(out, ".SS {}", roff_inline(&h));
            }
            Block::Paragraph(t) => {
                let _ = writeln!(out, "{pp}{}", roff_inline(&t));
            }
            Block::Definition(term, t) => {
                let _ = writeln!(out, ".TP\n{}\n{}", roff_inline(&term), roff_inline(&t));
            }
            Block::Item(t) => {
                let _ = writeln!(out, ".IP \\(bu 2\n{}", roff_inline(&t));
            }
            Block::Code(_, code) => {
                let _ = writeln!(out, "{pp}.nf");
                for l in code.lines() {
                    let _ = writeln!(out, "{}", roff_escape(l));
                }
                let _ = writeln!(out, ".fi");
            }
        }
    }
    out
}

/// A man page: `clap_mangen`'s rendering of `cmd`, then the extras.
///
/// The title line is ours: no date, quoted empty, so that a build gives the
/// same bytes whenever it runs; and `prototools VERSION` as the source.
/// `clap_mangen` leaves an empty date unquoted, and the source is then read
/// as the date.
pub fn roff_page(cmd: Command, title: &str, extras: &str) -> Vec<u8> {
    let man = clap_mangen::Man::new(cmd)
        .title(title.to_uppercase())
        .section("1")
        .manual("User Commands");
    let mut buf = Vec::new();
    man.render(&mut buf)
        .expect("rendering a man page into memory");
    let text = String::from_utf8_lossy(&buf);
    let mut out = String::new();
    for line in text.lines() {
        if line.starts_with(".TH ") {
            let _ = writeln!(
                out,
                ".TH {} 1 \"\" \"prototools {}\" \"User Commands\"",
                roff_escape(&title.to_uppercase()),
                env!("CARGO_PKG_VERSION")
            );
        } else {
            out.push_str(line);
            out.push('\n');
        }
    }
    out.push_str(&roff_extras(extras));
    out.into_bytes()
}

/// When `var` names a directory, writes the pages `pages` gives there,
/// each as `NAME.1`, and exits; else returns. Called before the arguments
/// are parsed, so that no argument is needed.
pub fn generate_and_exit_if_requested(var: &str, pages: impl FnOnce() -> Vec<(String, Vec<u8>)>) {
    let Some(dir) = std::env::var_os(var) else {
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let written = (|| -> std::io::Result<()> {
        std::fs::create_dir_all(&dir)?;
        for (name, page) in pages() {
            let dest = dir.join(format!("{name}.1"));
            std::fs::write(&dest, page)?;
            eprintln!("wrote {}", dest.display());
        }
        Ok(())
    })();
    match written {
        Ok(()) => std::process::exit(0),
        Err(e) => {
            eprintln!("{var}: writing the man pages: {e}");
            std::process::exit(1);
        }
    }
}

// ── Markdown ────────────────────────────────────────────────────────────

/// A tool's reference page: its synopsis and description, each command
/// with its visible arguments, then the extras (S5).
pub fn markdown_page(mut cmd: Command, extras: &str) -> String {
    cmd.build();
    let name = cmd.get_name().to_string();
    let mut out = String::new();
    let _ = writeln!(out, "# `{name}`\n");
    let _ = writeln!(
        out,
        "Generated from the parser and the page's extras by its reference \
         test (spec 0556 S7); do not edit. `{}=1` rewrites it.\n",
        crate::inventory::UPDATE
    );
    section(&mut out, &cmd, &name, 0);
    let mut in_list = false;
    for b in blocks(extras) {
        let list = matches!(b, Block::Definition(..) | Block::Item(_));
        if in_list && !list {
            out.push('\n');
        }
        in_list = list;
        match b {
            Block::Section(h) => {
                let _ = writeln!(out, "## {h}\n");
            }
            Block::Subsection(h) => {
                let _ = writeln!(out, "### {h}\n");
            }
            Block::Paragraph(t) => {
                let _ = writeln!(out, "{t}\n");
            }
            Block::Definition(term, t) => {
                let _ = writeln!(out, "- {term}: {t}");
            }
            Block::Item(t) => {
                let _ = writeln!(out, "- {t}");
            }
            Block::Code(info, code) => {
                let _ = writeln!(out, "```{info}\n{code}```\n");
            }
        }
    }
    if !out.ends_with('\n') {
        out.push('\n');
    }
    while out.ends_with("\n\n") {
        out.pop();
    }
    out
}

/// One command: its usage, its long description, its visible arguments,
/// then its subcommands one level deeper. `depth` 0 is the tool, under the
/// page's title; a subcommand is a `##` section, its own a `###`.
fn section(out: &mut String, cmd: &Command, path: &str, depth: usize) {
    if depth > 0 {
        let _ = writeln!(out, "{} `{path}`\n", "#".repeat((depth + 1).min(6)));
    }
    let usage = cmd
        .clone()
        .bin_name(path)
        .render_usage()
        .to_string()
        .trim_start_matches("Usage: ")
        .to_string();
    let _ = writeln!(out, "```text\n{usage}\n```\n");
    let about = cmd
        .get_long_about()
        .or_else(|| cmd.get_about())
        .map(|a| a.to_string());
    if let Some(about) = about {
        let _ = writeln!(out, "{}\n", about.trim_end());
    }
    let args: Vec<_> = cmd
        .get_arguments()
        .filter(|a| !a.is_hide_set())
        .filter(|a| !matches!(a.get_id().as_str(), "help" | "version"))
        .filter(|a| depth == 0 || !a.is_global_set())
        .collect();
    if !args.is_empty() {
        let _ = writeln!(out, "{} Options\n", "#".repeat((depth + 2).min(6)));
        for a in args {
            let mut spell = Vec::new();
            if let Some(s) = a.get_short() {
                spell.push(format!("-{s}"));
            }
            if let Some(l) = a.get_long() {
                spell.push(format!("--{l}"));
            }
            for l in a.get_visible_aliases().unwrap_or_default() {
                spell.push(format!("--{l}"));
            }
            let value = if a.get_action().takes_values() {
                a.get_value_names()
                    .map(|v| v.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(" "))
                    .unwrap_or_else(|| a.get_id().as_str().to_uppercase())
            } else {
                String::new()
            };
            let term = if a.is_positional() {
                format!("`{value}`")
            } else if value.is_empty() {
                format!("`{}`", spell.join(", "))
            } else {
                format!("`{} {value}`", spell.join(", "))
            };
            let help = a
                .get_long_help()
                .or_else(|| a.get_help())
                .map(|h| h.to_string())
                .unwrap_or_default();
            let mut notes = Vec::new();
            let defaults: Vec<String> = a
                .get_default_values()
                .iter()
                .map(|v| format!("`{}`", v.to_string_lossy()))
                .collect();
            if !defaults.is_empty() && a.get_action().takes_values() {
                notes.push(format!("default {}", defaults.join(" ")));
            }
            let possible: Vec<String> = a
                .get_possible_values()
                .iter()
                .filter(|p| !p.is_hide_set())
                .map(|p| format!("`{}`", p.get_name()))
                .collect();
            if !possible.is_empty() && a.get_action().takes_values() {
                notes.push(format!("one of {}", possible.join(", ")));
            }
            if let Some(e) = a.get_env() {
                notes.push(format!("environment `{}`", e.to_string_lossy()));
            }
            let help = indent(help.trim_end());
            if notes.is_empty() {
                let _ = writeln!(out, "- {term}: {help}");
            } else {
                let _ = writeln!(out, "- {term}: {help} ({})", notes.join("; "));
            }
        }
        let _ = writeln!(out);
    }
    for sub in cmd.get_subcommands() {
        if sub.get_name() == "help" || sub.is_hide_set() {
            continue;
        }
        section(out, sub, &format!("{path} {}", sub.get_name()), depth + 1);
    }
}

/// A help of several paragraphs as one list item: its later lines indented.
fn indent(help: &str) -> String {
    help.lines()
        .enumerate()
        .map(|(i, l)| {
            if i == 0 || l.is_empty() {
                l.to_string()
            } else {
                format!("  {l}")
            }
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Compares the page with the committed one at `path`, or rewrites it
/// (the inventories' rule, [`crate::inventory::check_text`]).
pub fn check(page: &str, path: &Path) {
    crate::inventory::check_text(page, path);
}

// ── The examples ────────────────────────────────────────────────────────

/// The command lines of `tool` (`protoscan`, or `git seriate-fdp`) in the
/// extras' `sh` blocks: continuations joined, each pipeline's parts and
/// leading `VAR=value` words split off, process substitutions skipped.
pub fn sh_commands(extras: &str, tool: &str) -> Vec<Vec<String>> {
    let words: Vec<&str> = tool.split(' ').collect();
    let mut out = Vec::new();
    for b in blocks(extras) {
        let Block::Code(info, code) = b else { continue };
        if info != "sh" {
            continue;
        }
        for line in code.replace("\\\n", " ").lines() {
            if line.contains("<(") {
                continue;
            }
            for part in line.split(['|', ';']) {
                let Some(argv) = shlex::split(part) else {
                    continue;
                };
                let argv: Vec<String> = argv
                    .into_iter()
                    .skip_while(|w| w.contains('=') && !w.starts_with('-'))
                    .collect();
                if argv.len() >= words.len() && argv.iter().zip(&words).all(|(a, w)| a == w) {
                    let mut command = vec![tool.to_string()];
                    command.extend(argv[words.len()..].iter().cloned());
                    out.push(command);
                }
            }
        }
    }
    out
}

/// Panics, naming it, when an example of `cmd`'s extras doesn't parse:
/// an option renamed or removed shows up here, though the example is
/// never run.
pub fn check_examples(cmd: Command, extras: &str) {
    let tool = cmd.get_name().to_string();
    let commands = sh_commands(extras, &tool);
    assert!(
        !commands.is_empty(),
        "{tool}: no example of it in its extras"
    );
    for argv in commands {
        if let Err(e) = cmd.clone().try_get_matches_from(&argv) {
            panic!(
                "{tool}: the example `{}` doesn't parse: {e}",
                argv.join(" ")
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXTRAS: &str = "\
# protoscan: extras

## Exit status

0 when the scan ran; 1 when FILE can't
be read.

## Environment

- `PROTOSCAN_COMPLETE`: a shell's name: print its
  completion script and exit.
- a plain item

## Examples

### List the descriptors

```sh
protoscan --origin ./a.out
```
";

    #[test]
    fn the_subset_is_read() {
        assert_eq!(
            blocks(EXTRAS),
            vec![
                Block::Section("Exit status".into()),
                Block::Paragraph("0 when the scan ran; 1 when FILE can't be read.".into()),
                Block::Section("Environment".into()),
                Block::Definition(
                    "`PROTOSCAN_COMPLETE`".into(),
                    "a shell's name: print its completion script and exit.".into()
                ),
                Block::Item("a plain item".into()),
                Block::Section("Examples".into()),
                Block::Subsection("List the descriptors".into()),
                Block::Code("sh".into(), "protoscan --origin ./a.out\n".into()),
            ]
        );
    }

    #[test]
    fn roff_escapes_and_fonts() {
        let roff = roff_extras(EXTRAS);
        assert!(roff.contains(".SH EXIT STATUS\n"), "{roff}");
        assert!(roff.contains(".TP\n\\fBPROTOSCAN_COMPLETE\\fR\n"), "{roff}");
        assert!(
            roff.contains(".nf\nprotoscan \\-\\-origin ./a.out\n.fi"),
            "{roff}"
        );
        assert_eq!(roff_inline(".x **b** *i*"), "\\&.x \\fBb\\fR \\fIi\\fR");
        assert_eq!(roff_inline("a * b"), "a * b");
    }

    #[test]
    fn examples_are_found() {
        let md = "```sh\nFOO=1 tool -x a | other tool\nsource <(tool)\ngit seriate-fdp list \\\n  --record-only\n```\n";
        assert_eq!(sh_commands(md, "tool"), vec![vec!["tool", "-x", "a"]]);
        assert_eq!(
            sh_commands(md, "git seriate-fdp"),
            vec![vec!["git seriate-fdp", "list", "--record-only"]]
        );
    }

    #[test]
    fn a_page_lists_visible_options_only() {
        let cmd = Command::new("tool")
            .about("Do a thing.")
            .arg(
                clap::Arg::new("db")
                    .short('d')
                    .long("db")
                    .value_name("FILE")
                    .help("The database."),
            )
            .arg(clap::Arg::new("old").long("old").hide(true))
            .subcommand(Command::new("run").about("Run it."));
        let page = markdown_page(cmd, EXTRAS);
        assert!(page.contains("- `-d, --db FILE`: The database."), "{page}");
        assert!(!page.contains("--old"), "{page}");
        assert!(page.contains("## `tool run`"), "{page}");
        assert!(page.contains("## Options\n"), "{page}");
        assert!(page.contains("## Exit status"), "{page}");
    }
}
