set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-subset-prepared-replay"
data="$stage/target/testdata"
control=/private/tmp/sofel-0322-trial
trial="$stage/target/paired/release/sofel-bench"
export SOFEL_0322_NO_HASH=1 SOFEL_ONLY=1 SOFEL_PAIRED_MS=30000
unset SOFEL_0322_DUMP_DIR
for scope in sans10 roboto42; do
  if [[ "$scope" == sans10 ]]; then
    filter='SourceSansPro-Regular.otf'
    export SOFEL_SHARD=2/8
  else
    filter='subset (42 glyphs, retain-gids)'
    export SOFEL_SHARD=0/1
  fi
  for route in control trial; do
    log="$raw/subset-prepared-replay-$scope-$route-profile"
    SOFEL_PAIRED="$log.tsv" "${(P)route}" --filter "$filter" --testdata "$data" \
      > "$log.out" 2> "$log.err" &
    run_pid=$!
    trap 'kill "$run_pid" 2>/dev/null || true' EXIT
    sleep 2
    /usr/bin/sample "$run_pid" 4 1 -file "$log.txt" > "$log.sample.log" 2>&1
    kill "$run_pid" 2>/dev/null || true
    wait "$run_pid" 2>/dev/null || true
    trap - EXIT
    test -s "$log.txt"
  done
done
