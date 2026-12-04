# SPDX-FileCopyrightText: 2026 Frederic Ruget <fred@atlant.is> (GitHub: @douzebis)
#
# SPDX-License-Identifier: MIT

# nix/consumer-guard.sh — sourced by mkConsumer's layers (nix/consumer.nix,
# spec 0526 S4), and by consumer-guard-clauses, which gives it recorded
# messages for cargo's.
#
#   consumer_guard <who> <args.json> <subcommand> [cargo arguments…]
#
# Runs `cargoWithProfile <subcommand> --message-format … <arguments>`,
# reads its messages with consumer-guard.jq (next to this file, path in
# CONSUMER_GUARD_JQ), and fails:
# - on a unit of ours compiled again (quick), naming it; what hakari can
#   see, mkConsumer's hakari check has caught before (spec 0530 S6);
# - on a package fetched from one of the consumer's URLs for our
#   repository, and on Cargo's warning that a [patch] was not used: our
#   crates would then come from git, compiled again;
# - on a run that found no unit fresh: it would not see one compiled again
#   (spec 0491 S4).
# <args.json> holds the jq arguments ($mode, $ours, $urls, $consumer,
# $locked). The consumer's executables are left in $TMPDIR/consumer-execs,
# one "<test> <package> <path>" per line, and every file its packages
# built in $TMPDIR/consumer-artifacts, one "<kinds> <package> <path>" per
# line (spec 0527 S1).
consumer_guard() {
  local who=$1 args=$2 sub=$3
  shift 3
  local verdicts="$TMPDIR/consumer-verdicts" stderr="$TMPDIR/consumer-stderr"
  local -a status
  set +e
  cargoWithProfile "$sub" --message-format json-render-diagnostics "$@" 2> "$stderr" \
    | jq -n -r \
        --argjson mode "$(jq '.mode' "$args")" \
        --argjson ours "$(jq '.ours' "$args")" \
        --argjson urls "$(jq '.urls' "$args")" \
        --argjson consumer "$(jq '.consumer' "$args")" \
        --argjson locked "$(jq '.locked' "$args")" \
        -f "$CONSUMER_GUARD_JQ" > "$verdicts"
  status=("${PIPESTATUS[@]}")
  set -e
  cat "$stderr" >&2
  grep '^exec ' "$verdicts" | cut -d' ' -f2- > "$TMPDIR/consumer-execs" || true
  grep '^artifact ' "$verdicts" | cut -d' ' -f2- > "$TMPDIR/consumer-artifacts" || true

  local last
  last=$(tail -n 1 "$verdicts")
  case $last in
    again\ *)
      local name version kinds
      read -r _ name version kinds _ <<< "$last"
      echo "$who compiled again $name $version ($kinds), which our workspace had" \
           "compiled (spec 0526 G1), and was stopped there. The unit check passed" \
           "(spec 0532 S2), so this is what cargo's unit graph does not hold: a" \
           "flag, an environment variable (a build input ours lacks?) or a source" \
           "path differing from our layers'." \
           "Rebuild with CARGO_LOG=cargo::core::compiler::fingerprint=info to see why." >&2
      return 1 ;;
    git\ *)
      echo "$who: ${last#git } comes from the consumer's URL for our repository," \
           "not from our members: a [patch] that no longer applies (spec 0526 S4)." >&2
      return 1 ;;
  esac
  if grep -E 'Patch `[^`]*` was not used' "$stderr" >&2; then
    echo "$who: a [patch] to our members was not used (spec 0526 S4): the crate" \
         "would come from git, compiled again." >&2
    return 1
  fi
  if [ "${status[0]}" -ne 0 ]; then
    return "${status[0]}"
  fi
  if [ "$last" = "fresh 0" ] || [ -z "$last" ]; then
    echo "$who: cargo reported no unit fresh, where ours must be (spec 0491 S4): its" \
         "messages are not what this guard reads any more, and it would not see a" \
         "compilation redone. Fix the guard (nix/consumer-guard.sh)." >&2
    return 1
  fi
}
