#!/bin/sh
# Root ADR 0205: build the seeds of a differential fuzz target in
# fuzz-hb/seeds/<target>/ from the fonts of the seed directories of the
# font target of fuzz/run.sh, each with the target's prefix, keeping
# those of at most 20000 bytes (fuzz/run.sh's -max_len).
# Usage: fuzz-hb/build-seeds.sh <target>
#
# diff_subset: flags 0, no axis pinned, first glyph 0, 127 glyphs and 95
# characters (six bytes), then the font.
# diff_shape: the length of the font (two bytes, big-endian) and a 0 byte
# that is skipped, then the font, then the text "A" and a 0 byte (an
# empty feature part).
#
# The fonts come from target/testdata (sh scripts/fetch-testdata.sh), or
# from SOFEL_TESTDATA when it is set. The seeds are not committed.
set -eu

usage() {
    echo "usage: fuzz-hb/build-seeds.sh diff_subset|diff_shape" >&2
    exit 2
}

[ "$#" -eq 1 ] || usage
target=$1
case $target in
    diff_subset | diff_shape) ;;
    *) usage ;;
esac

here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")
testdata=${SOFEL_TESTDATA:-$root/target/testdata}
hb=$testdata/harfbuzz/test
out=$here/seeds/$target
max=20000

# The seed directories of the font target of fuzz/run.sh.
set -- "$hb/fuzzing/fonts" "$hb/api/fonts" \
    "$hb/shape/data/in-house/fonts" "$hb/subset/data/fonts"
for dir in "$@"; do
    if [ ! -d "$dir" ]; then
        echo "fuzz-hb/build-seeds.sh: no seed directory $dir (run sh scripts/fetch-testdata.sh)" >&2
        exit 1
    fi
done

# One byte, given as a number from 0 to 255.
byte() {
    # shellcheck disable=SC2059 # the format is the octal escape
    printf "\\$(printf %03o "$1")"
}

rm -rf "$out"
mkdir -p "$out"
count=0
find "$@" -type f | LC_ALL=C sort | while IFS= read -r font; do
    size=$(wc -c <"$font" | tr -d ' ')
    case $target in
        diff_subset) total=$((size + 6)) ;;
        diff_shape) total=$((size + 5)) ;;
    esac
    [ "$total" -le "$max" ] || continue
    count=$((count + 1))
    seed=$out/$(printf %05d "$count")
    case $target in
        diff_subset)
            {
                byte 0; byte 0; byte 0; byte 0; byte 127; byte 95
                cat "$font"
            } >"$seed"
            ;;
        diff_shape)
            {
                byte $((size / 256)); byte $((size % 256)); byte 0
                cat "$font"
                printf A
                byte 0
            } >"$seed"
            ;;
    esac
done
echo "$out"
