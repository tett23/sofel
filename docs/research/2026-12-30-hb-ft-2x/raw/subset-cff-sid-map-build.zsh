#!/bin/zsh
set -euo pipefail
root=/Users/tett23/repositories/src/github.com/tett23/sofel
wt=$root/.worktrees/hb-ft-2x-cff-sid-map
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
cd $wt
print "started_utc=$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
start=$(date +%s)
CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline --release -j2 --manifest-path bench/Cargo.toml --bin sofel-bench --target-dir target/paired > $raw/subset-cff-sid-map-build.log 2>&1
print "build_seconds=$(( $(date +%s) - start ))"
cp -c target/paired/release/sofel-bench /private/tmp/sofel-0332-sid-map
print "ended_utc=$(date -u '+%Y-%m-%dT%H:%M:%SZ')"
shasum -a 256 /private/tmp/sofel-0322-trial /private/tmp/sofel-0332-sid-map
