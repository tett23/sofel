#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/../../.." && pwd)
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
base=$root/.worktrees/hb-ft-2x-native-prepared-geometry
trial=$root/.worktrees/hb-ft-2x-native-geometry-lazy
testdata=$root/.worktrees/hb-ft-2x-native-empty-glyph-zone/target/testdata
trial_bin=$trial/target/adr0363-release/release/sofel-bench

cp "$base/bench/tests/native_cold.rs" "$trial/bench/tests/native_cold.rs"
cd "$trial"
SOFEL_TESTDATA="$testdata" SOFEL_REQUIRE_TESTDATA=1 cargo test --offline -j2 \
    --manifest-path bench/Cargo.toml --target-dir target/test --test native_cold \
    -- --nocapture > "$raw/native-geometry-lazy-cold-test.log" 2>&1
rg '^COLD_VERIFY ' "$raw/native-prepared-geometry-cold-test.log" > "$raw/native-geometry-lazy-control-cold.tsv"
rg '^COLD_VERIFY ' "$raw/native-geometry-lazy-cold-test.log" > "$raw/native-geometry-lazy-trial-cold.tsv"
test "$(wc -l < "$raw/native-geometry-lazy-trial-cold.tsv")" -eq 30
cmp "$raw/native-geometry-lazy-control-cold.tsv" "$raw/native-geometry-lazy-trial-cold.tsv"
test -x "$trial_bin"
"$trial_bin" --native-verify --testdata "$testdata" > "$raw/native-geometry-lazy-verify.out" 2> "$raw/native-geometry-lazy-verify.err"
test "$(wc -l < "$raw/native-geometry-lazy-verify.out")" -eq 15498
cmp "$raw/native-prepared-geometry-trial-verify.out" "$raw/native-geometry-lazy-verify.out"
