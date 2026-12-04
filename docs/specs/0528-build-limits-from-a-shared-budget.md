<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# 0528 — build limits from a budget shared between repositories

Status: implemented
Implemented in: 2026-12-04
App: scripts/check
Refs: docs/specs/0490-two-worlds-and-a-fast-development-loop.md (S6: bounded builds),
      docs/specs/0525-the-push-decided-on-the-quick-world.md (the check a push is decided on)

## Background

`scripts/check` gives Nix `--max-jobs 2 --cores 6` whatever the machine is
doing. Our builds are mostly a chain (dependency cache, workspace, tests),
so one derivation compiles at a time: 6 `rustc` on this 12-CPU VM when it
is quiet. When another repository's build runs, unbounded, the same
settings oversubscribe it: loads of 35 to 55 were seen on 2026-12-04, and a
build was OOM-killed on 2026-11-29.

Neither cargo nor Nix adapts to load: cargo's job count is fixed when it
starts (`NIX_BUILD_CORES` in Nix), and Nix has no job pool shared between
derivations. And two checks started together on a quiet machine would each
see it idle and each take it all; the load average also lags by a minute.

## Goals

- **G1.** A check alone on a quiet machine uses all of it.
- **G2.** Concurrent checks, of this repository or of another that
  implements the same protocol, share the machine without
  oversubscribing CPU or memory.
- **G3.** Load from processes outside the protocol is left room.

## Non-goals

- **N1.** Adapting during a build: cargo and Nix fix their limits when they
  start.
- **N2.** Bounding builds that don't implement the protocol: they are
  counted (G3), not bounded.

## Specification

- **S1. The budget.** At its start, a `--nix` or `--release` check
  computes, under an exclusive lock (`flock` on
  `~/.cache/build-budget/lock`):
  - CPUs: `nproc`, minus the jobs other live checks reserved, minus the
    load not explained by them: `max(0, loadavg₁ − reserved)`;
  - memory: `MemAvailable` (`/proc/meminfo`) at 1.5 GiB per job, minus the
    other reservations' jobs, since their builds may not use their memory
    yet;
  - jobs: the smaller of the two, at least 2.
- **S2. The reservation.** It writes `~/.cache/build-budget/<pid>` holding
  its jobs, and removes it on exit (a trap). A reservation whose pid is no
  longer alive is ignored and removed by the next check.
- **S3. The limits.** `--max-jobs 1 --cores <jobs>`: one derivation at a
  time, each with all the jobs. Two derivations at `cores/2` each run no
  faster than one at `cores`, and one at a time makes the reservation exact:
  at most `<jobs>` compilers, whatever the build graph.
- **S4.** Explicit `--max-jobs`/`--cores`, or `PROTOTOOLS_MODEST=1`,
  override the budget, which is then not computed but still reserved (the
  jobs they allow), so others count them.
- **S5. The protocol is the files**, not this script: another repository
  implements it with the same directory, lock and file format (one integer,
  the jobs) to share the machine with us.
- **S6.** The check prints its budget and how it was computed.

## Alternatives considered

- **A snapshot of the load alone:** two checks started together both see
  an idle machine; the load average lags a minute.
- **`--max-jobs 2 --cores <jobs>`:** two compiling derivations (clippy beside
  the workspace build, seen) would run twice the reserved compilers.
- **A jobserver shared across derivations:** Nix's sandbox has none.

## Test plan

1. `scripts/check --budget`: prints the budget it would take and exits,
   reserving nothing; run alone, then with a fake live reservation
   (another shell's pid), whose jobs it subtracts.
2. A dead pid's reservation is removed by the next check.
3. Measured outcome: a `--nix` run alone, and one beside another check.

## Measured outcome

2026-12-04, this 12-CPU VM with about 13.5 GiB available:

- `--budget` alone: 9 jobs, memory the limit (12 CPUs, load 0). Beside a
  live reservation of 5 (a sleeping shell's pid): 4. That shell killed,
  the next run removed its reservation and took 9 again.
- The first `--nix` run on it, everything built but the changed consumer
  tests: `--max-jobs 1 --cores 9`, CI-QUICK PASSED in 84 s; its
  reservation removed on exit.
- Beside another repository's check implementing the protocol: not
  measured yet.
