#!/bin/sh
set -eu
cd "$1"
raw=$2
filter='outline 48px wght=500|Unicode properties|raster 48px|shaping ja-'
for flavor in generic native; do
  bin="./target/paired-$flavor/release/sofel-bench"
  "$bin" --once --filter "$filter" >"$raw/codegen-$flavor-once.txt" 2>"$raw/codegen-$flavor-once.err"
done
for run in 1 2 3; do
  case "$run" in
    2) order='native generic' ;;
    *) order='generic native' ;;
  esac
  for flavor in $order; do
    bin="./target/paired-$flavor/release/sofel-bench"
    SOFEL_PAIRED_MS=150 SOFEL_PAIRED="$raw/codegen-$flavor-$run.tsv"       "$bin" --filter "$filter" >"$raw/codegen-$flavor-$run.txt" 2>"$raw/codegen-$flavor-$run.err"
  done
done
