//! Measures each function of sofel-simd against its scalar implementation
//! (ADR 0169): A is `sofel_simd::scalar::<f>`, B is `sofel_simd::<f>`.
//!
//!   cargo run --release --manifest-path bench/simd/Cargo.toml -- [--sets N] [--filter S]
//!
//! One set runs A, B, B, A, each a full measurement of bench/'s harness
//! (batches of at least 10 ms, 3 warm-up batches, 30 measured batches,
//! the median per-call time). The ratio of a set is the sum of its two B
//! medians over the sum of its two A medians. For each item it prints the
//! per-set ratios and their median and range, as tab-separated lines.
//! On wasm32-wasip1, build with and without `-C target-feature=+simd128`
//! and run under wasmtime; without simd128, A and B are the same code.

#[path = "../../src/harness.rs"]
#[allow(dead_code)]
mod harness;

use harness::{Clock, Config, SystemClock, measure, median};
use std::hint::black_box;

/// A xorshift generator, so that every build sees the same inputs.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn bytes(&mut self, len: usize) -> Vec<u8> {
        (0..len).map(|_| (self.next() >> 24) as u8).collect()
    }
}

/// One item: a name and the A and B bodies, each returning a value that
/// keeps the call from being optimized away.
struct Item {
    name: String,
    a: Box<dyn FnMut() -> u64>,
    b: Box<dyn FnMut() -> u64>,
}

fn items() -> Vec<Item> {
    let mut rng = Rng(0x243f_6a88_85a3_08d3);
    let mut out = Vec::new();
    for len in [64usize, 1024, 65536] {
        let data = rng.bytes(len);
        let d = data.clone();
        out.push(Item {
            name: format!("crc32 {len} B"),
            a: Box::new(move || u64::from(sofel_simd::scalar::crc32(black_box(&d)))),
            b: Box::new(move || u64::from(sofel_simd::crc32(black_box(&data)))),
        });
    }
    for len in [64usize, 1024, 65536] {
        let data = rng.bytes(len);
        let d = data.clone();
        out.push(Item {
            name: format!("adler32 {len} B"),
            a: Box::new(move || u64::from(sofel_simd::scalar::adler32(black_box(&d)))),
            b: Box::new(move || u64::from(sofel_simd::adler32(black_box(&data)))),
        });
    }
    out
}

fn main() {
    let mut sets = 8usize;
    let mut filter = None;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--sets" => sets = args.next().and_then(|v| v.parse().ok()).unwrap_or(sets),
            "--filter" => filter = args.next(),
            _ => {
                eprintln!("usage: sofel-simd-bench [--sets N] [--filter S]");
                std::process::exit(2);
            }
        }
    }
    let config = Config::default();
    let mut clock = SystemClock::default();
    println!("item\tset\tA1 us\tB1 us\tB2 us\tA2 us\tB/A");
    for mut item in items() {
        if filter.as_ref().is_some_and(|f| !item.name.contains(f.as_str())) {
            continue;
        }
        let ratios: Vec<f64> = (0..sets)
            .map(|set| {
                let run = |body: &mut Box<dyn FnMut() -> u64>, clock: &mut dyn Clock| {
                    measure(clock, &mut **body, &config).median_ns / 1000.0
                };
                let a1 = run(&mut item.a, &mut clock);
                let b1 = run(&mut item.b, &mut clock);
                let b2 = run(&mut item.b, &mut clock);
                let a2 = run(&mut item.a, &mut clock);
                let ratio = (b1 + b2) / (a1 + a2);
                println!(
                    "{}\t{}\t{a1:.4}\t{b1:.4}\t{b2:.4}\t{a2:.4}\t{ratio:.4}",
                    item.name,
                    set + 1
                );
                ratio
            })
            .collect();
        let low = ratios.iter().copied().fold(f64::INFINITY, f64::min);
        let high = ratios.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        println!(
            "{}\tsummary\tsets {sets}\tmedian {:.4}\tlow {low:.4}\thigh {high:.4}\t",
            item.name,
            median(&ratios)
        );
    }
}
