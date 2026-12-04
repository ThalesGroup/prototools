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
# - on a unit of ours compiled again (quick), naming it and the likely
#   cause: the first crate of our lock compiled again, with its features
#   here and in the layers below, which name the missing stub line (S5);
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
      local name version kinds features
      read -r _ name version kinds features <<< "$last"
      echo "$who compiled again $name $version ($kinds), which our workspace" \
           "had compiled (spec 0526 G1), and was stopped there." >&2
      local cause
      cause=$(grep -m1 '^cause ' "$verdicts" || true)
      if [ -n "$cause" ]; then
        local cname cversion cfeatures
        read -r _ cname cversion cfeatures <<< "$cause"
        echo "Likely cause: $cname $cversion, compiled again first, here with the features" >&2
        echo "  $cfeatures" >&2
        echo "and in the layers below with:" >&2
        consumer_guard_features "$cname" "$cfeatures" >&2
        echo "A feature line on $cname in consumer-features/Cargo.toml (spec 0526 S5)," \
             "asked of oss-prototools by note, would have our build compile it alike." >&2
      else
        echo "No crate of our lock was compiled again before it: its flags or environment" \
             "differ from our layers'. Rebuild with" \
             "CARGO_LOG=cargo::core::compiler::fingerprint=info to see why." >&2
      fi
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

# The feature sets <name>'s units were compiled with, as the fingerprints
# in the target directory record them, the one given (this run's) left out.
consumer_guard_features() {
  local name=$1 ours=$2 target=${CARGO_TARGET_DIR:-target}
  find "$target" -path "*/.fingerprint/$name-*" -name '*.json' -print0 2> /dev/null \
    | xargs -0 -r jq -c '.features | fromjson? // empty' 2> /dev/null \
    | sort -u | grep -vxF "$ours" | sed 's/^/  /' || true
}
