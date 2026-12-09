#!/bin/sh
# Build all conformance test artifacts, then run at most JOBS at a time
# (ADR 0033). The CI job can select its shard (ADR 0129, ADR 0199).
# Requires cargo, jq and xargs (as on both CI runners).
# Usage: sh scripts/test-conformance.sh [JOBS] [cargo|priority] [all|heavy|heavy-1|heavy-2|rest]
# Defaults: 2 cargo all.
# heavy-1 and heavy-2 run each test of the heavy executables as its own
# process, split by scripts/conformance-heavy-shards.txt (or the file in
# SOFEL_CONFORMANCE_HEAVY_SHARDS); heavy-2 also runs the unlisted tests.
set -eu
root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
jobs=${1-2}
case "$jobs" in
  ''|*[!0-9]*) echo 'test-conformance.sh: JOBS must be a positive integer' >&2; exit 2 ;;
esac
case "$jobs" in
  *[1-9]*) ;;
  *) echo 'test-conformance.sh: JOBS must be a positive integer' >&2; exit 2 ;;
esac
order=${2-cargo}
case "$order" in
  cargo|priority) ;;
  *) echo 'test-conformance.sh: order must be cargo or priority' >&2; exit 2 ;;
esac
shard=${3-all}
case "$shard" in
  all|heavy|heavy-1|heavy-2|rest) ;;
  *) echo 'test-conformance.sh: shard must be all, heavy, heavy-1, heavy-2 or rest' >&2; exit 2 ;;
esac
table=${SOFEL_CONFORMANCE_HEAVY_SHARDS:-$root/scripts/conformance-heavy-shards.txt}
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel-conformance-run.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

# Cargo's artifact messages identify exactly this build's executables;
# globbing target/ would also pick up stale binaries from earlier builds.
cargo test --release -p sofel-conformance --no-run --message-format=json >"$tmp/build.json"
# Use Cargo target names, independent of the executable path or its hash.
# heavy-1 and heavy-2 select the heavy executables as "name<TAB>path" lines.
jq -js --arg order "$order" --arg shard "$shard" '
  ["autohint", "cff_hint", "ft_charmap_lookup"] as $heavy
  | ($shard | startswith("heavy-")) as $split
  | map(select(.reason == "compiler-artifact" and .profile.test and .executable != null))
  | if length == 0 then
      "test-conformance.sh: Cargo emitted no test executables\n" | halt_error(1)
    else . end
  | if $shard == "all" then . else
      map(.target.name) as $names
      | if any($names[]; type != "string" or (test("^[A-Za-z0-9_-]+$") | not)) then
          "test-conformance.sh: invalid Cargo target name\n" | halt_error(1)
        elif ($names | unique | length) != ($names | length) then
          "test-conformance.sh: duplicate Cargo target name\n" | halt_error(1)
        elif any($heavy[]; . as $name | ($names | index($name)) == null) then
          "test-conformance.sh: at least one required heavy Cargo target is missing\n" | halt_error(1)
        else . end
    end
  | to_entries
  | if $order == "priority" then
      sort_by(
        (.value.target.name as $name | $heavy | index($name) // length),
        .key
      )
    else . end
  | .[]
  | select($shard == "all" or (
      .value.target.name as $name
      | ($heavy | index($name) != null) == ($shard == "heavy" or $split)
    ))
  | if $split then
      if (.value.executable | test("[\t\n]")) then
        "test-conformance.sh: tab or newline in a test executable path\n" | halt_error(1)
      else .value.target.name, "\t", .value.executable, "\n" end
    else .value.executable, "\u0000" end
' "$tmp/build.json" >"$tmp/tests"
# Cargo runs test binaries from their package directory.
cd "$root/crates/sofel-conformance"
case "$shard" in
  heavy-1|heavy-2)
    # ADR 0199: rows "<heavy-1|heavy-2> <target> <test>"; # starts a comment.
    awk '
      /^[[:space:]]*(#|$)/ { next }
      NF != 3 || ($1 != "heavy-1" && $1 != "heavy-2") ||
      ($2 != "autohint" && $2 != "cff_hint" && $2 != "ft_charmap_lookup") {
        print "test-conformance.sh: invalid row in " FILENAME ": " $0 > "/dev/stderr"; bad = 1; next
      }
      ($2 SUBSEP $3) in seen {
        print "test-conformance.sh: duplicate row in " FILENAME ": " $2 " " $3 > "/dev/stderr"; bad = 1; next
      }
      { seen[$2, $3] = 1; print $1 "\t" $2 "\t" $3 }
      END { exit bad }
    ' "$table" >"$tmp/table"
    tab=$(printf '\t')
    : >"$tmp/listed"
    while IFS=$tab read -r name exe; do
      "$exe" --list --format terse >"$tmp/list"
      sed -n 's/: test$//p' "$tmp/list" | while IFS= read -r test; do
        printf '%s\t%s\t%s\n' "$name" "$test" "$exe"
      done >>"$tmp/listed"
    done <"$tmp/tests"
    # Keep the listing order; tests missing from the table go to heavy-2.
    awk -F '\t' -v shard="$shard" '
      NR == FNR { assigned[$2, $3] = $1; next }
      {
        to = assigned[$1, $2]
        if (to == "") {
          to = "heavy-2"
          if (shard == "heavy-2") print "test-conformance.sh: not in the shard table, running in heavy-2: " $1 " " $2 > "/dev/stderr"
        }
        if (to == shard) printf "%s%c%s%c", $3, 0, $2, 0
      }
    ' "$tmp/table" "$tmp/listed" >"$tmp/queue"
    # One process per test, each with one libtest thread (ADR 0121 I3 and
    # ADR 0033 I1, I3 as supplemented by ADR 0199).
    if [ -s "$tmp/queue" ]; then
      xargs -0 -n 2 -P "$jobs" sh -c '"$1" "$2" --exact --nocapture --test-threads=1' sh <"$tmp/queue"
    fi
    ;;
  *)
    # Each executable gets one libtest thread so the outer process limit
    # does not multiply libtest's default parallelism. Tests that explicitly
    # spawn threads keep that behaviour, as in cargo test.
    if [ -s "$tmp/tests" ]; then
      xargs -0 -n 1 -P "$jobs" sh -c '"$1" --nocapture --test-threads=1' sh <"$tmp/tests"
    fi
    ;;
esac
# --no-run does not emit doctest executables. Run them once on each OS,
# in the rest shard (ADR 0199 I5).
case "$shard" in
  all|rest) cargo test --release -p sofel-conformance --doc ;;
esac
