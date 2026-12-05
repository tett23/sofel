#!/bin/sh
# Build all conformance test artifacts, then run at most JOBS at a time
# (ADR 0033). Requires cargo, jq and xargs (as on both CI runners).
# Usage: sh scripts/test-conformance.sh [JOBS] [cargo|priority] [all|heavy|rest].
# Defaults: 2 cargo all.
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
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel-conformance-run.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

# Cargo's artifact messages identify exactly this build's executables;
# globbing target/ would also pick up stale binaries from earlier builds.
cargo test --release -p sofel-conformance --no-run --message-format=json >"$tmp/build.json"
# Use Cargo target names, independent of the executable path or its hash.
jq -js --arg order "$order" --arg shard "$shard" '
  ["autohint", "cff_hint", "ft_charmap_lookup"] as $heavy
  | map(select(.reason == "compiler-artifact" and .profile.test and .executable != null))
  | if $shard != "all" and ($heavy - map(.target.name) | length) != 0 then
      error("test-conformance.sh: a required heavy test target is missing")
    else . end
  | to_entries
  | if $order == "priority" then
      sort_by(
        (.value.target.name as $name
          | $heavy | index($name) // ($heavy | length)),
        .key
      )
    else . end
  | .[].value
  | select(
      .target.name as $name | ($heavy | index($name)) as $heavy_index
      | $shard == "all" or ($shard == "heavy") == ($heavy_index != null)
    )
  | .target.name, "\u0000", .executable, "\u0000"
' "$tmp/build.json" >"$tmp/tests"
if [ ! -s "$tmp/tests" ]; then
  echo 'test-conformance.sh: Cargo emitted no test executables' >&2
  exit 1
fi
# Each executable gets one libtest thread so the outer process limit
# does not multiply libtest's default parallelism. Tests that explicitly
# spawn threads keep that behaviour, as in cargo test.
# Cargo runs test binaries from their package directory.
cd "$root/crates/sofel-conformance"
xargs -0 -n 2 -P "$jobs" sh -c '
  if [ -z "${SOFEL_CONFORMANCE_LOG_DIR:-}" ]; then
    exec "$2" --nocapture --test-threads=1
  fi
  log=$SOFEL_CONFORMANCE_LOG_DIR/$1
  status=0
  "$2" --nocapture --test-threads=1 >"$log" 2>&1 || status=$?
  cat "$log" || exit
  exit "$status"
' sh <"$tmp/tests"
# --no-run does not emit doctest executables. The rest job owns them.
if [ "$shard" != heavy ]; then
  cargo test --release -p sofel-conformance --doc
fi
