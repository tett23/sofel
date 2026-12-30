#!/bin/sh
set -eu
cd "$1"
raw=$2
kind=$3
flavor=$4
if [ "$kind" = paired ]; then
  bin="./target/paired-$flavor/release/sofel-bench"
  SOFEL_PAIRED_MS=20000 SOFEL_ONLY=1 SOFEL_PAIRED="/private/tmp/sofel-profile-$$.tsv"     "$bin" --filter 'outline 48px wght=500' > /dev/null 2>"$raw/codegen-paired-$flavor-profile-bench.err" &
else
  bin="./target/diverse-$flavor/release/sofel-diverse-char-research"
  SOFEL_ROOT="$PWD" "$bin" --profile sofel_string_unhinted 12     > /dev/null 2>"$raw/codegen-diverse-$flavor-profile-bench.err" &
fi
pid=$!
trap 'kill "$pid" 2>/dev/null || true' EXIT
if [ "$kind" = paired ]; then
  sleep 2
else
  attempts=0
  until rg -q '^PROFILE_READY ' "$raw/codegen-diverse-$flavor-profile-bench.err"; do
    kill -0 "$pid"
    attempts=$((attempts + 1))
    test "$attempts" -lt 300
    sleep 1
  done
fi
/usr/bin/sample "$pid" 3 1 -file "$raw/codegen-$kind-$flavor-profile.txt"
