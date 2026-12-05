#!/bin/bash
# Compare the full-text shaping workloads on one pinned Linux runner.
set -euo pipefail

root=$(cd "$(dirname "$0")/.." && pwd)
cd "$root"
stock=268fe2e25b7339c1e6fe562439967635c6eb19ac
combined=f0d5b730da05906df112fc5f1343f73f5230e23e
work="${RUNNER_TEMP:?}/shaping-crossover-trees"
out="$RUNNER_TEMP/shaping-crossover"
data="$root/target/testdata"
shape_files=(
    crates/sofel-shape/src/layout/apply.rs
    crates/sofel-shape/src/layout/mod.rs
)
cpu=$(awk '$1 == "Cpus_allowed_list:" { split($2, cpus, /[-,]/); print cpus[1] }' /proc/self/status)
test -n "$cpu"
mkdir -p "$out" "$work"
git worktree add --detach "$work/A" "$stock"
git worktree add --detach "$work/B" "$combined"
git worktree add --detach "$work/C" "$combined"
git -C "$work/C" restore --source="$stock" --worktree -- "${shape_files[@]}"
git -C "$work/C" diff --name-only > "$out/shape-reverted-files.txt"
printf '%s\n' "${shape_files[@]}" | cmp - "$out/shape-reverted-files.txt"
git -C "$work/C" diff --exit-code "$stock" -- "${shape_files[@]}"
git -C "$work/C" diff --stat > "$out/shape-reverted-diff.txt"

{
    printf 'A stock=%s\nB combined=%s\nC base=%s (two shaping files from A)\n' "$stock" "$combined" "$combined"
    printf 'Probe=%s\nCPU=%s\nImageVersion=%s\n' "$(git rev-parse HEAD)" "$cpu" "${ImageVersion:-}"
    printf 'Warmup batches=1\nMeasured batches=5\n'
    cat /etc/os-release
    lscpu
    rustc -Vv
    wasmtime --version
    git -C "$data/harfbuzz" rev-parse HEAD
    git -C "$data/freetype" rev-parse HEAD
} > "$out/environment.txt"

for variant in A B C; do
    tree="$work/$variant"
    mkdir -p "$tree/target"
    ln -s "$root/target/bench-c" "$tree/target/bench-c"
    # The stock and combined revisions already use the same harness.
    # Apply the identical trial batch counts to all three builds.
    cp bench/src/harness.rs "$tree/bench/src/harness.rs"
    cargo build --locked --release --manifest-path "$tree/bench/Cargo.toml" \
        > "$out/build-native-$variant.log" 2>&1
    cargo build --locked --release --manifest-path "$tree/bench/Cargo.toml" \
        --target wasm32-wasip1 > "$out/build-wasi-$variant.log" 2>&1
done

selectors=('Gulzar-Regular' 'NotoSansDuployan-Regular' 'shaping ja-runs.txt')
fonts=('Gulzar-Regular' 'NotoSansDuployan-Regular' 'Mplus1p-Regular')
counts=(2 1 2)
printf 'platform\tblock\torder\tvariant\tfont\titem\tsofel (us, MAD)\tHarfBuzz (us, MAD)\tsofel / HarfBuzz\n' \
    > "$out/results.tsv"
for platform in native wasi; do
    block=0
    for order in ABC BCA CAB CBA ACB BAC; do
        block=$((block + 1))
        for workload in "${!selectors[@]}"; do
            for ((position = 0; position < 3; position++)); do
                variant=${order:position:1}
                tree="$work/$variant"
                log="$out/$platform-$block-${fonts[workload]}-$variant.log"
                if [ "$platform" = native ]; then
                    taskset -c "$cpu" "$tree/bench/target/release/sofel-bench" \
                        --filter "${selectors[workload]}" --testdata "$data" > "$log" 2>&1
                else
                    taskset -c "$cpu" wasmtime run -W exceptions=y --dir "$data" \
                        "$tree/bench/target/wasm32-wasip1/release/sofel-bench.wasm" \
                        --filter "${selectors[workload]}" --testdata "$data" > "$log" 2>&1
                fi
                awk -F '|' -v platform="$platform" -v block="$block" -v order="$order" \
                    -v variant="$variant" -v font="${fonts[workload]}" -v expected="${counts[workload]}" '
                    function trim(s) { sub(/^ +/, "", s); sub(/ +$/, "", s); return s }
                    NF == 9 && trim($3) == font && trim($2) ~ /^shaping / {
                        printf "%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n",
                            platform, block, order, variant, font, trim($2), trim($4), trim($7), trim($8)
                        rows++
                    }
                    END {
                        if (rows != expected) {
                            printf "expected %i full-text rows for %s, found %i\n", expected, font, rows > "/dev/stderr"
                            exit 1
                        }
                    }
                ' "$log" >> "$out/results.tsv"
            done
        done
    done
done

# Six orders, three variants and five selected items on each of two platforms.
test "$(awk 'END { print NR - 1 }' "$out/results.tsv")" = 180
printf 'Collected 180 full-text rows across six crossover orders.\n' >> "$GITHUB_STEP_SUMMARY"
