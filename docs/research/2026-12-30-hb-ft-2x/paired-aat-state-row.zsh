#!/bin/zsh
set -euo pipefail
root=$PWD
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
base=$root/.worktrees/hb-ft-2x-cold-integrated-profile/target/release-geometry/release/sofel-diverse-char-research
trial=$root/.worktrees/hb-ft-2x-aat-state-row-admission/target/release-geometry/release/sofel-diverse-char-research
export SOFEL_ROOT=$root/.worktrees/hb-ft-2x-string-workspace
export SOFEL_0346_GEOMETRY=1
unset SOFEL_WORKSPACE_INTERACTIVE SOFEL_FT_INTEGRATED_PROFILE SOFEL_FT_INTEGRATED_COPY SOFEL_0346_VERIFY_ONLY SOFEL_0346_DIAGNOSE
test -f "$raw/aat-state-row-verify.diff"
test ! -s "$raw/aat-state-row-verify.diff"
modes=("$@")
if (( $# == 0 )); then modes=(fresh warm); fi
for mode in $modes; do
  if [[ "$mode" == fresh ]]; then
    export SOFEL_0351_FRESH=1
    phase=fresh
  else
    unset SOFEL_0351_FRESH
    phase=warm
  fi
  for rep in 1 2 3; do
    order=(base trial)
    if (( rep == 2 )); then order=(trial base); fi
    for side in $order; do
      bin=${(P)side}
      prefix=$raw/aat-state-row-$mode-$side-$rep
      if [[ -e "$prefix.out" ]]; then
        test "$(rg -c "^FT_INTEGRATED_PAIR .*phase=$phase .*batch=" "$prefix.out")" -eq 72
        continue
      fi
      printf 'start=%s mode=%s rep=%s side=%s ' "$(date -u +%FT%TZ)" "$mode" "$rep" "$side" >> "$raw/aat-state-row-host-load.log"
      uptime >> "$raw/aat-state-row-host-load.log"
      "$bin" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
      printf 'end=%s mode=%s rep=%s side=%s\n' "$(date -u +%FT%TZ)" "$mode" "$rep" "$side" >> "$raw/aat-state-row-host-load.log"
      test "$(rg -c "^FT_INTEGRATED_PAIR .*phase=$phase .*batch=" "$prefix.out")" -eq 72
      diff -u <(rg '^(GLYF_GEOMETRY_VERIFY|FT_INTEGRATED_(INPUT|VERIFY))' "$raw/aat-state-row-base-verify.out") \
        <(rg '^(GLYF_GEOMETRY_VERIFY|FT_INTEGRATED_(INPUT|VERIFY))' "$prefix.out")
    done
  done
done
