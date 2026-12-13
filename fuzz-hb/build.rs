//! Links the static HarfBuzz and shim libraries built by
//! fuzz-hb/build-c.sh for the target (root ADR 0205), as bench/build.rs
//! does, without FreeType.

use std::path::PathBuf;

fn main() {
    let target = std::env::var("TARGET").unwrap_or_default();
    let root = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap_or_default()).join("..");
    let dir = root.join("target/fuzz-hb-c").join(&target);
    for lib in ["fuzzhbshim", "harfbuzz"] {
        let file = dir.join(format!("lib{lib}.a"));
        if !file.exists() {
            panic!(
                "{} is missing; run: sh scripts/fetch-testdata.sh && sh fuzz-hb/build-c.sh {target}",
                file.display()
            );
        }
        println!("cargo:rerun-if-changed={}", file.display());
    }
    println!("cargo:rustc-link-search=native={}", dir.display());
    println!("cargo:rustc-link-lib=static=fuzzhbshim");
    println!("cargo:rustc-link-lib=static=harfbuzz");
    // HarfBuzz's C++ runtime.
    if target.contains("apple") {
        println!("cargo:rustc-link-lib=dylib=c++");
    } else if target.contains("linux") {
        println!("cargo:rustc-link-lib=dylib=stdc++");
    }
}
