#!/bin/sh
# Build HarfBuzz and the differential fuzz shim as static libraries from
# the source fetched by scripts/fetch-testdata.sh (root ADR 0205).
#
# Usage: fuzz-hb/build-c.sh [TARGET]
#   TARGET  a Rust target triple; default: this host (`rustc -vV`).
# Output: target/fuzz-hb-c/<TARGET>/lib{harfbuzz,fuzzhbshim}.a
# The C and C++ compilers are $CC and $CXX (default: cc and c++).
#
# The flags are those of tools/hb-dump/build.sh, with the experimental
# API, so that HarfBuzz behaves as the one the conformance tests compare
# with. HarfBuzz is not built with sanitizer or coverage instrumentation.

set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/.." && pwd)
target=${1:-$(rustc -vV | awk '/^host:/ { print $2 }')}
hb=$root/target/testdata/harfbuzz
out=$root/target/fuzz-hb-c/$target
obj=$out/obj
cc=${CC:-cc}
cxx=${CXX:-c++}

if [ ! -f "$hb/src/harfbuzz-subset.cc" ]; then
  echo "build-c.sh: $hb/src/harfbuzz-subset.cc is missing; run scripts/fetch-testdata.sh first" >&2
  exit 1
fi

flags="-O2 -DNDEBUG -DHB_EXPERIMENTAL_API -ffp-contract=off"

rm -rf "$obj"
mkdir -p "$obj"

# HarfBuzz with its subsetter: one translation unit of the upstream
# include list.
# shellcheck disable=SC2086 # $flags is a word list
"$cxx" $flags -std=c++11 -fno-exceptions -fno-rtti -fno-threadsafe-statics -w \
  -I "$hb/src" -c "$hb/src/harfbuzz-subset.cc" -o "$obj/harfbuzz.o"
# shellcheck disable=SC2086
"$cc" $flags -I "$hb/src" -c "$here/c/shim.c" -o "$obj/shim.o"

rm -f "$out/libharfbuzz.a" "$out/libfuzzhbshim.a"
ar rcs "$out/libharfbuzz.a" "$obj/harfbuzz.o"
ar rcs "$out/libfuzzhbshim.a" "$obj/shim.o"
echo "$out"
