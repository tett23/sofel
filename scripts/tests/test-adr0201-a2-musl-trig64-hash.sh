#!/bin/sh
# Root ADR 0201 A2: the hash that tools/musl-trig64/build.sh's hash prints
# for musl's C sin, cos and tan equals MUSL_TRIG64_HASH in
# crates/sofel-geom/tests/trig_f64.rs, which the Rust functions must match
# (root ADR 0201 I2).

set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

fail() {
  echo "$1" >&2
  exit 1
}

sh "$root/tools/musl-trig64/build.sh" "$tmp/hash"
got=$("$tmp/hash")

want=$(sed -n 's/^const MUSL_TRIG64_HASH: u64 = 0x\([0-9a-f_]*\);$/\1/p' \
  "$root/crates/sofel-geom/tests/trig_f64.rs" | tr -d _)
[ -n "$want" ] || fail "ADR 0201 A2: MUSL_TRIG64_HASH not found in trig_f64.rs"
[ "$got" = "$want" ] ||
  fail "ADR 0201 A2: musl's C gives $got, trig_f64.rs expects $want"

# The table rows of trig_f64.rs are hash --table's output.
"$tmp/hash" --table >"$tmp/table"
[ "$(wc -l <"$tmp/table")" -eq 20 ] ||
  fail "ADR 0201 A2: hash --table printed $(wc -l <"$tmp/table") rows, not 20"

echo "ADR 0201 A2: musl trig64 hash $got"
