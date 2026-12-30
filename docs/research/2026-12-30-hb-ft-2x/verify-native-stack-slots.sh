#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/../../.." && pwd)
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
base=$root/.worktrees/hb-ft-2x-native-empty-glyph-zone
trial=$root/.worktrees/hb-ft-2x-native-stack-slots
testdata=$base/target/testdata
base_bin=$base/target/adr0320-release/release/sofel-bench
trial_bin=$trial/target/adr0361-release/release/sofel-bench

for file in bench/src/main.rs bench/src/ffi.rs bench/src/variation.rs bench/src/variation_deltas.rs bench/c/shim.c crates/sofel-outline/src/lib.rs; do
    cmp "$base/$file" "$trial/$file"
done
for library in freetype harfbuzz benchshim; do
    cmp "$base/target/bench-c/aarch64-apple-darwin/lib$library.a" \
        "$trial/target/bench-c/aarch64-apple-darwin/lib$library.a"
done
for font in \
    harfbuzz/perf/fonts/Roboto-Regular.ttf \
    harfbuzz/test/subset/data/fonts/Comfortaa-Regular-new.ttf \
    harfbuzz/perf/fonts/NotoNastaliqUrdu-Regular.ttf \
    harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf \
    harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf; do
    cmp "$base/target/testdata/$font" "$trial/target/testdata/$font"
done
shasum -a 256 "$base_bin" "$trial_bin" > "$raw/native-stack-slots-binaries.sha256"
"$base_bin" --native-verify --testdata "$testdata" > "$raw/native-stack-slots-base-verify.out" 2> "$raw/native-stack-slots-base-verify.err"
"$trial_bin" --native-verify --testdata "$testdata" > "$raw/native-stack-slots-trial-verify.out" 2> "$raw/native-stack-slots-trial-verify.err"
cmp "$raw/native-stack-slots-base-verify.out" "$raw/native-stack-slots-trial-verify.out"
if rg -q 'different=[1-9]' "$raw/native-stack-slots-base-verify.err" "$raw/native-stack-slots-trial-verify.err"; then
    exit 1
fi
printf 'output_lines='; wc -l < "$raw/native-stack-slots-trial-verify.out"
printf 'ft_groups='; rg -c '^NATIVE_VERIFY' "$raw/native-stack-slots-trial-verify.err"
