//! Applying `GSUB` subtables.
//!
//! Ported from HarfBuzz 15.1.0 `src/OT/Layout/GSUB/` and HarfRust 0.15.0
//! `src/ot/lookup/gsub.rs`, MIT; see THIRD_PARTY_NOTICES.md.

use sofel_font::read::GlyphId;
use sofel_font::read::gsub::{Ligature, SubstSubtable};
use sofel_font::read::layout::GlyphArray;

use super::apply::{
    ApplyContext, LAZY_PART_REV_BT, LAZY_PART_REV_LA, MAX_CONTEXT_LENGTH, MAX_NESTING_LEVEL,
    MatchFn, MatchPositions, NeighborWindow, Skip, Which, apply_chain_context_cold_win,
    apply_chain_context_win, apply_context_cold_win, apply_context_win, ligate_input,
    match_backtrack_win, match_input, match_lookahead_win,
};
use super::map::MAX_VALUE;
use crate::buffer::gprops;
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
    mut win: Option<&mut NeighborWindow>,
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
    let count = seq.len();
    if count == 1 {
        let g = seq.get(0).unwrap_or(0);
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
    if seq.width() == 2 {
        let (chunks, _) = seq.data().as_chunks::<2>();
        for (i, &bytes) in chunks.iter().enumerate() {
            if lig_id == 0 {
                let comp = u8::try_from(i & 0x0F).unwrap_or(0);
                c.buffer.soa.set_lig_props_for_component_at(idx, comp);
            }
            c.output_glyph_for_component_synced(u32::from(u16::from_be_bytes(bytes)), base_props);
        }
    } else {
        for i in 0..count {
            if lig_id == 0 {
                let comp = u8::try_from(i & 0x0F).unwrap_or(0);
                c.buffer.soa.set_lig_props_for_component_at(idx, comp);
            }
            let g = seq.get(i).unwrap_or(0);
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
    let count = u32::try_from(set.len()).unwrap_or(0);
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
        .and_then(|i| set.get(i))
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
fn apply_ligature_set<'a, const TRACK_UNSAFE: bool>(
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
