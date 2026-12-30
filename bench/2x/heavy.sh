#!/bin/sh
# usage: heavy.sh COMMAND...  - run a build or a test suite in one of two shared slots, niced, with 3 jobs
s=/private/tmp/claude/sofel-2x/slots; mkdir -p $s
while :; do
  for i in 1 2; do
    if mkdir $s/$i 2>/dev/null; then echo $$ > $s/$i/pid; trap 'rm -rf $s/$i' EXIT; trap 'exit 130' INT TERM
      CARGO_BUILD_JOBS=3 CARGO_INCREMENTAL=0 nice -n 5 "$@"; exit $?; fi
    p=$(cat $s/$i/pid 2>/dev/null); [ -n "$p" ] && [ -n "$(find $s/$i -maxdepth 0 -mmin +20)" ] && rm -rf $s/$i
  done; sleep 2
done
