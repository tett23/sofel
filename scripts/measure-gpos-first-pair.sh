#!/bin/bash
# Cross over the combined baseline and the PairPos format 2 first-glyph index.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
baseline=f0d5b730da05906df112fc5f1343f73f5230e23e
out="${RUNNER_TEMP:?}/gpos-first-pair"
base="$RUNNER_TEMP/gpos-first-pair-base"
data="$root/target/testdata"
cpu=$(awk '$1 == "Cpus_allowed_list:" { split($2, cpus, /[-,]/); print cpus[1] }' /proc/self/status)
test -n "$cpu"
mkdir -p "$out"
git worktree add --detach "$base" "$baseline"
mkdir -p "$base/target"
ln -s "$root/target/bench-c" "$base/target/bench-c"
# Both versions use the same trial harness and plan-construction items.
cp bench/src/harness.rs bench/src/shape.rs "$base/bench/src/"

{
    printf 'Baseline=%s\nCandidate=%s\nCPU=%s\nImageVersion=%s\n' \
        "$baseline" "$(git rev-parse HEAD)" "$cpu" "${ImageVersion:-}"
    printf 'Warmup batches=1\nMeasured batches=5\nOrder=A B B A\n'
    cat /etc/os-release
    lscpu
    rustc -Vv
    wasmtime --version
    git -C "$data/harfbuzz" rev-parse HEAD
} > "$out/environment.txt"

for variant in A B; do
    if [ "$variant" = A ]; then tree="$base"; else tree="$root"; fi
    cargo build --locked --release --manifest-path "$tree/bench/Cargo.toml" \
        > "$out/build-native-$variant.log" 2>&1
    cargo build --locked --release --manifest-path "$tree/bench/Cargo.toml" \
        --target wasm32-wasip1 > "$out/build-wasi-$variant.log" 2>&1
done

selectors=('react-dom.txt' 'shaping en-thelittleprince.txt' 'Gulzar-Regular' 'NotoSansDuployan-Regular' 'shaping ja-runs.txt')
fonts=('SourceSerifVariable-Roman' 'Roboto-Regular' 'Gulzar-Regular' 'NotoSansDuployan-Regular' 'Mplus1p-Regular')
counts=(5 1 2 1 2)
printf 'platform\tround\tvariant\tfont\titem\tsofel (us, MAD)\tHarfBuzz (us, MAD)\tsofel / HarfBuzz\n' \
    > "$out/results.tsv"
for platform in native wasi; do
    for workload in "${!selectors[@]}"; do
        round=0
        for variant in A B B A; do
            round=$((round + 1))
            if [ "$variant" = A ]; then tree="$base"; else tree="$root"; fi
            log="$out/$platform-$round-${fonts[workload]}-$variant.log"
            if [ "$platform" = native ]; then
                taskset -c "$cpu" "$tree/bench/target/release/sofel-bench" \
                    --filter "${selectors[workload]}" --testdata "$data" > "$log" 2>&1
            else
                taskset -c "$cpu" wasmtime run -W exceptions=y --dir "$data" \
                    "$tree/bench/target/wasm32-wasip1/release/sofel-bench.wasm" \
                    --filter "${selectors[workload]}" --testdata "$data" > "$log" 2>&1
            fi
            awk -F '|' -v platform="$platform" -v round="$round" -v variant="$variant" \
                -v font="${fonts[workload]}" -v expected="${counts[workload]}" '
                function trim(s) { sub(/^ +/, "", s); sub(/ +$/, "", s); return s }
                NF == 9 && trim($3) == font &&
                    (trim($2) ~ /^shaping / ||
                     (font == "SourceSerifVariable-Roman" && trim($2) ~ /^(first shaping|shape plan) /)) {
                    printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n",
                        platform, round, variant, font, trim($2), trim($4), trim($7), trim($8)
                    rows++
                }
                END {
                    if (rows != expected) {
                        printf "expected %i rows for %s, found %i\n", expected, font, rows > "/dev/stderr"
                        exit 1
                    }
                }
            ' "$log" >> "$out/results.tsv"
        done
    done
done

# Two platforms, four observations and eleven selected items each.
test "$(awk 'END { print NR - 1 }' "$out/results.tsv")" = 88
printf 'Collected 88 rows in A–B–B–A order.\n' >> "$GITHUB_STEP_SUMMARY"
