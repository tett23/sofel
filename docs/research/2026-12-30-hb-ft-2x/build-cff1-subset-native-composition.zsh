set -euo pipefail
root="$PWD"
base="$root/.worktrees/hb-ft-2x-stacked-native-subset"
subset="$root/.worktrees/hb-ft-2x-subset-second-wave"
stage="$root/.worktrees/hb-ft-2x-cff1-subset-native-composition"
report="$root/docs/research/2026-12-30-hb-ft-2x"
raw="$report/raw"

mkdir "$stage"
rsync -a --exclude=.git --exclude=target --exclude=.worktrees "$base/" "$stage/"
mkdir "$stage/target"
ln -s "$base/target/testdata" "$stage/target/testdata"
cd "$stage"
patch -p1 --dry-run < "$report/subset-output-scope-common.patch" > "$raw/cff1-subset-native-composition-harness-dry.log" 2>&1
patch -p1 < "$report/subset-output-scope-common.patch" > "$raw/cff1-subset-native-composition-harness.log"
target=$(rustc -vV | awk '/^host:/ {print $2}')
c_dir="$stage/target/bench-c/$target"
mkdir -p "$c_dir"
for lib in harfbuzz freetype; do
  ln -s "$base/target/bench-c/$target/lib$lib.a" "$c_dir/lib$lib.a"
done
cc -O2 -DNDEBUG -I target/testdata/freetype/include -I target/testdata/harfbuzz/src \
  -c bench/c/shim.c -o "$c_dir/shim.o" > "$raw/cff1-subset-native-composition-shim.log" 2>&1
ar rcs "$c_dir/libbenchshim.a" "$c_dir/shim.o"
shasum -a 256 "$c_dir"/lib*.a > "$raw/cff1-subset-native-composition-c.sha256"

export CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1
cargo build --offline --release -j 2 --manifest-path bench/Cargo.toml --bin sofel-bench \
  --target-dir target/composition > "$raw/cff1-subset-native-composition-control-build.log" 2>&1
cp target/composition/release/sofel-bench target/composition-control

rsync -a --exclude=target "$subset/crates/sofel-subset/" crates/sofel-subset/
cp "$subset/crates/sofel-read/src/cff/hb.rs" crates/sofel-read/src/cff/hb.rs
patch -p1 --dry-run < "$report/cff1-plain-unhinted-0339.patch" > "$raw/cff1-subset-native-composition-cff-dry.log" 2>&1
patch -p1 < "$report/cff1-plain-unhinted-0339.patch" > "$raw/cff1-subset-native-composition-cff.log"
cargo build --offline --release -j 2 --manifest-path bench/Cargo.toml --bin sofel-bench \
  --target-dir target/composition > "$raw/cff1-subset-native-composition-trial-build.log" 2>&1
cp target/composition/release/sofel-bench target/composition-trial
shasum -a 256 target/composition-{control,trial} > "$raw/cff1-subset-native-composition-binaries.sha256"
