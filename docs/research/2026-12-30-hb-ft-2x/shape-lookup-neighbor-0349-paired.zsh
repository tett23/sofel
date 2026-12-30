#!/bin/zsh
set -e
repo_root=$PWD
raw_dir=$repo_root/docs/research/2026-12-30-hb-ft-2x/raw
for rep in 1 2 3; do
  if [[ $rep == 2 ]]; then order=(trial base); else order=(base trial); fi
  for side in $order; do
    binary=$repo_root/.worktrees/hb-ft-2x-shape-0349-$side/target/fresh-plan/release/sofel-bench
    output=$raw_dir/shape-0349-$side-paired-$rep.tsv
    log=$raw_dir/shape-0349-$side-paired-$rep.log
    print "START side=$side rep=$rep utc=$(date -u +%Y-%m-%dT%H:%M:%SZ)" | tee $log
    SOFEL_TESTDATA=$repo_root/.worktrees/hb-ft-2x-shape-0349-$side/target/testdata \
    SOFEL_SHAPE_FOUR=1 SOFEL_PAIRED=$output SOFEL_PAIRED_MS=400 \
      $binary --testdata $repo_root/.worktrees/hb-ft-2x-shape-0349-$side/target/testdata --filter shaping >> $log 2>&1
    print "END side=$side rep=$rep utc=$(date -u +%Y-%m-%dT%H:%M:%SZ) rows=$(wc -l < $output)" | tee -a $log
  done
done
