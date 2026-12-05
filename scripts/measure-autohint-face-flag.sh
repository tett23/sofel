#!/bin/sh
set -eu
out="${RUNNER_TEMP:?}/autohint-face-flag"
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
for tree in . target/autohint-base; do
    cargo build --release --manifest-path "$tree/bench/Cargo.toml"
    cargo build --release --manifest-path "$tree/bench/Cargo.toml" --target wasm32-wasip1
done
for platform in native wasi; do
    for font in SourceSerifVariable-Roman Comfortaa-Regular-new; do
        label="$font:native hint alternating 16/17px"
        round=0
        for mode in A B B A B A A B; do
            round=$((round+1))
            if [ "$mode" = A ]; then tree=target/autohint-base; else tree=.; fi
            log="$out/$platform-$font-$round-$mode.log"
            if [ "$platform" = native ]; then
                taskset -c "$cpu" "$tree/bench/target/release/sofel-bench" --filter "$label" --testdata "$data" > "$log" 2>&1
            else
                taskset -c "$cpu" wasmtime run -W exceptions=y --dir "$data" \
                    "$tree/bench/target/wasm32-wasip1/release/sofel-bench.wasm" --filter "$label" --testdata "$data" > "$log" 2>&1
            fi
            row=$(grep -F "| native hint alternating 16/17px | $font |" "$log")
            printf '%s\t%s\n' "$platform-$round-$mode" "$row" >> "$out/results.tsv"
        done
    done
done
cat "$out/results.tsv" >> "$GITHUB_STEP_SUMMARY"
