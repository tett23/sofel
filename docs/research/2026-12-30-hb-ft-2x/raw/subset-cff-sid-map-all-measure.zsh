#!/bin/zsh
set -euo pipefail
root=/Users/tett23/repositories/src/github.com/tett23/sofel
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
data=$root/.worktrees/hb-ft-2x-subset-output-scope-trial/target/testdata
filter='subset (|subset prepared |subset unicode range |preprocess'
manifest=$raw/subset-cff-sid-map-all-measure-manifest.tsv
[[ ! -e $manifest ]] || { print -u2 "Existing manifest: $manifest"; exit 1; }
print 'round\torder\troute\tstarted_utc\tended_utc\trows' > $manifest
for round in 1 2 3; do
  if (( round == 2 )); then
    routes=(trial base)
  else
    routes=(base trial)
  fi
  order=0
  for route in ${routes[@]}; do
    (( order += 1 ))
    if [[ $route == base ]]; then
      binary=/private/tmp/sofel-0322-trial
    else
      binary=/private/tmp/sofel-0332-sid-map
    fi
    log=$raw/subset-cff-sid-map-all-$route-$round
    [[ ! -e $log.tsv ]] || { print -u2 "Existing TSV: $log.tsv"; exit 1; }
    started=$(date -u '+%Y-%m-%dT%H:%M:%SZ')
    env -u SOFEL_0322_DUMP_DIR -u SOFEL_ONLY SOFEL_0322_NO_HASH=1 SOFEL_PAIRED=$log.tsv SOFEL_PAIRED_MS=150 $binary --filter "$filter" --testdata $data > $log.out 2> $log.err
    ended=$(date -u '+%Y-%m-%dT%H:%M:%SZ')
    rows=$(wc -l < $log.tsv | tr -d ' ')
    print "$round\t$order\t$route\t$started\t$ended\t$rows" >> $manifest
    print "round=$round route=$route rows=$rows"
    [[ $rows -eq 75 ]] || exit 1
  done
done
