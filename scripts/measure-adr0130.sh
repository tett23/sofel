#!/bin/sh
set -eu

base=dba215802e0880bf986a173261bff4224197c9fc
out=${RUNNER_TEMP:?}/adr0130
source=crates/sofel-glyph-render/src/lib.rs
mkdir -p "$out"
git show "$base:$source" > "$out/old.rs"
cp "$source" "$out/both.rs"
trap 'cp "$out/both.rs" "$source"' EXIT

# Preserve the first base load in both isolated variants. The layer-error
# fallback still reloads the base because the scratch contents changed.
sed 's/return render_loaded(base, ppem, scratch, raster).map(ColorGlyph::Gray);/let _ = base; return render(outlines, glyph, ppem, scratch, raster).map(ColorGlyph::Gray);/' "$out/both.rs" > "$out/arrays.rs"
awk '
  /^pub fn render_colr_v0/ { colr = 1 }
  colr && /^    outlines$/ && !load++ { print "    let base = outlines"; next }
  colr && /if layers.is_empty\(\)/ { gray = 1 }
  gray && /return render\(outlines, glyph/ {
    print "        return render_loaded(base, ppem, scratch, raster).map(ColorGlyph::Gray);"
    gray = 0
    next
  }
  { print }
' "$out/old.rs" > "$out/reload.rs"
! cmp -s "$out/old.rs" "$out/reload.rs"
! cmp -s "$out/both.rs" "$out/arrays.rs"

{
  printf 'runner %s %s\n' "${ImageOS:-}" "${ImageVersion:-}"
  git rev-parse HEAD
  uname -a
  lscpu
  rustc --version
  awk '$1 == "freetype" || $1 == "harfbuzz"' testdata.lock
} > "$out/environment.txt"

for side in old arrays reload both; do
  cp "$out/$side.rs" "$source"
  cargo build --release --manifest-path bench/Cargo.toml --bin sofel-bench --bin colr-adr0130
  cp bench/target/release/sofel-bench "$out/bench-$side"
  bench/target/release/colr-adr0130 pixels > "$out/pixels-$side.dump"
  cmp "$out/pixels-old.dump" "$out/pixels-$side.dump"
done

round=0
for side in old arrays reload both both reload arrays old; do
  round=$((round + 1))
  "$out/bench-$side" --filter ADR0130 > "$out/$round-$side.log" 2>&1
  rows=$(grep -E '^\| COLRv0 raster (12|24|48)px \|' "$out/$round-$side.log")
  test "$(printf '%s\n' "$rows" | wc -l)" -eq 6
  printf '\n%s-%s\n%s\n' "$round" "$side" "$rows" >> "$out/results.txt"
done
printf '\n%s bytes of results, positions, dimensions and pixels matched for all four variants\n' \
  "$(wc -c < "$out/pixels-old.dump")" >> "$out/results.txt"
shasum -a 256 "$out"/pixels-*.dump >> "$out/results.txt"
rm "$out"/pixels-*.dump "$out"/bench-*

# Keep clock reads outside the main benchmark. Phase instrumentation is
# generated only after the four uninstrumented binaries finish.
for side in old both; do
  cp "$out/$side.rs" "$source"
  sh scripts/profile-adr0130.sh "$source"
  RUSTFLAGS="${RUSTFLAGS:-} --cfg adr0130_profile --check-cfg=cfg(adr0130_profile)" \
    cargo build --release --manifest-path bench/Cargo.toml --bin colr-adr0130
  printf '%s\n' "$side" >> "$out/phases.txt"
  bench/target/release/colr-adr0130 profile >> "$out/phases.txt"
done
cp "$out/both.rs" "$source"
cat "$out/results.txt"
cat "$out/phases.txt"
