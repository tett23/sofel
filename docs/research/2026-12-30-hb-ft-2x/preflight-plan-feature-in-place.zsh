set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-plan-feature-in-place"
base="$root/.worktrees/hb-ft-2x-stage-feature-borrow/target/fresh-plan/release/sofel-bench"
cd "$stage"
rg -q "^test result: ok. 66 passed" "$raw/plan-feature-in-place-tests.log"
trial="$stage/target/fresh-plan/release/sofel-bench"
if [[ ! -x "$trial" ]]; then
  CARGO_INCREMENTAL=0 cargo build --offline --release -j 2 --manifest-path bench/Cargo.toml --target-dir target/fresh-plan > "$raw/plan-feature-in-place-build.log" 2>&1
fi
for case_name in roboto devanagari gulzar duployan; do
  manifest="$raw/plan-feature-in-place-$case_name.manifest"
  "$trial" --prepared-plan-preflight --case "$case_name" --manifest "$manifest" > "$raw/plan-feature-in-place-$case_name-preflight.txt"
  cmp "$manifest" "$raw/prepared-fresh-plans-$case_name.manifest"
done
