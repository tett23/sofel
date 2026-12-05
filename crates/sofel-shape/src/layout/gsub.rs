//! Applying `GSUB` subtables.
//!
//! Ported from HarfBuzz 15.1.0 `src/OT/Layout/GSUB/` and HarfRust 0.15.0
//! `src/ot/lookup/gsub.rs`, MIT; see THIRD_PARTY_NOTICES.md.

use sofel_font::read::GlyphId;
use sofel_font::read::gsub::{Ligature, SubstSubtable};
use sofel_font::read::layout::GlyphArray;

use super::PreparedLigatures;
use super::apply::{
    ApplyContext, MAX_CONTEXT_LENGTH, MAX_NESTING_LEVEL, MatchFn, Skip, Which, apply_chain_context,
    apply_context, ligate_input, match_backtrack, match_input, match_lookahead,
};
use super::map::MAX_VALUE;
use crate::buffer::gprops;
use crate::digest::Digest;

/// Applies a subtable at the current glyph.
pub(super) fn apply<'a, 'p>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_>,
    s: &SubstSubtable<'a>,
    prepared: impl FnOnce() -> Option<&'p PreparedLigatures<'a>>,
) -> bool
where
    'a: 'p,
{
    let glyph = c.buffer.cur(0).codepoint;
    let g = GlyphId(glyph);
    match s {
        SubstSubtable::SingleDelta {
            coverage,
            delta,
            mask,
        } => {
            if coverage.get(g).is_none() {
                return false;
            }
            c.replace_glyph(glyph.wrapping_add(*delta) & mask);
            true
        }
        SubstSubtable::SingleList {
            coverage,
            substitutes,
        } => {
            let Some(index) = coverage.get(g) else {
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
            let Some(index) = coverage.get(g) else {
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
            let Some(index) = coverage.get(g) else {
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
            let Some(index) = coverage.get(g) else {
                return false;
            };
            let Ok(index) = usize::try_from(index) else {
                return false;
            };
            if let Some(prepared) = prepared() {
                let Some((ligatures, second)) = prepared.get(index) else {
                    return false;
                };
                return apply_ligature_set(c, ligatures.iter().copied(), second);
            }
            let Ok(Some(set)) = ligature_sets.get(index) else {
                return false;
            };
            let ligs = (0..set.len()).filter_map(|i| set.get(i).ok().flatten());
            apply_ligature_set(c, ligs, None)
        }
        SubstSubtable::Context(ctx) => apply_context(c, ctx),
        SubstSubtable::ChainContext(ctx) => apply_chain_context(c, ctx),
        SubstSubtable::ReverseChainSingle {
            coverage,
            backtrack,
            lookahead,
            substitutes,
        } => {
            let Some(index) = coverage.get(g) else {
                return false;
            };
            if c.nesting_level_left != MAX_NESTING_LEVEL {
                return false;
            }
            let Some(sub) = usize::try_from(index).ok().and_then(|i| substitutes.get(i)) else {
                return false;
            };
            let idx = c.buffer.idx;
            let back = match_backtrack(c, backtrack.len(), MatchFn::Coverage(*backtrack, 0));
            let (start, end, ok) = match back {
                Ok(start) => match match_lookahead(
                    c,
                    lookahead.len(),
                    MatchFn::Coverage(*lookahead, 0),
                    idx.wrapping_add(1),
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
                c.buffer.unsafe_to_concat_from_outbuffer(start, end);
                false
            }
        }
    }
}

/// `Sequence::apply`.
fn apply_sequence(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_>,
    seq: Option<GlyphArray<'_>>,
) -> bool {
    let count = seq.map_or(0, |s| s.len());
    if count == 1 {
        let g = seq.and_then(|s| s.get(0)).unwrap_or(0);
        c.replace_glyph(g);
        return true;
    }
    if count == 0 {
        c.buffer.delete_glyph();
        return true;
    }
    let cur = *c.buffer.cur(0);
    let klass = if cur.is_ligature() {
        gprops::BASE_GLYPH
    } else {
        0
    };
    let lig_id = cur.lig_id();
    for i in 0..count {
        if lig_id == 0 {
            let comp = u8::try_from(i & 0x0F).unwrap_or(0);
            c.buffer.cur_mut(0).set_lig_props_for_component(comp);
        }
        let g = seq.and_then(|s| s.get(i)).unwrap_or(0);
        c.output_glyph_for_component(g, klass);
    }
    c.buffer.skip_glyph();
    true
}

/// `AlternateSet::apply`.
fn apply_alternates(
    c: &mut ApplyContext<'_, '_, '_, '_, '_, '_, '_>,
    set: Option<GlyphArray<'_>>,
) -> bool {
    let Some(set) = set else { return false };
    let count = u32::try_from(set.len()).unwrap_or(0);
    if count == 0 {
        return false;
    }
    let glyph_mask = c.buffer.cur(0).mask;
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
fn apply_ligature<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_>,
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
    match match_input(c, count, MatchFn::Glyph(lig.components)) {
        Ok((end, total)) => {
            ligate_input(c, count, end, lig.glyph.0, total);
            true
        }
        Err(end) => {
            let idx = c.buffer.idx;
            c.buffer.unsafe_to_concat(idx, end);
            false
        }
    }
}

/// `LigatureSet::apply`, with HarfBuzz's fast path for more than one
/// ligature.
fn apply_ligature_set<'a>(
    c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_>,
    ligs: impl Iterator<Item = Ligature<'a>> + Clone,
    second_digest: Option<&Digest>,
) -> bool {
    let slow = |c: &mut ApplyContext<'_, 'a, '_, '_, '_, '_, '_>| {
        ligs.clone().any(|l| apply_ligature(c, &l))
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
            let info = c.buffer.info[at];
            if c.may_skip_at(Which::Context, &info) != Skip::No {
                return slow(c);
            }
            (info.codepoint, at.wrapping_add(1))
        }
        Err(_) => return slow(c),
    };
    // Every readable candidate would fail the same second-glyph check
    // and leave this unsafe-to-concat range in the regular fast path.
    if second_digest.is_some_and(|digest| !digest.may_have(second)) {
        c.buffer.unsafe_to_concat(idx, unsafe_to);
        return false;
    }
    let mut unsafe_to_concat = false;
    for l in ligs {
        if l.components.is_empty() || l.components.get(0) == Some(second) {
            if apply_ligature(c, &l) {
                if unsafe_to_concat {
                    let idx = c.buffer.idx;
                    c.buffer.unsafe_to_concat(idx, unsafe_to);
                }
                return true;
            }
        } else {
            unsafe_to_concat = true;
        }
    }
    if unsafe_to_concat {
        let idx = c.buffer.idx;
        c.buffer.unsafe_to_concat(idx, unsafe_to);
    }
    false
}

#[cfg(test)]
mod prepared_ligature_tests {
    use super::*;
    use crate::buffer::{Buffer, Info, gprops, uprops};
    use crate::font::ShapeFont;
    use crate::layout::{GSUB, PreparedLigatures};
    use crate::{BufferFlags, Direction, ResolvedProperties, Scale, ShapePlan};
    use alloc::vec::Vec;
    use sofel_font::read::gsub::{LIGATURE, parse};
    use sofel_font::{Font, HbScale};

    // A malformed offset between two readable candidates, a null set and an empty set.
    const SUBTABLE: [u8; 44] = [
        0, 1, 0, 12, 0, 3, 0, 22, 0, 0, 0, 42, 0, 1, 0, 3, 0, 10, 0, 11, 0, 12, 0, 3, 0, 8, 0xff,
        0xff, 0, 14, 0, 31, 0, 2, 0, 20, 0, 32, 0, 2, 0, 20, 0, 0,
    ];

    #[test]
    fn adr0145_i1_i3_prepared_records_match_old_order_and_budget_boundary()
    -> Result<(), &'static str> {
        let SubstSubtable::Ligature { ligature_sets, .. } =
            parse(LIGATURE, &SUBTABLE).map_err(|_| "ligature fixture")?
        else {
            return Err("expected ligature subtable");
        };
        let capacity =
            PreparedLigatures::max_storage(ligature_sets, usize::MAX).ok_or("storage estimate")?;
        let mut remaining = capacity.wrapping_sub(1);
        assert!(PreparedLigatures::new((0, 0), ligature_sets, &mut remaining).is_none());
        assert_eq!(remaining, capacity.wrapping_sub(1));
        let mut remaining = capacity;
        let prepared = PreparedLigatures::new((0, 0), ligature_sets, &mut remaining)
            .ok_or("prepare at capacity")?;
        assert!(remaining < capacity);
        for i in 0..ligature_sets.len() {
            let set = ligature_sets.get(i).ok().flatten();
            let direct: Vec<_> = set
                .into_iter()
                .flat_map(|set| (0..set.len()).filter_map(move |i| set.get(i).ok().flatten()))
                .map(|l| (l.glyph, l.components.get(0)))
                .collect();
            let (prepared, _) = prepared.get(i).ok_or("missing set")?;
            let pre: Vec<_> = prepared
                .iter()
                .map(|l| (l.glyph, l.components.get(0)))
                .collect();
            assert_eq!(pre, direct);
        }
        Ok(())
    }

    #[test]
    fn adr0145_i2_prepared_gsub_matches_original_glyphs_and_concat_flags()
    -> Result<(), &'static str> {
        let sfnt = [0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        let font = Font::for_shaping(&sfnt, 0).map_err(|_| "empty sfnt fixture")?;
        let instance = font.default_instance();
        let font = ShapeFont::new(
            instance,
            Scale::new(HbScale::for_font(&font, 1000, 1000), 0, 0),
            &|_| None,
            None,
        );
        let properties = ResolvedProperties {
            direction: Direction::Ltr,
            script: None,
            language: None,
        };
        let plan = ShapePlan::new(instance, properties, &[]);
        let mut no_second = SUBTABLE;
        // A legal candidate with no following components must never be skipped by the digest.
        if let Some(count) = no_second.get_mut(33) {
            *count = 1;
        }
        for data in [&SUBTABLE[..], &no_second[..]] {
            let subtable = parse(LIGATURE, data).map_err(|_| "ligature fixture")?;
            let SubstSubtable::Ligature { ligature_sets, .. } = subtable else {
                return Err("expected ligature subtable");
            };
            let mut budget = usize::MAX;
            let prepared = PreparedLigatures::new((0, 0), ligature_sets, &mut budget)
                .ok_or("prepared fixture")?;
            for (first, second, unicode_props) in [
                (10, 20, 0),
                (10, 21, 0),
                (10, 21, uprops::IGNORABLE),
                (11, 20, 0),
                (12, 20, 0),
            ] {
                let mut buffer = Buffer::new();
                buffer.flags = BufferFlags::PRODUCE_UNSAFE_TO_CONCAT;
                for (codepoint, cluster, unicode_props) in
                    [(first, 0, 0), (second, 1, unicode_props)]
                {
                    buffer.info.v.push(Info {
                        codepoint,
                        mask: 1,
                        cluster,
                        glyph_props: gprops::BASE_GLYPH,
                        unicode_props,
                        ..Info::default()
                    });
                }
                buffer.len = buffer.info.len();
                let run = |mut buffer: Buffer, prepared| {
                    buffer.clear_output();
                    let mut c = ApplyContext::new(GSUB, &plan, &font, &mut buffer, None);
                    let applied = apply(&mut c, &subtable, || prepared);
                    (
                        applied,
                        buffer.idx,
                        buffer.out_len,
                        buffer.info.v,
                        buffer.out.v,
                    )
                };
                let regular = run(buffer.clone(), None);
                if first == 10 && second == 20 {
                    assert!(regular.0);
                    assert!(
                        regular
                            .3
                            .iter()
                            .chain(&regular.4)
                            .any(|glyph| glyph.codepoint == 31)
                    );
                }
                if data == SUBTABLE && first == 10 && second == 21 && unicode_props == 0 {
                    assert!(!regular.0);
                    assert!(
                        regular
                            .3
                            .iter()
                            .any(|glyph| glyph.mask & crate::GlyphFlags::UNSAFE_TO_CONCAT.0 != 0)
                    );
                }
                assert_eq!(run(buffer, Some(&prepared)), regular);
            }
        }
        Ok(())
    }
}
