#!/usr/bin/env bash

# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

# tests/consumer/lock-cases.sh — spec 0533's cases, on the fixture registry,
# offline. Run by the consumer-lock-cases check, and by hand:
#
#   tests/consumer/lock-cases.sh <nix/consumer-lock.py> <registry dir> <work dir>
#
# A fixture workspace, `us`, plays our part: us-core depends on fixture-a,
# fixture-f, fixture-g 1.0, fixture-h 0.9 and 0.10 (two versions whose
# order as text is not cargo's, spec 0546), and fixture-i without its
# `extra` feature; its lock is made against the registry's
# older versions only, as a real lock outlives newer releases. Each case
# adds a consumer crate to an overlay of it.
set -euo pipefail
tool=$1 registry=$2 work=$3
export CARGO_NET_OFFLINE=true CARGO_HOME=$work/cargo-home
mkdir -p "$work"
fail() { echo "lock-cases: $*" >&2; exit 1; }

source_config() {
  mkdir -p "$1/.cargo"
  printf '[source.crates-io]\nreplace-with = "fixtures"\n[source.fixtures]\ndirectory = "%s"\n' "$2" \
    > "$1/.cargo/config.toml"
}

# Our part: the fixture workspace and its lock, on the older versions.
us=$work/us
mkdir -p "$us/us-core/src" "$work/old"
for c in fixture-a-1.0.0 fixture-f-1.0.0 fixture-g-1.0.0 fixture-h-0.9.0 fixture-h-0.10.0 \
    fixture-i-1.0.0 fixture-j-1.0.0; do
  cp -r "$registry/$c" "$work/old/"
done
printf '[workspace]\nresolver = "2"\nmembers = [\n    "us-core",\n]\n' > "$us/Cargo.toml"
printf '[package]\nname = "us-core"\nversion = "0.1.0"\nedition = "2021"\n\n[dependencies]\nfixture-a = "1.0"\nfixture-f = "1.0"\nfixture-g = "1.0"\nfixture-h = "0.9"\nfixture-h10 = { package = "fixture-h", version = "0.10" }\nfixture-i = "1.0"\n' \
  > "$us/us-core/Cargo.toml"
: > "$us/us-core/src/lib.rs"
source_config "$us" "$work/old"
(cd "$us" && cargo generate-lockfile --offline -q)
source_config "$us" "$registry"
our_lock=$work/ours.lock
cp "$us/Cargo.lock" "$our_lock"

# An overlay of `us` with a consumer crate depending on $2 (TOML lines).
overlay() {
  local o=$work/$1
  rm -rf "$o"
  cp -r "$us" "$o"
  mkdir -p "$o/consumers/x/src"
  sed -i 's|members = \[|members = [\n    "consumers/x",|' "$o/Cargo.toml"
  printf '[package]\nname = "consumer-x"\nversion = "0.1.0"\nedition = "2021"\n\n[dependencies]\n%b' "$2" \
    > "$o/consumers/x/Cargo.toml"
  : > "$o/consumers/x/src/lib.rs"
  echo "$o"
}
version_of() { awk -v n="$2" '$0 == "name = \""n"\"" { getline; gsub(/"/, "", $3); print $3 }' "$1"; }

# 1. A whim refused: fixture-b 1.1.0 needs fixture-a 1.1, fixture-b 1.0.0 doesn't.
o=$(overlay whim 'fixture-b = "1"\n')
python3 -I "$tool" consumer "$our_lock" "$o" "$work/whim.lock" > "$work/whim.out" \
  || fail "whim: consumerLock failed"
[ "$(version_of "$work/whim.lock" fixture-a)" = 1.0.0 ] || fail "whim: fixture-a moved"
grep -qF "held back: fixture-b 1.0.0 (1.1.0" "$work/whim.out" || fail "whim: held-back fixture-b not reported"

# 2. A necessary move: every fixture-c needs fixture-a 1.1.
o=$(overlay necessary 'fixture-c = "1"\n')
status=0
python3 -I "$tool" consumer "$our_lock" "$o" "$work/necessary.lock" 2> "$work/necessary.err" || status=$?
[ "$status" = 2 ] || fail "necessary: consumerLock exited $status, not 2"
grep -qF "Reach out to oss-prototools" "$work/necessary.err" || fail "necessary: no reach-out"
grep -qF fixture-a "$work/necessary.err" || fail "necessary: fixture-a not named"
python3 -I "$tool" joint "$our_lock" "$o" "$us" "$work/necessary-joint" > "$work/joint.out" \
  || fail "necessary: jointLock failed"
[ "$(cat "$work/necessary-joint/moved.txt")" = "fixture-a 1.0.0 -> 1.1.0" ] \
  || fail "necessary: moved set: $(cat "$work/necessary-joint/moved.txt")"
[ "$(version_of "$work/necessary-joint/ours.lock" fixture-f)" = 1.0.0 ] || fail "necessary: fixture-f moved"
! grep -q consumer-x "$work/necessary-joint/ours.lock" || fail "necessary: our part names the consumer's crate"

# 3. The consumer's own conflict: fixture-e needs fixture-d =1.1.0, the consumer =1.0.0.
o=$(overlay own 'fixture-d = "=1.0.0"\nfixture-e = "1"\n')
status=0
python3 -I "$tool" consumer "$our_lock" "$o" "$work/own.lock" 2> "$work/own.err" || status=$?
[ "$status" = 3 ] || fail "own conflict: consumerLock exited $status, not 3"
! grep -qF "Reach out" "$work/own.err" || fail "own conflict: blamed on us"

# 4. A second version of a crate ours holds once.
o=$(overlay second 'fixture-g = "2"\n')
python3 -I "$tool" consumer "$our_lock" "$o" "$work/second.lock" > /dev/null \
  || fail "second version: consumerLock failed"
awk '/^name = "us-core"$/ { p = 1 } p && /fixture-g/ { print; exit }' "$work/second.lock" \
  | grep -qF '"fixture-g 1.0.0"' || fail "second version: our edge not written with its version"

# 5. The pin-back pass: fixture-a and fixture-f unpinned where fixture-a suffices.
o=$(overlay pinback 'fixture-c = "1"\n')
python3 -I "$tool" joint "$our_lock" "$o" "$us" "$work/pinback" --start-unpinned fixture-a,fixture-f \
  > "$work/pinback.out" || fail "pin-back: jointLock failed"
grep -qF "fixture-f pinned back" "$work/pinback.out" || fail "pin-back: fixture-f not pinned back"
[ "$(cat "$work/pinback/moved.txt")" = "fixture-a 1.0.0 -> 1.1.0" ] || fail "pin-back: moved set"

# 6. Spec 0546: our two fixture-h, written in cargo's order (0.9.0 first),
#    so that the --locked check passes.
grep -n '^version = "0\.\(9\|10\)\.0"$' "$work/second.lock" | head -2 | cut -d'"' -f2 | tr '\n' ' ' \
  | grep -qx '0.9.0 0.10.0 ' || fail "order: fixture-h's entries not in cargo's order"

# 7. Spec 0546: the consumer turns on fixture-i's `extra`, which gives our
#    fixture-i an edge to fixture-j: kept, reported, the lock written.
o=$(overlay feature 'fixture-i = { version = "1", features = ["extra"] }\n')
python3 -I "$tool" consumer "$our_lock" "$o" "$work/feature.lock" > "$work/feature.out" \
  || fail "feature: consumerLock failed"
grep -qF "your features give our fixture-i 1.0.0 -> fixture-j 1.0.0" "$work/feature.out" \
  || fail "feature: the gained edge not reported"
awk '/^name = "fixture-i"$/ { p = 1 } p && /fixture-j/ { print; exit }' "$work/feature.lock" \
  | grep -qF '"fixture-j"' || fail "feature: the gained edge not in the lock"

echo "lock-cases: all seven cases pass"
