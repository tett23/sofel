#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/../../.." && pwd)
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
base=$root/.worktrees/hb-ft-2x-native-empty-glyph-zone
trial=$root/.worktrees/hb-ft-2x-native-prepared-geometry
testdata=$base/target/testdata

profile() {
    flavor=$1
    font=$2
    shard=$3
    case $flavor in
        base) bin=$base/target/adr0320-release/release/sofel-bench ;;
        trial) bin=$trial/target/adr0354-release/release/sofel-bench ;;
    esac
    printf 'start=%s font=%s flavor=%s ' "$(date -u +%FT%TZ)" "$font" "$flavor" >> "$raw/native-prepared-geometry-profile-host-load.log"
    uptime >> "$raw/native-prepared-geometry-profile-host-load.log"
    SOFEL_PAIRED_MS=20000 SOFEL_ONLY=1 SOFEL_SHARD="$shard/100" \
        SOFEL_PAIRED="$raw/native-prepared-geometry-$font-$flavor-profile.tsv" \
        "$bin" --filter 'native hint' --testdata "$testdata" \
        > /dev/null 2> "$raw/native-prepared-geometry-$font-$flavor-profile.err" &
    pid=$!
    printf 'sample_pid=%s font=%s flavor=%s\n' "$pid" "$font" "$flavor"
    trap 'kill "$pid" 2>/dev/null || true' EXIT
    sleep 2
    if ! /usr/bin/sample "$pid" 4 1 -file \
        "$raw/native-prepared-geometry-$font-$flavor-profile.txt"; then
        printf 'sample_denied pid=%s font=%s flavor=%s\n' "$pid" "$font" "$flavor" \
            >> "$raw/native-prepared-geometry-profile-host-load.log"
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
        return 1
    fi
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    trap - EXIT
    printf 'end=%s font=%s flavor=%s\n' "$(date -u +%FT%TZ)" "$font" "$flavor" >> "$raw/native-prepared-geometry-profile-host-load.log"
}

profile base roboto 1
profile trial roboto 1
profile base comfortaa 6
profile trial comfortaa 6
