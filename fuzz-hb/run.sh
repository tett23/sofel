#!/bin/sh
# Root ADR 0205: run one differential fuzz target with the limits of
# fuzz/run.sh and the dictionary fuzz/dict/sfnt.dict, and with --seeds,
# with the seeds that fuzz-hb/build-seeds.sh builds for the target.
# Usage: fuzz-hb/run.sh [--seeds] <target> <seconds>
#
# HarfBuzz must be built first (sh fuzz-hb/build-c.sh). New inputs go to
# fuzz-hb/corpus/<target>, the first corpus directory; failing inputs go
# to fuzz-hb/artifacts/<target>.
set -eu

usage() {
    echo "usage: fuzz-hb/run.sh [--seeds] diff_subset|diff_shape <seconds>" >&2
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
    diff_subset | diff_shape) ;;
    *) usage ;;
esac
case $seconds in
    '' | *[!0-9]*) usage ;;
esac

here=$(cd "$(dirname "$0")" && pwd)
root=$(dirname "$here")

set --
if [ "$seeds" -eq 1 ]; then
    set -- "$(sh "$here/build-seeds.sh" "$target")"
fi

cd "$root"
mkdir -p "fuzz-hb/corpus/$target"
exec cargo +"$(cat fuzz/nightly.txt)" fuzz run --fuzz-dir fuzz-hb "$target" \
    "fuzz-hb/corpus/$target" "$@" -- \
    -dict=fuzz/dict/sfnt.dict \
    "-max_total_time=$seconds" -max_len=20000 \
    -timeout=10 -rss_limit_mb=2048 -malloc_limit_mb=256
