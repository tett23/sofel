#!/bin/zsh
set -euo pipefail
repo_root=$PWD
raw_dir=$repo_root/docs/research/2026-12-30-hb-ft-2x/raw
stage=$repo_root/.worktrees/hb-ft-2x-gvar-header-scan
testdata=$stage/target/testdata
control=$repo_root/.worktrees/hb-ft-2x-gvar-ft-delta/target/gvar-ft-delta-control
trial=$stage/target/gvar-lto-matched/release/sofel-bench
filter='outline unscaled wght=500|outline 48px wght=500'
unset SOFEL_ONLY SOFEL_SHARD
export SOFEL_PAIRED_MS=150
for side in control trial; do
  binary=${(P)side}
  prefix=$raw_dir/gvar-header-scan-lto-$side-once
  $binary --once --filter "$filter" --testdata "$testdata" > $prefix.out 2> $prefix.err
done
cmp $raw_dir/gvar-header-scan-lto-control-once.err $raw_dir/gvar-header-scan-lto-trial-once.err
for rep in 1 2 3; do
  if (( rep == 2 )); then order=(trial control); else order=(control trial); fi
  for side in $order; do
    binary=${(P)side}
    prefix=$raw_dir/gvar-header-scan-lto-$side-$rep
    print "rep=$rep side=$side utc=$(date -u +%Y-%m-%dT%H:%M:%SZ) $(uptime)" >> $raw_dir/gvar-header-scan-lto-load.log
    SOFEL_PAIRED=$prefix.tsv $binary --filter "$filter" --testdata "$testdata" > $prefix.out 2> $prefix.err
    test "$(wc -l < $prefix.tsv)" -eq 6
  done
done
