#!/bin/zsh
set -euo pipefail
root=$PWD
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
base=$root/.worktrees/hb-ft-2x-cold-integrated-profile/target/release-geometry/release/sofel-diverse-char-research
trial=$root/.worktrees/hb-ft-2x-aat-state-row-admission/target/release-geometry/release/sofel-diverse-char-research
export SOFEL_ROOT=$root/.worktrees/hb-ft-2x-string-workspace
export SOFEL_0346_GEOMETRY=1 SOFEL_0351_FRESH=1 SOFEL_0346_VERIFY_ONLY=1
unset SOFEL_WORKSPACE_INTERACTIVE SOFEL_FT_INTEGRATED_PROFILE SOFEL_FT_INTEGRATED_COPY SOFEL_0346_DIAGNOSE
for side in base trial; do
  bin=${(P)side}
  prefix=$raw/aat-state-row-$side-verify
  "$bin" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
  test "$(rg -c '^(GLYF_GEOMETRY_VERIFY|FT_INTEGRATED_(INPUT|VERIFY)).*equal=true$' "$prefix.out")" -eq 12
done
diff -u <(rg '^(GLYF_GEOMETRY_VERIFY|FT_INTEGRATED_(INPUT|VERIFY))' "$raw/aat-state-row-base-verify.out") \
  <(rg '^(GLYF_GEOMETRY_VERIFY|FT_INTEGRATED_(INPUT|VERIFY))' "$raw/aat-state-row-trial-verify.out") \
  > "$raw/aat-state-row-verify.diff"
cmp "$raw/aat-state-row-base-verify.out" "$raw/aat-state-row-trial-verify.out"
print 'verified_sides=2 equal_lines=12 diff_bytes=0'
