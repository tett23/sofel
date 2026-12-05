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
for tree in . target/autohint-base target/autohint-single; do
    cargo build --release --manifest-path "$tree/bench/Cargo.toml"
    cargo build --release --manifest-path "$tree/bench/Cargo.toml" --target wasm32-wasip1
done
for platform in native wasi; do
    for font in SourceSerifVariable-Roman Comfortaa-Regular-new; do
        for item in 'native hint alternating 16/17px' 'native hint 16px'; do
            label="$font:$item"
            case_id=$(printf '%s' "$label" | tr -c 'A-Za-z0-9' '_')
            round=0
            for mode in A B C C B A; do
                round=$((round+1))
                case "$mode" in
                    A) tree=target/autohint-base ;;
                    B) tree=target/autohint-single ;;
                    C) tree=. ;;
                esac
                log="$out/$platform-$case_id-$round-$mode.log"
                if [ "$platform" = native ]; then
                    taskset -c "$cpu" "$tree/bench/target/release/sofel-bench" --filter "$label" --testdata "$data" > "$log" 2>&1
                else
                    taskset -c "$cpu" wasmtime run -W exceptions=y --dir "$data" \
                        "$tree/bench/target/wasm32-wasip1/release/sofel-bench.wasm" --filter "$label" --testdata "$data" > "$log" 2>&1
                fi
                row=$(grep -F "| $item | $font |" "$log")
                printf '%s\t%s\n' "$platform-$round-$mode" "$row" >> "$out/results.tsv"
            done
        done
    done
done
cat "$out/results.tsv" >> "$GITHUB_STEP_SUMMARY"
