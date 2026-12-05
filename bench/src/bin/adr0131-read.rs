use std::alloc::{GlobalAlloc, Layout, System};
use std::hint::black_box;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};
use std::time::Instant;

use sofel_font::read::{
    GlyphId,
    layout::{ClassDef, Coverage},
};

struct CountingAllocator;
static ALLOCATIONS: AtomicUsize = AtomicUsize::new(0);

// Only the standalone benchmark links this allocator wrapper.
unsafe impl GlobalAlloc for CountingAllocator {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOCATIONS.fetch_add(1, Relaxed);
        // SAFETY: Forward the caller's valid layout to the system allocator.
        unsafe { System.alloc(layout) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: Every allocation was delegated to the system allocator.
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: CountingAllocator = CountingAllocator;

fn measure(name: &str, lookups: impl Fn() -> u32) {
    let expected = lookups();
    let mut timings = [0.; 15];
    for time in &mut timings {
        let allocations_before = ALLOCATIONS.load(Relaxed);
        let start = Instant::now();
        assert_eq!(black_box(lookups()), expected);
        *time = start.elapsed().as_secs_f64() * 1e6;
        assert_eq!(ALLOCATIONS.load(Relaxed), allocations_before, "{name}");
    }
    timings.sort_by(f64::total_cmp);
    let median = timings[timings.len() / 2];
    let mut deviations = timings.map(|value| (value - median).abs());
    deviations.sort_by(f64::total_cmp);
    println!(
        "{name}\t{median:.3}\t{:.3}\t{expected}\t0",
        deviations[deviations.len() / 2]
    );
}

fn words_table(format: u16, start: Option<u16>, words: impl IntoIterator<Item = u16>) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend(format.to_be_bytes());
    if let Some(start) = start {
        bytes.extend(start.to_be_bytes());
    }
    bytes.extend(256u16.to_be_bytes());
    for word in words {
        bytes.extend(word.to_be_bytes());
    }
    bytes
}

fn main() {
    let glyphs = (0..256).map(|i| i * 8);
    let ranges = (0..256).flat_map(|i| [i * 8, i * 8 + 3, i * 4]);
    let cov1 = words_table(1, None, glyphs);
    let cov2 = words_table(2, None, ranges.clone());
    let cls1 = words_table(1, Some(32), 0..256);
    let cls2 = words_table(2, None, ranges);
    let mut rng = 0x1234_5678u32;
    let queries: [GlyphId; 8192] = std::array::from_fn(|_| {
        rng ^= rng << 13;
        rng ^= rng >> 17;
        rng ^= rng << 5;
        GlyphId(rng & 2047)
    });
    println!("case\tmedian_us\tmad_us\tchecksum\tallocations");
    for (n, bytes) in [(1, cov1), (2, cov2)] {
        let table = Coverage::new(&bytes).unwrap();
        measure(&format!("coverage{n}.read"), || {
            queries
                .iter()
                .map(|&id| black_box(&table).get(black_box(id)).unwrap_or(u32::MAX))
                .fold(0, u32::wrapping_add)
        });
        measure(&format!("coverage{n}.construct-read"), || {
            queries
                .iter()
                .map(|&id| {
                    Coverage::new(black_box(&bytes))
                        .unwrap()
                        .get(black_box(id))
                        .unwrap_or(u32::MAX)
                })
                .fold(0, u32::wrapping_add)
        });
    }
    for (n, bytes) in [(1, cls1), (2, cls2)] {
        let table = ClassDef::new(&bytes).unwrap();
        measure(&format!("classdef{n}.read"), || {
            queries
                .iter()
                .map(|&id| black_box(&table).get(black_box(id)))
                .fold(0, u32::wrapping_add)
        });
        measure(&format!("classdef{n}.construct-read"), || {
            queries
                .iter()
                .map(|&id| ClassDef::new(black_box(&bytes)).unwrap().get(black_box(id)))
                .fold(0, u32::wrapping_add)
        });
    }
}
