//! What the syllabic shapers share (ADR 0024, indic、khmer、myanmar): the
//! dotted circle inserted at the start of each broken syllable, and the
//! pause after which the syllables are no longer needed.
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-ot-shaper-syllabic.cc`, MIT; see
//! THIRD_PARTY_NOTICES.md.

use crate::buffer::{Buffer, BufferFlags, Info, scratch};
use crate::font::ShapeFont;
use crate::plan::ShapePlan;

/// U+25CC DOTTED CIRCLE.
pub(crate) const DOTTED_CIRCLE: u32 = 0x25CC;

/// `hb_syllabic_insert_dotted_circles`: inserts the font's dotted circle
/// glyph at the start of every syllable whose type (the low four bits of
/// `syllable`) is `broken_syllable_type`, after the items of category
/// `repha_category` that start it. The dotted circle takes the cluster,
/// mask and syllable of the item it is put before, the category
/// `dotted_circle_category`, and the position `dotted_circle_position`
/// (in `shaper_position`) when given.
///
/// Nothing is done with [`BufferFlags::DO_NOT_INSERT_DOTTED_CIRCLE`],
/// without a broken syllable (`HAS_BROKEN_SYLLABLE`, which the syllable
/// machine's caller sets) or without a dotted circle in the font.
/// Returns whether the buffer was rewritten.
pub(crate) fn insert_dotted_circles(
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    broken_syllable_type: u8,
    dotted_circle_category: u8,
    repha_category: Option<u8>,
    dotted_circle_position: Option<u8>,
) -> bool {
    if buffer
        .flags
        .contains(BufferFlags::DO_NOT_INSERT_DOTTED_CIRCLE)
    {
        return false;
    }
    if buffer.scratch_flags & scratch::HAS_BROKEN_SYLLABLE == 0 {
        return false;
    }
    let Some(glyph) = font.nominal_glyph(DOTTED_CIRCLE) else {
        return false;
    };
    buffer.digest.add(glyph);
    insert_dotted_circle_glyphs(
        buffer,
        glyph,
        broken_syllable_type,
        dotted_circle_category,
        repha_category,
        dotted_circle_position,
    );
    true
}

/// The insertion of [`insert_dotted_circles`] with the dotted circle's
/// glyph.
fn insert_dotted_circle_glyphs(
    buffer: &mut Buffer,
    glyph: u32,
    broken_syllable_type: u8,
    dotted_circle_category: u8,
    repha_category: Option<u8>,
    dotted_circle_position: Option<u8>,
) {
    let dotted_circle = Info {
        codepoint: glyph,
        shaper_category: dotted_circle_category,
        shaper_position: dotted_circle_position.unwrap_or(0),
        ..Info::default()
    };

    buffer.clear_output();
    buffer.idx = 0;
    let mut last_syllable = 0u8;
    while buffer.idx < buffer.len && buffer.successful {
        let cur = buffer.cur_info(0);
        if last_syllable != cur.syllable && cur.syllable & 0x0F == broken_syllable_type {
            last_syllable = cur.syllable;
            let info = Info {
                cluster: cur.cluster,
                mask: cur.mask,
                syllable: cur.syllable,
                ..dotted_circle
            };
            if let Some(repha) = repha_category {
                while buffer.idx < buffer.len
                    && buffer.successful
                    && last_syllable == buffer.soa.syllable_at(buffer.idx)
                    && buffer.soa.shaper_category_at(buffer.idx) == repha
                {
                    let _ = buffer.next_glyph();
                }
            }
            let _ = buffer.output_info(info);
        } else {
            let _ = buffer.next_glyph();
        }
    }
    buffer.sync();
}

/// `hb_syllabic_clear_var`: the pause after which the syllables are no
/// longer needed. HarfBuzz frees the buffer variable; the named field
/// keeps its values, which the later per-syllable lookups still see, as
/// in HarfBuzz.
pub(crate) fn clear_syllables(
    _: &ShapePlan<'_>,
    _: &ShapeFont<'_, '_, '_, '_, '_>,
    _: &mut Buffer,
) -> bool {
    false
}

/// The `(start, end)` of each syllable (`foreach_syllable`), found as
/// the loop goes: `f` may reorder items within the syllable it is given
/// but must leave their `syllable` values as they were.
pub(crate) fn for_each_syllable(buffer: &mut Buffer, mut f: impl FnMut(&mut Buffer, usize, usize)) {
    let count = buffer.len;
    let mut start = 0;
    let mut end = if count > 0 {
        buffer.next_syllable(0)
    } else {
        0
    };
    while start < count {
        f(buffer, start, end);
        start = end;
        end = buffer.next_syllable(start);
    }
}

/// Segments `buffer` with `machine` via `Machine::syllables_from_cold`,
/// setting `HAS_BROKEN_SYLLABLE` when any syllable has `broken_action`, and
/// optionally fusing `unsafe_to_break(start, end)` in the same pass.
pub(crate) fn find_syllables_from_cold(
    buffer: &mut Buffer,
    machine: &crate::machine::Machine,
    broken_action: u8,
    mark_unsafe_to_break: bool,
) {
    let len = buffer.len;
    if len == 0 {
        return;
    }
    let cluster_level = buffer.cluster_level;
    let max_ops = &mut buffer.max_ops;
    let successful = &mut buffer.successful;
    let broke = &mut buffer.broke;
    let mut broken = false;
    let cold = &buffer.soa.cold;
    let syls = &mut buffer.soa.syllables;
    let clusters = &buffer.soa.clusters;
    let masks = &mut buffer.soa.masks;
    let flag_mask =
        crate::glyph::GlyphFlags::UNSAFE_TO_BREAK.0 | crate::glyph::GlyphFlags::UNSAFE_TO_CONCAT.0;
    machine.syllables_from_cold(
        cold,
        syls,
        len,
        |c| c.shaper_category,
        |start, end, action| {
            broken |= action == broken_action;
            if mark_unsafe_to_break {
                *broke = true;
                if end.wrapping_sub(start) > 255 {
                    return;
                }
                let end = end.min(len);
                if end.wrapping_sub(start) < 2 {
                    return;
                }
                let cluster = if cluster_level == crate::buffer::ClusterLevel::Characters {
                    clusters
                        .get(start..end)
                        .unwrap_or_default()
                        .iter()
                        .fold(u32::MAX, |c, &x| c.min(x))
                } else {
                    let first = clusters.get(start).copied().unwrap_or(0);
                    let last = clusters.get(end.wrapping_sub(1)).copied().unwrap_or(0);
                    first.min(last)
                };
                let charge_n = i32::try_from(end.wrapping_sub(start)).unwrap_or(i32::MAX);
                *max_ops = max_ops.saturating_sub(charge_n);
                if *max_ops < 0 {
                    *successful = false;
                }
                let first = clusters.get(start).copied().unwrap_or(0);
                let last = clusters.get(end.wrapping_sub(1)).copied().unwrap_or(0);
                if cluster_level == crate::buffer::ClusterLevel::Characters
                    || (cluster != first && cluster != last)
                {
                    if let (Some(ms), Some(cs)) =
                        (masks.get_mut(start..end), clusters.get(start..end))
                    {
                        for (m, &c) in ms.iter_mut().zip(cs) {
                            if cluster != c {
                                *m |= flag_mask;
                            }
                        }
                    }
                } else if cluster == first {
                    let mut i = end;
                    while start < i {
                        let prev = i.wrapping_sub(1);
                        if clusters.get(prev).copied().unwrap_or(0) == first {
                            break;
                        }
                        if let Some(m) = masks.get_mut(prev) {
                            *m |= flag_mask;
                        }
                        i = prev;
                    }
                } else {
                    let mut i = start;
                    while i < end {
                        if clusters.get(i).copied().unwrap_or(0) == last {
                            break;
                        }
                        if let Some(m) = masks.get_mut(i) {
                            *m |= flag_mask;
                        }
                        i = i.wrapping_add(1);
                    }
                }
            }
        },
    );
    if broken {
        buffer.scratch_flags |= crate::buffer::scratch::HAS_BROKEN_SYLLABLE;
    }
}

#[cfg(test)]
#[allow(clippy::indexing_slicing, clippy::cast_possible_truncation)]
mod tests {
    use alloc::vec::Vec;

    use super::insert_dotted_circle_glyphs;
    use crate::buffer::Buffer;

    /// A buffer of `(glyph, category, syllable)` items, cluster `i`.
    fn buffer(items: &[(u32, u8, u8)]) -> Buffer {
        let mut b = Buffer::new();
        for (i, &(g, c, s)) in items.iter().enumerate() {
            b.add(g, i as u32);
            b.soa.cold[i].shaper_category = c;
            b.soa.syllables[i] = s;
        }
        b
    }

    fn items(b: &Buffer) -> Vec<(u32, u8, u8, u32, u8)> {
        (0..b.len)
            .map(|i| {
                (
                    b.soa.codepoints[i],
                    b.soa.cold[i].shaper_category,
                    b.soa.syllables[i],
                    b.soa.clusters[i],
                    b.soa.cold[i].shaper_position,
                )
            })
            .collect()
    }

    #[test]
    fn dotted_circle_starts_each_broken_syllable_after_repha() {
        // Syllable 1 (type 0), syllable 2 (broken, type 4: a repha, 14,
        // then a mark), syllable 3 (broken: two marks, one circle).
        let mut b = buffer(&[
            (10, 1, 0x10),
            (11, 14, 0x24),
            (12, 7, 0x24),
            (13, 7, 0x34),
            (14, 7, 0x34),
        ]);
        insert_dotted_circle_glyphs(&mut b, 99, 4, 11, Some(14), Some(14));
        assert_eq!(
            items(&b),
            [
                (10, 1, 0x10, 0, 0),
                (11, 14, 0x24, 1, 0),
                (99, 11, 0x24, 1, 14),
                (12, 7, 0x24, 2, 0),
                (99, 11, 0x34, 3, 14),
                (13, 7, 0x34, 3, 0),
                (14, 7, 0x34, 4, 0),
            ]
        );
        // Without a repha category the circle comes first; without a
        // position it is 0.
        let mut b = buffer(&[(11, 14, 0x14), (12, 7, 0x14)]);
        insert_dotted_circle_glyphs(&mut b, 99, 4, 11, None, None);
        assert_eq!(
            items(&b),
            [
                (99, 11, 0x14, 0, 0),
                (11, 14, 0x14, 0, 0),
                (12, 7, 0x14, 1, 0)
            ]
        );
    }

    #[test]
    fn ad5_syllables_from_cold_fused_parity() {
        use crate::buffer::{Buffer, ClusterLevel, Info, scratch};
        use crate::tables::{INDIC_MACHINE, KHMER_MACHINE, MYANMAR_MACHINE};

        let machines: [(&crate::machine::Machine, u8, &[u8]); 3] = [
            (&INDIC_MACHINE, 4, &[1, 4, 1, 7, 2, 0]),
            (&MYANMAR_MACHINE, 1, &[1, 4, 1, 22, 32, 0]),
            (&KHMER_MACHINE, 1, &[1, 4, 15, 22, 7, 0]),
        ];

        for (machine, broken_action, cats) in machines {
            // Build >20 syllables so serial wraps from 15 -> 1, mixing multi-char,
            // single-char, and broken clusters.
            let mut pattern = Vec::new();
            for rep in 0..22u32 {
                let base = rep * 10;
                pattern.push((base, cats[0], base));
                pattern.push((base + 1, cats[1], base + 1));
                pattern.push((base + 2, cats[2], base + 2));
                if rep % 3 == 0 {
                    pattern.push((base + 3, cats[3], base)); // non-monotone cluster
                }
                if rep % 4 == 1 {
                    pattern.push((base + 4, cats[4], base + 4)); // broken/standalone
                }
                pattern.push((base + 5, cats[5], base + 5)); // single-item X
            }

            for level in [
                ClusterLevel::MonotoneGraphemes,
                ClusterLevel::MonotoneCharacters,
                ClusterLevel::Characters,
            ] {
                let make_buf = || {
                    let mut b = Buffer::new();
                    b.cluster_level = level;
                    b.max_ops = 10_000;
                    for &(cp, cat, cl) in &pattern {
                        let mut info = Info {
                            codepoint: cp,
                            cluster: cl,
                            ..Info::default()
                        };
                        info.shaper_category = cat;
                        b.add_info(info);
                    }
                    b
                };

                let mut actual = make_buf();
                super::find_syllables_from_cold(&mut actual, machine, broken_action, true);

                let mut expected = make_buf();
                let mut broken_ref = false;
                let len = expected.len;
                let cold = &expected.soa.cold;
                let syls = &mut expected.soa.syllables;
                let mut out_syls = alloc::vec![0u8; len];
                machine.syllables(
                    len,
                    |i| cold.get(i).map_or(0, |c| c.shaper_category),
                    |i, s| {
                        out_syls[i] = s;
                        broken_ref |= (s & 0x0F) == broken_action;
                    },
                );
                syls[..len].copy_from_slice(&out_syls);
                if broken_ref {
                    expected.scratch_flags |= scratch::HAS_BROKEN_SYLLABLE;
                }
                super::for_each_syllable(&mut expected, |b, start, end| {
                    b.unsafe_to_break(start, end);
                });

                assert_eq!(actual.soa.syllables[..len], expected.soa.syllables[..len]);
                assert_eq!(actual.soa.masks[..len], expected.soa.masks[..len]);
                assert_eq!(actual.max_ops, expected.max_ops);
                assert_eq!(actual.broke, expected.broke);
                assert_eq!(
                    actual.scratch_flags & scratch::HAS_BROKEN_SYLLABLE,
                    expected.scratch_flags & scratch::HAS_BROKEN_SYLLABLE
                );
            }
        }
    }
}
