#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/../../.." && pwd)
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
base=$root/.worktrees/hb-ft-2x-native-prepared-geometry
trial=$root/.worktrees/hb-ft-2x-native-geometry-budget
testdata=$root/.worktrees/hb-ft-2x-native-empty-glyph-zone/target/testdata
base_bin=$base/target/adr0354-release/release/sofel-bench
trial_bin=$trial/target/adr0362-release/release/sofel-bench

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
        printf 'start=%s pair=%s flavor=%s ' "$(date -u +%FT%TZ)" "$run" "$flavor" >> "$raw/native-geometry-budget-host-load.log"
        uptime >> "$raw/native-geometry-budget-host-load.log"
        SOFEL_PAIRED_MS=150 SOFEL_PAIRED="$raw/native-geometry-budget-$flavor-$run.tsv" \
            "$bin" --filter 'native hint' --testdata "$testdata" \
            > "$raw/native-geometry-budget-$flavor-$run.out" \
            2> "$raw/native-geometry-budget-$flavor-$run.err"
        printf 'end=%s pair=%s flavor=%s\n' "$(date -u +%FT%TZ)" "$run" "$flavor" >> "$raw/native-geometry-budget-host-load.log"
    done
done
