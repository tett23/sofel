#!/bin/sh
# Reproduce all diverse-character benchmarks, HarfBuzz/FreeType comparisons,
# sampled TSV testdata dumps, and macOS `sample` profiler outputs.
# Usage: sh run-bench.sh [--skip-profile]
# Outputs go to <YYYY-MM-DD>-<commit>/profiles next to this script, named by
# the run date and the measured commit, so earlier runs stay for comparison.
set -eu

here=$(cd "$(dirname "$0")" && pwd)
root=$(cd "$here/../../.." && pwd)
target_dir=$root/target/diverse-bench
bin=$target_dir/release/sofel-diverse-char-research
run_dir=$here/$(date +%Y-%m-%d)-$(git -C "$root" rev-parse --short=8 HEAD)
profiles=$run_dir/profiles

sh "$here/fetch-fonts.sh"
sh "$here/build-c.sh"

CARGO_INCREMENTAL=0 cargo build --release --manifest-path "$here/Cargo.toml" --target-dir "$target_dir"

mkdir -p "$here/testdata" "$profiles"
git -C "$root" status --porcelain=v1 -- crates > "$run_dir/worktree-status.txt"

SOFEL_ROOT="$root" "$bin" --dump-testdata "$here/testdata" | tee "$profiles/bench_results.txt"
SOFEL_ROOT="$root" "$bin" --micro | tee "$profiles/micro_results.txt"

if [ "${1:-}" = "--skip-profile" ]; then
  exit 0
fi

if ! command -v sample >/dev/null 2>&1; then
  echo "run-bench.sh: macOS sample command not found; skipping raw profile capture" >&2
  exit 0
fi

modes="sofel_mixed_cached sofel_outline_cached sofel_render_face_cached sofel_shape_unplanned sofel_hint_native sofel_hint_auto sofel_color freetype_mixed harfbuzz_mixed sofel_string_unhinted sofel_string_mixed hb_ft_string_unhinted hb_ft_string_mixed hb_string_mixed"
for mode in $modes; do
  log=$(mktemp "${TMPDIR:-/tmp}/sofel-prof-${mode}.XXXXXX")
  SOFEL_ROOT="$root" "$bin" --profile "$mode" 8 > /dev/null 2>"$log" &
  pid=$!
  i=0
  while [ "$i" -lt 200 ]; do
    if grep -q "PROFILE_READY" "$log" 2>/dev/null; then
      break
    fi
    sleep 0.1
    i=$((i + 1))
  done
  sample "$pid" 4 1 -file "$profiles/profile_${mode}.txt" >/dev/null 2>&1 || true
  wait "$pid" || true
  rm -f "$log"
  echo "Captured $profiles/profile_${mode}.txt"
done

alloc_modes="sofel_mixed_cached sofel_outline_cached sofel_render_face_cached sofel_shape_unplanned sofel_hint_native sofel_hint_auto sofel_color sofel_string_unhinted sofel_string_mixed"
for mode in $alloc_modes; do
  raw_out=$(SOFEL_ROOT="$root" "$bin" --rust-alloc "$mode" 2>/dev/null)
  base=$(printf '%s\n' "$raw_out" | awk -F'\t' '/^ALLOC_MODE/ { print $4 }')
  out_file="$profiles/rust_alloc_${mode}.txt"
  {
    printf '%s\n' "$raw_out" | grep -E '^(ALLOC_MODE|ALLOC_TOTAL)'
    printf '%s\n' "$raw_out" | awk -F'\t' '/^STACK/ { print $2 "\t" $3 "\t" $4 "\t" $5 }' | while IFS="$(printf '\t')" read -r c b m addrs; do
      clean_addrs=$(printf '%s' "${addrs#addrs=}" | tr ',' ' ')
      sym=$(printf '%s\n' "$clean_addrs" | tr ' ' '\n' | xargs xcrun atos -o "$bin" -l "$base" 2>/dev/null | tr '\n' '|' | sed 's/|$//')
      printf '%s\t%s\t%s\t%s\n' "$c" "$b" "$m" "$sym"
    done
  } > "$out_file"
  echo "Captured $profiles/rust_alloc_${mode}.txt"
done

if command -v cargo-instruments >/dev/null 2>&1 && command -v xcrun >/dev/null 2>&1; then
  traces_dir="$root/target/diverse-bench-traces"
  mkdir -p "$traces_dir"
  inst_modes="baseline_noop sofel_mixed_cached freetype_mixed harfbuzz_mixed sofel_string_unhinted sofel_string_mixed hb_ft_string_unhinted hb_ft_string_mixed hb_string_mixed"
  for mode in $inst_modes; do
    rm -rf "$traces_dir/alloc_${mode}.trace"
    SOFEL_ROOT="$root" CARGO_TARGET_DIR="$target_dir" CARGO_INCREMENTAL=0 \
      cargo instruments --release --manifest-path "$here/Cargo.toml" -t alloc --no-open \
      -o "$traces_dir/alloc_${mode}.trace" -- --trace-once "$mode" >/dev/null 2>&1 || true
    xcrun xctrace export --input "$traces_dir/alloc_${mode}.trace" \
      --xpath '/trace-toc/run[@number="1"]/tracks/track[@name="Allocations"]/details/detail[@name="Statistics"]' \
      > "$profiles/xctrace_alloc_stats_${mode}.xml" 2>/dev/null || true
    echo "Captured $profiles/xctrace_alloc_stats_${mode}.xml"
    if [ "$mode" != "baseline_noop" ]; then
      rm -rf "$traces_dir/time_${mode}.trace"
      SOFEL_ROOT="$root" CARGO_TARGET_DIR="$target_dir" CARGO_INCREMENTAL=0 \
        cargo instruments --release --manifest-path "$here/Cargo.toml" -t time --no-open \
        -o "$traces_dir/time_${mode}.trace" -- --trace-once "$mode" >/dev/null 2>&1 || true
      xcrun xctrace export --input "$traces_dir/time_${mode}.trace" \
        --xpath '/trace-toc/run[@number="1"]/data/table[@schema="time-profile"]' \
        > "$traces_dir/time_${mode}.xml" 2>/dev/null || true
      echo "Captured $traces_dir/time_${mode}.xml"
    fi
  done
fi
