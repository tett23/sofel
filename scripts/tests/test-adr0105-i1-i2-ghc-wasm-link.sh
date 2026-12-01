#!/bin/sh
# ADR 0105 I1: a copy of tools/ghc-wasm-link/run.sh that links without the
# static library of sofel-capi fails at the link.
# ADR 0105 I2: a copy whose expected.txt has one value changed fails at the
# comparison.
#
# Both copies need the GHC wasm toolchain (tools/ghc-wasm-link/fetch.sh),
# which runs on x86-64 Linux only. Without it the test is skipped, unless
# SOFEL_REQUIRE_GHC_WASM is set, as in the CI job of ADR 0105.

set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
src=$root/tools/ghc-wasm-link
toolchain=${SOFEL_GHC_WASM:-$root/target/ghc-wasm}
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

fail() {
  echo "$1" >&2
  exit 1
}

if ! cmp -s "$toolchain/VERSION" "$src/ghc-wasm.lock" 2>/dev/null; then
  [ -z "${SOFEL_REQUIRE_GHC_WASM:-}" ] ||
    fail "ADR 0105 I1, I2: no GHC wasm toolchain of ghc-wasm.lock in $toolchain"
  echo "skipped: no GHC wasm toolchain in $toolchain (tools/ghc-wasm-link/fetch.sh)" >&2
  exit 0
fi

# copy NAME: a copy of tools/ghc-wasm-link in $tmp/NAME
copy() {
  cp -R "$src" "$tmp/$1"
}

# run NAME: runs the copy NAME on this repository and its toolchain; fails
# when the copy passes.
run() {
  if SOFEL_ROOT=$root SOFEL_GHC_WASM=$toolchain sh "$tmp/$1/run.sh" \
    >"$tmp/$1.out" 2>"$tmp/$1.err"; then
    cat "$tmp/$1.err" >&2
    return 1
  fi
}

copy nolib
sed 's/ "\$lib" >/ >/' "$src/run.sh" >"$tmp/nolib/run.sh"
cmp -s "$src/run.sh" "$tmp/nolib/run.sh" &&
  fail "ADR 0105 I1: the copy of run.sh still passes the library"
run nolib || fail "ADR 0105 I1: linking without the library of sofel-capi passed"
grep -F 'ADR 0105 I1: linking failed' "$tmp/nolib.err" >/dev/null ||
  fail "ADR 0105 I1: the copy without the library failed elsewhere than at the link"

copy changed
sed '2s/ 1000$/ 1001/' "$src/expected.txt" >"$tmp/changed/expected.txt"
cmp -s "$src/expected.txt" "$tmp/changed/expected.txt" &&
  fail "ADR 0105 I2: the copy of expected.txt is unchanged"
run changed || fail "ADR 0105 I2: a changed expected value passed"
grep -F 'ADR 0105 I2: the output differs from expected.txt' "$tmp/changed.err" >/dev/null ||
  fail "ADR 0105 I2: the copy with a changed value failed elsewhere than at the comparison"

echo "ADR 0105 I1, I2: ok, run.sh fails without the library and on a changed value"
