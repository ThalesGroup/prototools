// SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
//
// SPDX-License-Identifier: MIT

// A build script doing nothing (spec 0532 S4): cargo attaches a package's
// build dependencies to its build script, so without one the stub's
// host-side lines (its fragments' build-dependencies) would never reach the
// resolution, nor hakari's output. hakari gives workspace-hack one for the
// same reason.
fn main() {}
