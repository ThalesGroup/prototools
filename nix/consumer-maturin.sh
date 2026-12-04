# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

# nix/consumer-maturin.sh — sourced by mkExtension's build phase (spec 0527
# S1), after the guard's run, and by consumer-maturin-check, which gives
# consumerMaturinCheck recorded logs. Runs in the source root.
#
#   consumerMaturin [maturin build arguments…]
#       our maturin, with our arguments ($CONSUMER_MATURIN_ARGS: the
#       profile, --offline --locked, our Python), so that a consumer
#       passes no --release; PYO3_ENVIRONMENT_SIGNATURE (spec 0477) is in
#       the environment.
#   consumerMaturinCheck <log> <crate>…
#       fails when maturin's log shows a crate compiled other than the
#       named ones, naming it, and when it shows nothing compiled at all (a
#       maturin whose output changed would make it blind). A crate of ours
#       among the names is refused. In release (spec 0527 S4), reports
#       and fails nothing.
# Reads $CONSUMER_GUARD_ARGS (the guard's JSON arguments: mode, ours).

consumerMaturin() {
  local -a ours
  read -r -a ours <<< "$CONSUMER_MATURIN_ARGS"
  env -u _PYTHON_HOST_PLATFORM maturin build "${ours[@]}" "$@"
}

consumerMaturinCheck() {
  local log=$1 mode compiled name
  shift
  mode=$(jq -r '.mode' "$CONSUMER_GUARD_ARGS")
  for name in "$@"; do
    if jq -e --arg n "$name" 'any(.ours[]; . == $n)' "$CONSUMER_GUARD_ARGS" > /dev/null; then
      echo "consumerMaturinCheck: $name is a crate of ours, which maturin must not compile (spec 0527 S1)" >&2
      return 1
    fi
  done
  # The crates maturin's cargo compiled, its colors taken out.
  compiled=$(sed 's/\x1b\[[0-9;]*m//g' "$log" | awk '$1 == "Compiling" { print $2 }' | sort -u)
  if [ -z "$compiled" ]; then
    echo "consumerMaturinCheck: maturin's log shows nothing compiled, its own crate included:" \
         "its output is not what this check reads any more, and it would not see a crate" \
         "compiled again (spec 0527 S1). Fix the check (nix/consumer-maturin.sh)." >&2
    [ "$mode" = quick ] && return 1
    return 0
  fi
  local again=() c
  for c in $compiled; do
    case " $* " in *" $c "*) ;; *) again+=("$c") ;; esac
  done
  if [ ${#again[@]} -gt 0 ]; then
    echo "consumerMaturinCheck: maturin compiled ${again[*]} again, beside ${*:-nothing named}:" \
         "its resolution differs from our layers' (spec 0527 S3)." >&2
    [ "$mode" = quick ] && return 1
  fi
  return 0
}
