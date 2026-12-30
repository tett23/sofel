set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-gvar-ft-delta"
data="$stage/target/testdata"
filter='outline unscaled wght=500|outline 48px wght=500'
unset SOFEL_ONLY SOFEL_SHARD
export SOFEL_PAIRED_MS=150

if [[ "${1:-}" == profile ]]; then
  export SOFEL_ONLY=1 SOFEL_SHARD=1/3 SOFEL_PAIRED_MS=20000
  for kind in control trial; do
    prefix="$raw/gvar-ft-integer-delta-$kind-profile"
    SOFEL_PAIRED="$prefix.tsv" "$stage/target/gvar-ft-delta-$kind" \
      --filter 'outline 48px wght=500' --testdata "$data" > "$prefix.out" 2> "$prefix.err" &
    run_pid=$!
    trap 'kill "$run_pid" 2>/dev/null || true' EXIT
    sleep 2
    /usr/bin/sample "$run_pid" 4 1 -file "$prefix.txt" > "$prefix.sample.log" 2>&1
    kill "$run_pid" 2>/dev/null || true
    wait "$run_pid" 2>/dev/null || true
    trap - EXIT
    test -s "$prefix.txt"
  done
  exit
fi

for kind in control trial; do
  prefix="$raw/gvar-ft-integer-delta-$kind-once"
  "$stage/target/gvar-ft-delta-$kind" --once --filter "$filter" --testdata "$data" \
    > "$prefix.out" 2> "$prefix.err"
done
cmp "$raw/gvar-ft-integer-delta-control-once.err" "$raw/gvar-ft-integer-delta-trial-once.err"

for rep in 1 2 3; do
  order=(control trial)
  if (( rep == 2 )); then order=(trial control); fi
  for kind in "${order[@]}"; do
    prefix="$raw/gvar-ft-integer-delta-$kind-$rep"
    test ! -e "$prefix.tsv"
    printf 'rep=%s side=%s ' "$rep" "$kind" >> "$raw/gvar-ft-integer-delta-load.log"
    uptime >> "$raw/gvar-ft-integer-delta-load.log"
    SOFEL_PAIRED="$prefix.tsv" "$stage/target/gvar-ft-delta-$kind" --filter "$filter" \
      --testdata "$data" > "$prefix.out" 2> "$prefix.err"
    test "$(wc -l < "$prefix.tsv")" -eq 6
  done
done
