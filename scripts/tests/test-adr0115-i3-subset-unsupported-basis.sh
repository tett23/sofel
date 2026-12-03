#!/bin/sh
# ADR 0115 I3: no row of crates/sofel-subset/unsupported.tsv has a basis
# beginning with `ADR 0022 deferred`, the deferral basis
# (scripts/check-subset-unsupported.sh).

set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
script=$root/scripts/check-subset-unsupported.sh
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

fail() {
  echo "ADR 0115 I3: $*" >&2
  exit 1
}

tsv=$root/crates/sofel-subset/unsupported.tsv
if tail -n +2 "$tsv" | cut -f4 | grep '^ADR 0022 deferred' >/dev/null; then
  fail "unsupported.tsv has a row with the deferral basis"
fi
sh "$script" >/dev/null || fail "check-subset-unsupported.sh rejects the repository's list"

# The same list with the first row's basis put back to ADR 0022 deferred.
mkdir -p "$tmp/crate"
cp -R "$root/crates/sofel-subset/src" "$tmp/crate/src"
awk 'BEGIN { FS = OFS = "\t" } NR == 2 { $4 = "ADR 0022 deferred: variable font instancing" } { print }' \
  "$tsv" >"$tmp/crate/unsupported.tsv"
if sh "$script" "$tmp/crate" >/dev/null 2>&1; then
  fail "a row with the deferral basis was accepted"
fi

echo "ADR 0115 I3: no row of unsupported.tsv has the deferral basis"
