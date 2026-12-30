#!/bin/sh
# usage: shape-prof.sh BIN 'filter' [secs-before] [lines]
f=$(mktemp -t prof)
SOFEL_PAIRED=/dev/null SOFEL_PAIRED_MS=9000 $1 --filter "$2" >/dev/null 2>&1 &
p=$!; sleep ${3:-2.5}; sample $p 4 -file $f >/dev/null 2>&1; kill $p 2>/dev/null; wait $p 2>/dev/null
python3 -I /private/tmp/claude/sofel-2x/notes/shape-prof.py $f $1 ${4:-40}
