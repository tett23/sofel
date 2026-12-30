#!/bin/sh
# LTO bench build into target/lto
cd /private/tmp/claude/sofel-2x/shape
CARGO_PROFILE_RELEASE_LTO=fat CARGO_PROFILE_RELEASE_CODEGEN_UNITS=1 sh ../heavy.sh cargo build --release --manifest-path bench/Cargo.toml --target-dir target/lto 2>&1 | grep -E "^(error|warning)|-->|^\s+\|" | head -${1:-40}
