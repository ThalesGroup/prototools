<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# Exit codes and streams

What every command line follows (spec 0553), then what each one adds.

## The convention

- `0`: success. A closed standard output (`tool | head`) is success
  too.
- `1`: a failure: an input that can't be read, something refused.
- `2`: a usage error: an unknown option, a missing argument, old and
  new spellings of one option given together.
- `3`: a warning that a policy turned into the failure: `prototext
  decode --strict`, `protoback --fail-on CODE`.

A *predicate* answers a question by its exit code: `0` yes, `1` no, and
`2` for any error, so that an error is never read as an answer. The
predicates are `prototext is-canonical` (canonical or not), `git
seriate-fdp advise` (a problem left undecided or not) and `advise
--check` (stale or not).

Standard output holds the answer, which a script reads; standard error
holds progress, warnings and errors. A deprecated spelling prints one
line on standard error, `TOOL: deprecated: OLD: use NEW`, until 1.0.

## Each command line

| command | 0 | 1 | 2 | 3 |
|---|---|---|---|---|
| `prototext decode` | success; also no type inferred (nothing on stdout, the report on stderr) | a failure | usage | `--strict` and no type inferred |
| `prototext encode`, `list-schemas`, `score` | success | a failure | usage | |
| `prototext is-canonical` | canonical | anomalous | usage, any error | |
| `protoscan` | the scan ran, whatever it found | FILE unreadable, a write failed | usage | |
| `protoback` | success; also a missing import (W5) | a failure; a named input not found | usage | a code `--fail-on` names |
| `protoback instantiate` | every instance written | a failure, a missing database | usage | |
| `protolens export`, `script`, `findings` | success | a failure: an input, a path that doesn't resolve, no scoring graph | usage | |
| `git seriate`, `git seriate-fdp` | success, "nothing to add" included | a failure, a refusal; `settle --verify-canon` finding an item not canonical | usage | |
| `git seriate-fdp advise` | nothing left undecided; `--check`: current | a problem left undecided; `--check`: stale | usage, any error | |
| `prototools-mcp` | the session ended | a failure at start or while serving | usage | |

## The server's tools

A tool call fails in one of three ways, never by an exit code:

- a JSON-RPC error: arguments that don't parse, an unknown tool;
- a result marked `isError`: the call can't answer what was asked (a
  path outside the roots, no such type), or ran past its deadline;
- a partial result, which says what is missing: a verdict `none` or
  `ambiguous`, `truncated` and a `cursor`, `omitted`, `cut`.
