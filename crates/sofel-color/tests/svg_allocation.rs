//! The allocation bound of OT-SVG documents (ADR 0181 I3, I4), measured
//! by a counting global allocator (ADR 0185). The allocator serves the
//! whole binary, so this file holds this one test only.

#![allow(unsafe_code)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;
#[path = "support/gzip.rs"]
mod gzip;

use build::*;
use sofel_color::{PaintOptions, Painted, Recording, Scratch, paint_recording};
use sofel_outline::font::Font;
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

/// Bytes allocated now, and the most allocated at once since the last
/// reset.
static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

struct Counting;

fn add(size: usize) {
    let now = CURRENT
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |c| {
            Some(c.saturating_add(size))
        })
        .unwrap_or(0)
        .saturating_add(size);
    PEAK.fetch_max(now, Ordering::SeqCst);
}

fn sub(size: usize) {
    let _ = CURRENT.try_update(Ordering::SeqCst, Ordering::SeqCst, |c| {
        Some(c.saturating_sub(size))
    });
}

// SAFETY: every method passes its arguments unchanged to `System`, which
// upholds the `GlobalAlloc` contract; the counters only observe sizes.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        // SAFETY: the caller's contract for `alloc` is passed on to `System`.
        let p = unsafe { std::alloc::System.alloc(layout) };
        if !p.is_null() {
            add(layout.size());
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        sub(layout.size());
        // SAFETY: `ptr` was allocated by `System` with `layout`.
        unsafe { std::alloc::System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

const LIMIT: usize = 16 << 20;
const MIB: usize = 1 << 20;

/// Paints `glyph` into a recording; returns the result and the most
/// bytes allocated at once during the call, above what was allocated
/// before it.
fn measured(font: &Font<'_>, glyph: u32) -> (Painted, usize) {
    let options = PaintOptions::default();
    let mut scratch = Scratch::default();
    let base = CURRENT.load(Ordering::SeqCst);
    PEAK.store(base, Ordering::SeqCst);
    let painted = {
        let mut rec = Recording::new();
        paint_recording(font, glyph, &options, &mut scratch, &mut rec)
    };
    (painted, PEAK.load(Ordering::SeqCst).saturating_sub(base))
}

#[test]
fn adr0181_i3_i4_allocation_bound() {
    let large = gzip::gzip_run(b"", 0, 1_572_864_000, false);
    let records = [
        // Expanded 16,777,216 bytes, correct ISIZE: painted.
        gzip::gzip_run(b"<svg/>", b' ', LIMIT - 6, true),
        // Expanded 16,777,217 bytes, correct ISIZE.
        gzip::gzip_run(b"", 0, LIMIT + 1, false),
        // Expanded 1,572,864,000 bytes, correct ISIZE.
        large.clone(),
        // The same with ISIZE rewritten to 100.
        gzip::with_isize(large, 100),
    ];
    let records: Vec<_> = (1u16..).zip(records).map(|(g, doc)| (g, g, doc)).collect();
    let bytes = glyph_font_with(
        &vec![Vec::new(); records.len() + 1],
        false,
        false,
        vec![(b"SVG ", svg_table(&records))],
    );
    let font = Font::new(&bytes, 0).unwrap();

    // I1, I4: the document of 16 MiB is expanded into one allocation of
    // its size, without growing.
    let (painted, peak) = measured(&font, 1);
    assert_eq!(painted, Painted::Svg);
    assert!(peak >= LIMIT, "{peak}");
    assert!(peak <= LIMIT + MIB, "{peak}");

    // I3: an ISIZE above the limit is refused before anything is
    // allocated for the expansion.
    for glyph in [2, 3] {
        let (painted, peak) = measured(&font, glyph);
        assert_eq!(painted, Painted::None);
        assert!(peak < 64 << 10, "glyph {glyph}: {peak}");
    }

    // I4: a false ISIZE stops at the limit, with at most 48 MiB at once.
    let (painted, peak) = measured(&font, 4);
    assert_eq!(painted, Painted::None);
    assert!(peak <= 48 * MIB, "{peak}");
}
