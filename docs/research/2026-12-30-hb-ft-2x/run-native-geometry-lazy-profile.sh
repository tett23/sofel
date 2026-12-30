#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/../../.." && pwd)
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
base=$root/.worktrees/hb-ft-2x-native-prepared-geometry
trial=$root/.worktrees/hb-ft-2x-native-geometry-lazy
testdata=$root/.worktrees/hb-ft-2x-native-empty-glyph-zone/target/testdata

profile() {
    flavor=$1
    font=$2
    shard=$3
    filter=$4
    case $flavor in
        base) bin=$base/target/adr0354-release/release/sofel-bench ;;
        trial) bin=$trial/target/adr0363-release/release/sofel-bench ;;
    esac
    printf 'start=%s font=%s flavor=%s ' "$(date -u +%FT%TZ)" "$font" "$flavor" >> "$raw/native-geometry-lazy-profile-host-load.log"
    uptime >> "$raw/native-geometry-lazy-profile-host-load.log"
    SOFEL_PAIRED_MS=20000 SOFEL_ONLY=1 SOFEL_SHARD="$shard/100" \
        SOFEL_PAIRED="$raw/native-geometry-lazy-$font-$flavor-profile.tsv" \
        "$bin" --filter "$filter" --testdata "$testdata" \
        > /dev/null 2> "$raw/native-geometry-lazy-$font-$flavor-profile.err" &
    pid=$!
    printf 'sample_pid=%s font=%s flavor=%s\n' "$pid" "$font" "$flavor"
    trap 'kill "$pid" 2>/dev/null || true' EXIT
    sleep 2
    if ! /usr/bin/sample "$pid" 4 1 -file \
        "$raw/native-geometry-lazy-$font-$flavor-profile.txt"; then
        printf 'sample_denied pid=%s font=%s flavor=%s\n' "$pid" "$font" "$flavor" \
            >> "$raw/native-geometry-lazy-profile-host-load.log"
        kill "$pid" 2>/dev/null || true
        wait "$pid" 2>/dev/null || true
        return 1
    fi
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    trap - EXIT
    printf 'end=%s font=%s flavor=%s\n' "$(date -u +%FT%TZ)" "$font" "$flavor" >> "$raw/native-geometry-lazy-profile-host-load.log"
}

case "${1:-warm}" in
    warm)
        profile base roboto 1 'native hint'
        profile trial roboto 1 'native hint'
        profile base comfortaa 6 'native hint'
        profile trial comfortaa 6 'native hint'
        ;;
    cold)
        profile base roboto-cold 1 'native hint 16px cold face normal'
        profile trial roboto-cold 1 'native hint 16px cold face normal'
        ;;
    *) exit 2 ;;
esac
