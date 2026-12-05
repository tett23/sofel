#!/bin/sh
set -eu
workspace=$(pwd)
data="$workspace/target/testdata"
out="${RUNNER_TEMP:?}/upstream-followup"
trees="$RUNNER_TEMP/upstream-build"
cpu=$(awk '$1=="Cpus_allowed_list:" {split($2, cpus, /[-,]/); print cpus[1]}' /proc/self/status)
mkdir -p "$out" "$trees"
{
    cat /etc/os-release
    printf 'ImageVersion=%s\nCPU=%s\n' "${ImageVersion:-unknown}" "$cpu"
    lscpu
    git rev-parse HEAD
    rustc -Vv
    wasmtime --version
    git -C "$data/harfbuzz" rev-parse HEAD
    git -C "$data/freetype" rev-parse HEAD
} > "$out/environment.txt"

for t in base hb ft; do
    mkdir "$trees/$t"
    git archive HEAD | tar -xf - -C "$trees/$t"
    (
        cd "$trees/$t"
        mkdir -p target
        ln -s "$data" target/testdata
        ln -s "$workspace/target/bench-c" target/bench-c
        if [ "$t" != base ]; then
            git apply "experiments/upstream-followup/$t.patch"
        fi
        cargo build --release --manifest-path bench/Cargo.toml --bin sofel-bench --bin raster-pixels
        cargo build --release --manifest-path bench/Cargo.toml --bin sofel-bench --bin raster-pixels --target wasm32-wasip1
    )
done

run() {
    tree=$1
    bin=$2
    shift 2
    if [ "$platform" = native ]; then
        SOFEL_PROBE_GRAY_MIN_WIDTH="$width" taskset -c "$cpu" "$trees/$tree/bench/target/release/$bin" "$@"
    else
        taskset -c "$cpu" wasmtime run -W exceptions=y --dir "$data" --dir target/testdata \
            --env "SOFEL_PROBE_GRAY_MIN_WIDTH=$width" \
            "$trees/$tree/bench/target/wasm32-wasip1/release/$bin.wasm" "$@"
    fi
}

for platform in native wasi; do
    width=999999
    mode_dir="$out/$platform"
    mkdir -p "$mode_dir"
    for t in base ft; do
        run "$t" sofel-bench --once --filter FreeType-gray-hit-cells --testdata "$data" > "$mode_dir/warmup-$t.log" 2>&1
    done
    round=0
    for mode in A A O I W32 W48 W48 W32 I O A; do
        round=$((round+1))
        case "$mode" in
            A) t=base; width=999999 ;;
            O) t=ft; width=999999 ;;
            I) t=ft; width=0 ;;
            W32) t=ft; width=32 ;;
            W48) t=ft; width=48 ;;
        esac
        log="$mode_dir/ft-$round-$mode.log"
        run "$t" sofel-bench --filter FreeType-gray-hit-cells --testdata "$data" > "$log" 2>&1
        test "$(grep -c '^| raster ' "$log")" -eq 6
        grep '^| raster ' "$log" | awk -v id="$platform/ft-$round-$mode" '{print id "\t" $0}' >> "$out/summary.tsv"
        if [ "$round" -le 6 ] && [ "$round" -ne 2 ]; then
            run "$t" raster-pixels > "$mode_dir/pixels-$mode.bin"
            cmp "$mode_dir/pixels-A.bin" "$mode_dir/pixels-$mode.bin"
            sha256sum "$mode_dir/pixels-$mode.bin" >> "$mode_dir/pixels.sha256"
        fi
    done
    wc -c "$mode_dir/pixels-A.bin" > "$mode_dir/pixels-size.txt"
    rm "$mode_dir"/pixels-*.bin

    width=999999
    for label in \
        'Gulzar-Regular:first shaping fa-thelittleprince.txt' \
        'Gulzar-Regular:plan build fa-thelittleprince.txt' \
        'Roboto-Regular:plan build en-thelittleprince.txt' \
        'Gulzar-Regular:shaping fa-thelittleprince.txt' \
        'Gulzar-Regular:shaping fa-words.txt' \
        'Roboto-Regular:shaping en-thelittleprince.txt'; do
        key=$(printf '%s' "$label" | tr -c '[:alnum:].-' _)
        round=0
        for t in base hb hb base; do
            round=$((round+1))
            log="$mode_dir/hb-$key-$round-$t.log"
            run "$t" sofel-bench --filter "$label" --testdata "$data" > "$log" 2>&1
            grep -F "| ${label#*:} | ${label%%:*} |" "$log" | awk -v id="$platform/hb-$round-$t" '{print id "\t" $0}' >> "$out/summary.tsv"
        done
    done
done

(cd "$trees/hb" && SOFEL_TESTDATA="$data" cargo test --release -p sofel-shape --lib --test shape) > "$out/hb-tests.log" 2>&1
for width in 0 32 48; do
    (cd "$trees/ft" && SOFEL_PROBE_GRAY_MIN_WIDTH="$width" cargo test --release -p sofel-raster) > "$out/ft-tests-$width.log" 2>&1
done
