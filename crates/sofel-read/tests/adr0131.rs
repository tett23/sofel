//! Root ADR 0131 I1 and I2: Coverage and ClassDef formats 1 and 2 read
//! their records as fixed-size arrays and give the same results as the
//! generic record reads they replace, written out here from the bytes.

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use core::cmp::Ordering;

use sofel_read::GlyphId;
use sofel_read::layout::{ClassDef, Coverage};

/// HarfBuzz's `hb_bsearch_impl`, as the code before the ADR used it.
fn bsearch(len: usize, cmp: impl Fn(usize) -> Option<Ordering>) -> Option<usize> {
    let (mut min, mut max) = (0usize, len.checked_sub(1)?);
    while min <= max {
        let mid = (min + max) / 2;
        match cmp(mid)? {
            Ordering::Less => max = mid.checked_sub(1)?,
            Ordering::Greater => min = mid + 1,
            Ordering::Equal => return Some(mid),
        }
    }
    None
}

fn u16_at(d: &[u8], at: usize) -> Option<u32> {
    d.get(at..at + 2)
        .map(|b| u32::from(u16::from_be_bytes([b[0], b[1]])))
}

fn uint(d: &[u8], at: usize, w: usize) -> Option<u32> {
    d.get(at..at + w)
        .map(|b| b.iter().fold(0u32, |v, &x| (v << 8) | u32::from(x)))
}

/// The coverage index before the ADR, from the table's bytes.
fn coverage_reference(data: &[u8], g: u32) -> Option<u32> {
    let format = u16_at(data, 0)?;
    let (w, size) = match format {
        1 => (2, 2),
        2 => (2, 6),
        3 => (3, 3),
        _ => (3, 9),
    };
    let count = uint(data, 2, w)? as usize;
    let rec = |i: usize| data.get(2 + w + i * size..2 + w + (i + 1) * size);
    match format {
        1 | 3 => bsearch(count, |i| {
            rec(i).and_then(|r| uint(r, 0, w)).map(|x| g.cmp(&x))
        })
        .map(|i| i as u32),
        _ => {
            let range = |i: usize| {
                let r = rec(i)?;
                Some((uint(r, 0, w)?, uint(r, w, w)?, uint(r, 2 * w, w)?))
            };
            let i = bsearch(count, |i| {
                range(i).map(|(first, last, _)| {
                    if g < first {
                        Ordering::Less
                    } else if g <= last {
                        Ordering::Equal
                    } else {
                        Ordering::Greater
                    }
                })
            })?;
            let (first, last, start) = range(i)?;
            (first <= last).then(|| start.wrapping_add(g.wrapping_sub(first)))
        }
    }
}

/// The class before the ADR, from the table's bytes.
fn class_reference(data: &[u8], g: u32) -> u32 {
    match u16_at(data, 0) {
        Some(1) => {
            let start = u16_at(data, 2).unwrap();
            let count = u16_at(data, 4).unwrap() as usize;
            let i = g.wrapping_sub(start) as usize;
            if i < count {
                u16_at(data, 6 + 2 * i).unwrap_or(0)
            } else {
                0
            }
        }
        Some(2) => {
            let count = u16_at(data, 2).unwrap() as usize;
            let range = |i: usize| {
                let at = 4 + 6 * i;
                Some((
                    u16_at(data, at)?,
                    u16_at(data, at + 2)?,
                    u16_at(data, at + 4)?,
                ))
            };
            bsearch(count, |i| {
                range(i).map(|(first, last, _)| {
                    if g < first {
                        Ordering::Less
                    } else if g <= last {
                        Ordering::Equal
                    } else {
                        Ordering::Greater
                    }
                })
            })
            .and_then(range)
            .map_or(0, |(_, _, class)| class)
        }
        _ => unreachable!(),
    }
}

fn queries() -> impl Iterator<Item = u32> {
    (0..=70_000).chain([u32::MAX - 1, u32::MAX])
}

fn check_coverage(data: &[u8], what: &str) {
    let coverage = Coverage::new(data).unwrap();
    for g in queries() {
        assert_eq!(
            coverage.get(GlyphId(g)),
            coverage_reference(data, g),
            "{what}: glyph {g}"
        );
    }
}

fn check_class(data: &[u8], what: &str) {
    let classes = ClassDef::new(data).unwrap();
    for g in queries() {
        assert_eq!(
            classes.get(GlyphId(g)),
            class_reference(data, g),
            "{what}: glyph {g}"
        );
    }
}

fn table(format: u16, words: &[u16]) -> Vec<u8> {
    let count = match format {
        1 => words.len(),
        _ => words.len() / 3,
    } as u16;
    [format, count]
        .iter()
        .chain(words)
        .flat_map(|w| w.to_be_bytes())
        .collect()
}

fn class1(start: u16, classes: &[u16]) -> Vec<u8> {
    [1, start, classes.len() as u16]
        .iter()
        .chain(classes)
        .flat_map(|w| w.to_be_bytes())
        .collect()
}

#[test]
fn adr0131_i1_i2_boundary_tables_match_the_record_reads() {
    let coverages: Vec<(&str, Vec<u8>)> = vec![
        ("format 1 empty", table(1, &[])),
        ("format 1 one", table(1, &[7])),
        ("format 1 duplicates", table(1, &[3, 3, 3, 9])),
        ("format 1 unsorted", table(1, &[9, 2, 40, 1, 5])),
        ("format 1 largest id", table(1, &[0, 65_534, 65_535])),
        ("format 2 empty", table(2, &[])),
        ("format 2 one", table(2, &[10, 20, 0])),
        (
            "format 2 overlapping",
            table(2, &[5, 30, 0, 10, 12, 26, 40, 50, 29]),
        ),
        (
            "format 2 unsorted",
            table(2, &[40, 50, 0, 1, 3, 11, 9, 9, 14]),
        ),
        (
            "format 2 start after end",
            table(2, &[5, 9, 0, 20, 12, 5, 30, 31, 6]),
        ),
        ("format 2 largest id", table(2, &[65_000, 65_535, 3])),
        ("format 2 start index wraps", table(2, &[10, 20, 65_535])),
    ];
    for (what, data) in &coverages {
        check_coverage(data, what);
        // Data after the records changes nothing.
        let mut longer = data.clone();
        longer.extend([0xFF; 7]);
        check_coverage(&longer, what);
    }
    let classes: Vec<(&str, Vec<u8>)> = vec![
        ("format 1 empty", class1(5, &[])),
        ("format 1", class1(5, &[1, 0, 2, 65_535])),
        ("format 1 to the largest id", class1(65_533, &[1, 2, 3])),
        ("format 2 empty", table(2, &[])),
        ("format 2 one", table(2, &[10, 20, 4])),
        (
            "format 2 overlapping",
            table(2, &[5, 30, 1, 10, 12, 2, 40, 50, 3]),
        ),
        (
            "format 2 unsorted",
            table(2, &[40, 50, 1, 1, 3, 2, 9, 9, 3]),
        ),
        (
            "format 2 start after end",
            table(2, &[5, 9, 1, 20, 12, 2, 30, 31, 3]),
        ),
        ("format 2 largest id", table(2, &[65_000, 65_535, 65_535])),
    ];
    for (what, data) in &classes {
        check_class(data, what);
        let mut longer = data.clone();
        longer.extend([0xFF; 7]);
        check_class(&longer, what);
    }
}

#[test]
fn adr0131_i1_truncated_tables_keep_their_errors() {
    for data in [table(1, &[1, 2, 3]), table(2, &[1, 2, 0, 5, 6, 2])] {
        let short = &data[..data.len() - 1];
        assert_eq!(
            format!("{:?}", Coverage::new(short).err()),
            "Some(Truncated { needed: 8, available: 7 })".replace(
                "needed: 8, available: 7",
                &format!("needed: {}, available: {}", data.len(), data.len() - 1)
            )
        );
        assert!(Coverage::new(&data).is_ok());
    }
    let data = table(2, &[1, 2, 0, 5, 6, 2]);
    assert!(ClassDef::new(&data[..data.len() - 1]).is_err());
    let data = class1(3, &[1, 2]);
    assert!(ClassDef::new(&data[..data.len() - 1]).is_err());
}

#[test]
fn adr0131_i1_i2_wide_formats_keep_their_reads() {
    // Formats 3 and 4 keep the 24-bit reads; glyph ids above 16 bits.
    let format3: Vec<u8> = [
        0, 3, 0, 0, 3, 0x01, 0x00, 0x00, 0x01, 0x00, 0x05, 0x02, 0x00, 0x00,
    ]
    .to_vec();
    let coverage = Coverage::new(&format3).unwrap();
    assert_eq!(coverage.get(GlyphId(0x01_0005)), Some(1));
    assert_eq!(
        coverage.get(GlyphId(0x01_0005)),
        coverage_reference(&format3, 0x01_0005)
    );
    assert_eq!(coverage.get(GlyphId(5)), None);
    let format4: Vec<u8> = [0, 4, 0, 0, 1, 0x01, 0, 0, 0x01, 0, 9, 0, 2].to_vec();
    let classes = ClassDef::new(&format4).unwrap();
    assert_eq!(classes.get(GlyphId(0x01_0004)), 2);
    assert_eq!(classes.get(GlyphId(4)), 0);
}

#[test]
fn adr0131_i1_i2_generated_record_lists_match() {
    // Short lists, sorted and not, from a fixed linear congruential
    // generator.
    let mut state = 0x2545_f491_u32;
    let mut next = |n: u32| {
        state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (state >> 8) % n
    };
    for round in 0..200 {
        let n = next(9) as usize;
        let sorted = round % 2 == 0;
        let mut glyphs: Vec<u16> = (0..n).map(|_| next(300) as u16).collect();
        if sorted {
            glyphs.sort();
        }
        check_coverage(&table(1, &glyphs), "generated format 1");
        let mut words = Vec::new();
        let mut at = 0u16;
        for _ in 0..n {
            let first = if sorted {
                at + next(20) as u16
            } else {
                next(300) as u16
            };
            let last = first + next(15) as u16;
            if sorted {
                at = last + 1;
            }
            words.extend([first, last, next(70) as u16]);
        }
        check_coverage(&table(2, &words), "generated format 2");
        check_class(&table(2, &words), "generated format 2");
    }
}
