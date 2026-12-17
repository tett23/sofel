mod alloc_tracker;
mod bench_util;
mod cases;

use std::collections::HashMap;
use std::hint::black_box;
use std::time::{Duration, Instant};

use alloc_tracker::{TracingAlloc, load_base, measure_counts, measure_stacks, resolve_addresses};
use bench_util::{TimingConfig, default_testdata, measure_timing};
use cases::{build_all_cases, inspect_fonts};

#[global_allocator]
static GLOBAL_ALLOC: TracingAlloc = TracingAlloc;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mode = args.get(1).map(String::as_str).unwrap_or("help");
    let mut filter: Option<String> = None;
    let mut exact_case: Option<String> = None;
    let mut secs: u64 = 5;
    let mut top: usize = 25;

    let mut i = 2usize;
    while i < args.len() {
        match args[i].as_str() {
            "--filter" => {
                i += 1;
                filter = args.get(i).cloned();
            }
            "--case" => {
                i += 1;
                exact_case = args.get(i).cloned();
            }
            "--secs" => {
                i += 1;
                secs = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(5);
            }
            "--top" => {
                i += 1;
                top = args.get(i).and_then(|s| s.parse().ok()).unwrap_or(25);
            }
            other => {
                eprintln!("unknown argument: {other}");
                std::process::exit(2);
            }
        }
        i += 1;
    }

    let td = default_testdata();

    match mode {
        "inspect-fonts" => {
            inspect_fonts(&td);
        }
        "list" => {
            for c in build_all_cases(&td) {
                println!("{}\t{}\t{}\t{}", c.category, c.name, c.units_per_iter, c.unit_desc);
            }
        }
        "alloc-summary" => {
            println!("category\tcase\tunits\tunit_desc\talloc_calls\talloc_zeroed_calls\trealloc_calls\tdealloc_calls\ttotal_alloc_events\talloc_bytes\trealloc_new_bytes\trealloc_growth_bytes\ttotal_requested_bytes\tpeak_live_bytes\tend_live_bytes");
            for c in build_all_cases(&td) {
                if let Some(ref f) = filter
                    && !c.name.contains(f.as_str())
                    && !c.category.contains(f.as_str())
                {
                    continue;
                }
                let mut run = (c.init)();
                let (res, st) = measure_counts(|| black_box(run()));
                black_box(res);
                println!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                    c.category,
                    c.name,
                    c.units_per_iter,
                    c.unit_desc,
                    st.alloc_calls,
                    st.alloc_zeroed_calls,
                    st.realloc_calls,
                    st.dealloc_calls,
                    st.total_alloc_events(),
                    st.alloc_bytes,
                    st.realloc_new_bytes,
                    st.realloc_growth_bytes,
                    st.total_requested_bytes,
                    st.peak_live_bytes,
                    st.live_bytes,
                );
            }
        }
        "alloc-stacks" => {
            let base = load_base();
            println!("# load_base={base:#x}");
            println!("case\trank\tcalls\tbytes\tmax_bytes\tshare_pct\tstack_symbols");
            for c in build_all_cases(&td) {
                let want = if let Some(ref exact) = exact_case {
                    c.name == *exact
                } else if let Some(ref f) = filter {
                    c.name.contains(f.as_str()) || c.category.contains(f.as_str())
                } else {
                    false
                };
                if !want {
                    continue;
                }
                let mut run = (c.init)();
                let (res, st, stacks) = measure_stacks(|| black_box(run()));
                black_box(res);
                if st.total_requested_bytes == 0 {
                    println!(
                        "{}\t0\t0\t0\t0\t0.00\t(zero allocations)",
                        c.name
                    );
                    continue;
                }
                let mut all_addrs = Vec::new();
                for (frames, _) in stacks.iter().take(top) {
                    all_addrs.extend_from_slice(frames);
                }
                let syms = resolve_addresses(&all_addrs);
                for (rank, (frames, stat)) in stacks.iter().take(top).enumerate() {
                    let pct = (stat.bytes as f64) * 100.0 / (st.total_requested_bytes as f64);
                    let resolved: Vec<String> = frames
                        .iter()
                        .map(|a| {
                            syms.get(a)
                                .cloned()
                                .unwrap_or_else(|| format!("{a:#x}"))
                        })
                        .collect();
                    println!(
                        "{}\t{}\t{}\t{}\t{}\t{:.2}\t{}",
                        c.name,
                        rank + 1,
                        stat.calls,
                        stat.bytes,
                        stat.max_bytes,
                        pct,
                        resolved.join(" <- ")
                    );
                }
            }
        }
        "timing" => {
            println!("category\tcase\tunits\tunit_desc\tbatch_iters\tsamples\tmedian_ns\tmad_ns\tmedian_us\tmad_us\tns_per_unit");
            for c in build_all_cases(&td) {
                if let Some(ref f) = filter
                    && !c.name.contains(f.as_str())
                    && !c.category.contains(f.as_str())
                {
                    continue;
                }
                let mut run = (c.init)();
                // Quick pre-probe (also serves as warmup for >1s cases)
                let t0 = Instant::now();
                black_box(run());
                let single_ns = t0.elapsed().as_nanos() as u64;
                let stats = if single_ns > 1_000_000_000 {
                    let mut times = Vec::with_capacity(3);
                    for _ in 0..3 {
                        let s = Instant::now();
                        black_box(run());
                        times.push(s.elapsed().as_nanos() as f64);
                    }
                    bench_util::TimingStats {
                        median_ns: bench_util::median(&times),
                        mad_ns: bench_util::mad(&times),
                        batch_iters: 1,
                        samples: 3,
                    }
                } else {
                    let cfg = if single_ns > 150_000_000 {
                        TimingConfig {
                            min_batch_ns: 15_000_000,
                            warmup: 2,
                            samples: 7,
                        }
                    } else {
                        TimingConfig::default()
                    };
                    measure_timing(&mut *run, cfg)
                };
                let per_unit = stats.median_ns / (c.units_per_iter.max(1) as f64);
                println!(
                    "{}\t{}\t{}\t{}\t{}\t{}\t{:.1}\t{:.1}\t{:.3}\t{:.3}\t{:.3}",
                    c.category,
                    c.name,
                    c.units_per_iter,
                    c.unit_desc,
                    stats.batch_iters,
                    stats.samples,
                    stats.median_ns,
                    stats.mad_ns,
                    stats.median_ns / 1000.0,
                    stats.mad_ns / 1000.0,
                    per_unit,
                );
            }
        }
        "cpu" => {
            let target = exact_case.expect("--case <name> required for cpu mode");
            let c = build_all_cases(&td)
                .into_iter()
                .find(|c| c.name == target)
                .unwrap_or_else(|| panic!("unknown case: {target}"));
            let mut run = (c.init)();
            // Warm once before profiler attaches / begins sampling
            black_box(run());
            eprintln!("CPU_READY pid={} case={} secs={}", std::process::id(), c.name, secs);
            let deadline = Instant::now() + Duration::from_secs(secs);
            let mut iters = 0u64;
            while Instant::now() < deadline {
                black_box(run());
                iters += 1;
            }
            eprintln!("CPU_DONE case={} iters={}", c.name, iters);
        }
        _ => {
            eprintln!(
                "Usage: sofel-alloc-hot-profile <inspect-fonts|list|alloc-summary|alloc-stacks|timing|cpu> [options]"
            );
            std::process::exit(2);
        }
    }
    let _: HashMap<usize, String> = HashMap::new();
}
