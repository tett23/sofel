#!/bin/sh
# Build the four reference tools cached by native conformance.
# Usage: sh scripts/build-ci-reference-tools.sh [TESTDATA [OUTPUT_ROOT]]
#        sh scripts/build-ci-reference-tools.sh --pins | --cache-inputs
set -eu

root=$(cd "$(dirname "$0")/.." && pwd)

reference_pins() {
    awk '
        $1 == "freetype" || $1 == "harfbuzz" {
            if (NF != 3 || ($1 in pins)) invalid = 1
            pins[$1] = $1 " " $2 " " $3
        }
        END {
            if (invalid || !("freetype" in pins) || !("harfbuzz" in pins)) exit 1
            print pins["freetype"]
            print pins["harfbuzz"]
        }
    ' "$root/testdata.lock"
}

cache_inputs() {
    cd "$root"
    LC_ALL=C
    export LC_ALL
    shasum -a 256 \
        scripts/build-ci-reference-tools.sh \
        tools/ft-dump/build.sh tools/ft-dump/ft-dump.c \
        tools/ft-dump/ftmodule.h tools/ft-dump/psrandom.c \
        tools/hb-dump/build.sh tools/hb-dump/hb-dump.cc \
        tools/variation-sample.h
    reference_pins
    uname -s -m
    printf '%s\n' "ImageOS=${ImageOS:-}" "ImageVersion=${ImageVersion:-}" \
        "CPATH=${CPATH:-}" "C_INCLUDE_PATH=${C_INCLUDE_PATH:-}" \
        "CPLUS_INCLUDE_PATH=${CPLUS_INCLUDE_PATH:-}" "LIBRARY_PATH=${LIBRARY_PATH:-}" \
        "SDKROOT=${SDKROOT:-}" "DEVELOPER_DIR=${DEVELOPER_DIR:-}" \
        "MACOSX_DEPLOYMENT_TARGET=${MACOSX_DEPLOYMENT_TARGET:-}"
    for compiler in "${CC:-cc}" "${CXX:-c++}"; do
        command -v "$compiler"
        "$compiler" --version
        "$compiler" -dumpmachine
    done
}

if [ "$#" -eq 1 ]; then
    case "$1" in
        --pins) reference_pins; exit ;;
        --cache-inputs) cache_inputs; exit ;;
    esac
fi
if [ "$#" -gt 2 ]; then
    echo 'usage: build-ci-reference-tools.sh [TESTDATA [OUTPUT_ROOT]]' >&2
    exit 2
fi

testdata=${1:-$root/target/testdata}
out=${2:-$root/target}

# The conformance variants use a single set of pinned sources and build flags.
export SOFEL_FT_PNG=0
sh "$root/tools/ft-dump/build.sh" "$testdata/freetype" "$out/ft-dump/ft-dump"
sh "$root/tools/ft-dump/build.sh" "$testdata/freetype" "$out/ft-dump/ft-dump-filtered" --filtered-lcd
SOFEL_HB_SRC="$testdata/harfbuzz" \
    sh "$root/tools/ft-dump/build.sh" "$testdata/freetype" "$out/ft-dump/ft-dump-harfbuzz" --harfbuzz
sh "$root/tools/hb-dump/build.sh" "$testdata/harfbuzz" "$out/hb-dump/hb-dump"
