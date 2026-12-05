#!/bin/sh
# Build all conformance test artifacts, then run at most JOBS at a time
# for the root ADR 0129 trial. Requires cargo, jq and xargs.
# Usage: sh scripts/run-conformance-trial.sh JOBS ORDER SHARD RESULTS_DIR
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
  all|heavy|rest) ;;
  *) echo 'test-conformance.sh: shard must be all, heavy or rest' >&2; exit 2 ;;
esac
out=${4:?missing absolute results directory}
case "$out" in /*) ;; *) echo 'conformance trial: results path must be absolute' >&2; exit 2 ;; esac
mkdir -p "$out/tests"
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel-conformance-run.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

# Cargo's artifact messages identify exactly this build's executables;
# globbing target/ would also pick up stale binaries from earlier builds.
cargo test --release -p sofel-conformance --no-run --message-format=json >"$tmp/build.json"
# Use Cargo target names, independent of the executable path or its hash.
jq -js --arg order "$order" --arg shard "$shard" '
  ["autohint", "cff_hint", "ft_charmap_lookup"] as $heavy
  | map(select(.reason == "compiler-artifact" and .profile.test and .executable != null))
  | if length == 0 then
      "test-conformance.sh: Cargo emitted no test executables\n" | halt_error(1)
    else . end
  | (map(.target.name)) as $names
  | if any($names[]; type != "string" or (test("^[A-Za-z0-9_-]+$") | not)) then
      "conformance trial: invalid Cargo target name\n" | halt_error(1)
    elif ($names | unique | length) != ($names | length) then
      "conformance trial: duplicate Cargo target name\n" | halt_error(1)
    elif any($heavy[]; . as $name | ($names | index($name)) == null) then
      "conformance trial: at least one specified Cargo target is missing\n" | halt_error(1)
    else . end
  | to_entries
  | if $order == "priority" then
      sort_by(
        (.value.target.name as $name
          | $heavy | index($name) // length),
        .key
      )
    else . end
  | .[]
  | select($shard == "all" or (
      .value.target.name as $name
      | ($heavy | index($name) != null) == ($shard == "heavy")
    ))
  | .value.target.name, "\u0000", .value.executable, "\u0000"
' "$tmp/build.json" >"$tmp/tests"
# Each executable gets one libtest thread so the outer process limit
# does not multiply libtest's default parallelism. Tests that explicitly
# spawn threads keep that behaviour, as in cargo test.
# Cargo runs test binaries from their package directory.
cd "$root/crates/sofel-conformance"
if [ -s "$tmp/tests" ]; then
  xargs -0 -n 2 -P "$jobs" sh -c '
    log=$1/tests/$2.log
    status=0
    "$3" --nocapture --test-threads=1 >"$log" 2>&1 || status=$?
    printf "\n=== conformance target %s (exit %s) ===\n" "$2" "$status"
    cat "$log"
    exit "$status"
  ' sh "$out" <"$tmp/tests"
fi
# --no-run does not emit doctest executables. Run them only once when split.
if [ "$shard" != heavy ]; then
  status=0
  cargo test --release -p sofel-conformance --doc >"$out/tests/doctests.log" 2>&1 || status=$?
  cat "$out/tests/doctests.log"
  exit "$status"
fi
