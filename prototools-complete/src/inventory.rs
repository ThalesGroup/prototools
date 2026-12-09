// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! The inventory of a command line, as Markdown: every command, and every
//! argument with its spellings, value, default, environment variable and
//! help, read from the parser itself (spec 0552 S1). Each tool's test holds
//! its inventory to the committed copy under `docs/manual/inventory/`, so a
//! change to the command line shows up as a change to that file.
//!
//! What a parser can't say (exit codes, which stream a command writes) is
//! not here: the conventions say it (spec 0553).

use std::fmt::Write as _;
use std::path::Path;

use clap::{ArgAction, Command};

/// The environment variable that rewrites the committed inventories instead
/// of comparing with them.
pub const UPDATE: &str = "PROTOTOOLS_INVENTORY_UPDATE";

/// The inventory of `cmd` and of its subcommands, depth first.
pub fn render(mut cmd: Command) -> String {
    cmd.build();
    let mut out = String::new();
    let _ = writeln!(out, "# `{}`: the command line\n", cmd.get_name());
    let _ = writeln!(
        out,
        "Generated from the parser by its inventory test (spec 0552 S1); \
         do not edit. `{UPDATE}=1` rewrites it.\n"
    );
    command(&mut out, &cmd, cmd.get_name(), true);
    out
}

/// Compare `render(cmd)` with the file at `path`, or rewrite the file when
/// [`UPDATE`] is set. Panics with the way to update on a difference.
pub fn check(cmd: Command, path: &Path) {
    check_text(&render(cmd), path);
}

/// Compare `now` with the file at `path`, or rewrite the file when
/// [`UPDATE`] is set: for an inventory not made from a parser (the server's
/// tools). Panics with the way to update on a difference.
pub fn check_text(now: &str, path: &Path) {
    if std::env::var_os(UPDATE).is_some() {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir).expect("create the inventory's directory");
        }
        std::fs::write(path, now).expect("write the inventory");
        return;
    }
    let committed = std::fs::read_to_string(path).unwrap_or_default();
    if committed != now {
        let first = committed
            .lines()
            .zip(now.lines())
            .position(|(a, b)| a != b)
            .unwrap_or_else(|| committed.lines().count().min(now.lines().count()));
        panic!(
            "{} differs from what it lists, first at line {}: the command \
             line or the server changed. Review the change, then rewrite it \
             with {UPDATE}=1.",
            path.display(),
            first + 1
        );
    }
}

/// One command's section, then its subcommands'. A global option is listed
/// at the top only: below, it is the same option.
fn command(out: &mut String, cmd: &Command, path: &str, top: bool) {
    let _ = writeln!(out, "## `{path}`\n");
    if cmd.is_hide_set() {
        let _ = writeln!(out, "Hidden.\n");
    }
    let aliases: Vec<&str> = cmd.get_all_aliases().collect();
    if !aliases.is_empty() {
        let _ = writeln!(out, "Aliases: {}.\n", code_list(&aliases));
    }
    if let Some(about) = cmd.get_about() {
        let _ = writeln!(out, "{}\n", one_line(&about.to_string()));
    }
    let short = cmd.clone().render_help().to_string();
    let long = cmd.clone().render_long_help().to_string();
    let _ = writeln!(
        out,
        "Help: `-h` {} lines, `--help` {} lines; spec numbers in `--help`: {}.\n",
        short.lines().count(),
        long.lines().count(),
        spec_numbers(&long)
    );

    let args: Vec<_> = cmd
        .get_arguments()
        .filter(|a| !matches!(a.get_id().as_str(), "help" | "version"))
        .filter(|a| top || !a.is_global_set())
        .collect();
    if !args.is_empty() {
        let _ = writeln!(
            out,
            "| argument | spellings | hidden spellings | value | default | \
             possible values | env | traits | help |"
        );
        let _ = writeln!(out, "|---|---|---|---|---|---|---|---|---|");
        for a in args {
            let mut spell = Vec::new();
            let mut hidden = Vec::new();
            if let Some(s) = a.get_short() {
                spell.push(format!("-{s}"));
            }
            if let Some(l) = a.get_long() {
                spell.push(format!("--{l}"));
            }
            let vis_short = a.get_visible_short_aliases().unwrap_or_default();
            for s in a.get_all_short_aliases().unwrap_or_default() {
                let s_str = format!("-{s}");
                if vis_short.contains(&s) {
                    spell.push(s_str);
                } else {
                    hidden.push(s_str);
                }
            }
            let vis = a.get_visible_aliases().unwrap_or_default();
            for l in a.get_all_aliases().unwrap_or_default() {
                let l_str = format!("--{l}");
                if vis.contains(&l) {
                    spell.push(l_str);
                } else {
                    hidden.push(l_str);
                }
            }
            if a.is_positional() {
                spell.push(format!("position {}", a.get_index().unwrap_or(0)));
            }
            let takes = a.get_action().takes_values();
            let value = if takes {
                a.get_value_names()
                    .map(|v| v.iter().map(|n| n.as_str()).collect::<Vec<_>>().join(" "))
                    .unwrap_or_else(|| a.get_id().as_str().to_uppercase())
            } else {
                String::new()
            };
            let default: Vec<String> = a
                .get_default_values()
                .iter()
                .map(|v| v.to_string_lossy().into_owned())
                .collect();
            let possible: Vec<String> = if takes {
                a.get_possible_values()
                    .iter()
                    .filter(|p| !p.is_hide_set())
                    .map(|p| p.get_name().to_owned())
                    .collect()
            } else {
                Vec::new()
            };
            let env = a
                .get_env()
                .map(|e| format!("`{}`", e.to_string_lossy()))
                .unwrap_or_default();
            let mut traits = Vec::new();
            if a.is_required_set() {
                traits.push("required");
            }
            match a.get_action() {
                ArgAction::Append => traits.push("repeatable"),
                ArgAction::Count => traits.push("counted"),
                _ => {}
            }
            if a.is_positional() && a.get_num_args().is_some_and(|n| n.max_values() > 1) {
                traits.push("several");
            }
            if a.is_global_set() {
                traits.push("global");
            }
            if a.is_hide_set() {
                traits.push("hidden");
            }
            let help = a
                .get_help()
                .map(|h| one_line(&h.to_string()))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "| `{}` | {} | {} | {} | {} | {} | {} | {} | {} |",
                a.get_id(),
                code_list(&spell),
                code_list(&hidden),
                cell_code(&value),
                code_list(&default),
                code_list(&possible),
                env,
                traits.join(", "),
                cell(&help)
            );
        }
        let _ = writeln!(out);
    }

    for sub in cmd.get_subcommands() {
        if sub.get_name() == "help" {
            continue;
        }
        command(out, sub, &format!("{path} {}", sub.get_name()), false);
    }
}

/// How many four-digit numbers starting with 0 (our specs' numbers) the
/// text cites.
fn spec_numbers(text: &str) -> usize {
    let b = text.as_bytes();
    let mut n = 0;
    let mut i = 0;
    while i + 4 <= b.len() {
        let before_ok = i == 0 || !b[i - 1].is_ascii_alphanumeric();
        let after_ok = i + 4 == b.len() || !b[i + 4].is_ascii_alphanumeric();
        if before_ok && after_ok && b[i] == b'0' && b[i + 1..i + 4].iter().all(u8::is_ascii_digit) {
            n += 1;
            i += 4;
        } else {
            i += 1;
        }
    }
    n
}

/// One line: runs of white space as one space.
pub fn one_line(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Text for a Markdown table's cell.
pub fn cell(s: &str) -> String {
    s.replace('|', "\\|")
}

fn cell_code(s: &str) -> String {
    if s.is_empty() {
        String::new()
    } else {
        format!("`{}`", cell(s))
    }
}

fn code_list<S: AsRef<str>>(items: &[S]) -> String {
    items
        .iter()
        .map(|s| cell_code(s.as_ref()))
        .collect::<Vec<_>>()
        .join(", ")
}

#[cfg(test)]
mod tests {
    use super::spec_numbers;

    #[test]
    fn spec_numbers_counts_our_spec_numbers_only() {
        assert_eq!(spec_numbers("spec 0540 S3, and 0542"), 2);
        assert_eq!(spec_numbers("port 8080, 1024 bytes, 00123, x0540"), 0);
    }
}
