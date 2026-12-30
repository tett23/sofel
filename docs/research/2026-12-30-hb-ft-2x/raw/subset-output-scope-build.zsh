#!/bin/zsh
set -euo pipefail
root=/Users/tett23/repositories/src/github.com/tett23/sofel
wt=$root/.worktrees/hb-ft-2x-subset-output-scope-trial
raw=$root/docs/research/2026-12-30-hb-ft-2x/raw
trial_patch=$root/docs/research/2026-12-30-hb-ft-2x/subset-table-bulk-trial.patch
cd $wt
if [[ ${SOFEL_0322_RESUME_CONTROL:-0} != 1 ]]; then
  patch -p1 --dry-run -R < $trial_patch > $raw/subset-output-scope-reverse-dryrun.log
  patch -p1 -R < $trial_patch > $raw/subset-output-scope-reverse.log
fi
print "control_source_ready $(date -u +%Y-%m-%dT%H:%M:%SZ)"
start=$(date +%s)
CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline --release -j2 --manifest-path bench/Cargo.toml --bin sofel-bench --target-dir target/paired > $raw/subset-output-scope-control-build.log 2>&1
cp -c target/paired/release/sofel-bench /private/tmp/sofel-0322-control
print "control_build_seconds=$(( $(date +%s) - start ))"
patch -p1 --dry-run < $trial_patch > $raw/subset-output-scope-forward-dryrun.log
patch -p1 < $trial_patch > $raw/subset-output-scope-forward.log
print "trial_source_ready $(date -u +%Y-%m-%dT%H:%M:%SZ)"
start=$(date +%s)
CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1 cargo build --offline --release -j2 --manifest-path bench/Cargo.toml --bin sofel-bench --target-dir target/paired > $raw/subset-output-scope-trial-build.log 2>&1
cp -c target/paired/release/sofel-bench /private/tmp/sofel-0322-trial
print "trial_build_seconds=$(( $(date +%s) - start ))"
shasum -a 256 /private/tmp/sofel-0322-control /private/tmp/sofel-0322-trial
