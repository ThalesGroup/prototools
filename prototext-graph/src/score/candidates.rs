// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Candidates restricted by name (spec 0548 S1-S4): the roots of a scoring
//! graph whose type, or the file defining it, matches a pattern. The
//! subset is what [`super::score_subset`] scores, so the types left out
//! cost nothing.

use std::path::Path;

use crate::build_scoring_graph::serial::ArchivedCompiledGraph;

/// How errors and results name the database when no descriptor set was
/// given: the built-in well-known types.
pub const BUILT_IN: &str = "(built-in well-known types)";

/// How errors name a database (spec 0551 S9): its path, or [`BUILT_IN`].
pub fn database_name(path: Option<&Path>) -> String {
    path.map_or_else(|| BUILT_IN.to_string(), |p| p.display().to_string())
}

/// Patterns restricting the candidates: a type is one when its full name
/// matches any of `types`, or the name of its file any of `files`. No
/// pattern at all: every type is.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Candidates {
    pub types: Vec<String>,
    pub files: Vec<String>,
}

impl Candidates {
    pub fn is_unrestricted(&self) -> bool {
        self.types.is_empty() && self.files.is_empty()
    }

    /// The patterns, types then files, as results show them.
    pub fn patterns(&self) -> Vec<String> {
        self.types.iter().chain(&self.files).cloned().collect()
    }

    /// The indices of `graph.roots` that are candidates, in graph order;
    /// every index when unrestricted. `file_of` gives the name of the file
    /// defining a type, `None` when unknown. An error, naming `database`
    /// (spec 0551 S9), when patterns match no root.
    pub fn roots(
        &self,
        graph: &ArchivedCompiledGraph,
        file_of: impl Fn(&str) -> Option<String>,
        database: &str,
    ) -> Result<Vec<u32>, String> {
        let all = 0..graph.roots.len() as u32;
        if self.is_unrestricted() {
            return Ok(all.collect());
        }
        let kept: Vec<u32> = all
            .filter(|&i| {
                let fqdn = graph.roots[i as usize].fqdn.as_str();
                self.types.iter().any(|p| glob_match(p, fqdn))
                    || (!self.files.is_empty()
                        && file_of(fqdn)
                            .is_some_and(|f| self.files.iter().any(|p| glob_match(p, &f))))
            })
            .collect();
        if kept.is_empty() {
            return Err(format!(
                "no candidate type matches {} in {database}",
                self.patterns().join(", ")
            ));
        }
        Ok(kept)
    }
}

/// `pattern` against `text`: `*` is any run of characters (`.` and `/`
/// included), `?` any one character, every other character itself.
pub fn glob_match(pattern: &str, text: &str) -> bool {
    let p: Vec<char> = pattern.chars().collect();
    let t: Vec<char> = text.chars().collect();
    // The classic two-pointer walk, backtracking to the last `*`.
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while j < t.len() {
        if i < p.len() && (p[i] == '?' || p[i] == t[j]) {
            i += 1;
            j += 1;
        } else if i < p.len() && p[i] == '*' {
            star = Some((i, j));
            i += 1;
        } else if let Some((si, sj)) = star {
            i = si + 1;
            j = sj + 1;
            star = Some((si, sj + 1));
        } else {
            return false;
        }
    }
    p[i..].iter().all(|&c| c == '*')
}

#[cfg(test)]
mod tests {
    use super::glob_match;

    #[test]
    fn globs() {
        assert!(glob_match("foo.bar.*", "foo.bar.Baz"));
        assert!(glob_match("foo.bar.*", "foo.bar.Baz.Inner"));
        assert!(!glob_match("foo.bar.*", "foo.barx.Baz"));
        assert!(glob_match("*.Config", "a.b.Config"));
        assert!(!glob_match("*.Config", "a.b.ConfigX"));
        assert!(glob_match("a?c", "abc"));
        assert!(!glob_match("a?c", "ac"));
        assert!(glob_match("*", ""));
        assert!(glob_match("foo/*/*.proto", "foo/x/y.proto"));
        assert!(glob_match("exact.Name", "exact.Name"));
        assert!(!glob_match("exact.Name", "exact.Names"));
    }
}
