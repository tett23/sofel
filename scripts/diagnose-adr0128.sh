#!/bin/sh
set -eu

out="${RUNNER_TEMP:?}/adr0128-diagnostic"
mkdir -p "$out"
cpu="$(taskset -pc $$ | sed -e 's/.*: //' -e 's/[-,].*//')"
{
  printf 'runner %s %s; pinned CPU %s\n' "$ImageOS" "$ImageVersion" "$cpu"
  git rev-parse HEAD
  lscpu
  rustc --version
  wasmtime --version
  awk '$1 == "freetype" || $1 == "harfbuzz"' testdata.lock
} > "$out/environment.txt"
cargo build --release --manifest-path bench/Cargo.toml --bin raster-probe
cargo build --release --manifest-path bench/Cargo.toml --bin raster-probe --target wasm32-wasip1
RUSTC_WRAPPER="$PWD/scripts/adr0128-rustc-probe.sh" SOFEL_PROBE_ALIGN=6 CARGO_TARGET_DIR="$RUNNER_TEMP/adr0128-align-64" \
  cargo build --release --manifest-path bench/Cargo.toml --bin raster-probe
default="$PWD/bench/target/release/raster-probe"
align="$RUNNER_TEMP/adr0128-align-64/release/raster-probe"
for side in native-default native-align64; do
  case "$side" in native-default) binary="$default";; *) binary="$align";; esac
  nm -S -n -C "$binary" | awk '/sofel_raster.*(sweep_|render_|add_samples)/' > "$out/$side-symbols.txt"
  objdump -d -C --no-addresses --no-show-raw-insn "$binary" |
    awk '/^[[:xdigit:]]*[[:space:]]*<.*>:[[:space:]]*$/ { raster = /sofel_raster.*(sweep_|render_|add_samples)/ } raster'     > "$out/$side-sweep-assembly.txt"
done
for round in 1 2 3 4; do
  case "$round" in 1|4) kind=default; binary="$default";; *) kind=align64; binary="$align";; esac
  taskset -c "$cpu" "$binary" > "$out/native-$round-$kind.tsv" 2> "$out/native-$round-$kind-pixels.txt"
done
taskset -c "$cpu" wasmtime run -W exceptions=y --dir target/testdata \
  bench/target/wasm32-wasip1/release/raster-probe.wasm > "$out/wasm.tsv" 2> "$out/wasm-pixels.txt"
if command -v perf >/dev/null; then
  for case in SourceSerif:old SourceSerif:new Roboto:old Roboto:new RobotoFlex:old RobotoFlex:new; do
    artifact_name=$(printf '%s\n' "$case" | tr ':' '-')
    if ! taskset -c "$cpu" perf stat -x ';' -e instructions,branches,branch-misses,L1-icache-load-misses \
        -o "$out/perf-$artifact_name.txt" -- "$default" "$case" > "$out/perf-$artifact_name.stdout" 2>> "$out/perf-$artifact_name.txt"; then
      printf 'perf returned a failure for %s\n' "$case" >> "$out/perf-status.txt"
    fi
  done
else
  printf '%s\n' 'perf is unavailable on this runner' > "$out/perf-status.txt"
fi
for evidence in "$out"/native-*-default.tsv "$out"/native-*-align64.tsv "$out/wasm.tsv"; do
  printf '\n%s\n' "${evidence##*/}"
  awk -F '\t' 'NR == 1 || ($2 == 96 && $6 == 3)' "$evidence"
done
