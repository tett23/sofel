#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/../../.." && pwd)
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
base=$root/.worktrees/hb-ft-2x-native-empty-glyph-zone
trial=$root/.worktrees/hb-ft-2x-native-shared-bodies
testdata=$base/target/testdata
base_bin=$base/target/adr0320-release/release/sofel-bench
trial_bin=$trial/target/adr0343-release/release/sofel-bench

root_adr0343_manifest() {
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
    for library in freetype harfbuzz benchshim; do
        left=$base/target/bench-c/aarch64-apple-darwin/lib$library.a
        right=$trial/target/bench-c/aarch64-apple-darwin/lib$library.a
        cmp "$left" "$right"
        shasum -a 256 "$left" "$right"
    done
}

root_adr0343_manifest > "$raw/native-shared-bodies-manifest.txt"
"$base_bin" --native-verify --testdata "$testdata" \
    > "$raw/native-shared-bodies-base-verify.out" \
    2> "$raw/native-shared-bodies-base-verify.err"
"$trial_bin" --native-verify --testdata "$testdata" \
    > "$raw/native-shared-bodies-trial-verify.out" \
    2> "$raw/native-shared-bodies-trial-verify.err"
if cmp "$raw/native-shared-bodies-base-verify.out" "$raw/native-shared-bodies-trial-verify.out"; then
    echo identical > "$raw/native-shared-bodies-production-output.status"
else
    echo differs > "$raw/native-shared-bodies-production-output.status"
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
        printf 'start=%s pair=%s flavor=%s ' "$(date -u +%FT%TZ)" "$run" "$flavor" >> "$raw/native-shared-bodies-host-load.log"
        uptime >> "$raw/native-shared-bodies-host-load.log"
        SOFEL_PAIRED_MS=150 SOFEL_PAIRED="$raw/native-shared-bodies-$flavor-$run.tsv" \
            "$bin" --filter 'native hint' --testdata "$testdata" \
            > "$raw/native-shared-bodies-$flavor-$run.out" \
            2> "$raw/native-shared-bodies-$flavor-$run.err"
        printf 'end=%s pair=%s flavor=%s\n' "$(date -u +%FT%TZ)" "$run" "$flavor" >> "$raw/native-shared-bodies-host-load.log"
    done
done
