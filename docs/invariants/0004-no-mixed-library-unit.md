<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0004 — no mixed library unit in our builds

Spec: docs/specs/0534-release-consumers-on-the-release-workspace.md (S3)

## The guarantee

No target-side unit of our workspace's builds (`cargo build`, `cargo test
--no-run`, `cargo check`, as our layers run them) needs object code
without running LTO: no library target whose crate types mix `rlib` (or
`lib`) with `cdylib`, `staticlib` or `dylib`, and no `dylib`. Host units
(build scripts, proc macros) are exempt: cargo compiles them object only,
always.

## Why it matters

Under release's `lto = "thin"`, cargo derives each unit's LTO mode from
the crate types above it, and hashes it into the unit's identity. With no
mixed unit, every target-side library is bitcode only in every invocation:
our workspace build, maturin's build of one extension, a consumer's build
on our workspace. One mixed unit gives its whole closure object code and
bitcode in the invocations that include it, and not in the others, which
then compile that closure, and every unit above it, again.

It holds for third-party crates too: tree-sitter-highlight declares
`["lib", "staticlib"]` upstream; we use it vendored with `["lib"]`
(`vendor/tree-sitter-highlight`, patched in by the workspace's
`[patch.crates-io]`).

## Regression tests

- `no-mixed-library-unit` (in `ci`, either profile): `consumer-hakari.py
  mixed-check` on our three unit graphs.
- `no-mixed-library-unit-fails` (`ci-quick`): the same check fails on a
  recorded graph holding a mixed unit.
