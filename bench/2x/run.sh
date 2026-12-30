#!/bin/sh
# usage: run.sh NAME BINARY [FILTER] [MS]  - three shards in parallel, joined into out/NAME.tsv
cd "${WT:-/private/tmp/claude/sofel-2x/wt}"
o=../out; rm -f $o/$1-[012].tsv
for i in 0 1 2; do
  SOFEL_SHARD=$i/3 SOFEL_PAIRED_MS=${4:-250} SOFEL_PAIRED=$o/$1-$i.tsv $2 ${3:+--filter "$3"} >/dev/null 2>$o/$1-$i.err || { echo "shard $i failed"; tail -3 $o/$1-$i.err; } &
done; wait
cat $o/$1-[012].tsv > $o/$1.tsv
