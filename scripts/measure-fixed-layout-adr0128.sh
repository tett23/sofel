#!/bin/sh
set -eu

out="${RUNNER_TEMP:?}/adr0128-fixed-layout"
mkdir -p "$out"
source=crates/sofel-raster/src/lib.rs
stock=05bd908675dd3fb9b45f67d5ee2f336d0e1eecdd
row=43af5be1d34663c87a53c5cb180a5f734f8b7751
git show "$stock:$source" > "$out/stock.rs"
git show "$row:$source" > "$out/row.rs"
cp "$source" "$out/fixed.rs"
trap 'cp "$out/fixed.rs" "$source"' EXIT
cpu="$(taskset -pc $$ | sed -e 's/.*: //' -e 's/[-,].*//')"
{
    printf 'runner %s %s; pinned CPU %s\n' "$ImageOS" "$ImageVersion" "$cpu"
    git rev-parse HEAD
    lscpu
    rustc --version
    awk '$1 == "freetype" || $1 == "harfbuzz"' testdata.lock
} > "$out/environment.txt"

record_assembly() {
    variant=$1
    binary=$2
    nm -S -n -C "$binary" |
        awk '/sofel_raster.*(sweep_|render_|add_samples|probe_)/' > "$out/symbols-$variant.txt"
    objdump -d -C --no-show-raw-insn "$binary" |
        awk '/^[[:xdigit:]]+[[:space:]]+<.*>:[[:space:]]*$/ { raster = /sofel_raster.*(sweep_|render_|add_samples|probe_)/ } raster' \
        > "$out/sweep-assembly-$variant.txt"
}

cargo build --release --manifest-path bench/Cargo.toml --bin raster-fixed-layout
fixed="$PWD/bench/target/release/raster-fixed-layout"
record_assembly fixed "$fixed"
taskset -c "$cpu" "$fixed" > "$out/fixed.tsv" 2> "$out/fixed-evidence.txt"
test "$(wc -l < "$out/fixed.tsv")" -eq 3601
grep -E '^(SourceSerif|RobotoFlex) (12|96):' "$out/fixed-evidence.txt"

build_unfixed() {
    variant=$1
    cp "$out/$variant.rs" "$source"
    cargo build --release --manifest-path bench/Cargo.toml --bin sofel-bench --bin raster-pixels
    cp bench/target/release/sofel-bench "$RUNNER_TEMP/adr0128-bench-$variant"
    record_assembly "$variant" "$RUNNER_TEMP/adr0128-bench-$variant"
    taskset -c "$cpu" bench/target/release/raster-pixels > "$RUNNER_TEMP/adr0128-pixels-$variant"
}

build_unfixed row
build_unfixed stock
cmp "$RUNNER_TEMP/adr0128-pixels-stock" "$RUNNER_TEMP/adr0128-pixels-row"
{
    wc -c "$RUNNER_TEMP/adr0128-pixels-stock" "$RUNNER_TEMP/adr0128-pixels-row"
    sha256sum "$RUNNER_TEMP/adr0128-pixels-stock" "$RUNNER_TEMP/adr0128-pixels-row"
} > "$out/unfixed-pixels.txt"
round=0
for variant in stock row row stock row stock stock row; do
    round=$((round+1))
    logfile="$out/unfixed-$round-$variant.log"
    taskset -c "$cpu" "$RUNNER_TEMP/adr0128-bench-$variant" --filter ADR0128-raster > "$logfile" 2>&1
    rows=$(grep -E '^\| raster (12|24|48|96)px \|' "$logfile")
    test "$(printf '%s\n' "$rows" | wc -l)" -eq 12
    printf '\n%s-%s\n%s\n' "$round" "$variant" "$rows" >> "$out/unfixed-results.txt"
done
cat "$out/unfixed-results.txt"
