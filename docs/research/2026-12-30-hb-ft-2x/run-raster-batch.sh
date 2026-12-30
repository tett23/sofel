#!/usr/bin/env bash
set -euo pipefail

if (( $# != 4 )); then
    echo "usage: bash run-raster-batch.sh individual|string WORKSPACE BINARY RAW_LOG_DIRECTORY" >&2
    exit 2
fi

suite=$1
workspace=$2
binary=$3
raw=$4
cd "$workspace"

case "$suite" in
    individual)
        filter='raster 12px|raster 48px|raster 96px'
        for mode in scalar batch-scalar batch-simd; do
            SOFEL_RASTER_WALK="$mode" "$binary" --once --filter "$filter" \
                >"$raw/raster-batch-$mode-once.out" 2>"$raw/raster-batch-$mode-once.err"
        done
        for round in 1 2 3; do
            modes=(scalar batch-scalar batch-simd)
            if (( round == 2 )); then
                modes=(batch-simd batch-scalar scalar)
            fi
            for mode in "${modes[@]}"; do
                SOFEL_RASTER_WALK="$mode" SOFEL_PAIRED_MS=150 \
                    SOFEL_PAIRED="$raw/raster-batch-$mode-$round.tsv" \
                    "$binary" --filter "$filter" \
                    > /dev/null 2>"$raw/raster-batch-$mode-$round.err"
            done
        done
        ;;
    string)
        for mode in scalar batch-scalar batch-simd; do
            status=0
            SOFEL_RASTER_WALK="$mode" "$binary" --verify-hb-ft-strings \
                >"$raw/raster-batch-string-$mode-verify.out" \
                2>"$raw/raster-batch-string-$mode-verify.err" || status=$?
            printf '%s\n' "$status" >"$raw/raster-batch-string-$mode-verify.status"
            if (( status > 1 )); then
                exit "$status"
            fi
            for n in 100 1000 10000; do
                SOFEL_RASTER_WALK="$mode" "$binary" --paired-string-plan-reuse "$n" \
                    >"$raw/raster-batch-string-$mode-$n.tsv" \
                    2>"$raw/raster-batch-string-$mode-$n.err"
            done
        done
        ;;
    *)
        echo "unknown suite: $suite" >&2
        exit 2
        ;;
esac
