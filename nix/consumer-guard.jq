# nix/consumer-guard.jq — reads the JSON messages of a cargo run in a
# consumer's build on our workspace (spec 0526 S4), and prints, as it goes:
#
#   exec <test> <package> <path>   an executable of the consumer's
#   artifact <kinds> <package> <path>
#                                  a file the consumer's packages built
#                                  (spec 0527 S1, S2): <kinds> their crate
#                                  types, comma-separated
#   cause <name> <version> <features>
#                                  the first unit of a crate we lock
#                                  compiled again: what made ours compile
#                                  again, most likely (quick only)
#   again <name> <version> <kinds> <features>
#                                  a unit of ours compiled again (quick
#                                  only): the last line
#   git <package id>               a package fetched from one of the
#                                  consumer's URLs for our repository: a
#                                  [patch] that no longer applies; the
#                                  last line
#   fresh <count>                  the end of the run, with the number of
#                                  units found fresh
#
# Arguments (--argjson): $mode ("quick" or "release"), $ours (our crate
# names), $urls (the consumer's URLs for our repository), $consumer (its
# package names), $locked ("name@version" of every package in our lock).

# A package id's name and version, in Cargo's three spellings:
# "<url>#<name>@<version>", or "<url>#<version>" where the name is the
# url's last segment.
def pname:
  (.package_id | split("#")) as $p
  | if ($p[1] // "" | contains("@")) then ($p[1] | split("@")[0])
    else ($p[0] | sub("\\?.*$"; "") | split("/") | last | sub("\\.git$"; ""))
    end;
def pversion:
  (.package_id | split("#")[1] // "") | if contains("@") then split("@")[1] else . end;
def fromours: . as $m | any($urls[]; . as $u | $m.package_id | startswith("git+" + $u));
def member($list; $x): any($list[]; . == $x);

label $stop
| foreach ((inputs | select(.reason == "compiler-artifact")), null) as $m (
    {fresh: 0, cause: false, stop: false, out: []};
    .out = []
    | if $m == null then .out = ["fresh \(.fresh)"]
      else
        ($m | pname) as $n | ($m | pversion) as $v
        | (if $m.fresh then .fresh += 1 else . end)
        | if ($m | fromours) then
            .out += ["git \($m.package_id)"] | .stop = true
          elif ($m.fresh | not) and $mode == "quick" and member($ours; $n) then
            .out += ["again \($n) \($v) \($m.target.kind | join(",")) \($m.features | tojson)"]
            | .stop = true
          elif ($m.fresh | not) and $mode == "quick" and (.cause | not)
               and member($locked; "\($n)@\($v)") and (member($consumer; $n) | not) then
            .out += ["cause \($n) \($v) \($m.features | tojson)"] | .cause = true
          else . end
        | if member($consumer; $n) and $m.executable != null and (.stop | not) then
            .out += ["exec \($m.profile.test) \($n) \($m.executable)"]
          else . end
        | if member($consumer; $n) and (.stop | not) then
            .out += [$m.filenames[] | "artifact \($m.target.crate_types | join(",")) \($n) \(.)"]
          else . end
      end;
    (.out[]), (if .stop then break $stop else empty end))
