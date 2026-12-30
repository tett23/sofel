set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
stage="$root/.worktrees/hb-ft-2x-plan-feature-in-place"
base="$root/.worktrees/hb-ft-2x-stage-feature-borrow/target/fresh-plan/release/sofel-bench"
cd "$stage"
cases=("$@")
if (( ${#cases} == 0 )); then
  cases=(roboto devanagari gulzar duployan)
fi
rg -q "^test result: ok. 66 passed" "$raw/plan-feature-in-place-tests.log"
trial="$stage/target/fresh-plan/release/sofel-bench"
if [[ ! -x "$trial" ]]; then
  CARGO_INCREMENTAL=0 cargo build --offline --release -j 2 --manifest-path bench/Cargo.toml --target-dir target/fresh-plan > "$raw/plan-feature-in-place-build.log" 2>&1
fi
for case_name in "${cases[@]}"; do
  manifest="$raw/plan-feature-in-place-$case_name.manifest"
  preflight="$raw/plan-feature-in-place-$case_name-preflight.txt"
  if ! rg -q '^PREFLIGHT_OK' "$preflight"; then
    "$trial" --prepared-plan-preflight --case "$case_name" --manifest "$manifest" > "$preflight"
  fi
  cmp "$manifest" "$raw/prepared-fresh-plans-$case_name.manifest"
done
for rep in 1 2 3; do
  order=(control trial)
  reverse=()
  if (( rep == 2 )); then
    order=(trial control)
    reverse=(--reverse)
  fi
  for kind in "${order[@]}"; do
    bench="$base"
    if [[ "$kind" == trial ]]; then bench="$trial"; fi
    log="$raw/plan-feature-in-place-$kind-$rep.txt"
    test ! -e "$log"
    for case_name in "${cases[@]}"; do
      manifest="$raw/plan-feature-in-place-$case_name.manifest"
      for variant in base alternate; do
        for route in U T B HB ALL; do
          "$bench" --prepared-plan-measure --case "$case_name" --manifest "$manifest" --route "$route" --variant "$variant" --iterations 50 "${reverse[@]}" >> "$log"
        done
      done
    done
  done
done
