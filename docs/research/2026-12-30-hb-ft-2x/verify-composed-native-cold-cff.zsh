set -euo pipefail
root="$PWD"
report="$root/docs/research/2026-12-30-hb-ft-2x"
raw="$report/raw"
stage="$root/.worktrees/hb-ft-2x-cff1-subset-native-composition"
test -s "$raw/cff1-subset-native-composition-binaries.sha256"
test -x /private/tmp/sofel-0345-ft-dump
cp "$root/.worktrees/hb-ft-2x-native-bulk-glyf/bench/tests/native_cold.rs" "$stage/bench/tests/native_cold.rs"
cp "$root/.worktrees/hb-ft-2x-cff1-ft-exact-trial/crates/sofel-conformance/tests/adr0345_cff1_exact.rs" "$stage/crates/sofel-conformance/tests/adr0345_cff1_exact.rs"
cd "$stage"
export CARGO_INCREMENTAL=0 SOFEL_TESTDATA="$stage/target/testdata" SOFEL_FT_DUMP=/private/tmp/sofel-0345-ft-dump
for font in SourceSansPro-Regular NotoSerifMyanmar-Regular SourceHanSans-Regular_subset; do
  log="$raw/cff1-subset-native-composition-$font-exact.log"
  SOFEL_0345_FONT="$font" cargo test --offline -j 2 -p sofel-conformance --test adr0345_cff1_exact adr0345_ -- --nocapture > "$log" 2>&1
  test "$(rg -c 'reference_ok=true .*mismatches=0' "$log")" -eq 3
done
SOFEL_REQUIRE_TESTDATA=1 cargo test --offline -j 2 --manifest-path bench/Cargo.toml --test native_cold -- --nocapture > "$raw/cff1-subset-native-composition-cold-exact.log" 2>&1
test "$(rg -c '^COLD_VERIFY' "$raw/cff1-subset-native-composition-cold-exact.log")" -eq 30
