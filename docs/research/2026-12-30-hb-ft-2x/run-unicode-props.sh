#!/bin/sh
# Compare two sofel source trees against a common, already built HarfBuzz.
set -eu
baseline=$1
trial=$2
raw=$3
here=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd)
work=$(mktemp -d)
printf 'Benchmark binaries: %s\n' "$work"
references=$baseline/target/bench-c/aarch64-apple-darwin
text=$baseline/target/testdata/harfbuzz/perf/texts

for flavor in generic trial; do
  case "$flavor" in
    generic) source=$baseline ;;
    trial) source=$trial ;;
  esac
  dir=$work/$flavor
  mkdir -p "$dir/src"
  cp "$here/unicode-props-bench.rs" "$dir/src/main.rs"
  cp "$baseline/bench/src/paired.rs" "$dir/src/paired.rs"
  cat >"$dir/Cargo.toml" <<MANIFEST
[package]
name = "unicode-props-bench"
version = "0.0.0"
edition = "2024"

[dependencies]
sofel-unicode = { path = "$source/crates/sofel-unicode" }

[profile.release]
lto = "fat"
codegen-units = 1
debug = 1
MANIFEST
  RUSTFLAGS="-L native=$references -l static=harfbuzz -l dylib=c++"     cargo build --offline --release --manifest-path "$dir/Cargo.toml"
  "$dir/target/release/unicode-props-bench" "$text"
done

for run in 1 2 3; do
  case "$run" in
    2) order='trial generic' ;;
    *) order='generic trial' ;;
  esac
  for flavor in $order; do
    SOFEL_PAIRED_MS=150 SOFEL_PAIRED="$raw/unicode-$flavor-$run.tsv"       "$work/$flavor/target/release/unicode-props-bench" "$text"
  done
done
