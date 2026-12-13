#!/bin/sh
# docs/adr/0184, 0186: run one fuzz target with the shared resource limits and
# the target's dictionary, and with --seeds, with the seed directories of
# the target. Usage: fuzz/run.sh [--seeds] <target> <seconds>
#
# New inputs go to fuzz/corpus/<target>, always the first corpus
# directory; the seed directories are only read. The seeds come from
# target/testdata (sh scripts/fetch-testdata.sh), or from SOFEL_TESTDATA
# when it is set, and from crates/sofel-bitmapfont/tests/data.
set -eu

usage() {
    echo "usage: fuzz/run.sh [--seeds] <target> <seconds>" >&2
    exit 2
}

seeds=0
if [ "${1-}" = "--seeds" ]; then
    seeds=1
    shift
fi
[ "$#" -eq 2 ] || usage
target=$1
seconds=$2
case $target in
    '' | *[!A-Za-z0-9_]*) usage ;;
esac
case $seconds in
    '' | *[!0-9]*) usage ;;
esac

fuzz=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$fuzz")
testdata=${SOFEL_TESTDATA:-$root/target/testdata}
cd "$fuzz"

# docs/adr/0184, 0203: the dictionary of each target.
case $target in
    bitmap_validators | bitmap_face) dict=dict/bitmap.dict ;;
    type1_validators | type1 | attach) dict=dict/type1.dict ;;
    container | deserialize | repack | png | svg | pfr | text) dict= ;;
    *) dict=dict/sfnt.dict ;;
esac

# docs/adr/0184, 0203, 0206: the seed directories of each target, passed whole.
hb=$testdata/harfbuzz/test
set --
if [ "$seeds" -eq 1 ]; then
    case $target in
        font | outline | hint | color | bitmap | rebuild)
            set -- "$hb/fuzzing/fonts" "$hb/api/fonts" \
                "$hb/shape/data/in-house/fonts" "$hb/subset/data/fonts"
            ;;
        bitmap_validators | bitmap_face)
            set -- "$root/crates/sofel-bitmapfont/tests/data"
            ;;
        face | validate)
            set -- "$hb/fuzzing/fonts" "$hb/api/fonts" \
                "$hb/shape/data/in-house/fonts" "$hb/subset/data/fonts" \
                "$root/crates/sofel-bitmapfont/tests/data"
            ;;
    esac
    for dir in "$@"; do
        if [ ! -d "$dir" ]; then
            echo "fuzz/run.sh: no seed directory $dir (run sh scripts/fetch-testdata.sh)" >&2
            exit 1
        fi
    done
fi

mkdir -p "corpus/$target"
if [ -n "$dict" ]; then
    set -- "$@" -- "-dict=$dict"
else
    set -- "$@" --
fi
exec cargo +"$(cat nightly.txt)" fuzz run "$target" "corpus/$target" "$@" \
    "-max_total_time=$seconds" -max_len=20000 \
    -timeout=10 -rss_limit_mb=2048 -malloc_limit_mb=256
