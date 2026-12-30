set -euo pipefail
root="$PWD"
raw="$root/docs/research/2026-12-30-hb-ft-2x/raw"
archive="${raw:h}"
stage="$root/.worktrees/hb-ft-2x-stacked-native-subset"
cd "$stage"
export CARGO_INCREMENTAL=0 CARGO_PROFILE_RELEASE_LTO=fat
export CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_PROFILE_RELEASE_DEBUG=1
for kind in control trial; do
  if [[ "$kind" == trial ]]; then
    for name in native-vertical-phantoms-trial native-empty-glyph-zone-trial subset-table-bulk-trial; do
      patch -p1 --dry-run < "$archive/$name.patch"
      patch -p1 < "$archive/$name.patch"
    done
  fi
  cargo build --offline --release -j 2 --manifest-path bench/Cargo.toml --bin sofel-bench \
    --target-dir target/stacked > "$raw/stacked-native-subset-$kind-build.log" 2>&1
  cp target/stacked/release/sofel-bench "target/stacked-$kind"
  shasum -a 256 "target/stacked-$kind"
done
