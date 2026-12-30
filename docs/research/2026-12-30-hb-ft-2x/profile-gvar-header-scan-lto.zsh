set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-gvar-header-scan"
control="$root/.worktrees/hb-ft-2x-gvar-ft-delta/target/gvar-ft-delta-control"
trial="$stage/target/gvar-lto-matched/release/sofel-bench"

for side in control trial; do
  bench=${(P)side}
  prefix="$raw/gvar-header-scan-lto-$side-profile"
  SOFEL_ONLY=1 SOFEL_SHARD=1/3 SOFEL_PAIRED_MS=20000 SOFEL_PAIRED="$prefix.tsv" \
    "$bench" --filter 'outline 48px wght=500' --testdata "$stage/target/testdata" \
    > "$prefix.out" 2> "$prefix.err" &
  run_pid=$!
  trap 'kill "$run_pid" 2>/dev/null || true' EXIT
  sleep 2
  /usr/bin/sample "$run_pid" 4 1 -file "$prefix.txt" > "$prefix.sample.log" 2>&1
  kill "$run_pid" 2>/dev/null || true
  wait "$run_pid" 2>/dev/null || true
  trap - EXIT
  test -s "$prefix.txt"
done
