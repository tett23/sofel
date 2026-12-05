#!/bin/sh
set -eu

out="${RUNNER_TEMP:?}/combined-autohint-toggle"
data="$PWD/target/testdata"
stock=268fe2e25b7339c1e6fe562439967635c6eb19ac
combined=f0d5b730da05906df112fc5f1343f73f5230e23e
without_policy=cf92701c5d54fa98d9f3271fa54e728efb78a87e
cpu=$(awk '$1 == "Cpus_allowed_list:" { split($2, cpus, /[-,]/); print cpus[1] }' /proc/self/status)
test -n "$cpu"
mkdir -p "$out"

{
    printf 'A=%s\nB=%s\nC=%s\n' "$stock" "$combined" "$without_policy"
    printf 'workflow=%s\nCPU=%s\nImageVersion=%s\nsamples=9\n' "$(git rev-parse HEAD)" "$cpu" "${ImageVersion:-}"
    uname -a
    lscpu
    rustc -Vv
    wasmtime --version
    git -C "$data/harfbuzz" rev-parse HEAD
    git -C "$data/freetype" rev-parse HEAD
    git diff --name-status "$combined" "$without_policy"
} > "$out/environment.txt"

for variant in A B C; do
    case "$variant" in
        A) revision="$stock" ;;
        B) revision="$combined" ;;
        C) revision="$without_policy" ;;
    esac
    tree="target/combined-autohint-$variant"
    mkdir -p "$tree/target"
    git archive "$revision" | tar -xf - -C "$tree"
    cp bench/src/main.rs bench/src/harness.rs "$tree/bench/src/"
    ln -s "$PWD/target/bench-c" "$tree/target/bench-c"
    cargo build --release --manifest-path "$tree/bench/Cargo.toml"
    cargo build --release --manifest-path "$tree/bench/Cargo.toml" --target wasm32-wasip1
done

for platform in native wasi; do
    for font in SourceHanSans-Regular_subset RobotoFlex-Variable; do
        for mode in normal light; do
            item="autohint 16px $mode"
            label="$font:$item"
            round=0
            for variant in A B C C B A; do
                round=$((round+1))
                tree="target/combined-autohint-$variant"
                log="$out/$platform-$font-$mode-$round-$variant.log"
                if [ "$platform" = native ]; then
                    taskset -c "$cpu" "$tree/bench/target/release/sofel-bench" \
                        --filter "$label" --testdata "$data" > "$log" 2>&1
                else
                    taskset -c "$cpu" wasmtime run -W exceptions=y --dir "$data" \
                        "$tree/bench/target/wasm32-wasip1/release/sofel-bench.wasm" \
                        --filter "$label" --testdata "$data" > "$log" 2>&1
                fi
                row=$(grep -F "| $item | $font |" "$log")
                printf '%s\t%s\t%s\n' "$platform-$round-$variant" "$mode" "$row" >> "$out/results.tsv"
            done
        done
    done
done

test "$(wc -l < "$out/results.tsv")" -eq 48
{
    printf '\140\140\140\n'
    cat "$out/results.tsv"
    printf '\140\140\140\n'
} >> "$GITHUB_STEP_SUMMARY"
