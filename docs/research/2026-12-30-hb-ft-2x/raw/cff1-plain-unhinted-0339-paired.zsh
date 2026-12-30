#!/bin/zsh
set -euo pipefail
root=$PWD
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
stage=$root/.worktrees/hb-ft-2x-cff1-plain-unhinted
base=$root/.worktrees/hb-ft-2x-stacked-native-subset/target/stacked-trial
trial=$stage/target/stacked/release/sofel-bench
data=$stage/target/testdata
filter='outline unscaled|outline 48px|raster 48px'
for rep in 1 2 3; do
  order=(base trial)
  (( rep == 2 )) && order=(trial base)
  for kind in $order; do
    bin=$base
    [[ $kind == trial ]] && bin=$trial
    prefix=$raw/cff1-plain-unhinted-$kind-paired-$rep
    [[ ! -e $prefix.tsv ]] || { print -u2 "exists: $prefix.tsv"; exit 1; }
    print -n "rep=$rep kind=$kind utc=$(date -u '+%F %T') " >> $raw/cff1-plain-unhinted-host-load.log
    uptime >> $raw/cff1-plain-unhinted-host-load.log
    env -u SOFEL_ONLY SOFEL_PAIRED_MS=150 SOFEL_PAIRED=$prefix.tsv $bin --filter "$filter" --testdata $data > $prefix.out 2> $prefix.err
    print "$kind rep=$rep rows=$(wc -l < $prefix.tsv)"
  done
done
