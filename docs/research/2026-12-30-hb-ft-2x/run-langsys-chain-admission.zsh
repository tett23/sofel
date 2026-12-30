#!/bin/zsh
set -euo pipefail
repo=/Users/tett23/repositories/src/github.com/tett23/sofel
raw="$repo/docs/research/2026-12-30-hb-ft-2x/raw"
control="$repo/.worktrees/hb-ft-2x-langsys-feature-map/target/fresh-plan/release/sofel-bench"
trial="$repo/.worktrees/hb-ft-2x-langsys-chain-admission/target/fresh-plan/release/sofel-bench"
cd "$repo/.worktrees/hb-ft-2x-langsys-chain-admission"
for rep in 1 2 3; do
  order=(control trial)
  reverse=()
  if (( rep == 2 )); then order=(trial control); reverse=(--reverse); fi
  for side in "${order[@]}"; do
    if [[ "$side" == control ]]; then bin="$control"; else bin="$trial"; fi
    log="$raw/langsys-chain-admission-$side-$rep.measure"
    test ! -e "$log"
    print "START $side $rep $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$raw/langsys-chain-admission-measure-times.log"
    for case_name in roboto devanagari gulzar duployan; do
      manifest="$raw/langsys-chain-admission-$case_name.manifest"
      for variant in base alternate; do
        for route in U T B HB ALL; do
          "$bin" --prepared-plan-measure --case "$case_name" --manifest "$manifest" --route "$route" --variant "$variant" --iterations 50 "${reverse[@]}" >> "$log"
        done
      done
    done
    print "END $side $rep $(date -u +%Y-%m-%dT%H:%M:%SZ)" >> "$raw/langsys-chain-admission-measure-times.log"
  done
done
wc -l "$raw"/langsys-chain-admission-{control,trial}-{1,2,3}.measure
