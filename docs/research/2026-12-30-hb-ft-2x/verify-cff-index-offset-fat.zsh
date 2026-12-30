#!/bin/zsh
set -euo pipefail
root=$PWD
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
data=$root/.worktrees/hb-ft-2x-subset-prepared-replay/target/testdata
control=$root/.worktrees/hb-ft-2x-subset-prepared-replay/target/paired/release/sofel-bench
trial=$root/.worktrees/hb-ft-2x-cff-index-offset/target/paired-fat-remeasure/release/sofel-bench
filter='subset (|subset prepared |subset unicode range |preprocess'
for route in control trial; do
  dir=/private/tmp/sofel-0342-fat-$route-outputs
  if [[ -e $dir ]]; then
    print -u2 "output directory already exists: $dir"
    exit 1
  fi
  mkdir $dir
  env SOFEL_0322_NO_HASH=1 SOFEL_0322_DUMP_DIR=$dir ${(P)route} --once --filter "$filter" --testdata $data > $raw/cff-index-offset-fat-$route-once.out 2> $raw/cff-index-offset-fat-$route-once.err
  print "$route once_exit=0 files=$(ls -1 $dir | wc -l | tr -d ' ')"
done
table=$raw/cff-index-offset-fat-byte-comparison.tsv
print 'item\tcontrol_sofel_bytes\tcontrol_hb_bytes\ttrial_sofel_bytes\ttrial_hb_bytes\tcontrol_sofel_hb\ttrial_sofel_hb\tsofel_control_trial\thb_control_trial' > $table
count=0
mismatches=0
for control_sofel in /private/tmp/sofel-0342-fat-control-outputs/*__sofel; do
  key=${control_sofel:t}
  key=${key%__sofel}
  control_hb=/private/tmp/sofel-0342-fat-control-outputs/${key}__hb
  trial_sofel=/private/tmp/sofel-0342-fat-trial-outputs/${key}__sofel
  trial_hb=/private/tmp/sofel-0342-fat-trial-outputs/${key}__hb
  for file in $control_hb $trial_sofel $trial_hb; do
    [[ -f $file ]] || { print -u2 "missing $file"; exit 1; }
  done
  sizes=($(stat -f%z $control_sofel $control_hb $trial_sofel $trial_hb))
  checks=()
  for pair in "$control_sofel $control_hb" "$trial_sofel $trial_hb" "$control_sofel $trial_sofel" "$control_hb $trial_hb"; do
    parts=($=pair)
    if cmp -s $parts[1] $parts[2]; then
      checks+=(same)
    else
      checks+=(DIFF)
      mismatches=$((mismatches + 1))
    fi
  done
  print "$key\t$sizes[1]\t$sizes[2]\t$sizes[3]\t$sizes[4]\t$checks[1]\t$checks[2]\t$checks[3]\t$checks[4]" >> $table
  count=$((count + 1))
done
print "items=$count pair_mismatches=$mismatches"
[[ $count -eq 72 && $mismatches -eq 0 ]]
