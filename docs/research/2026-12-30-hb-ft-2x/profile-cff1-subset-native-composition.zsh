set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-cff1-subset-native-composition"
export SOFEL_0322_NO_HASH=1
cd "$stage"
for scope in raster subset native; do
  case "$scope" in
    raster) filter='raster 48px'; shard=1/100 ;;
    subset) filter='subset unicode range 10000'; shard=3/4 ;;
    native) filter='native hint'; shard=1/100 ;;
  esac
  for kind in control trial; do
    prefix="$raw/cff1-subset-native-composition-$kind-$scope-profile"
    SOFEL_PAIRED_MS=20000 SOFEL_ONLY=1 SOFEL_SHARD="$shard" \
      SOFEL_PAIRED="$prefix.tsv" "target/composition-$kind" --filter "$filter" \
      --testdata "$stage/target/testdata" > "$prefix.out" 2> "$prefix.err" &
    run_pid=$!
    trap 'kill "$run_pid" 2>/dev/null || true' EXIT
    sleep 3
    /usr/bin/sample "$run_pid" 4 1 -file "$prefix.txt" > "$prefix.sample.log" 2>&1
    kill "$run_pid" 2>/dev/null || true
    wait "$run_pid" 2>/dev/null || true
    test -s "$prefix.txt"
    trap - EXIT
  done
done
