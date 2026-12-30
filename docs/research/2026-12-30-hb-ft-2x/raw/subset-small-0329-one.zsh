#!/bin/zsh
set -euo pipefail
route=${1:?control-or-trial}
case_name=${2:?sans10-or-han10-or-roboto42}
kind=${3:?smoke-or-measure-or-profile}
number=${4:-1}
root=/Users/tett23/repositories/src/github.com/tett23/sofel
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
data=$root/.worktrees/hb-ft-2x-subset-output-scope-trial/target/testdata
[[ $route == control || $route == trial ]] || exit 2
case $case_name in
  sans10)
    filter=SourceSansPro-Regular.otf
    shard=2/8
    expected_font=SourceSansPro-Regular.otf
    expected_item='subset unicode range 10, retain-gids'
    ;;
  han10)
    filter=SourceHanSans-Regular_subset.otf
    shard=2/10
    expected_font=SourceHanSans-Regular_subset.otf
    expected_item='subset unicode range 10, retain-gids'
    ;;
  roboto42)
    filter='subset (42 glyphs, retain-gids)'
    shard=0/1
    expected_font=Roboto-Regular
    expected_item='subset (42 glyphs, retain-gids)'
    ;;
  *) exit 2 ;;
esac
case $kind in
  smoke) budget=150 ;;
  measure) budget=150 ;;
  profile) budget=30000 ;;
  *) exit 2 ;;
esac
log=$raw/subset-small-0329-$route-$case_name-$kind-$number
[[ ! -e $log.tsv ]] || { print -u2 "Existing TSV: $log.tsv"; exit 1; }
if [[ $kind == profile ]]; then
  print "PROFILE_READY pid=$$ route=$route case=$case_name filter=$filter shard=$shard"
  exec env -u SOFEL_0322_DUMP_DIR SOFEL_0322_NO_HASH=1 SOFEL_ONLY=1 SOFEL_SHARD=$shard SOFEL_PAIRED=$log.tsv SOFEL_PAIRED_MS=$budget /private/tmp/sofel-0322-$route --filter "$filter" --testdata $data > $log.out 2> $log.err
fi
env -u SOFEL_0322_DUMP_DIR -u SOFEL_ONLY SOFEL_0322_NO_HASH=1 SOFEL_SHARD=$shard SOFEL_PAIRED=$log.tsv SOFEL_PAIRED_MS=$budget /private/tmp/sofel-0322-$route --filter "$filter" --testdata $data > $log.out 2> $log.err
awk -F '\t' -v font="$expected_font" -v item="$expected_item" 'NR==1 {if ($1!=font || $2!=item || $4<=0 || $5<=0 || $10<=0 || $11<=0) exit 1} END {if (NR!=1) exit 1}' $log.tsv
print "$route $case_name $kind rows=1 font=$expected_font item=$expected_item"
