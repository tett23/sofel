#!/bin/sh
set -eu

root=$(cd "$(dirname "$0")/../../.." && pwd)
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
base=$root/.worktrees/hb-ft-2x-native-call-frame-base
trial=$root/.worktrees/hb-ft-2x-native-call-frame-trial
testdata=$base/target/testdata

profile() {
    flavor=$1
    font=$2
    shard=$3
    case $flavor in
        base) bin=$base/target/adr0323-release/release/sofel-bench ;;
        trial) bin=$trial/target/adr0323-release/release/sofel-bench ;;
    esac
    printf 'font=%s flavor=%s ' "$font" "$flavor" >> "$raw/native-call-frame-profile-host-load.log"
    uptime >> "$raw/native-call-frame-profile-host-load.log"
    SOFEL_PAIRED_MS=20000 SOFEL_ONLY=1 SOFEL_SHARD="$shard/100" \
        SOFEL_PAIRED="$raw/native-call-frame-$font-$flavor-profile.tsv" \
        "$bin" --filter 'native hint' --testdata "$testdata" \
        > /dev/null 2> "$raw/native-call-frame-$font-$flavor-profile.err" &
    pid=$!
    printf 'sample_pid=%s font=%s flavor=%s\n' "$pid" "$font" "$flavor"
    sleep 2
    /usr/bin/sample "$pid" 4 1 -file \
        "$raw/native-call-frame-$font-$flavor-profile.txt"
    wait "$pid"
}

profile base roboto 1
profile trial roboto 1
profile base comfortaa 6
profile trial comfortaa 6
