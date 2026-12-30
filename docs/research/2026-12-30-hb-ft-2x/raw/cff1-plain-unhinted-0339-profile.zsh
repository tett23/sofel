#!/bin/zsh
set -euo pipefail
root=$PWD
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
stage=$root/.worktrees/hb-ft-2x-cff1-plain-unhinted
base=$root/.worktrees/hb-ft-2x-stacked-native-subset/target/stacked-trial
trial=$stage/target/stacked/release/sofel-bench
data=$stage/target/testdata
for kind in base trial; do
  bin=$base
  [[ $kind == trial ]] && bin=$trial
  prefix=$raw/cff1-plain-unhinted-$kind-raster-profile
  SOFEL_ONLY=1 SOFEL_SHARD=1/100 SOFEL_PAIRED_MS=30000 SOFEL_PAIRED=$prefix.tsv $bin --filter 'raster 48px' --testdata $data > $prefix.out 2> $prefix.err &
  run_pid=$!
  trap 'kill $run_pid 2>/dev/null || true' EXIT
  sleep 3
  /usr/bin/sample $run_pid 5 1 -file $prefix.txt > $prefix.sample.log 2>&1
  kill $run_pid 2>/dev/null || true
  wait $run_pid 2>/dev/null || true
  test -s $prefix.txt
  print "$kind profile pid=$run_pid bytes=$(wc -c < $prefix.txt)"
  trap - EXIT
done
