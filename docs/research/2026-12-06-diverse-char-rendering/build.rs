use std::env;
use std::fs;
use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=c/ref_shim.c");
    println!("cargo:rerun-if-changed=build-c.sh");

    let target = env::var("TARGET").expect("TARGET not set");
    let manifest_dir = PathBuf::from(env::var("CARGO_MANIFEST_DIR").unwrap());
    let root = manifest_dir
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .expect("repo root");
    let c_dir = root.join("target").join("diverse-bench-c").join(&target);
    if !c_dir.join("librefshim.a").exists() {
        panic!(
            "missing {}; run `sh docs/research/2026-12-06-diverse-char-rendering/build-c.sh` first",
            c_dir.display()
        );
    }

    println!("cargo:rustc-link-search=native={}", c_dir.display());
    println!("cargo:rustc-link-lib=static=refshim");
    println!("cargo:rustc-link-lib=static=harfbuzz");
    println!("cargo:rustc-link-lib=static=freetype");

    let png_libs = fs::read_to_string(c_dir.join("png_libs.txt")).unwrap_or_default();
    for tok in png_libs.split_whitespace() {
        if let Some(dir) = tok.strip_prefix("-L") {
            println!("cargo:rustc-link-search=native={dir}");
        } else if let Some(lib) = tok.strip_prefix("-l") {
            println!("cargo:rustc-link-lib=dylib={lib}");
        } else if tok.starts_with("-Wl,") {
            println!("cargo:rustc-link-arg={tok}");
        }
    }

    let cxx_stdlib = if target.contains("apple") {
        "c++"
    } else {
        "stdc++"
    };
    println!("cargo:rustc-link-lib={cxx_stdlib}");
}
