//! Applying `GSUB` subtables.
//!
//! Ported from HarfBuzz 15.1.0 `src/OT/Layout/GSUB/` and HarfRust 0.15.0
//! `src/ot/lookup/gsub.rs`, MIT; see THIRD_PARTY_NOTICES.md.

use sofel_font::read::gsub::{Ligature, SubstSubtable};
use sofel_font::read::layout::GlyphArray;
use sofel_font::read::{GlyphId, be};

use super::apply::{
    ApplyContext, LAZY_PART_REV_BT, LAZY_PART_REV_LA, MAX_CONTEXT_LENGTH, MAX_NESTING_LEVEL,
    MatchFn, MatchPositions, NeighborWindow, Skip, Which, apply_chain_context_cold_win,
    apply_chain_context_win, apply_context_cold_win, apply_context_win, ligate_input,
    match_backtrack_win, match_input, match_lookahead_win,
};
use super::map::MAX_VALUE;
use crate::buffer::{Buffer, gprops, scratch};
use crate::digest::Digest;

/// Applies a subtable at the current glyph.
pub(crate) fn apply<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &SubstSubtable<'a>,
    digest_second: Digest,
    context_id: Option<super::context_index::ContextSubtableId>,
) -> bool {
    apply_with::<TRACK_UNSAFE, false>(c, s, digest_second, context_id, None, None)
}

/// Applies a subtable with an optional pre-resolved primary coverage index and shared neighbor window.
pub(crate) fn apply_covered_win<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &SubstSubtable<'a>,
    digest_second: Digest,
    context_id: Option<super::context_index::ContextSubtableId>,
    cov_index: Option<u32>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    apply_with::<TRACK_UNSAFE, false>(c, s, digest_second, context_id, cov_index, win)
}

/// Applies a subtable on the cold path when the current glyph is already
/// known to be covered by the subtable's primary coverage, with an optional neighbor window.
pub(crate) fn apply_cold_win<'p, 'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &SubstSubtable<'a>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    apply_with::<TRACK_UNSAFE, true>(c, s, Digest::full(), None, None, win)
}

#[inline]
fn apply_with<'p, 'a, const TRACK_UNSAFE: bool, const FIRST_COVERED: bool>(
    c: &mut ApplyContext<'p, 'a, '_, '_, '_, '_, '_, '_>,
    s: &SubstSubtable<'a>,
    digest_second: Digest,
    context_id: Option<super::context_index::ContextSubtableId>,
    cov_index: Option<u32>,
    win: Option<&mut NeighborWindow>,
) -> bool {
    let glyph = c.buffer.soa.codepoint_at(c.buffer.idx);
    let g = GlyphId(glyph);
    match s {
        SubstSubtable::SingleDelta {
            coverage,
            delta,
            mask,
        } => {
            if !FIRST_COVERED && cov_index.is_none() && coverage.get(g).is_none() {
                return false;
            }
            c.replace_glyph(glyph.wrapping_add(*delta) & mask);
            true
        }
        SubstSubtable::SingleList {
            coverage,
            substitutes,
        } => {
            let Some(index) = cov_index.or_else(|| coverage.get(g)) else {
                return false;
            };
            let Some(sub) = usize::try_from(index).ok().and_then(|i| substitutes.get(i)) else {
                return false;
            };
            c.replace_glyph(sub);
            true
        }
        SubstSubtable::Multiple {
            coverage,
            sequences,
        } => {
            let Some(index) = cov_index.or_else(|| coverage.get(g)) else {
                return false;
            };
            let seq = usize::try_from(index)
                .ok()
                .and_then(|i| sequences.get(i).ok().flatten());
            apply_sequence(c, seq)
        }
        SubstSubtable::Alternate {
            coverage,
            alternate_sets,
        } => {
            let Some(index) = cov_index.or_else(|| coverage.get(g)) else {
                return false;
            };
            let set = usize::try_from(index)
                .ok()
                .and_then(|i| alternate_sets.get(i).ok().flatten());
            apply_alternates(c, set)
        }
        SubstSubtable::Ligature {
            coverage,
            ligature_sets,
        } => {
            let Some(index) = cov_index.or_else(|| coverage.get(g)) else {
                return false;
            };
            let Some(set) = usize::try_from(index)
                .ok()
                .and_then(|i| ligature_sets.get(i).ok().flatten())
            else {
                return false;
            };
            let ligs = (0..set.len()).filter_map(|i| set.get(i).ok().flatten());
            apply_ligature_set::<TRACK_UNSAFE>(c, ligs, digest_second)
        }
        SubstSubtable::Context(ctx) => {
            if FIRST_COVERED || cov_index.is_some() {
                apply_context_cold_win::<TRACK_UNSAFE>(c, ctx, win)
            } else {
                apply_context_win::<TRACK_UNSAFE>(c, ctx, digest_second, context_id, win)
            }
        }
        SubstSubtable::ChainContext(ctx) => {
            if FIRST_COVERED || cov_index.is_some() {
                apply_chain_context_cold_win::<TRACK_UNSAFE>(c, ctx, win)
            } else {
                apply_chain_context_win::<TRACK_UNSAFE>(c, ctx, digest_second, context_id, win)
            }
        }
        SubstSubtable::ReverseChainSingle {
            coverage,
            backtrack,
            lookahead,
            substitutes,
        } => {
            let Some(index) = cov_index.or_else(|| coverage.get(g)) else {
                return false;
            };
            if c.nesting_level_left != MAX_NESTING_LEVEL {
                return false;
            }
            let Some(sub) = usize::try_from(index).ok().and_then(|i| substitutes.get(i)) else {
                return false;
            };
            let cc = &c.plan.layout.context_coverages;
            let (bt_len, bt_match, la_len, la_match) = if let Some((bt_slots, la_slots)) =
                context_id.and_then(|id| cc.reverse_chain(id))
            {
                (
                    bt_slots.len(),
                    MatchFn::PreindexedCoverage {
                        index: cc,
                        slots: bt_slots,
                    },
                    la_slots.len(),
                    MatchFn::PreindexedCoverage {
                        index: cc,
                        slots: la_slots,
                    },
                )
            } else if let (Some(id), Some(lc)) = (context_id, c.buffer.lazy_cache.as_deref())
                && let Some((bt_slots, la_slots)) = lc.context_reverse_chain(id)
            {
                (
                    bt_slots.len(),
                    MatchFn::LazyCoverage {
                        id,
                        part: LAZY_PART_REV_BT,
                        offset: 0,
                    },
                    la_slots.len(),
                    MatchFn::LazyCoverage {
                        id,
                        part: LAZY_PART_REV_LA,
                        offset: 0,
                    },
                )
            } else {
                (
                    backtrack.len(),
                    MatchFn::Coverage(*backtrack, 0),
                    lookahead.len(),
                    MatchFn::Coverage(*lookahead, 0),
                )
            };
            let idx = c.buffer.idx;
            apply_reverse_chain_with::<TRACK_UNSAFE>(
                c, sub, bt_len, bt_match, la_len, la_match, idx, win,
            )
        }
    }
}

#[inline(always)]
fn set_sequence_component_lig_props(buffer: &mut Buffer, idx: usize, lig_id: u8, i: usize) {
    if lig_id == 0 {
        let comp = u8::try_from(i & 0x0F).unwrap_or(0);
        buffer.soa.set_lig_props_for_component_at(idx, comp);
        if comp != 0 {
            buffer.scratch_flags |= scratch::HAS_LIG_PROPS;
        }
    }
}

#[allow(clippy::too_many_arguments)]
pub(super) fn apply_reverse_chain_with<'p, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'p, '_, '_, '_, '_, '_, '_, '_>,
    sub: u32,
    bt_len: usize,
    bt_match: MatchFn<'p>,
    la_len: usize,
    la_match: MatchFn<'p>,
    idx: usize,
    mut win: Option<&mut NeighborWindow>,
) -> bool {
    let back = match_backtrack_win::<TRACK_UNSAFE>(c, bt_len, bt_match, win.as_deref_mut());
    let (start, end, ok) = match back {
        Ok(start) => match match_lookahead_win::<TRACK_UNSAFE>(
            c,
            la_len,
            la_match,
            idx.wrapping_add(1),
            win,
            Some(0),
        ) {
            Ok(end) => (start, end, true),
            Err(end) => (start, end, false),
        },
        Err(start) => (start, 0, false),
    };
    if ok {
        c.buffer.unsafe_to_break_from_outbuffer(start, end);
        c.replace_glyph_inplace(sub);
        true
    } else {
        if TRACK_UNSAFE {
            c.buffer.unsafe_to_concat_from_outbuffer(start, end);
        }
        false
    }
}

#[inline]
fn glyph_at(data: &[u8], width: usize, i: usize) -> Option<u32> {
    if width == 2 {
        be::u16_at(data, i.checked_mul(2)?).map(u32::from)
    } else if width == 3 {
        be::u24_at(data, i.checked_mul(3)?)
    } else {
        None
    }
}

/// `Sequence::apply`.
pub(crate) fn apply_sequence(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    seq: Option<GlyphArray<'_>>,
) -> bool {
    let Some(seq) = seq else {
        c.buffer.delete_glyph();
        return true;
    };
    apply_sequence_data(c, seq.data(), seq.width())
}

/// Applies `Multiple` sequence substitution directly from raw glyph-array bytes.
pub(super) fn apply_sequence_data(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    data: &[u8],
    width: usize,
) -> bool {
    let count = data.len().checked_div(width).unwrap_or(0);
    if count == 1 {
        let g = glyph_at(data, width, 0).unwrap_or(0);
        c.replace_glyph(g);
        return true;
    }
    if count == 0 {
        c.buffer.delete_glyph();
        return true;
    }
    if !c.buffer.make_room_for(1, count) {
        return false;
    }
    let idx = c.buffer.idx;
    let klass = if c.buffer.soa.is_ligature_at(idx) {
        gprops::BASE_GLYPH
    } else {
        0
    };
    let lig_id = c.buffer.soa.lig_id_at(idx);
    let base_props = c.prepare_sequence_component_props(klass);
    if width == 2 {
        let (chunks, _) = data.as_chunks::<2>();
        for (i, &bytes) in chunks.iter().enumerate() {
            set_sequence_component_lig_props(c.buffer, idx, lig_id, i);
            c.output_glyph_for_component_synced(u32::from(u16::from_be_bytes(bytes)), base_props);
        }
    } else {
        for i in 0..count {
            set_sequence_component_lig_props(c.buffer, idx, lig_id, i);
            let g = glyph_at(data, width, i).unwrap_or(0);
            c.output_glyph_for_component_synced(g, base_props);
        }
    }
    c.buffer.skip_glyph();
    true
}

/// `AlternateSet::apply`.
fn apply_alternates(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    set: Option<GlyphArray<'_>>,
) -> bool {
    let Some(set) = set else { return false };
    apply_alternates_data(c, set.data(), set.width())
}

/// Applies `Alternate` substitution directly from raw glyph-array bytes.
pub(super) fn apply_alternates_data(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_, '_>,
    data: &[u8],
    width: usize,
) -> bool {
    let count = u32::try_from(data.len().checked_div(width).unwrap_or(0)).unwrap_or(0);
    if count == 0 {
        return false;
    }
    let glyph_mask = c.buffer.soa.mask_at(c.buffer.idx);
    let lookup_mask = c.lookup_mask;
    let shift = lookup_mask.trailing_zeros();
    let mut alt_index = (lookup_mask & glyph_mask).checked_shr(shift).unwrap_or(0);
    if alt_index == MAX_VALUE && c.random {
        let len = c.buffer.len;
        c.buffer.unsafe_to_break(0, len);
        alt_index = (c.random_number().checked_rem(count).unwrap_or(0)).wrapping_add(1);
    }
    if alt_index > count || alt_index == 0 {
        return false;
    }
    let Some(g) = usize::try_from(alt_index.wrapping_sub(1))
        .ok()
        .and_then(|i| glyph_at(data, width, i))
    else {
        return false;
    };
    c.replace_glyph(g);
    true
}

/// `Ligature::apply`.
pub(super) fn apply_ligature<'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    lig: &Ligature<'a>,
) -> bool {
    let count = lig.components.len().wrapping_add(1);
    if count == 1 {
        c.replace_glyph(lig.glyph.0);
        return true;
    }
    if count > MAX_CONTEXT_LENGTH {
        return false;
    }
    let mut positions = MatchPositions::new();
    match match_input(c, count, MatchFn::Glyph(lig.components), &mut positions) {
        Ok((end, total)) => {
            ligate_input(c, count, end, lig.glyph.0, total, &positions);
            true
        }
        Err(end) => {
            if TRACK_UNSAFE {
                let idx = c.buffer.idx;
                c.buffer.unsafe_to_concat(idx, end);
            }
            false
        }
    }
}

/// `LigatureSet::apply`, with HarfBuzz's fast path for more than one
/// ligature.
pub(super) fn apply_ligature_set<'a, const TRACK_UNSAFE: bool>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>,
    ligs: impl Iterator<Item = Ligature<'a>> + Clone,
    digest_second: Digest,
) -> bool {
    let slow = |c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_, '_>| {
        ligs.clone().any(|l| apply_ligature::<TRACK_UNSAFE>(c, &l))
    };
    // The fast path depends on the number of readable ligatures, not on
    // the raw offset count. Inspect only two; do not allocate or parse
    // the unused tail for every glyph (ADR 0033).
    if ligs.clone().take(2).count() <= 1 {
        return slow(c);
    }
    let idx = c.buffer.idx;
    c.iter_reset(Which::Context, idx);
    c.iter_context.set_match(Some(MatchFn::Always));
    let (second, unsafe_to) = match c.iter_next(Which::Context) {
        Ok(()) => {
            let at = c.iter_context.idx;
            if c.may_skip_at(Which::Context, at) != Skip::No {
                return slow(c);
            }
            (c.buffer.soa.codepoint_at(at), at.wrapping_add(1))
        }
        Err(_) => return slow(c),
    };
    if !digest_second.is_full() && !digest_second.may_have(second) {
        if TRACK_UNSAFE {
            c.buffer.unsafe_to_concat(idx, unsafe_to);
        }
        return false;
    }
    let mut unsafe_to_concat = false;
    for l in ligs {
        if l.components.is_empty() || l.components.get(0) == Some(second) {
            if apply_ligature::<TRACK_UNSAFE>(c, &l) {
                if TRACK_UNSAFE && unsafe_to_concat {
                    let idx = c.buffer.idx;
                    c.buffer.unsafe_to_concat(idx, unsafe_to);
                }
                return true;
            }
        } else {
            unsafe_to_concat = true;
        }
    }
    if TRACK_UNSAFE && unsafe_to_concat {
        let idx = c.buffer.idx;
        c.buffer.unsafe_to_concat(idx, unsafe_to);
    }
    false
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use sofel_font::read::gsub::{SubstSubtable, parse as parse_gsub_subtable};

    use super::*;
    use crate::Direction;
    use crate::font::ShapeFont;
    use crate::layout::GSUB;
    use crate::plan::ShapePlan;
    use crate::props::ResolvedProperties;

    fn minimal_font_bytes() -> Result<Vec<u8>, &'static str> {
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = [1u8, 0xF4, 0, 0];
        let maxp = [0u8, 0, 0x50, 0, 0, 30];
        let tables: [(&[u8; 4], &[u8]); 4] = [
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut sfnt = Vec::new();
        sfnt.extend(0x0001_0000u32.to_be_bytes());
        sfnt.extend(4u16.to_be_bytes());
        sfnt.extend([0, 64, 0, 2, 0, 0]);
        let mut body = Vec::new();
        let dir_end = 12usize.saturating_add(16usize.saturating_mul(tables.len()));
        for (tag, data) in tables {
            sfnt.extend(tag);
            sfnt.extend(0u32.to_be_bytes());
            let off = u32::try_from(dir_end.saturating_add(body.len())).map_err(|_| "offset")?;
            let len = u32::try_from(data.len()).map_err(|_| "len")?;
            sfnt.extend(off.to_be_bytes());
            sfnt.extend(len.to_be_bytes());
            body.extend_from_slice(data);
            while !body.len().is_multiple_of(4) {
                body.push(0);
            }
        }
        sfnt.extend(body);
        Ok(sfnt)
    }

    #[test]
    fn adr0502_i2_apply_sequence_comp_zero_keeps_has_lig_props_clear() -> Result<(), &'static str> {
        // 1. Direct check on `set_sequence_component_lig_props`: `i == 0` and `i == 16`
        // (`comp == 0`) keep `HAS_LIG_PROPS == 0`, while `i == 1` (`comp == 1`) sets it.
        let mut buf = Buffer::new();
        buf.add(15, 0);
        set_sequence_component_lig_props(&mut buf, 0, 0, 0);
        assert_eq!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);
        assert_eq!(buf.soa.lig_props_at(0), 0);

        set_sequence_component_lig_props(&mut buf, 0, 0, 16);
        assert_eq!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);
        assert_eq!(buf.soa.lig_props_at(0), 0);

        set_sequence_component_lig_props(&mut buf, 0, 0, 1);
        assert_ne!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);
        assert_eq!(buf.soa.lig_props_at(0), 1);

        // 2. Real `apply_sequence` calls: `count == 1` takes the early return without
        // touching `HAS_LIG_PROPS`, while `count == 2` outputs `comp == 0` (`lig_props == 0`)
        // on `i == 0` and sets `HAS_LIG_PROPS` on `i == 1` (`comp == 1`).
        let sfnt = minimal_font_bytes()?;
        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "sfnt")?;
        let instance = font.default_instance();
        let props = ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, props, &[]);
        let sf = ShapeFont::new(instance, crate::Scale::unscaled(&font), None, None, None);

        // MultipleSubstFormat1 (`count == 1`: gid 14 -> [13]).
        let single_seq_data = [
            0, 1, 0, 8, 0, 1, 0, 14, // fmt=1, covOff=8, seqCount=1, seqOff[0]=14
            0, 1, 0, 1, 0, 14, // CoverageFormat1: gid 14
            0, 1, 0, 13, // Sequence: count=1, [13]
        ];
        let sub_single = parse_gsub_subtable(2, &single_seq_data).map_err(|_| "parse1")?;
        let SubstSubtable::Multiple { sequences, .. } = sub_single else {
            return Err("expected multiple 1");
        };
        let mut buf_single = Buffer::new();
        buf_single.add(14, 0);
        buf_single.clear_output();
        {
            let mut ctx = ApplyContext::new(GSUB, &plan, &sf, &mut buf_single);
            assert!(apply_sequence(
                &mut ctx,
                sequences.get(0).map_err(|_| "seq1")?
            ));
        }
        assert_eq!(buf_single.scratch_flags & scratch::HAS_LIG_PROPS, 0);
        assert_eq!(buf_single.out_soa().lig_props_at(0), 0);

        // MultipleSubstFormat1 (`count == 2`: gid 15 -> [11, 12]).
        let multi_seq_data = [
            0, 1, 0, 8, 0, 1, 0, 14, // fmt=1, covOff=8, seqCount=1, seqOff[0]=14
            0, 1, 0, 1, 0, 15, // CoverageFormat1: gid 15
            0, 2, 0, 11, 0, 12, // Sequence: count=2, [11, 12]
        ];
        let sub_multi = parse_gsub_subtable(2, &multi_seq_data).map_err(|_| "parse2")?;
        let SubstSubtable::Multiple { sequences, .. } = sub_multi else {
            return Err("expected multiple 2");
        };
        let mut buf_multi = Buffer::new();
        buf_multi.add(15, 0);
        buf_multi.clear_output();
        {
            let mut ctx = ApplyContext::new(GSUB, &plan, &sf, &mut buf_multi);
            assert!(apply_sequence(
                &mut ctx,
                sequences.get(0).map_err(|_| "seq2")?
            ));
        }
        assert_eq!(buf_multi.out_len, 2);
        assert_eq!(buf_multi.out_soa().lig_props_at(0), 0);
        assert_eq!(buf_multi.out_soa().lig_props_at(1), 1);
        assert_ne!(buf_multi.scratch_flags & scratch::HAS_LIG_PROPS, 0);
        Ok(())
    }
}
