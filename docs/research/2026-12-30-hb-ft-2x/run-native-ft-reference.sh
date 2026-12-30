#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/../../.." && pwd)
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
base=$root/.worktrees/hb-ft-2x-native-ft-reference-base
trial=$root/.worktrees/hb-ft-2x-native-ft-reference-trial
testdata=$base/target/testdata
base_bin=$base/target/adr0319-release/release/sofel-bench
trial_bin=$trial/target/adr0319-release/release/sofel-bench

root_adr0319_i3_manifest() {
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
    for library in freetype harfbuzz benchshim; do
        left=$base/target/bench-c/aarch64-apple-darwin/lib$library.a
        right=$trial/target/bench-c/aarch64-apple-darwin/lib$library.a
        cmp "$left" "$right"
        shasum -a 256 "$left" "$right"
    done
}

root_adr0319_i3_manifest > "$raw/native-ft-reference-manifest.txt"
"$base_bin" --native-verify --testdata "$testdata" \
    > "$raw/native-ft-reference-base-verify.out" \
    2> "$raw/native-ft-reference-base-verify.err"
"$trial_bin" --native-verify --testdata "$testdata" \
    > "$raw/native-ft-reference-trial-verify.out" \
    2> "$raw/native-ft-reference-trial-verify.err"
if cmp "$raw/native-ft-reference-base-verify.out" "$raw/native-ft-reference-trial-verify.out"; then
    echo identical > "$raw/native-ft-reference-production-output.status"
else
    echo differs > "$raw/native-ft-reference-production-output.status"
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
        printf 'pair=%s flavor=%s ' "$run" "$flavor" >> "$raw/native-ft-reference-host-load.log"
        uptime >> "$raw/native-ft-reference-host-load.log"
        SOFEL_PAIRED_MS=150 SOFEL_PAIRED="$raw/native-ft-reference-$flavor-$run.tsv" \
            "$bin" --filter 'native hint' --testdata "$testdata" \
            > "$raw/native-ft-reference-$flavor-$run.out" \
            2> "$raw/native-ft-reference-$flavor-$run.err"
    done
done
