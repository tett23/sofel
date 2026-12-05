#!/bin/sh
set -eu
out="${RUNNER_TEMP:?}/specialized-raster-bands"
mkdir -p "$out"
raster=crates/sofel-raster/src/lib.rs
git show "84ffe6d930eecfd2b3bec05e0a1cb513c8cc8ad5:$raster" > "$out/base.rs"
cp "$raster" "$out/trial.rs"
trap 'cp "$out/trial.rs" "$raster"' EXIT
cpu="$(taskset -pc $$ | sed -e 's/.*: //' -e 's/[-,].*//')"
{
    printf 'runner %s %s; pinned CPU %s\n' "$ImageOS" "$ImageVersion" "$cpu"
    git rev-parse HEAD
    lscpu
    rustc --version
    wasmtime --version
    awk '$1 == "freetype" || $1 == "harfbuzz"' testdata.lock
} > "$out/environment.txt"

build() {
    variant=$1
    cargo build --release --manifest-path bench/Cargo.toml --bin sofel-bench --bin raster-pixels
    cargo build --release --manifest-path bench/Cargo.toml --bin sofel-bench --bin raster-pixels --target wasm32-wasip1
    cp bench/target/release/sofel-bench "$out/bench-$variant"
    cp bench/target/release/raster-pixels "$out/pixels-$variant"
    cp bench/target/wasm32-wasip1/release/sofel-bench.wasm "$out/bench-$variant.wasm"
    cp bench/target/wasm32-wasip1/release/raster-pixels.wasm "$out/pixels-$variant.wasm"
}
build B
cp "$out/base.rs" "$raster"
build A
cp "$out/trial.rs" "$raster"
for platform in native wasm; do
    configure_mode() {
        case "$1" in
            A) side=A; width=999999 ;;
            O) side=B; width=999999 ;;
            I) side=B; width=0 ;;
            W32) side=B; width=32 ;;
        esac
    }
    for mode in A O I W32; do
        configure_mode "$mode"
        if [ "$platform" = native ]; then
            SOFEL_PROBE_RASTER_MIN_WIDTH="$width" taskset -c "$cpu" "$out/pixels-$side" > "$out/pixels-$mode.dump"
        else
            taskset -c "$cpu" wasmtime run -W exceptions=y --dir target/testdata \
                --env "SOFEL_PROBE_RASTER_MIN_WIDTH=$width" "$out/pixels-$side.wasm" > "$out/pixels-$mode.dump"
        fi
        cmp "$out/pixels-A.dump" "$out/pixels-$mode.dump"
        shasum -a 256 "$out/pixels-$mode.dump" >> "$out/pixels.txt"
    done
    printf '%s: %s byte comparison passed\n' "$platform" "$(wc -c < "$out/pixels-A.dump")" >> "$out/pixels.txt"
    rm "$out"/pixels-*.dump
    run_bench() {
        configure_mode "$1"
        shift
        if [ "$platform" = native ]; then
            SOFEL_PROBE_RASTER_MIN_WIDTH="$width" taskset -c "$cpu" "$out/bench-$side" --filter FreeType-gray-hit-cells "$@"
        else
            taskset -c "$cpu" wasmtime run -W exceptions=y --dir target/testdata \
                --env "SOFEL_PROBE_RASTER_MIN_WIDTH=$width" "$out/bench-$side.wasm" --filter FreeType-gray-hit-cells "$@"
        fi
    }
    for mode in A O I W32; do
        run_bench "$mode" --once > "$out/warmup-$platform-$mode.log" 2>&1
    done
    round=0
    for mode in A A O I W32 W32 I O A; do
        round=$((round+1))
        log="$out/$platform-$round-$mode.log"
        run_bench "$mode" > "$log" 2>&1
        rows=$(grep -E '^\| raster (24|96)px \|' "$log")
        test "$(printf '%s\n' "$rows" | wc -l)" -eq 6
        printf '\n%s %s-%s\n%s\n' "$platform" "$round" "$mode" "$rows" >> "$out/results.txt"
    done
done
for side in A B; do
    nm -S -n -C "$out/bench-$side" |
        awk '/sofel_raster.*(sweep_|render_|add_samples)/' > "$out/symbols-$side.txt"
    objdump -d -C --no-addresses --no-show-raw-insn "$out/bench-$side" |
        awk '/^[[:xdigit:]]*[[:space:]]*<.*>:[[:space:]]*$/ { raster = /sofel_raster.*(sweep_|render_|add_samples)/ } raster' > "$out/sweep-assembly-$side.txt"
done
rm "$out"/bench-[AB] "$out"/bench-[AB].wasm "$out"/pixels-[AB] "$out"/pixels-[AB].wasm
cat "$out/results.txt"
