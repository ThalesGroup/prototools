<!--
SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)

SPDX-License-Identifier: MIT
-->

# Consumers built on our workspace (spec 0526)

Two consumers, as another repository would write them, which `ci-quick`
builds with `mkConsumer` (nix/consumer.nix):

- `fixture/`: a virtual workspace whose crate links prototext,
  prototext-core, prototext-upb and a pyo3 crate, by our public URL, and a
  dev-dependency. Built with each command (build, test, clippy), the guard
  passing: none of our units compiled again.
- `drift/`: a crate turning on a feature of a crate we lock
  (`serde_json/raw_value`), which our build lacks. Its build is expected
  to fail, the guard naming the crate and the feature.

Their locks are ours plus their own entries (`consumerFixtureLock`,
default.nix): no copy of our lock to keep in step.
