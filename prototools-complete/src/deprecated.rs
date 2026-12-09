// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

//! Old spellings, kept until 1.0 (spec 0553 C7).
//!
//! A replaced option stays accepted as a hidden argument of its own, so
//! that the command knows it was used and says so, once per call, in one
//! stable form a consumer can filter: `TOOL: deprecated: OLD: use NEW`.
//! `-q` does not hide it. The environment variable and the server's old
//! parameter names are read silently instead (C7, C8).

/// The deprecation line for `old`, replaced by `new`, in `tool`.
pub fn line(tool: &str, old: &str, new: &str) -> String {
    format!("{tool}: deprecated: {old}: use {new}")
}

/// Print [`line`] on stderr.
pub fn warn(tool: &str, old: &str, new: &str) {
    eprintln!("{}", line(tool, old, new));
}

/// The value given under the new spelling or the old one, warning when
/// the old one was used. Both given is a usage error, exit 2 (C7).
pub fn either<T>(
    tool: &str,
    new: Option<T>,
    new_name: &str,
    old: Option<T>,
    old_name: &str,
) -> Option<T> {
    match (new, old) {
        (Some(_), Some(_)) => {
            eprintln!("error: {old_name} and {new_name} both given: give {new_name} only");
            std::process::exit(2);
        }
        (Some(v), None) => Some(v),
        (None, Some(v)) => {
            warn(tool, old_name, new_name);
            Some(v)
        }
        (None, None) => None,
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn line_has_its_stable_form() {
        assert_eq!(
            super::line("protoback", "-C", "-f, --filter-config"),
            "protoback: deprecated: -C: use -f, --filter-config"
        );
    }
}
