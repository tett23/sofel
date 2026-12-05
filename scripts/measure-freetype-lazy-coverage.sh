#!/bin/sh
set -eu
out="${RUNNER_TEMP:?}/freetype-lazy-coverage"
mkdir -p "$out"
raster=crates/sofel-raster/src/lib.rs
git show "4bb17b5bdfa76e71088a6826ebe6b5f394bfb64c:$raster" > "$out/base.rs"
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
    for side in A B; do
        if [ "$platform" = native ]; then
            taskset -c "$cpu" "$out/pixels-$side" > "$out/pixels-$side.dump"
        else
            taskset -c "$cpu" wasmtime run -W exceptions=y --dir target/testdata "$out/pixels-$side.wasm" > "$out/pixels-$side.dump"
        fi
    done
    cmp "$out/pixels-A.dump" "$out/pixels-B.dump"
    printf '%s: %s byte comparison passed\n' "$platform" "$(wc -c < "$out/pixels-A.dump")" >> "$out/pixels.txt"
    shasum -a 256 "$out/pixels-A.dump" "$out/pixels-B.dump" >> "$out/pixels.txt"
    rm "$out/pixels-A.dump" "$out/pixels-B.dump"
    run_bench() {
        side=$1
        shift
        if [ "$platform" = native ]; then
            taskset -c "$cpu" "$out/bench-$side" --filter FreeType-raster-coverage "$@"
        else
            taskset -c "$cpu" wasmtime run -W exceptions=y --dir target/testdata "$out/bench-$side.wasm" --filter FreeType-raster-coverage "$@"
        fi
    }
    for side in A B B A; do
        run_bench "$side" --once >> "$out/warmup-$platform-$side.log" 2>&1
    done
    round=0
    # Start with an A/A control, then alternate the comparison direction.
    if [ "$platform" = native ]; then order='A A A B B A B A A B'; else order='A A A B B A'; fi
    for side in $order; do
        round=$((round+1))
        run_bench "$side" > "$out/$platform-$round-$side.log" 2>&1
        rows=$(grep -E '^\| raster (12|24|48|96)px \|' "$out/$platform-$round-$side.log")
        test "$(printf '%s\n' "$rows" | wc -l)" -eq 20
        printf '\n%s %s-%s\n%s\n' "$platform" "$round" "$side" "$rows" >> "$out/results.txt"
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
