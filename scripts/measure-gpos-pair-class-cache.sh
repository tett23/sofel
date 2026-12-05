#!/bin/sh
set -eu
out="${RUNNER_TEMP:?}/gpos-pair-class-cache"
data="$PWD/target/testdata"
cpu=$(awk '$1=="Cpus_allowed_list:" {split($2, cpus, /[-,]/); print cpus[1]}' /proc/self/status)
mkdir -p "$out"
{
    cat /etc/os-release
    printf 'ImageVersion=%s\nCPU=%s\n' "$ImageVersion" "$cpu"
    lscpu
    git rev-parse HEAD
    rustc -Vv
    wasmtime --version
    git -C "$data/harfbuzz" rev-parse HEAD
} > "$out/environment.txt"
for tree in . target/shaping-base target/shaping-wide; do
    cargo build --release --manifest-path "$tree/bench/Cargo.toml"
    cargo build --release --manifest-path "$tree/bench/Cargo.toml" --target wasm32-wasip1
done
for platform in native wasi; do
    for label in \
        'NotoSansDuployan-Regular:shaping duployan.txt' \
        'NotoSansDuployan-Regular:first shaping duployan.txt' \
        'Roboto-Regular:shaping en-thelittleprince.txt' \
        'Roboto-Regular:first shaping en-thelittleprince.txt' \
        'Gulzar-Regular:shaping fa-thelittleprince.txt' \
        'Mplus1p-Regular:shaping ja-runs.txt TTB'; do
        case_id=$(printf '%s' "$label" | tr -c 'A-Za-z0-9' '_')
        round=0
        for mode in A B C C B A; do
            round=$((round+1))
            case "$mode" in
                A) tree=target/shaping-base ;;
                B) tree=target/shaping-wide ;;
                C) tree=. ;;
            esac
            log="$out/$platform-$case_id-$round-$mode.log"
            if [ "$platform" = native ]; then
                taskset -c "$cpu" "$tree/bench/target/release/sofel-bench" --filter "$label" --testdata "$data" > "$log" 2>&1
            else
                taskset -c "$cpu" wasmtime run -W exceptions=y --dir "$data" \
                    "$tree/bench/target/wasm32-wasip1/release/sofel-bench.wasm" --filter "$label" --testdata "$data" > "$log" 2>&1
            fi
            row=$(grep -F "| ${label#*:} | ${label%%:*} |" "$log")
            printf '%s\t%s\n' "$platform-$case_id-$round-$mode" "$row" >> "$out/results.tsv"
        done
    done
done
cat "$out/results.tsv" >> "$GITHUB_STEP_SUMMARY"
