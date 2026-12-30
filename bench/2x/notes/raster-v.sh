cd /private/tmp/claude/sofel-2x/raster
echo "== lto"; CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 CARGO_BUILD_JOBS=6 cargo build --release --manifest-path bench/Cargo.toml --target-dir bench/target/lto 2>&1 | tail -1
cp bench/target/lto/release/sofel-bench ../out/raster-lto4; echo ltodone
echo "== clippy"; cargo clippy --all-targets -p sofel-simd -p sofel-raster -p sofel-outline -p sofel-glyph-render 2>&1 | grep -E "^(error|warning)" -A6; echo clippydone
echo "== fmt"; cargo fmt --all -- --check | head; 
echo "== deps"; sh scripts/check-deps.sh 2>&1 | tail -3; echo deps=$?
echo "== x86"; cargo test --release --target x86_64-apple-darwin -p sofel-simd 2>&1 | grep -E "^error|test result|Bad CPU|FAILED" 
echo "== wasm"; RUSTFLAGS="-C target-feature=+simd128" cargo clippy --target wasm32-unknown-unknown -p sofel-simd -p sofel-raster 2>&1 | grep -E "^(error|warning)|Finished" -A6
