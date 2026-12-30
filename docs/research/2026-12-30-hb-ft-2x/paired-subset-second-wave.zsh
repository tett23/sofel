set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-subset-second-wave"
data="$stage/target/testdata"
control="$root/.worktrees/hb-ft-2x-subset-prepared-replay/target/paired/release/sofel-bench"
trial="$stage/target/paired/release/sofel-bench"
filter='subset (|subset prepared |subset unicode range |preprocess'
export SOFEL_0322_NO_HASH=1 SOFEL_PAIRED_MS=150
unset SOFEL_0322_DUMP_DIR SOFEL_ONLY SOFEL_SHARD
for rep in 1 2 3; do
  order=(control trial)
  if (( rep == 2 )); then order=(trial control); fi
  for route in "${order[@]}"; do
    log="$raw/subset-second-wave-$route-$rep"
    test ! -e "$log.tsv"
    printf 'start=%s rep=%s side=%s ' "$(date -u +%FT%TZ)" "$rep" "$route" >> "$raw/subset-second-wave-host-load.log"
    uptime >> "$raw/subset-second-wave-host-load.log"
    SOFEL_PAIRED="$log.tsv" "${(P)route}" --filter "$filter" --testdata "$data" \
      > "$log.out" 2> "$log.err"
    test "$(wc -l < "$log.tsv")" -eq 75
    printf 'end=%s rep=%s side=%s\n' "$(date -u +%FT%TZ)" "$rep" "$route" >> "$raw/subset-second-wave-host-load.log"
  done
done
