set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
for workload in roboto gulzar; do
  filter='shaping en-thelittleprince.txt'
  if [[ "$workload" == gulzar ]]; then filter='shaping fa-thelittleprince.txt'; fi
  for kind in base trial; do
    stage="$root/.worktrees/hb-ft-2x-shape-0349-$kind"
    bin="$stage/target/fresh-plan/release/sofel-bench"
    prefix="$raw/shape-0349-$workload-$kind-profile"
    SOFEL_SHAPE_FOUR=1 SOFEL_ONLY=1 SOFEL_SHARD=1/2 SOFEL_PAIRED="$prefix.tsv" SOFEL_PAIRED_MS=30000 \
      "$bin" --testdata "$stage/target/testdata" --filter "$filter" > "$prefix.out" 2> "$prefix.err" &
    run_pid=$!
    trap 'kill "$run_pid" 2>/dev/null || true' EXIT
    sleep 3
    /usr/bin/sample "$run_pid" 4 1 -file "$prefix.txt" > "$prefix.sample.log" 2>&1
    kill "$run_pid" 2>/dev/null || true
    wait "$run_pid" 2>/dev/null || true
    trap - EXIT
    test -s "$prefix.txt"
  done
done
