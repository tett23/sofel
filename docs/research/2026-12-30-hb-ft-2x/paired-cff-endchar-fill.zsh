set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-cff-endchar-fill"
data="$stage/target/testdata"
control=/private/tmp/sofel-0322-trial
trial="$stage/target/paired/release/sofel-bench"
filter='subset (|subset prepared |subset unicode range |preprocess'
export SOFEL_0322_NO_HASH=1 SOFEL_PAIRED_MS=150
unset SOFEL_0322_DUMP_DIR SOFEL_ONLY SOFEL_SHARD
if [[ "${1:-}" == profile ]]; then
  export SOFEL_ONLY=1 SOFEL_SHARD=2/10 SOFEL_PAIRED_MS=30000
  filter='SourceHanSans-Regular_subset.otf'
  for route in control trial; do
    log="$raw/cff-endchar-fill-$route-profile"
    SOFEL_PAIRED="$log.tsv" "${(P)route}" --filter "$filter" --testdata "$data" \
      > "$log.out" 2> "$log.err" &
    run_pid=$!
    trap 'kill "$run_pid" 2>/dev/null || true' EXIT
    sleep 2
    /usr/bin/sample "$run_pid" 5 1 -file "$log.txt" > "$log.sample.log" 2>&1
    kill "$run_pid" 2>/dev/null || true
    wait "$run_pid" 2>/dev/null || true
    trap - EXIT
    test -s "$log.txt"
  done
  exit
fi
for rep in 1 2 3; do
  order=(control trial)
  if (( rep == 2 )); then order=(trial control); fi
  for route in "${order[@]}"; do
    log="$raw/cff-endchar-fill-$route-$rep"
    test ! -e "$log.tsv"
    printf 'rep=%s side=%s ' "$rep" "$route" >> "$raw/cff-endchar-fill-host-load.log"
    uptime >> "$raw/cff-endchar-fill-host-load.log"
    SOFEL_PAIRED="$log.tsv" "${(P)route}" --filter "$filter" --testdata "$data" \
      > "$log.out" 2> "$log.err"
    test "$(wc -l < "$log.tsv")" -eq 75
  done
done
