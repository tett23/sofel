cd /private/tmp/claude/sofel-2x/raster
cargo clippy --keep-going --all-targets -p sofel-simd -p sofel-raster -p sofel-outline -p sofel-glyph-render 2>&1 | grep -E "^(error|warning)" -A5; echo clippydone
for t in wasm32-unknown-unknown x86_64-apple-darwin; do echo "== $t"; RUSTFLAGS="$([ $t = wasm32-unknown-unknown ] && echo -C target-feature=+simd128)" cargo clippy --keep-going --target $t -p sofel-simd -p sofel-raster 2>&1 | grep -E "^(error|warning)|Finished" -A5; done
cargo test --release -p sofel-raster -p sofel-simd 2>&1 | grep -E "^error|test result|FAILED"
sh scripts/check-deps.sh; echo deps=$?
