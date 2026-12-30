#!/bin/zsh
set -euo pipefail
root=/Users/tett23/repositories/src/github.com/tett23/sofel
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
data=$root/.worktrees/hb-ft-2x-subset-output-scope-trial/target/testdata
filter='subset (|subset prepared |subset unicode range |preprocess'
for number in 1 2 3; do
  order=(control trial)
  modes=(fnv len)
  if (( number == 2 )); then
    order=(trial control)
    modes=(len fnv)
  fi
  for mode in $modes; do
    for route in $order; do
      log=$raw/subset-output-scope-$mode-$route-$number
      [[ ! -e $log.tsv ]] || { print -u2 "Existing result: $log.tsv"; exit 1; }
      if [[ $mode == len ]]; then
        env -u SOFEL_0322_DUMP_DIR SOFEL_0322_NO_HASH=1 SOFEL_PAIRED=$log.tsv SOFEL_PAIRED_MS=150 /private/tmp/sofel-0322-$route --filter "$filter" --testdata $data > $log.out 2> $log.err
      else
        env -u SOFEL_0322_DUMP_DIR -u SOFEL_0322_NO_HASH SOFEL_PAIRED=$log.tsv SOFEL_PAIRED_MS=150 /private/tmp/sofel-0322-$route --filter "$filter" --testdata $data > $log.out 2> $log.err
      fi
      rows=$(wc -l < $log.tsv | tr -d ' ')
      print "$mode $route round=$number rows=$rows"
      [[ $rows -eq 75 ]] || exit 1
    done
  done
done
