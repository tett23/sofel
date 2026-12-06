#!/bin/sh
set -eu
out="${RUNNER_TEMP:?}/specialized-raster-bands"
mkdir -p "$out"
raster=crates/sofel-raster/src/lib.rs
base=4ef44da60464ae6675f28045cf0d7dc2105403b9
git show "$base:$raster" > "$out/base.rs"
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
    cargo build --locked --release --manifest-path bench/Cargo.toml --bin sofel-bench --bin raster-pixels
    cargo build --locked --release --manifest-path bench/Cargo.toml --bin sofel-bench --bin raster-pixels --target wasm32-wasip1
    cp bench/target/release/sofel-bench "$out/bench-$variant"
    cp bench/target/release/raster-pixels "$out/pixels-$variant"
    cp bench/target/wasm32-wasip1/release/sofel-bench.wasm "$out/bench-$variant.wasm"
    cp bench/target/wasm32-wasip1/release/raster-pixels.wasm "$out/pixels-$variant.wasm"
    cargo build --locked --release -p sofel-raster --target wasm32-unknown-unknown
    cargo build --locked --release -p sofel-capi
    nm -D --defined-only target/release/libsofel_capi.so |
        awk '{ print $NF }' | LC_ALL=C sort -u > "$out/public-c-$variant.txt"
    sh scripts/public-api.sh > "$out/public-rust-$variant.txt"
}

build B
cp "$out/base.rs" "$raster"
build A
cp "$out/trial.rs" "$raster"
cmp "$out/public-c-A.txt" "$out/public-c-B.txt"
cmp "$out/public-rust-A.txt" "$out/public-rust-B.txt"
printf 'API symbols agree: C %s, Rust %s\n' \
    "$(wc -l < "$out/public-c-A.txt")" "$(wc -l < "$out/public-rust-A.txt")" >> "$out/results.txt"

for platform in native wasm; do
    for side in A B; do
        if [ "$platform" = native ]; then
            taskset -c "$cpu" "$out/pixels-$side" > "$out/pixels-$platform-$side.dump"
        else
            taskset -c "$cpu" wasmtime run -W exceptions=y --dir target/testdata \
                "$out/pixels-$side.wasm" > "$out/pixels-$platform-$side.dump"
        fi
    done
    cmp "$out/pixels-$platform-A.dump" "$out/pixels-$platform-B.dump"
    printf '%s: %s byte comparison passed (each glyph without and with overlap)\n' \
        "$platform" "$(wc -c < "$out/pixels-$platform-A.dump")" >> "$out/results.txt"
    shasum -a 256 "$out/pixels-$platform-A.dump" "$out/pixels-$platform-B.dump" >> "$out/pixels.txt"

    run_bench() {
        side=$1
        shift
        if [ "$platform" = native ]; then
            taskset -c "$cpu" "$out/bench-$side" --filter FreeType-gray-hit-cells "$@"
        else
            taskset -c "$cpu" wasmtime run -W exceptions=y --dir target/testdata \
                "$out/bench-$side.wasm" --filter FreeType-gray-hit-cells "$@"
        fi
    }
    for side in A B; do
        run_bench "$side" --once > "$out/warmup-$platform-$side.log" 2>&1
    done
    round=0
    for side in A A A B B A A B B A; do
        round=$((round+1))
        log="$out/$platform-$round-$side.log"
        run_bench "$side" > "$log" 2>&1
        rows=$(grep -E '^\| raster (24|96)px \|' "$log")
        test "$(printf '%s\n' "$rows" | wc -l)" -eq 6
        printf '\n%s %s-%s\n%s\n' "$platform" "$round" "$side" "$rows" >> "$out/results.txt"
    done
done
cmp "$out/pixels-native-A.dump" "$out/pixels-wasm-A.dump"
rm "$out"/pixels-*.dump "$out"/bench-[AB] "$out"/bench-[AB].wasm "$out"/pixels-[AB] "$out"/pixels-[AB].wasm
cat "$out/results.txt"
