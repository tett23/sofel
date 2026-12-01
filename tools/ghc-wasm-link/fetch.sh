#!/bin/sh
# Fetch and install the GHC wasm toolchain of ghc-wasm.lock (ADR 0105):
# the GHC of the 9.10 flavour of ghc-wasm-meta, its wasi-sdk and
# libffi-wasm, each checked by its SHA-256. x86-64 Linux only, as for
# Golem's scripts/fetch-ghc-wasm.sh.
#
# Usage: tools/ghc-wasm-link/fetch.sh [LOCK [DEST]]
#   LOCK  default: ghc-wasm.lock next to this script
#   DEST  default: $SOFEL_GHC_WASM, or target/ghc-wasm at the repository root
#
# DEST/VERSION is a copy of LOCK; a DEST whose VERSION is LOCK is used as
# it is. After sourcing DEST/env, wasm32-wasi-ghc is on the PATH. The
# installation is that of setup.sh of ghc-wasm-meta for the 9.10 flavour,
# as Golem's script copies it, without cabal, Node, wasmtime and the rest
# that linking a program does not need.

set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../.." && pwd)
lock=${1:-$here/ghc-wasm.lock}
dest=${2:-${SOFEL_GHC_WASM:-$root/target/ghc-wasm}}

if cmp -s "$lock" "$dest/VERSION" 2>/dev/null; then
  exit 0
fi
case "$(uname -s)-$(uname -m)" in
  Linux-x86_64) ;;
  *)
    echo "fetch.sh: the GHC wasm toolchain runs on x86-64 Linux only, not $(uname -s)-$(uname -m)" >&2
    exit 1
    ;;
esac

tmp=$(mktemp -d "${TMPDIR:-/tmp}/sofel.XXXXXX")
trap 'rm -rf "$tmp"' EXIT

# fetch NAME FILE: the archive NAME of the lock, checked, as $tmp/FILE
fetch() {
  line=$(grep -v '^[[:space:]]*#' "$lock" | awk -v n="$1" '$1 == n { print; exit }')
  url=$(echo "$line" | awk '{ print $2 }')
  sum=$(echo "$line" | awk '{ print $3 }')
  if [ -z "$url" ] || [ -z "$sum" ]; then
    echo "fetch.sh: no $1 in $lock" >&2
    exit 1
  fi
  curl -fsSL --retry 5 --retry-all-errors -o "$tmp/$2" "$url"
  got=$(sha256sum "$tmp/$2" | awk '{ print $1 }')
  if [ "$got" != "$sum" ]; then
    echo "fetch.sh: SHA-256 mismatch for $url: expected $sum, got $got" >&2
    exit 1
  fi
  echo "fetch.sh: fetched $url (sha256 $sum)" >&2
}

fetch ghc ghc.tar.xz
fetch wasi-sdk wasi-sdk.tar.gz
fetch libffi-wasm libffi-wasm.zip

rm -rf "$dest"
mkdir -p "$dest/wasi-sdk" "$dest/wasm32-wasi-ghc" "$tmp/ghc" "$tmp/ffi"
tar -xzf "$tmp/wasi-sdk.tar.gz" -C "$dest/wasi-sdk" --no-same-owner --strip-components=1
(cd "$tmp/ffi" && unzip -q "$tmp/libffi-wasm.zip")
cp -R "$tmp/ffi/out/libffi-wasm/include/." "$dest/wasi-sdk/share/wasi-sysroot/include/wasm32-wasi"
cp -R "$tmp/ffi/out/libffi-wasm/lib/." "$dest/wasi-sdk/share/wasi-sysroot/lib/wasm32-wasi"

# The environment of setup.sh for the 9.10 flavour.
env=$dest/env
sdk=$dest/wasi-sdk/bin
cat >"$env" <<EOF
export PATH=$dest/wasm32-wasi-ghc/bin:$sdk:\$PATH
export AR=$sdk/llvm-ar
export CC=$sdk/wasm32-wasi-clang
export CC_FOR_BUILD=cc
export CXX=$sdk/wasm32-wasi-clang++
export LD=$sdk/wasm-ld
export NM=$sdk/llvm-nm
export OBJCOPY=$sdk/llvm-objcopy
export OBJDUMP=$sdk/llvm-objdump
export RANLIB=$sdk/llvm-ranlib
export SIZE=$sdk/llvm-size
export STRINGS=$sdk/llvm-strings
export STRIP=$sdk/llvm-strip
export LLC=/bin/false
export OPT=/bin/false
export CONF_CC_OPTS_STAGE2="-Wno-error=int-conversion -O3 -mcpu=lime1 -mreference-types -msimd128"
export CONF_CXX_OPTS_STAGE2="-fno-exceptions -Wno-error=int-conversion -O3 -mcpu=lime1 -mreference-types -msimd128"
export CONF_GCC_LINKER_OPTS_STAGE2="-Wl,--error-limit=0,--keep-section=ghc_wasm_jsffi,--keep-section=target_features,--stack-first,--strip-debug "
export CONF_CC_OPTS_STAGE1="-Wno-error=int-conversion -O3 -mcpu=lime1 -mreference-types -msimd128"
export CONF_CXX_OPTS_STAGE1="-fno-exceptions -Wno-error=int-conversion -O3 -mcpu=lime1 -mreference-types -msimd128"
export CONF_GCC_LINKER_OPTS_STAGE1="-Wl,--error-limit=0,--keep-section=ghc_wasm_jsffi,--keep-section=target_features,--stack-first,--strip-debug "
export CONFIGURE_ARGS="--host=x86_64-linux --target=wasm32-wasi --with-intree-gmp --with-system-libffi"
EOF

tar -xJf "$tmp/ghc.tar.xz" -C "$tmp/ghc" --no-same-owner --strip-components=1
if ! (cd "$tmp/ghc" && . "$env" &&
  # shellcheck disable=SC2086 # word splitting is intended
  ./configure $CONFIGURE_ARGS --prefix="$dest/wasm32-wasi-ghc" &&
  RelocatableBuild=YES make install) >"$tmp/ghc-install.log" 2>&1; then
  tail -n 50 "$tmp/ghc-install.log" >&2
  exit 1
fi
cp "$lock" "$dest/VERSION"
echo "fetch.sh: installed the GHC wasm toolchain in $dest" >&2
