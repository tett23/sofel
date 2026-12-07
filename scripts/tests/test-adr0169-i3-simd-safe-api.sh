#!/bin/sh
# ADR 0169 I3: no public function of sofel-simd is an `unsafe fn`.
#
# Reads the functions from rustdoc's JSON output, as scripts/public-api.sh
# does, for the host target. A function counts as public when rustdoc
# marks it `public`, even in a module that is not reachable. A crate made
# here with a `pub unsafe fn` shows that the check finds one.
# Needs cargo and jq.

set -eu

root=$(cd "$(dirname "$0")/../.." && pwd)
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

fail() {
  echo "FAIL: $*" >&2
  exit 1
}

# The public unsafe functions of the library of MANIFEST's package
# CRATE, one name per line, written to OUT.
unsafe_fns() {
  manifest=$1 crate=$2 out=$3
  target=$(cargo metadata --format-version 1 --no-deps --offline --manifest-path "$manifest" | jq -r .target_directory)
  RUSTC_BOOTSTRAP=1 cargo rustdoc --quiet --offline --manifest-path "$manifest" -p "$crate" --lib \
    -- -Z unstable-options --output-format json
  jq -r '.index[] | select(.crate_id == 0 and .visibility == "public")
    | select(.inner.function.header.is_unsafe == true) | .name' \
    "$target/doc/$(echo "$crate" | tr - _).json" >"$out"
}

mkdir -p "$tmp/probe/src"
cp "$root/rust-toolchain.toml" "$tmp/probe/"
printf '[package]\nname = "probe"\nversion = "0.0.0"\nedition = "2024"\n\n[workspace]\n' >"$tmp/probe/Cargo.toml"
printf '#![no_std]\n/// Safe.\npub fn safe() {}\n/// # Safety\n/// None.\npub unsafe fn exposed() {}\n#[allow(dead_code)]\nunsafe fn hidden() {}\n' \
  >"$tmp/probe/src/lib.rs"
unsafe_fns "$tmp/probe/Cargo.toml" probe "$tmp/probe.txt"
[ "$(cat "$tmp/probe.txt")" = exposed ] ||
  fail "ADR 0169 I3: the check did not find exactly the public unsafe fn: $(cat "$tmp/probe.txt")"

unsafe_fns "$root/Cargo.toml" sofel-simd "$tmp/simd.txt"
if [ -s "$tmp/simd.txt" ]; then
  fail "ADR 0169 I3: sofel-simd has public unsafe functions: $(tr '\n' ' ' <"$tmp/simd.txt")"
fi
echo "ADR 0169 I3: sofel-simd has no public unsafe fn"
