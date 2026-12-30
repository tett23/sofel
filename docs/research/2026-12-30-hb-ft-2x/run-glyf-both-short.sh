#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/../../.." && pwd)
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
base=$root/.worktrees/hb-ft-2x-native-empty-glyph-zone
trial=$root/.worktrees/hb-ft-2x-glyf-both-short-trial
testdata=$base/target/testdata
base_bin=$base/target/adr0320-release/release/sofel-bench
trial_bin=$trial/target/adr0334-release/release/sofel-bench

root_adr0334_i4_manifest() {
    for font in \
        harfbuzz/perf/fonts/Roboto-Regular.ttf \
        harfbuzz/test/subset/data/fonts/Comfortaa-Regular-new.ttf \
        harfbuzz/perf/fonts/NotoNastaliqUrdu-Regular.ttf \
        harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf \
        harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf; do
        shasum -a 256 "$testdata/$font"
    done
    for file in bench/src/main.rs bench/src/ffi.rs bench/c/shim.c \
        bench/src/variation.rs bench/src/variation_deltas.rs; do
        cmp "$base/$file" "$trial/$file"
        shasum -a 256 "$base/$file" "$trial/$file"
    done
    shasum -a 256 "$base/crates/sofel-outline/src/lib.rs" \
        "$trial/crates/sofel-outline/src/lib.rs"
    shasum -a 256 "$base/crates/sofel-outline/src/tt_hint.rs" \
        "$trial/crates/sofel-outline/src/tt_hint.rs"
    shasum -a 256 "$base/crates/sofel-read/src/glyf.rs" \
        "$trial/crates/sofel-read/src/glyf.rs"
    for library in freetype harfbuzz benchshim; do
        left=$base/target/bench-c/aarch64-apple-darwin/lib$library.a
        right=$trial/target/bench-c/aarch64-apple-darwin/lib$library.a
        cmp "$left" "$right"
        shasum -a 256 "$left" "$right"
    done
}

root_adr0334_i4_manifest > "$raw/glyf-both-short-manifest.txt"
"$base_bin" --native-verify --testdata "$testdata" \
    > "$raw/glyf-both-short-base-verify.out" \
    2> "$raw/glyf-both-short-base-verify.err"
"$trial_bin" --native-verify --testdata "$testdata" \
    > "$raw/glyf-both-short-trial-verify.out" \
    2> "$raw/glyf-both-short-trial-verify.err"
if cmp "$raw/glyf-both-short-base-verify.out" "$raw/glyf-both-short-trial-verify.out"; then
    echo identical > "$raw/glyf-both-short-production-output.status"
else
    echo differs > "$raw/glyf-both-short-production-output.status"
fi

for run in 1 2 3; do
    case $run in
        2) order='trial base' ;;
        *) order='base trial' ;;
    esac
    for flavor in $order; do
        case $flavor in
            base) bin=$base_bin ;;
            trial) bin=$trial_bin ;;
        esac
        printf 'pair=%s flavor=%s ' "$run" "$flavor" >> "$raw/glyf-both-short-host-load.log"
        uptime >> "$raw/glyf-both-short-host-load.log"
        SOFEL_PAIRED_MS=150 SOFEL_PAIRED="$raw/glyf-both-short-$flavor-$run.tsv" \
            "$bin" --filter 'native hint' --testdata "$testdata" \
            > "$raw/glyf-both-short-$flavor-$run.out" \
            2> "$raw/glyf-both-short-$flavor-$run.err"
    done
done
