set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
archive="${raw:h}"
stage="$root/.worktrees/hb-ft-2x-plan-feature-in-place"
map="crates/sofel-shape/src/layout/map.rs"
bench="bench/src/shape.rs"
work=$(mktemp -d /private/tmp/sofel-0324-verify.XXXXXX)
cd "$stage"
cp "$map" "$work/trial-map.rs"
cp "$bench" "$work/original-shape.rs"
cp target/fresh-plan/release/sofel-bench "$work/timed-sofel-bench"
trap 'cp "$work/trial-map.rs" "$map"; cp "$work/original-shape.rs" "$bench"; cp "$work/timed-sofel-bench" target/fresh-plan/release/sofel-bench' EXIT
patch -p1 < "$archive/plan-feature-in-place-exact-preflight.patch"

for kind in trial control; do
  if [[ "$kind" == control ]]; then
    cp "$root/.worktrees/hb-ft-2x-stage-feature-borrow/$map" "$map"
  fi
  CARGO_INCREMENTAL=0 cargo build --offline --release -j 2 --manifest-path bench/Cargo.toml \
    --target-dir target/fresh-plan > "$raw/plan-feature-in-place-exact-$kind-build.log" 2>&1
  cp target/fresh-plan/release/sofel-bench "$work/$kind"
  for case_name in roboto devanagari gulzar duployan; do
    "$work/$kind" --prepared-plan-preflight --case "$case_name" --emit-sofel-outputs \
      --manifest "$work/$kind-$case_name.manifest" > "$work/$kind-$case_name.output"
  done
done

for case_name in roboto devanagari gulzar duployan; do
  cmp "$work/control-$case_name.manifest" "$work/trial-$case_name.manifest"
  cmp "$work/control-$case_name.output" "$work/trial-$case_name.output"
  rg -c '^OUTPUT ' "$work/trial-$case_name.output"
  tail -1 "$work/trial-$case_name.output"
  shasum -a 256 "$work/"{control,trial}"-$case_name.output"
done
