set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-cff-index-offset"
data="$stage/target/testdata"
control="$root/.worktrees/hb-ft-2x-subset-prepared-replay/target/paired/release/sofel-bench"
trial="$stage/target/paired-fat-remeasure/release/sofel-bench"
export SOFEL_0322_NO_HASH=1 SOFEL_ONLY=1 SOFEL_PAIRED_MS=30000
unset SOFEL_0322_DUMP_DIR
for scope in sans10; do
  if [[ "$scope" == sans10 ]]; then
    filter='SourceSansPro-Regular.otf'
    export SOFEL_SHARD=2/8
  else
    filter='subset (42 glyphs, retain-gids)'
    export SOFEL_SHARD=0/1
  fi
  for route in control trial; do
    log="$raw/cff-index-offset-fat-$scope-$route-profile"
    printf 'start=%s scope=%s side=%s ' "$(date -u +%FT%TZ)" "$scope" "$route" >> "$raw/cff-index-offset-fat-profile-host-load.log"
    uptime >> "$raw/cff-index-offset-fat-profile-host-load.log"
    SOFEL_PAIRED="$log.tsv" "${(P)route}" --filter "$filter" --testdata "$data" \
      > "$log.out" 2> "$log.err" &
    run_pid=$!
    trap 'kill "$run_pid" 2>/dev/null || true' EXIT
    sleep 2
    if ! /usr/bin/sample "$run_pid" 4 1 -file "$log.txt" > "$log.sample.log" 2>&1; then
      print "sample denied pid=$run_pid scope=$scope side=$route" >> "$raw/cff-index-offset-fat-profile-host-load.log"
      kill "$run_pid" 2>/dev/null || true
      wait "$run_pid" 2>/dev/null || true
      exit 1
    fi
    kill "$run_pid" 2>/dev/null || true
    wait "$run_pid" 2>/dev/null || true
    trap - EXIT
    test -s "$log.txt"
    printf 'end=%s scope=%s side=%s\n' "$(date -u +%FT%TZ)" "$scope" "$route" >> "$raw/cff-index-offset-fat-profile-host-load.log"
  done
done
