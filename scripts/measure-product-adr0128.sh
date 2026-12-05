#!/bin/sh
set -eu
out="${RUNNER_TEMP:?}/adr0128-row"
mkdir -p "$out"
raster=crates/sofel-raster/src/lib.rs
git show "05bd908675dd3fb9b45f67d5ee2f336d0e1eecdd:$raster" > "$out/base.rs"
git show "3aa27fd1b25a66656a8f6c0440e3e35184a4eba3:$raster" > "$out/static.rs"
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
build C
cp "$out/static.rs" "$raster"
build B
cp "$out/base.rs" "$raster"
build A
cp "$out/trial.rs" "$raster"
for platform in native wasm; do
    for side in A B C; do
        if [ "$platform" = native ]; then
            taskset -c "$cpu" "$out/pixels-$side" > "$out/pixels-$side.dump"
        else
            taskset -c "$cpu" wasmtime run -W exceptions=y --dir target/testdata "$out/pixels-$side.wasm" > "$out/pixels-$side.dump"
        fi
    done
    cmp "$out/pixels-A.dump" "$out/pixels-B.dump"
    cmp "$out/pixels-A.dump" "$out/pixels-C.dump"
    printf '%s: %s byte comparison passed\n' "$platform" "$(wc -c < "$out/pixels-A.dump")" >> "$out/pixels.txt"
    shasum -a 256 "$out/pixels-A.dump" "$out/pixels-B.dump" "$out/pixels-C.dump" >> "$out/pixels.txt"
    rm "$out/pixels-A.dump" "$out/pixels-B.dump" "$out/pixels-C.dump"
    round=0
    if [ "$platform" = native ]; then order='A B C C B A C A B B A C'; else order='A B C C B A'; fi
    for side in $order; do
        round=$((round+1))
        if [ "$platform" = native ]; then
            taskset -c "$cpu" "$out/bench-$side" --filter ADR0128-raster > "$out/$platform-$round-$side.log" 2>&1
        else
            taskset -c "$cpu" wasmtime run -W exceptions=y --dir target/testdata "$out/bench-$side.wasm" --filter ADR0128-raster > "$out/$platform-$round-$side.log" 2>&1
        fi
        rows=$(grep -E '^\| raster (12|24|48|96)px \|' "$out/$platform-$round-$side.log")
        test "$(printf '%s\n' "$rows" | wc -l)" -eq 12
        printf '\n%s %s-%s\n%s\n' "$platform" "$round" "$side" "$rows" >> "$out/results.txt"
    done
done
for side in A B C; do
    nm -S -n -C "$out/bench-$side" |
        awk '/sofel_raster.*(sweep_|render_|add_samples)/' > "$out/symbols-$side.txt"
    objdump -d -C --no-addresses --no-show-raw-insn "$out/bench-$side" |
        awk '/^[[:xdigit:]]*[[:space:]]*<.*>:[[:space:]]*$/ { raster = /sofel_raster.*(sweep_|render_|add_samples)/ } raster' > "$out/sweep-assembly-$side.txt"
done
rm "$out"/bench-[ABC] "$out"/bench-[ABC].wasm "$out"/pixels-[ABC] "$out"/pixels-[ABC].wasm
cat "$out/results.txt"
