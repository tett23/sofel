#!/bin/zsh
set -euo pipefail
root=/Users/tett23/repositories/src/github.com/tett23/sofel
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
manifest=$raw/subset-small-0329-measure-manifest.tsv
[[ ! -e $manifest ]] || { print -u2 "Existing manifest: $manifest"; exit 1; }
print 'round\torder\troute\tcase\tstarted_utc\tended_utc' > $manifest
for round in 1 2 3; do
  if (( round == 2 )); then
    routes=(trial control)
  else
    routes=(control trial)
  fi
  for case_name in sans10 han10 roboto42; do
    order=0
    for route in ${routes[@]}; do
      (( order += 1 ))
      started=$(date -u '+%Y-%m-%dT%H:%M:%SZ')
      zsh /private/tmp/sofel-0329-one.zsh $route $case_name measure $round
      ended=$(date -u '+%Y-%m-%dT%H:%M:%SZ')
      print "$round\t$order\t$route\t$case_name\t$started\t$ended" >> $manifest
    done
  done
done
