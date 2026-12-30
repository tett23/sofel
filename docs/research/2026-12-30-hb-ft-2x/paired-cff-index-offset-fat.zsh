set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-cff-index-offset"
data="$root/.worktrees/hb-ft-2x-subset-prepared-replay/target/testdata"
control=$root/.worktrees/hb-ft-2x-subset-prepared-replay/target/paired/release/sofel-bench
trial="$stage/target/paired-fat-remeasure/release/sofel-bench"
filter='subset (|subset prepared |subset unicode range |preprocess'
export SOFEL_0322_NO_HASH=1 SOFEL_PAIRED_MS=150
unset SOFEL_0322_DUMP_DIR SOFEL_ONLY SOFEL_SHARD
for rep in 1 2 3; do
  order=(control trial)
  if (( rep == 2 )); then order=(trial control); fi
  for route in "${order[@]}"; do
    log="$raw/cff-index-offset-fat-$route-$rep"
    test ! -e "$log.tsv"
    printf 'rep=%s side=%s ' "$rep" "$route" >> "$raw/cff-index-offset-fat-host-load.log"
    uptime >> "$raw/cff-index-offset-fat-host-load.log"
    SOFEL_PAIRED="$log.tsv" "${(P)route}" --filter "$filter" --testdata "$data" \
      > "$log.out" 2> "$log.err"
    test "$(wc -l < "$log.tsv")" -eq 75
  done
done
