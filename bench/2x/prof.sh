#!/bin/sh
# usage: prof.sh BINARY FILTER [SECONDS] - sample the benchmark while it runs one filter; print the hottest frames
cd "${WT:-/private/tmp/claude/sofel-2x/wt}"
t=$(mktemp -d "$TMPDIR/p.XXXXXX"); SOFEL_PAIRED_MS=60000 SOFEL_PAIRED=$t/x SOFEL_ONLY=${ONLY:-sofel} $1 --filter "$2" >/dev/null 2>&1 & p=$!
sleep 1.5; sample $p ${3:-3} -file $t/s >/dev/null 2>$t/e || cat $t/e; kill $p
sed -n '/Sort by top of stack/,/Binary Images/p' $t/s | head -${4:-30}
