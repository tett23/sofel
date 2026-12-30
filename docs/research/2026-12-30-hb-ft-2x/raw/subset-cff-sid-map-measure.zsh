#!/bin/zsh
set -euo pipefail
root=/Users/tett23/repositories/src/github.com/tett23/sofel
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
manifest=$raw/subset-cff-sid-map-measure-manifest.tsv
[[ ! -e $manifest ]] || { print -u2 "Existing manifest: $manifest"; exit 1; }
print 'round\torder\troute\tstarted_utc\tended_utc' > $manifest
for round in 1 2 3; do
  if (( round == 2 )); then
    routes=(trial base)
  else
    routes=(base trial)
  fi
  order=0
  for route in ${routes[@]}; do
    (( order += 1 ))
    started=$(date -u '+%Y-%m-%dT%H:%M:%SZ')
    zsh $raw/subset-cff-sid-map-one.zsh $route measure $round
    ended=$(date -u '+%Y-%m-%dT%H:%M:%SZ')
    print "$round\t$order\t$route\t$started\t$ended" >> $manifest
  done
done
