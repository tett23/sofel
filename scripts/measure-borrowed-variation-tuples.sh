#!/bin/sh
set -eu
out="${RUNNER_TEMP:?}/borrowed-variation-tuples"
mkdir -p "$out"
data="$PWD/target/testdata"
cpu=$(awk '$1=="Cpus_allowed_list:" {split($2, cpus, /[-,]/); print cpus[1]}' /proc/self/status)
{
    cat /etc/os-release
    printf 'ImageVersion=%s\nCPU=%s\n' "$ImageVersion" "$cpu"
    lscpu
    git rev-parse HEAD
    rustc -Vv
    wasmtime --version
    git -C "$data/harfbuzz" rev-parse HEAD
    git -C "$data/freetype" rev-parse HEAD
} > "$out/environment.txt"
for tree in . target/variation-base target/variation-tuples; do
    cargo build --release --manifest-path "$tree/bench/Cargo.toml"
    cargo build --release --manifest-path "$tree/bench/Cargo.toml" --target wasm32-wasip1
done
for platform in native wasi; do
    round=0
    for mode in A B C C B A; do
        round=$((round+1))
        case "$mode" in
            A) tree=target/variation-base ;;
            B) tree=target/variation-tuples ;;
            C) tree=. ;;
        esac
        log="$out/$platform-$round-$mode.log"
        if [ "$platform" = native ]; then
            taskset -c "$cpu" "$tree/bench/target/release/sofel-bench" --filter wght= --testdata "$data" > "$log" 2>&1
        else
            taskset -c "$cpu" wasmtime run -W exceptions=y --dir "$data" \
                "$tree/bench/target/wasm32-wasip1/release/sofel-bench.wasm" --filter wght= --testdata "$data" > "$log" 2>&1
        fi
        test "$(grep -c '^| location alternating' "$log")" -eq 3
        grep -E '^\| (location|box|outline|advance|raster)' "$log" | awk -v run="$platform-$round-$mode" '{print run "\t" $0}' >> "$out/results.tsv"
    done
done
cat "$out/results.tsv" >> "$GITHUB_STEP_SUMMARY"
