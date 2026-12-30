set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-raster-reciprocal"
control="$root/.worktrees/hb-ft-2x-ft-batched/target/ft-batched-control/release/sofel-diverse-char-research"
trial="$stage/target/ft-reciprocal/release/sofel-diverse-char-research"
export SOFEL_ROOT="$root/.worktrees/hb-ft-2x-string-workspace"
unset SOFEL_WORKSPACE_INTERACTIVE SOFEL_FT_INTEGRATED_PROFILE SOFEL_FT_INTEGRATED_VERIFY_ONLY
test -x "$trial"
test -f "$raw/raster-reciprocal-preflight.diff"
test ! -s "$raw/raster-reciprocal-preflight.diff"

if [[ "${1:-}" == profile ]]; then
  export SOFEL_FT_INTEGRATED_PROFILE=sofel
  for kind in control trial; do
    bench="$control"
    if [[ "$kind" == trial ]]; then bench="$trial"; fi
    prefix="$raw/raster-reciprocal-$kind-profile"
    : > "$prefix.err"
    "$bench" --paired-ft-integrated-batched 1000 > "$prefix.out" 2> "$prefix.err" &
    run_pid=$!
    trap 'kill "$run_pid" 2>/dev/null || true' EXIT
    for attempt in {1..60}; do
      if rg -q 'FT_INTEGRATED_PROFILE_READY N=1000 side=sofel' "$prefix.err"; then break; fi
      kill -0 "$run_pid"
      sleep 1
    done
    rg -q 'FT_INTEGRATED_PROFILE_READY N=1000 side=sofel' "$prefix.err"
    /usr/bin/sample "$run_pid" 4 1 -file "$prefix.txt" > "$prefix.sample.log" 2>&1
    kill "$run_pid" 2>/dev/null || true
    wait "$run_pid" 2>/dev/null || true
    trap - EXIT
    test -s "$prefix.txt"
  done
  exit
fi

for rep in 1 2 3; do
  order=(control trial)
  if (( rep == 2 )); then order=(trial control); fi
  for kind in "${order[@]}"; do
    bench="$control"
    if [[ "$kind" == trial ]]; then bench="$trial"; fi
    prefix="$raw/raster-reciprocal-$kind-$rep"
    test ! -e "$prefix.out"
    printf 'rep=%s side=%s ' "$rep" "$kind" >> "$raw/raster-reciprocal-paired-load.log"
    uptime >> "$raw/raster-reciprocal-paired-load.log"
    "$bench" --paired-ft-integrated-batched > "$prefix.out" 2> "$prefix.err"
    test "$(rg -c '^FT_INTEGRATED_PAIR' "$prefix.out")" -eq 78
    diff -u \
      <(rg '^FT_INTEGRATED_(INPUT|VERIFY)' "$raw/raster-reciprocal-preflight.out") \
      <(rg '^FT_INTEGRATED_(INPUT|VERIFY)' "$prefix.out")
  done
done
