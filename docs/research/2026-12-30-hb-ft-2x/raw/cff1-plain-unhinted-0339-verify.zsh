#!/bin/zsh
set -euo pipefail
root=$PWD
stage=$root/.worktrees/hb-ft-2x-cff1-plain-unhinted
base=$root/.worktrees/hb-ft-2x-stacked-native-subset/target/stacked-trial
trial=$stage/target/stacked/release/sofel-bench
data=$stage/target/testdata
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
for kind in base trial; do
  bin=$base
  [[ $kind == trial ]] && bin=$trial
  $bin --once --filter SourceSansPro-Regular --testdata $data > $raw/cff1-plain-unhinted-$kind-source-once.out 2> $raw/cff1-plain-unhinted-$kind-source-once.err
  print "$kind source once exit=0 stdout=$(wc -l < $raw/cff1-plain-unhinted-$kind-source-once.out) stderr=$(wc -l < $raw/cff1-plain-unhinted-$kind-source-once.err)"
done
cmp $raw/cff1-plain-unhinted-base-source-once.out $raw/cff1-plain-unhinted-trial-source-once.out
cmp $raw/cff1-plain-unhinted-base-source-once.err $raw/cff1-plain-unhinted-trial-source-once.err
print 'source once outputs equal'
