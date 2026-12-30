#!/bin/zsh
set -euo pipefail
root=$PWD
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
base=$root/.worktrees/hb-ft-2x-cold-integrated-profile/target/release-geometry/release/sofel-diverse-char-research
trial=$root/.worktrees/hb-ft-2x-aat-state-row-admission/target/release-geometry/release/sofel-diverse-char-research
export SOFEL_ROOT=$root/.worktrees/hb-ft-2x-string-workspace
export SOFEL_0346_GEOMETRY=1 SOFEL_0351_FRESH=1
unset SOFEL_WORKSPACE_INTERACTIVE SOFEL_FT_INTEGRATED_COPY SOFEL_0346_VERIFY_ONLY SOFEL_0346_DIAGNOSE
for size in 1000 10000; do
  for variant in base trial; do
    bin=${(P)variant}
    prefix=$raw/aat-state-row-$size-$variant-profile
    printf 'start=%s size=%s variant=%s ' "$(date -u +%FT%TZ)" "$size" "$variant" >> "$raw/aat-state-row-profile-host-load.log"
    uptime >> "$raw/aat-state-row-profile-host-load.log"
    SOFEL_FT_INTEGRATED_PROFILE=sofel "$bin" --paired-ft-integrated-batched "$size" > "$prefix.out" 2> "$prefix.err" &
    pid=$!
    trap 'kill "$pid" 2>/dev/null || true' EXIT
    for attempt in {1..60}; do
      if [[ -f "$prefix.err" ]] && rg -q "^FT_INTEGRATED_PROFILE_READY N=$size side=sofel$" "$prefix.err"; then break; fi
      kill -0 "$pid"
      sleep 1
    done
    rg -q "^FT_INTEGRATED_PROFILE_READY N=$size side=sofel$" "$prefix.err"
    if ! /usr/bin/sample "$pid" 4 1 -file "$prefix.txt" > "$prefix.sample.log" 2>&1; then
      print "sample denied pid=$pid size=$size variant=$variant" >> "$raw/aat-state-row-profile-host-load.log"
      kill "$pid" 2>/dev/null || true
      wait "$pid" 2>/dev/null || true
      exit 1
    fi
    kill "$pid" 2>/dev/null || true
    wait "$pid" 2>/dev/null || true
    trap - EXIT
    test -s "$prefix.txt"
    printf 'end=%s size=%s variant=%s\n' "$(date -u +%FT%TZ)" "$size" "$variant" >> "$raw/aat-state-row-profile-host-load.log"
  done
done
