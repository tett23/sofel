#!/bin/sh
set -eu

base=dba215802e0880bf986a173261bff4224197c9fc
out=${RUNNER_TEMP:?}/adr0128
source=crates/sofel-raster/src/lib.rs
mkdir -p "$out"
git show "$base:$source" > "$out/base.rs"
cp "$source" "$out/trial.rs"

# B isolates only the overlapping sweep and retains A's accumulation.
awk '
  FNR == NR && /^fn add_samples\(/ { reading = 1 }
  FNR == NR && reading { old = old $0 ORS }
  FNR == NR && reading && /^}/ { reading = 0 }
  FNR == NR { next }
  /^fn add_samples\(/ { printf "%s", old; replacing = 1; next }
  replacing && /^}/ { replacing = 0; next }
  replacing { next }
  { print }
' "$out/base.rs" "$out/trial.rs" > "$out/split-only.rs"
trap 'cp "$out/trial.rs" "$source"' EXIT

extract_kernel() {
  awk -v variant="$1" '
    /^fn add_samples\(/ { print "fn " variant substr($0, 15); found = 1; next }
    found { print }
    found && /^}/ { exit }
  ' "$2"
}
{
  extract_kernel base "$out/base.rs"
  extract_kernel trial "$out/trial.rs"
  awk '
    /^fn add_complete_pixels\(/ { found = 1; print "#[inline(never)]" }
    found { print }
    found && /^}/ { exit }
  ' "$out/trial.rs"
} > bench/src/bin/adr0128_kernels.inc

{
  printf 'runner %s %s\n' "$ImageOS" "$ImageVersion"
  git rev-parse HEAD
  uname -a
  command -v lscpu >/dev/null && lscpu || sysctl -n machdep.cpu.brand_string
  rustc --version
  wasmtime --version
  awk '$1 == "freetype" || $1 == "harfbuzz"' testdata.lock
} > "$out/environment.txt"

build_side() {
  side=$1
  cargo build --release --manifest-path bench/Cargo.toml --bins
  cargo build --release --manifest-path bench/Cargo.toml --bins --target wasm32-wasip1
  cp bench/target/release/sofel-bench "$out/bench-$side"
  cp bench/target/release/raster-adr0128 "$out/pixels-$side"
  cp bench/target/wasm32-wasip1/release/sofel-bench.wasm "$out/bench-$side.wasm"
  cp bench/target/wasm32-wasip1/release/raster-adr0128.wasm "$out/pixels-$side.wasm"
}
build_side C
cp "$out/split-only.rs" "$source"
build_side B
cp "$out/base.rs" "$source"
build_side A
cp "$out/trial.rs" "$source"
for platform in native wasm; do
  round=0
  for side in A B C C B A; do
    round=$((round + 1))
    if [ "$platform" = native ]; then
      "$out/bench-$side" --filter ADR0128-raster > "$out/$platform-$round-$side.log" 2>&1
    else
      wasmtime run -W exceptions=y --dir target/testdata "$out/bench-$side.wasm" --filter ADR0128-raster > "$out/$platform-$round-$side.log" 2>&1
    fi
    rows=$(grep -E '^\| raster (12|24|48|96)px \|' "$out/$platform-$round-$side.log")
    test "$(printf '%s\n' "$rows" | wc -l)" -eq 12
    printf '\n%s %s-%s\n%s\n' "$platform" "$round" "$side" "$rows" >> "$out/results.txt"
  done
  for side in A B C; do
    if [ "$platform" = native ]; then
      "$out/pixels-$side" pixels > "$out/pixels-$side.dump"
    else
      wasmtime run -W exceptions=y --dir target/testdata "$out/pixels-$side.wasm" pixels > "$out/pixels-$side.dump"
    fi
  done
  cmp "$out/pixels-A.dump" "$out/pixels-B.dump"
  cmp "$out/pixels-A.dump" "$out/pixels-C.dump"
  printf '\n%s: %s bytes of glyph IDs, results, placements and pixels match\n' "$platform" "$(wc -c < "$out/pixels-A.dump")" >> "$out/results.txt"
  shasum -a 256 "$out/pixels-A.dump" "$out/pixels-B.dump" "$out/pixels-C.dump" >> "$out/results.txt"
  rm "$out/pixels-A.dump" "$out/pixels-B.dump" "$out/pixels-C.dump"
done
"$out/pixels-C" spans > "$out/spans-native.txt"
wasmtime run -W exceptions=y "$out/pixels-C.wasm" spans > "$out/spans-wasm.txt"
for side in A B C; do
  nm -S -n -C "$out/bench-$side" |
    awk '/sofel_raster.*(sweep_|render_|add_samples)/' > "$out/symbols-$side.txt"
  objdump -d -C --no-addresses --no-show-raw-insn "$out/bench-$side" |
    awk '/^[[:xdigit:]]*[[:space:]]*<.*>:[[:space:]]*$/ { raster = /sofel_raster.*(sweep_|render_|add_samples)/ } raster' > "$out/sweep-assembly-$side.txt"
done
rm "$out"/bench-[ABC] "$out"/bench-[ABC].wasm "$out"/pixels-[ABC] "$out"/pixels-[ABC].wasm
cat "$out/results.txt"

# Count real span lengths separately, with no timing of this instrumented binary.
awk '
  /^fn add_samples\(/ {
    print
    print "    if v != 0 {"
    print "        let index = match to.saturating_sub(from) {"
    print "            0..=1 => 0, 2..=3 => 1, 4 => 2, 5..=7 => 3, 8..=15 => 4, _ => 5,"
    print "        };"
    print "        ADR0128_SPAN_COUNTS[index].fetch_add(1, core::sync::atomic::Ordering::Relaxed);"
    print "    }"
    next
  }
  { print }
' "$out/trial.rs" > "$source"
cat >> "$source" <<'RS'

static ADR0128_SPAN_COUNTS: [core::sync::atomic::AtomicUsize; 6] =
    [const { core::sync::atomic::AtomicUsize::new(0) }; 6];

pub fn adr0128_take_histogram() -> [usize; 6] {
    core::array::from_fn(|i| ADR0128_SPAN_COUNTS[i].swap(0, core::sync::atomic::Ordering::Relaxed))
}
RS
RUSTFLAGS="${RUSTFLAGS:-} --cfg adr0128_histogram --check-cfg=cfg(adr0128_histogram)" \
  cargo build --release --manifest-path bench/Cargo.toml --bin raster-adr0128
{
  printf '%s\n' 'sample lengths: 1, 2–3, 4, 5–7, 8–15, 16+'
  bench/target/release/raster-adr0128 histogram >/dev/null
} > "$out/span-histograms.txt" 2>&1
