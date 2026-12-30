//! Font serial uniqueness and copy/clone preservation tests for ADR 0418 I2.
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::sample_font;
use sofel_font::Font;

#[test]
fn adr0418_i2_new_and_for_shaping_produce_distinct_nonzero_serials() {
    let bytes = sample_font();
    let f1 = Font::new(&bytes, 0).unwrap();
    let f2 = Font::new(&bytes, 0).unwrap();
    let f3 = Font::for_shaping(&bytes, 0).unwrap();
    let f4 = Font::for_shaping(&bytes, 0).unwrap();

    let serials = [f1.serial(), f2.serial(), f3.serial(), f4.serial()];
    for s in serials {
        assert_ne!(s, 0);
    }
    for i in 0..serials.len() {
        for j in (i + 1)..serials.len() {
            assert_ne!(serials[i], serials[j], "duplicate serial at ({i}, {j})");
        }
    }
}

#[test]
fn adr0418_i2_clone_copy_and_with_shaping_tables_preserve_serial() {
    let bytes = sample_font();
    let original = Font::new(&bytes, 0).unwrap();
    let copied = original;
    let cloned = original.clone();
    let with_tables = original.with_shaping_tables();
    let with_tables_again = with_tables.with_shaping_tables();

    assert_ne!(original.serial(), 0);
    assert_eq!(copied.serial(), original.serial());
    assert_eq!(cloned.serial(), original.serial());
    assert_eq!(with_tables.serial(), original.serial());
    assert_eq!(with_tables_again.serial(), original.serial());

    let shaping = Font::for_shaping(&bytes, 0).unwrap();
    assert_ne!(shaping.serial(), 0);
    assert_ne!(shaping.serial(), original.serial());
    assert_eq!(shaping.with_shaping_tables().serial(), shaping.serial());
}

#[cfg(not(target_family = "wasm"))]
#[test]
fn adr0418_i2_concurrent_opens_produce_unique_serials() {
    let bytes = sample_font();
    let threads = 8usize;
    let per_thread = 128usize;
    let all: Vec<Vec<u64>> = std::thread::scope(|scope| {
        let handles: Vec<_> = (0..threads)
            .map(|t| {
                let bytes = &bytes;
                scope.spawn(move || {
                    let mut out = Vec::with_capacity(per_thread);
                    for i in 0..per_thread {
                        let font = if (t + i) % 2 == 0 {
                            Font::new(bytes, 0).unwrap()
                        } else {
                            Font::for_shaping(bytes, 0).unwrap()
                        };
                        out.push(font.serial());
                    }
                    out
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });

    let mut serials: Vec<u64> = all.into_iter().flatten().collect();
    assert!(serials.iter().all(|&s| s != 0));
    let total = serials.len();
    assert_eq!(total, threads * per_thread);
    serials.sort_unstable();
    serials.dedup();
    assert_eq!(serials.len(), total, "duplicate serial across threads");
}

#[cfg(target_family = "wasm")]
#[test]
fn adr0418_i2_concurrent_opens_produce_unique_serials() {
    let bytes = sample_font();
    let count = 256usize;
    let mut serials = Vec::with_capacity(count);
    for i in 0..count {
        let font = if i % 2 == 0 {
            Font::new(&bytes, 0).unwrap()
        } else {
            Font::for_shaping(&bytes, 0).unwrap()
        };
        assert_ne!(font.serial(), 0);
        serials.push(font.serial());
    }
    serials.sort_unstable();
    serials.dedup();
    assert_eq!(serials.len(), count);
}
