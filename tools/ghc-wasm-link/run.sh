#!/bin/sh
# ADR 0105: build the static library of sofel-capi for wasm32-wasip1, link
# it with Main.hs by the GHC wasm toolchain of ghc-wasm.lock (fetch.sh),
# run the program with wasmtime, and compare its output with expected.txt.
#
#   I1: the link passes no library besides the static library, and neither
#       the setjmp library nor libc++/libc++abi is linked.
#   I2: the output is expected.txt.
#
# Environment: SOFEL_ROOT (default: the repository of this script),
# SOFEL_GHC_WASM (default: target/ghc-wasm there), WASMTIME (default
# wasmtime). Needs cargo and jq; x86-64 Linux only, as the toolchain.

set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=${SOFEL_ROOT:-$(cd "$here/../.." && pwd)}
toolchain=${SOFEL_GHC_WASM:-$root/target/ghc-wasm}
tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

sh "$here/fetch.sh" "$here/ghc-wasm.lock" "$toolchain"
# shellcheck disable=SC1091 # written by fetch.sh
. "$toolchain/env"

cargo build --quiet --release --manifest-path "$root/Cargo.toml" -p sofel-capi \
  --target wasm32-wasip1
dir=$(cargo metadata --format-version 1 --no-deps --manifest-path "$root/Cargo.toml" |
  jq -r .target_directory)
lib=$dir/wasm32-wasip1/release/libsofel_capi.a

# -v2 shows the command GHC links with, and -optl-v the wasm-ld command
# that clang runs.
if ! wasm32-wasi-ghc -O -v2 -optl-v -outputdir "$tmp/build" -o "$tmp/main.wasm" \
  "$here/Main.hs" "$lib" >"$tmp/link" 2>&1; then
  tail -n 50 "$tmp/link" >&2
  echo "run.sh: ADR 0105 I1: linking failed" >&2
  exit 1
fi
grep 'wasm-ld' "$tmp/link" | tail -n 1
if grep -E -e '(^|[ "])-l(setjmp|c\+\+|c\+\+abi)([ "]|$)' -e 'wasm-enable-sjlj|exception-handling' \
  "$tmp/link" >/dev/null; then
  cat "$tmp/link" >&2
  echo "run.sh: ADR 0105 I1: linking needs the setjmp library or C++" >&2
  exit 1
fi
echo "ok: ADR 0105 I1: linked without the setjmp library or C++"

if ! ${WASMTIME:-wasmtime} run "$tmp/main.wasm" >"$tmp/out"; then
  echo "run.sh: ADR 0105 I2: the program failed" >&2
  exit 1
fi
if ! diff -u "$here/expected.txt" "$tmp/out" >&2; then
  echo "run.sh: ADR 0105 I2: the output differs from expected.txt" >&2
  exit 1
fi
echo "ok: ADR 0105 I2: the output is expected.txt"
