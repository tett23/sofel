//! Normalization before glyph mapping (ADR 0020, シェーピングの手順):
//! decomposition with the font's glyphs in mind, reordering by combining
//! class, and recomposition (`_hb_ot_shape_normalize`).
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-ot-shape-normalize.cc`, and
//! HarfRust 0.15.0 `src/normalize.rs`, MIT; see THIRD_PARTY_NOTICES.md.

use crate::buffer::{ASCII_CMAP_MISS, Buffer, Info, LazyLayoutCache, SoaColumns, scratch, uprops};
use crate::font::ShapeFont;
use crate::plan::{NormalizationMode, ShapePlan, Shaper};
use crate::unicode;
use alloc::boxed::Box;

/// `HB_OT_SHAPE_MAX_COMBINING_MARKS`.
const MAX_COMBINING_MARKS: usize = 32;

const NOMINAL_GLYPH_CACHE_SLOTS: usize = 2048;

/// A fixed-size cmap cache, kept by the buffer for one font.
#[derive(Clone, Debug)]
pub(crate) struct NominalGlyphCache([u64; NOMINAL_GLYPH_CACHE_SLOTS]);

impl NominalGlyphCache {
    pub(crate) fn new() -> Self {
        Self([0; NOMINAL_GLYPH_CACHE_SLOTS])
    }

    /// Forgets every glyph.
    pub(crate) fn clear(&mut self) {
        self.0.fill(0);
    }

    #[inline]
    pub(crate) fn get_or_insert_with(
        &mut self,
        codepoint: u32,
        lookup: impl FnOnce(u32) -> Option<u32>,
    ) -> Option<u32> {
        let index = (codepoint as usize) & NOMINAL_GLYPH_CACHE_SLOTS.wrapping_sub(1);
        let Some(slot) = self.0.get_mut(index) else {
            return lookup(codepoint);
        };
        // Zero is the empty tag. Keep the key wide so a non-scalar u32
        // cannot alias a stored scalar.
        let tag = u64::from(codepoint).wrapping_add(1) << 1;
        let stored = *slot >> 32;
        if stored & !1 == tag {
            return (stored & 1 != 0)
                .then(|| u32::try_from(*slot & u64::from(u32::MAX)).unwrap_or(0));
        }
        let glyph = lookup(codepoint);
        if char::from_u32(codepoint).is_some() {
            *slot = ((tag | u64::from(glyph.is_some())) << 32) | u64::from(glyph.unwrap_or(0));
        }
        glyph
    }
}

/// `hb_ot_shape_normalize_context_t`: what a shaper's `decompose` and
/// `compose` see.
pub(crate) struct NormalizeContext<'p, 'e, 'f, 'a, 'l, 's> {
    pub(crate) plan: &'p ShapePlan<'a>,
    pub(crate) font: &'f ShapeFont<'e, 'f, 'a, 'l, 's>,
}

/// `decompose_unicode`.
fn decompose_unicode(ab: u32) -> Option<(u32, u32)> {
    sofel_unicode::decompose(ab)
}

/// `compose_unicode`.
fn compose_unicode(a: u32, b: u32) -> Option<u32> {
    sofel_unicode::compose(a, b)
}

impl NormalizeContext<'_, '_, '_, '_, '_, '_> {
    fn decompose(&self, ab: u32) -> Option<(u32, u32)> {
        match self.plan.funcs().decompose {
            Some(f) => f(self, ab),
            None => decompose_unicode(ab),
        }
    }
    fn compose(&self, a: u32, b: u32) -> Option<u32> {
        if a == 0 || b == 0 {
            return None;
        }
        match self.plan.funcs().compose {
            Some(f) => f(self, a, b),
            None => compose_unicode(a, b),
        }
    }
}

/// Bitmask of U+0300..=0x0345 codepoints that appear as second component in `DM2`.
const COMPOSE_0300_MASK: u128 = (1 << 0x00)
    | (1 << 0x01)
    | (1 << 0x02)
    | (1 << 0x03)
    | (1 << 0x04)
    | (1 << 0x06)
    | (1 << 0x07)
    | (1 << 0x08)
    | (1 << 0x09)
    | (1 << 0x0A)
    | (1 << 0x0B)
    | (1 << 0x0C)
    | (1 << 0x0F)
    | (1 << 0x11)
    | (1 << 0x13)
    | (1 << 0x14)
    | (1 << 0x1B)
    | (1 << 0x23)
    | (1 << 0x24)
    | (1 << 0x25)
    | (1 << 0x26)
    | (1 << 0x27)
    | (1 << 0x28)
    | (1 << 0x2D)
    | (1 << 0x2E)
    | (1 << 0x30)
    | (1 << 0x31)
    | (1 << 0x38)
    | (1 << 0x42)
    | (1 << 0x45);

#[inline(always)]
fn mark_compose_flag(u: u32) -> u32 {
    if u < 0x0300 {
        return 0;
    }
    if u <= 0x0345 {
        let bit = (COMPOSE_0300_MASK >> u.wrapping_sub(0x0300)) & 1;
        return if bit != 0 { scratch::HAS_COMPOSABLE } else { 0 };
    }
    if u <= 0x06FF {
        return match u {
            0x05B4 | 0x05B7 | 0x05B8 | 0x05B9 | 0x05BC | 0x05BF | 0x05C1 | 0x05C2 => {
                scratch::HAS_HEBREW_COMPOSABLE
            }
            0x0653..=0x0655 => scratch::HAS_COMPOSABLE,
            _ => 0,
        };
    }
    let composable = matches!(
        u,
        0x093C
            | 0x09BC
            | 0x09BE
            | 0x09D7
            | 0x0B3E
            | 0x0B56
            | 0x0B57
            | 0x0BBE
            | 0x0BD7
            | 0x0C56
            | 0x0CC2
            | 0x0CD5
            | 0x0CD6
            | 0x0D3E
            | 0x0D57
            | 0x0DCA
            | 0x0DCF
            | 0x0DDF
            | 0x102E
            | 0x1B35
            | 0x3099
            | 0x309A
            | 0x110BA
            | 0x11127
            | 0x1133E
            | 0x11357
            | 0x113B8
            | 0x113BB
            | 0x113C2
            | 0x113C9
            | 0x114B0
            | 0x114BA
            | 0x114BD
            | 0x115AF
            | 0x11930
            | 0x1611E..=0x16120 | 0x16129 | 0x16D67
    );
    if composable {
        scratch::HAS_COMPOSABLE
    } else {
        0
    }
}

/// GeneralCategory bitmask of codepoints where `unicode::is_default_ignorable` can be true.
const DEFAULT_IGNORABLE_GC_MASK: u32 = (1u32 << (sofel_unicode::GeneralCategory::Format as u8))
    | (1u32 << (sofel_unicode::GeneralCategory::Unassigned as u8))
    | (1u32 << (sofel_unicode::GeneralCategory::NonspacingMark as u8));

/// Computes `(GeneralCategory, unicode_props)` for `u` and updates `scratch_flags`.
#[inline]
pub(crate) fn compute_unicode_props(
    u: u32,
    scratch_flags: &mut u32,
) -> (sofel_unicode::GeneralCategory, u16) {
    if (u >= 0x3040
        && ((0x4E00..=0x9FFF).contains(&u)
            || (0x3041..=0x3096).contains(&u)
            || (0x30A1..=0x30FA).contains(&u)
            || (0xAC00..=0xD7A3).contains(&u)))
        || ((0x05D0..=0x064A).contains(&u)
            && ((0x05D0..=0x05EA).contains(&u)
                || (0x0621..=0x063F).contains(&u)
                || (0x0641..=0x064A).contains(&u)))
    {
        let gc = sofel_unicode::GeneralCategory::OtherLetter;
        return (gc, u16::from(gc as u8));
    }
    let gc = sofel_unicode::general_category(u);
    let mut props = u16::from(gc as u8);
    if u >= 0x80 {
        if ((1u32 << (gc as u8)) & DEFAULT_IGNORABLE_GC_MASK) != 0
            && unicode::is_default_ignorable(u)
        {
            *scratch_flags |= scratch::HAS_DEFAULT_IGNORABLES;
            props |= uprops::IGNORABLE;
            if u == 0x200C {
                props |= uprops::CF_ZWNJ;
            } else if u == 0x200D {
                props |= uprops::CF_ZWJ;
            } else if matches!(u, 0x180B..=0x180D | 0x180F | 0xE0020..=0xE007F) {
                props |= uprops::HIDDEN;
            } else if u == 0x034F {
                *scratch_flags |= scratch::HAS_CGJ;
                props |= uprops::HIDDEN;
            } else {
                *scratch_flags |= scratch::HAS_GSUB_SKIP_DI;
            }
        }
        if unicode::is_mark_category(gc) {
            *scratch_flags |= scratch::HAS_CONTINUATIONS | mark_compose_flag(u);
            props |= uprops::CONTINUATION;
            props |= u16::from(unicode::modified_combining_class(u)) << 8;
        }
    }
    (gc, props)
}

/// `_hb_glyph_info_set_unicode_props` directly on [`SoaColumns`].
pub(crate) fn set_unicode_props_soa(soa: &mut SoaColumns, i: usize, scratch_flags: &mut u32) {
    let u = soa.codepoint_at(i);
    let (_, props) = compute_unicode_props(u, scratch_flags);
    soa.set_unicode_props_at(i, props);
}

/// Fast-path `normalize` for pure-ASCII runs under [`Shaper::Default`].
#[inline]
pub(crate) fn map_ascii_miss(
    up: &mut u16,
    scratch_flags: &mut u32,
    invisible: u32,
    not_found: u32,
    cp: u32,
    space_glyph: Option<u32>,
) -> u32 {
    if cp == 0x20 {
        let space_type = unicode::space_fallback_type(cp);
        if space_type != unicode::SpaceFallback::NotSpace {
            let sg = space_glyph.unwrap_or(invisible);
            if sg != 0 {
                *up = (u16::from(space_type as u8) << 8)
                    | u16::from(sofel_unicode::GeneralCategory::SpaceSeparator as u8);
                *scratch_flags |= scratch::HAS_SPACE_FALLBACK;
                return sg;
            }
        }
    }
    not_found
}

#[allow(dead_code)]
pub(crate) fn normalize_ascii_default(buffer: &mut Buffer, font: &ShapeFont<'_, '_, '_, '_, '_>) {
    let len = buffer.len;
    if len == 0 {
        return;
    }
    if !font.has_subfont() && (buffer.lazy_cache.is_some() || buffer.shape_count > 0 || len >= 16) {
        let lc = buffer
            .lazy_cache
            .get_or_insert_with(|| Box::new(LazyLayoutCache::new()));
        lc.sync_cmap(font.font.serial());
        let ascii_cmap = &mut lc.ascii_cmap;
        let soa = &mut buffer.soa;
        let scratch_flags = &mut buffer.scratch_flags;
        let invisible = buffer.invisible;
        let not_found = buffer.not_found;
        if let (Some(cps), Some(colds), Some(ups)) = (
            soa.codepoints.get(..len),
            soa.cold.get_mut(..len),
            soa.unicode_props.get_mut(..len),
        ) {
            for ((&cp, cold), up) in cps.iter().zip(colds.iter_mut()).zip(ups.iter_mut()) {
                let slot = ascii_cmap.get(cp as usize).copied().unwrap_or(u32::MAX);
                let gid = if slot < ASCII_CMAP_MISS {
                    slot
                } else if slot == ASCII_CMAP_MISS {
                    map_ascii_miss(up, scratch_flags, invisible, not_found, cp, None)
                } else if let Some(g) = font.nominal_glyph(cp) {
                    if let Some(entry) = ascii_cmap.get_mut(cp as usize) {
                        *entry = g;
                    }
                    g
                } else {
                    if let Some(entry) = ascii_cmap.get_mut(cp as usize) {
                        *entry = ASCII_CMAP_MISS;
                    }
                    map_ascii_miss(up, scratch_flags, invisible, not_found, cp, None)
                };
                cold.glyph_index = gid;
            }
        }
    } else if len >= 16 {
        let mut ascii_cmap = [u32::MAX; 128];
        let mut cached_space: Option<Option<u32>> = None;
        let soa = &mut buffer.soa;
        let scratch_flags = &mut buffer.scratch_flags;
        let invisible = buffer.invisible;
        let not_found = buffer.not_found;
        if let (Some(cps), Some(colds), Some(ups)) = (
            soa.codepoints.get(..len),
            soa.cold.get_mut(..len),
            soa.unicode_props.get_mut(..len),
        ) {
            for ((&cp, cold), up) in cps.iter().zip(colds.iter_mut()).zip(ups.iter_mut()) {
                let slot = ascii_cmap.get(cp as usize).copied().unwrap_or(u32::MAX);
                let gid = if slot != u32::MAX {
                    slot
                } else if let Some(g) = font.nominal_glyph(cp) {
                    if let Some(entry) = ascii_cmap.get_mut(cp as usize) {
                        *entry = g;
                    }
                    g
                } else {
                    let sg = *cached_space.get_or_insert_with(|| font.nominal_glyph(0x20));
                    map_ascii_miss(up, scratch_flags, invisible, not_found, cp, sg)
                };
                cold.glyph_index = gid;
            }
        }
    } else {
        let soa = &mut buffer.soa;
        let scratch_flags = &mut buffer.scratch_flags;
        let invisible = buffer.invisible;
        let not_found = buffer.not_found;
        if let (Some(cps), Some(colds), Some(ups)) = (
            soa.codepoints.get(..len),
            soa.cold.get_mut(..len),
            soa.unicode_props.get_mut(..len),
        ) {
            for ((&cp, cold), up) in cps.iter().zip(colds.iter_mut()).zip(ups.iter_mut()) {
                let gid = if let Some(g) = font.nominal_glyph(cp) {
                    g
                } else {
                    let sg = if cp == 0x20 {
                        None
                    } else {
                        font.nominal_glyph(0x20)
                    };
                    map_ascii_miss(up, scratch_flags, invisible, not_found, cp, sg)
                };
                cold.glyph_index = gid;
            }
        }
    }
}

/// `_hb_glyph_info_set_unicode_props`.
pub(crate) fn set_unicode_props(info: &mut Info, scratch_flags: &mut u32) {
    let u = info.codepoint;
    let gc = sofel_unicode::general_category(u);
    let mut props = u16::from(gc as u8);
    if u >= 0x80 {
        if unicode::is_default_ignorable(u) {
            *scratch_flags |= scratch::HAS_DEFAULT_IGNORABLES;
            props |= uprops::IGNORABLE;
            if u == 0x200C {
                props |= uprops::CF_ZWNJ;
            } else if u == 0x200D {
                props |= uprops::CF_ZWJ;
            } else if matches!(u, 0x180B..=0x180D | 0x180F | 0xE0020..=0xE007F) {
                props |= uprops::HIDDEN;
            } else if u == 0x034F {
                *scratch_flags |= scratch::HAS_CGJ;
                props |= uprops::HIDDEN;
            } else {
                *scratch_flags |= scratch::HAS_GSUB_SKIP_DI;
            }
        }
        if unicode::is_mark_category(gc) {
            *scratch_flags |= scratch::HAS_CONTINUATIONS | mark_compose_flag(u);
            props |= uprops::CONTINUATION;
            props |= u16::from(unicode::modified_combining_class(u)) << 8;
        }
    }
    info.unicode_props = props;
}

/// `output_char`.
fn output_char(buffer: &mut Buffer, unichar: u32, glyph: u32) {
    let idx = buffer.idx;
    buffer.soa.set_glyph_index_at(idx, glyph);
    let _ = buffer.output_glyph(unichar);
    let prev_idx = buffer.out_len.wrapping_sub(1);
    let mut flags = buffer.scratch_flags;
    set_unicode_props_soa(buffer.out_soa_mut(), prev_idx, &mut flags);
    buffer.scratch_flags = flags;
}

/// `next_char`.
fn next_char(buffer: &mut Buffer, glyph: u32) {
    let idx = buffer.idx;
    buffer.soa.set_glyph_index_at(idx, glyph);
    let _ = buffer.next_glyph();
}

/// `decompose`: the number of characters output.
fn decompose(
    c: &NormalizeContext<'_, '_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    shortest: bool,
    ab: u32,
    nominal_glyph: &mut impl FnMut(&ShapeFont<'_, '_, '_, '_, '_>, u32) -> Option<u32>,
) -> usize {
    let Some((a, b)) = c.decompose(ab) else {
        return 0;
    };
    let b_glyph = if b != 0 {
        match nominal_glyph(c.font, b) {
            Some(g) => g,
            None => return 0,
        }
    } else {
        0
    };
    let a_glyph = nominal_glyph(c.font, a);
    if shortest && let Some(ag) = a_glyph {
        output_char(buffer, a, ag);
        if b != 0 {
            output_char(buffer, b, b_glyph);
            return 2;
        }
        return 1;
    }
    let ret = decompose(c, buffer, shortest, a, nominal_glyph);
    if ret != 0 {
        if b != 0 {
            output_char(buffer, b, b_glyph);
            return ret.wrapping_add(1);
        }
        return ret;
    }
    if let Some(ag) = a_glyph {
        output_char(buffer, a, ag);
        if b != 0 {
            output_char(buffer, b, b_glyph);
            return 2;
        }
        return 1;
    }
    0
}

/// `decompose_current_character`.
fn decompose_current_character(
    c: &NormalizeContext<'_, '_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    shortest: bool,
    nominal_glyph: &mut impl FnMut(&ShapeFont<'_, '_, '_, '_, '_>, u32) -> Option<u32>,
) {
    let u = buffer.soa.codepoint_at(buffer.idx);
    let not_found = buffer.not_found;
    let mut glyph = 0u32;
    if shortest {
        match nominal_glyph(c.font, u) {
            Some(g) => {
                next_char(buffer, g);
                return;
            }
            None => glyph = not_found,
        }
    }
    if decompose(c, buffer, shortest, u, nominal_glyph) != 0 {
        buffer.skip_glyph();
        return;
    }
    if !shortest {
        match nominal_glyph(c.font, u) {
            Some(g) => {
                next_char(buffer, g);
                return;
            }
            None => glyph = not_found,
        }
    }
    if buffer.soa.is_unicode_space_at(buffer.idx) {
        let space_type = unicode::space_fallback_type(u);
        if space_type != unicode::SpaceFallback::NotSpace {
            let space_glyph = nominal_glyph(c.font, 0x20).unwrap_or(buffer.invisible);
            if space_glyph != 0 {
                let idx = buffer.idx;
                buffer.soa.set_space_fallback_at(idx, space_type);
                next_char(buffer, space_glyph);
                buffer.scratch_flags |= scratch::HAS_SPACE_FALLBACK;
                return;
            }
        }
    }
    if u == 0x2011
        && let Some(g) = nominal_glyph(c.font, 0x2010)
    {
        next_char(buffer, g);
        return;
    }
    next_char(buffer, glyph);
}

/// `set_glyph`.
fn set_glyph(
    buffer: &mut Buffer,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    nominal_glyph: &mut impl FnMut(&ShapeFont<'_, '_, '_, '_, '_>, u32) -> Option<u32>,
) {
    let idx = buffer.idx;
    let u = buffer.soa.codepoint_at(idx);
    let glyph = nominal_glyph(font, u).unwrap_or(0);
    buffer.soa.set_glyph_index_at(idx, glyph);
}

/// `handle_variation_selector_cluster`.
fn handle_variation_selector_cluster(
    c: &NormalizeContext<'_, '_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    end: usize,
    nominal_glyph: &mut impl FnMut(&ShapeFont<'_, '_, '_, '_, '_>, u32) -> Option<u32>,
) {
    let font = c.font;
    while buffer.idx < end.wrapping_sub(1) && buffer.successful {
        let idx = buffer.idx;
        if unicode::is_variation_selector(buffer.soa.codepoint_at(idx.wrapping_add(1))) {
            let (u, vs) = (
                buffer.soa.codepoint_at(idx),
                buffer.soa.codepoint_at(idx.wrapping_add(1)),
            );
            if let Some(g) = font.variation_glyph(u, vs) {
                buffer.soa.set_glyph_index_at(idx, g);
                let _ = buffer.replace_glyphs(2, 1, &[u]);
            } else {
                set_glyph(buffer, font, nominal_glyph);
                let _ = buffer.next_glyph();
                buffer.scratch_flags |= scratch::HAS_VARIATION_SELECTOR_FALLBACK;
                let cur_idx = buffer.idx;
                buffer.soa.set_variation_selector_at(cur_idx, true);
                if buffer.not_found_variation_selector.is_some() {
                    buffer.soa.clear_default_ignorable_at(cur_idx);
                }
                set_glyph(buffer, font, nominal_glyph);
                let _ = buffer.next_glyph();
            }
            while buffer.idx < end
                && buffer.successful
                && unicode::is_variation_selector(buffer.soa.codepoint_at(buffer.idx))
            {
                set_glyph(buffer, font, nominal_glyph);
                let _ = buffer.next_glyph();
            }
        } else {
            set_glyph(buffer, font, nominal_glyph);
            let _ = buffer.next_glyph();
        }
    }
    if buffer.idx < end {
        set_glyph(buffer, font, nominal_glyph);
        let _ = buffer.next_glyph();
    }
}

/// `decompose_multi_char_cluster`.
fn decompose_multi_char_cluster(
    c: &NormalizeContext<'_, '_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    end: usize,
    short_circuit: bool,
    nominal_glyph: &mut impl FnMut(&ShapeFont<'_, '_, '_, '_, '_>, u32) -> Option<u32>,
) {
    let has_vs =
        (buffer.idx..end).any(|i| unicode::is_variation_selector(buffer.soa.codepoint_at(i)));
    if has_vs {
        handle_variation_selector_cluster(c, buffer, end, nominal_glyph);
        return;
    }
    while buffer.idx < end && buffer.successful {
        decompose_current_character(c, buffer, short_circuit, nominal_glyph);
    }
}

#[inline(always)]
pub(crate) fn can_short_cached_plan(plan: &ShapePlan<'_>) -> bool {
    let mut mode = plan.funcs().normalization_preference;
    if mode == NormalizationMode::Auto {
        mode = NormalizationMode::ComposedDiacritics;
    }
    mode != NormalizationMode::Decomposed
}

#[inline(always)]
pub(crate) fn might_short_circuit_plan(plan: &ShapePlan<'_>) -> bool {
    let mut mode = plan.funcs().normalization_preference;
    if mode == NormalizationMode::Auto {
        mode = NormalizationMode::ComposedDiacritics;
    }
    mode != NormalizationMode::Decomposed
        && mode != NormalizationMode::ComposedDiacriticsNoShortCircuit
}

#[inline(always)]
pub(crate) fn may_decompose_for_plan(plan: &ShapePlan<'_>, cp: u32) -> bool {
    if plan.shaper == Shaper::Khmer && matches!(cp, 0x17BE | 0x17BF | 0x17C0 | 0x17C4 | 0x17C5) {
        return true;
    }
    if plan.shaper == Shaper::Indic && matches!(cp, 0x0931 | 0x09DC | 0x09DD | 0x0B94) {
        return false;
    }
    if matches!(
        cp,
        0x04FA..=0x0621
            | 0x0627..=0x06BF
            | 0x06D4..=0x0928
            | 0x0960..=0x097F
            | 0x0FBA..=0x1025
            | 0x1027..=0x1B05
    ) {
        return false;
    }
    sofel_unicode::decompose(cp).is_some()
}

#[inline(always)]
fn normalize_short_cached(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
) -> Option<usize> {
    let count = buffer.len;
    let lc = buffer
        .lazy_cache
        .get_or_insert_with(|| Box::new(LazyLayoutCache::new()));
    lc.sync_cmap(font.font.serial());
    let short_circuit = might_short_circuit_plan(plan);
    let mut done = 0usize;
    if let (Some(cps), Some(colds)) = (
        buffer.soa.codepoints.get(..count),
        buffer.soa.cold.get_mut(..count),
    ) {
        for (&cp, cold) in cps.iter().zip(colds.iter_mut()) {
            if !short_circuit && may_decompose_for_plan(plan, cp) {
                break;
            }
            match lc.nominal_glyph(cp, |cp| font.nominal_glyph(cp)) {
                Some(g) => cold.glyph_index = g,
                None => break,
            }
            done = done.wrapping_add(1);
        }
    }
    Some(done)
}

#[cold]
#[inline(never)]
pub(crate) fn normalize_from_done(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    done: usize,
) {
    let mut lc = buffer
        .lazy_cache
        .take()
        .unwrap_or_else(|| Box::new(LazyLayoutCache::new()));
    lc.sync_cmap(font.font.serial());
    normalize_with_short_done(plan, buffer, font, done, &mut |font, cp| {
        lc.nominal_glyph(cp, |cp| font.nominal_glyph(cp))
    });
    buffer.lazy_cache = Some(lc);
}

/// `_hb_ot_shape_normalize`.
pub(crate) fn normalize(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
) {
    if buffer.len == 0 {
        return;
    }
    if !font.has_subfont()
        && (buffer.lazy_cache.is_some() || buffer.shape_count > 0 || buffer.len >= 256)
    {
        if buffer.scratch_flags & scratch::HAS_CONTINUATIONS == 0 && can_short_cached_plan(plan) {
            if let Some(done) = normalize_short_cached(plan, buffer, font) {
                if done == buffer.len && buffer.scratch_flags & scratch::HAS_CGJ == 0 {
                    return;
                }
                normalize_from_done(plan, buffer, font, done);
            }
            return;
        }
        let mut lc = buffer
            .lazy_cache
            .take()
            .unwrap_or_else(|| Box::new(LazyLayoutCache::new()));
        lc.sync_cmap(font.font.serial());
        normalize_with(plan, buffer, font, |font, cp| {
            lc.nominal_glyph(cp, |cp| font.nominal_glyph(cp))
        });
        buffer.lazy_cache = Some(lc);
    } else {
        normalize_with(plan, buffer, font, |font, cp| font.nominal_glyph(cp));
    }
}

fn normalize_with_short_done(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    done: usize,
    nominal_glyph: &mut impl FnMut(&ShapeFont<'_, '_, '_, '_, '_>, u32) -> Option<u32>,
) {
    let mut mode = plan.funcs().normalization_preference;
    if mode == NormalizationMode::Auto {
        mode = NormalizationMode::ComposedDiacritics;
    }
    let c = NormalizeContext { plan, font };
    let might_short_circuit = mode != NormalizationMode::Decomposed
        && mode != NormalizationMode::ComposedDiacriticsNoShortCircuit;
    let count = buffer.len;
    let (may_reorder, may_recompose) = (false, false);
    if done < count {
        buffer.clear_output();
        buffer.out_len = done;
        buffer.idx = done;
        while buffer.idx < count && buffer.successful {
            decompose_current_character(&c, buffer, might_short_circuit, nominal_glyph);
        }
        buffer.sync();
    }
    reorder_and_recompose(
        plan,
        buffer,
        font,
        &c,
        mode,
        may_reorder,
        may_recompose,
        nominal_glyph,
    );
}

fn normalize_with(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    mut nominal_glyph: impl FnMut(&ShapeFont<'_, '_, '_, '_, '_>, u32) -> Option<u32>,
) {
    let funcs = plan.funcs();
    let mut mode = funcs.normalization_preference;
    if mode == NormalizationMode::Auto {
        mode = NormalizationMode::ComposedDiacritics;
    }
    let c = NormalizeContext { plan, font };
    let always_short_circuit = mode == NormalizationMode::None;
    let might_short_circuit = always_short_circuit
        || (mode != NormalizationMode::Decomposed
            && mode != NormalizationMode::ComposedDiacriticsNoShortCircuit);

    // First round, decompose.
    let mut may_reorder = false;
    let mut may_recompose = false;
    let count = buffer.len;
    if buffer.scratch_flags & scratch::HAS_CONTINUATIONS == 0
        && mode != NormalizationMode::Decomposed
    {
        let mut done = 0usize;
        if let (Some(cps), Some(colds)) = (
            buffer.soa.codepoints.get(..count),
            buffer.soa.cold.get_mut(..count),
        ) {
            for (&cp, cold) in cps.iter().zip(colds.iter_mut()) {
                if !might_short_circuit && may_decompose_for_plan(plan, cp) {
                    break;
                }
                match nominal_glyph(font, cp) {
                    Some(g) => cold.glyph_index = g,
                    None => break,
                }
                done = done.wrapping_add(1);
            }
        }
        if done == count {
            if buffer.scratch_flags & scratch::HAS_CGJ == 0 {
                return;
            }
        } else {
            buffer.clear_output();
            buffer.out_len = done;
            buffer.idx = done;
            while buffer.idx < count && buffer.successful {
                decompose_current_character(&c, buffer, might_short_circuit, &mut nominal_glyph);
            }
            buffer.sync();
        }
    } else {
        buffer.prepare_deferred_output();
        loop {
            let mut end = buffer.idx.wrapping_add(1);
            while end < count && !buffer.soa.is_unicode_mark_at(end) {
                end = end.wrapping_add(1);
            }
            if end < count {
                end = end.wrapping_sub(1);
            }
            if might_short_circuit {
                // `get_nominal_glyphs`: as many as map from the start.
                let mut done = 0usize;
                let mut i = buffer.idx;
                while i < end {
                    match nominal_glyph(font, buffer.soa.codepoint_at(i)) {
                        Some(g) => buffer.soa.set_glyph_index_at(i, g),
                        None => break,
                    }
                    done = done.wrapping_add(1);
                    i = i.wrapping_add(1);
                }
                if !buffer.next_glyphs(done) {
                    break;
                }
            }
            while buffer.idx < end && buffer.successful {
                decompose_current_character(&c, buffer, might_short_circuit, &mut nominal_glyph);
            }
            if buffer.idx == count || !buffer.successful {
                break;
            }
            may_recompose = true;
            let cluster_start = buffer.idx;
            let mut end = cluster_start.wrapping_add(1);
            while end < count && buffer.soa.is_unicode_mark_at(end) {
                end = end.wrapping_add(1);
            }
            let mark_run_len = end
                .saturating_sub(cluster_start)
                .saturating_sub(usize::from(!buffer.soa.is_unicode_mark_at(cluster_start)));
            may_reorder |= mark_run_len >= 2;
            decompose_multi_char_cluster(&c, buffer, end, always_short_circuit, &mut nominal_glyph);
            if !(buffer.idx < count && buffer.successful) {
                break;
            }
        }
        may_reorder |= buffer.have_output || (buffer.scratch_flags & scratch::HAS_CGJ != 0);
        buffer.sync();
    }

    reorder_and_recompose(
        plan,
        buffer,
        font,
        &c,
        mode,
        may_reorder,
        may_recompose,
        &mut nominal_glyph,
    );
}

#[allow(clippy::too_many_arguments)]
fn reorder_and_recompose(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    c: &NormalizeContext<'_, '_, '_, '_, '_, '_>,
    mode: NormalizationMode,
    may_reorder: bool,
    may_recompose: bool,
    nominal_glyph: &mut impl FnMut(&ShapeFont<'_, '_, '_, '_, '_>, u32) -> Option<u32>,
) {
    let funcs = plan.funcs();
    // Second round, reorder.
    if may_reorder {
        let count = buffer.len;
        let mut i = 0usize;
        while i < count {
            if buffer.soa.modified_combining_class_at(i) == 0 {
                i = i.wrapping_add(1);
                continue;
            }
            let mut end = i.wrapping_add(1);
            while end < count && buffer.soa.modified_combining_class_at(end) != 0 {
                end = end.wrapping_add(1);
            }
            let run_len = end.wrapping_sub(i);
            if (2..=MAX_COMBINING_MARKS).contains(&run_len) {
                buffer.sort(i, end, |soa, a, b| {
                    let (x, y) = (
                        soa.modified_combining_class_at(a),
                        soa.modified_combining_class_at(b),
                    );
                    i32::from(x > y).wrapping_sub(i32::from(x < y))
                });
                if let Some(f) = funcs.reorder_marks {
                    f(plan, buffer, i, end);
                }
            } else if run_len == 1
                && buffer.scratch_flags & scratch::HAS_CGJ != 0
                && let Some(f) = funcs.reorder_marks
            {
                f(plan, buffer, i, end);
            }
            i = end.wrapping_add(1);
        }
    }

    if buffer.scratch_flags & scratch::HAS_CGJ != 0 {
        let count = buffer.len;
        let mut i = 1usize;
        while i.wrapping_add(1) < count {
            let next_cc = buffer.soa.modified_combining_class_at(i.wrapping_add(1));
            if buffer.soa.codepoint_at(i) == 0x034F
                && (next_cc == 0
                    || buffer.soa.modified_combining_class_at(i.wrapping_sub(1)) <= next_cc)
            {
                buffer.soa.unhide_at(i);
                buffer.scratch_flags |= scratch::HAS_GSUB_SKIP_DI;
            }
            i = i.wrapping_add(1);
        }
    }

    // Third round, recompose.
    let need_compose = (buffer.scratch_flags & scratch::HAS_COMPOSABLE != 0)
        || (plan.shaper == Shaper::Hebrew
            && !plan.has_gpos_mark
            && buffer.scratch_flags & scratch::HAS_HEBREW_COMPOSABLE != 0);
    if may_recompose
        && need_compose
        && buffer.successful
        && matches!(
            mode,
            NormalizationMode::ComposedDiacritics
                | NormalizationMode::ComposedDiacriticsNoShortCircuit
        )
    {
        let count = buffer.len;
        let mut starter = 0usize;
        let mut idx = 1usize;
        while idx < count {
            if buffer.soa.is_unicode_mark_at(idx) {
                let cur_cc = buffer.soa.modified_combining_class_at(idx);
                let cur_cp = buffer.soa.codepoint_at(idx);
                let prev_idx = idx.wrapping_sub(1);
                let prev_cc = buffer.soa.modified_combining_class_at(prev_idx);
                let starter_cp = buffer.soa.codepoint_at(starter);
                if (starter == prev_idx || prev_cc < cur_cc)
                    && let Some(composed) = c.compose(starter_cp, cur_cp)
                    && let Some(glyph) = nominal_glyph(font, composed)
                {
                    buffer.clear_output();
                    if !buffer.next_glyphs(idx.wrapping_add(1)) {
                        break;
                    }
                    let out_len = buffer.out_len;
                    buffer.merge_out_clusters(starter, out_len);
                    buffer.out_len = buffer.out_len.wrapping_sub(1);
                    let mut flags = buffer.scratch_flags;
                    let out_soa = buffer.out_soa_mut();
                    out_soa.set_codepoint_at(starter, composed);
                    out_soa.set_glyph_index_at(starter, glyph);
                    set_unicode_props_soa(out_soa, starter, &mut flags);
                    buffer.scratch_flags = flags;
                    break;
                }
            }
            if buffer.soa.modified_combining_class_at(idx) == 0 {
                starter = idx;
            }
            idx = idx.wrapping_add(1);
        }
        if buffer.have_output {
            while buffer.idx < count {
                let idx = buffer.idx;
                if buffer.soa.is_unicode_mark_at(idx) {
                    let cur_cc = buffer.soa.modified_combining_class_at(idx);
                    let cur_cp = buffer.soa.codepoint_at(idx);
                    let prev_idx = buffer.out_len.wrapping_sub(1);
                    let prev_cc = buffer.out_soa().modified_combining_class_at(prev_idx);
                    let starter_cp = buffer.out_soa().codepoint_at(starter);
                    if (starter == prev_idx || prev_cc < cur_cc)
                        && let Some(composed) = c.compose(starter_cp, cur_cp)
                        && let Some(glyph) = nominal_glyph(font, composed)
                    {
                        if !buffer.next_glyph() {
                            break;
                        }
                        let out_len = buffer.out_len;
                        buffer.merge_out_clusters(starter, out_len);
                        buffer.out_len = buffer.out_len.wrapping_sub(1);
                        let mut flags = buffer.scratch_flags;
                        let out_soa = buffer.out_soa_mut();
                        out_soa.set_codepoint_at(starter, composed);
                        out_soa.set_glyph_index_at(starter, glyph);
                        set_unicode_props_soa(out_soa, starter, &mut flags);
                        buffer.scratch_flags = flags;
                        continue;
                    }
                }
                if !buffer.next_glyph() {
                    break;
                }
                let prev_idx = buffer.out_len.wrapping_sub(1);
                if buffer.out_soa().modified_combining_class_at(prev_idx) == 0 {
                    starter = prev_idx;
                }
            }
            buffer.sync();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::NominalGlyphCache;
    use core::cell::Cell;
    use core::mem::size_of;

    #[test]
    fn adr0208_i1_adr0408_i5_caches_raw_results_and_replaces_collisions() {
        let mut cache = NominalGlyphCache::new();
        let lookups = Cell::new(0usize);
        let mut lookup = |codepoint| {
            cache.get_or_insert_with(codepoint, |codepoint| {
                lookups.set(lookups.get().saturating_add(1));
                match codepoint {
                    0 | 0x61 => Some(0),
                    0x861 | 0x10FFFF => Some(u32::MAX),
                    _ => None,
                }
            })
        };
        assert_eq!(size_of::<NominalGlyphCache>(), 16384);
        assert_eq!(lookup(0x61), Some(0));
        assert_eq!(lookup(0x61), Some(0));
        assert_eq!(lookup(0x861), Some(u32::MAX));
        assert_eq!(lookup(0x861), Some(u32::MAX));
        assert_eq!(lookup(0x61), Some(0));
        assert_eq!(lookup(0), Some(0));
        assert_eq!(lookup(0), Some(0));
        assert_eq!(lookup(0x10FFFF), Some(u32::MAX));
        assert_eq!(lookup(0x10FFFF), Some(u32::MAX));
        assert_eq!(lookup(0xFFFE), None);
        assert_eq!(lookup(0xFFFE), None);
        assert_eq!(lookups.get(), 6);
        for codepoint in [0xD800, 0xDFFF, 0x110000, 0x80000061, u32::MAX] {
            assert_eq!(lookup(codepoint), None);
            assert_eq!(lookup(codepoint), None);
        }
        assert_eq!(lookups.get(), 16);

        let mut other_face = NominalGlyphCache::new();
        assert_eq!(other_face.get_or_insert_with(0x61, |_| Some(2)), Some(2));
        assert_eq!(lookup(0x61), Some(0));
    }

    #[test]
    fn adr0494_i3_default_ignorable_gc_mask_exhaustive() {
        use super::{
            DEFAULT_IGNORABLE_GC_MASK, compute_unicode_props, mark_compose_flag, scratch, uprops,
        };
        use crate::unicode;

        fn compute_unicode_props_unmasked(
            u: u32,
            scratch_flags: &mut u32,
        ) -> (sofel_unicode::GeneralCategory, u16) {
            if u >= 0x3040
                && ((0x4E00..=0x9FFF).contains(&u)
                    || (0x3041..=0x3096).contains(&u)
                    || (0x30A1..=0x30FA).contains(&u)
                    || (0xAC00..=0xD7A3).contains(&u))
            {
                let gc = sofel_unicode::GeneralCategory::OtherLetter;
                return (gc, u16::from(gc as u8));
            }
            let gc = sofel_unicode::general_category(u);
            let mut props = u16::from(gc as u8);
            if u >= 0x80 {
                if unicode::is_default_ignorable(u) {
                    *scratch_flags |= scratch::HAS_DEFAULT_IGNORABLES;
                    props |= uprops::IGNORABLE;
                    if u == 0x200C {
                        props |= uprops::CF_ZWNJ;
                    } else if u == 0x200D {
                        props |= uprops::CF_ZWJ;
                    } else if matches!(u, 0x180B..=0x180D | 0x180F | 0xE0020..=0xE007F) {
                        props |= uprops::HIDDEN;
                    } else if u == 0x034F {
                        *scratch_flags |= scratch::HAS_CGJ;
                        props |= uprops::HIDDEN;
                    } else {
                        *scratch_flags |= scratch::HAS_GSUB_SKIP_DI;
                    }
                }
                if unicode::is_mark_category(gc) {
                    *scratch_flags |= scratch::HAS_CONTINUATIONS | mark_compose_flag(u);
                    props |= uprops::CONTINUATION;
                    props |= u16::from(unicode::modified_combining_class(u)) << 8;
                }
            }
            (gc, props)
        }

        let mut observed_mask = 0u32;
        for cp in 0u32..=0x10_FFFF {
            let gc = sofel_unicode::general_category(cp);
            let gc_bit = 1u32 << (gc as u8);
            if unicode::is_default_ignorable(cp) {
                observed_mask |= gc_bit;
                assert_ne!(
                    gc_bit & DEFAULT_IGNORABLE_GC_MASK,
                    0,
                    "U+{cp:04X} has gc {gc:?} outside DEFAULT_IGNORABLE_GC_MASK"
                );
            }
            let mut flags_gated = 0u32;
            let mut flags_ref = 0u32;
            let (gc_out, props_out) = compute_unicode_props(cp, &mut flags_gated);
            let (gc_ref, props_ref) = compute_unicode_props_unmasked(cp, &mut flags_ref);
            assert_eq!(gc_out, gc_ref, "U+{cp:04X} gc mismatch");
            assert_eq!(props_out, props_ref, "U+{cp:04X} props mismatch");
            assert_eq!(flags_gated, flags_ref, "U+{cp:04X} scratch_flags mismatch");
        }
        assert_eq!(observed_mask, DEFAULT_IGNORABLE_GC_MASK);
    }

    #[test]
    fn ae1_hebrew_arabic_lo_fast_path_exhaustive() {
        use super::compute_unicode_props;

        for cp in 0x05D0u32..=0x05EA {
            let mut flags = 0u32;
            let (gc, props) = compute_unicode_props(cp, &mut flags);
            assert_eq!(gc, sofel_unicode::GeneralCategory::OtherLetter);
            assert_eq!(props, u16::from(gc as u8));
            assert_eq!(flags, 0);
        }
        for cp in (0x0621u32..=0x063F).chain(0x0641u32..=0x064A) {
            let mut flags = 0u32;
            let (gc, props) = compute_unicode_props(cp, &mut flags);
            assert_eq!(gc, sofel_unicode::GeneralCategory::OtherLetter);
            assert_eq!(props, u16::from(gc as u8));
            assert_eq!(flags, 0);
        }
        let mut tatweel_flags = 0u32;
        let (tatweel_gc, tatweel_props) = compute_unicode_props(0x0640, &mut tatweel_flags);
        assert_eq!(tatweel_gc, sofel_unicode::GeneralCategory::ModifierLetter);
        assert_eq!(tatweel_props, u16::from(tatweel_gc as u8));
        assert_eq!(tatweel_flags, 0);
    }

    #[test]
    fn adr0499_i1_may_decompose_zero_dm_ranges_exhaustive() -> Result<(), &'static str> {
        use crate::{Direction, ResolvedProperties, Script, Shaper};

        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let maxp = [0u8, 0, 0x50, 0, 0, 4];
        let mut sfnt = alloc::vec::Vec::new();
        sfnt.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        sfnt.extend_from_slice(&2u16.to_be_bytes());
        sfnt.extend_from_slice(&32u16.to_be_bytes());
        sfnt.extend_from_slice(&1u16.to_be_bytes());
        sfnt.extend_from_slice(&0u16.to_be_bytes());
        let head_off = 12u32 + 32;
        let maxp_off = head_off + 56;
        sfnt.extend_from_slice(b"head");
        sfnt.extend_from_slice(&0u32.to_be_bytes());
        sfnt.extend_from_slice(&head_off.to_be_bytes());
        sfnt.extend_from_slice(&54u32.to_be_bytes());
        sfnt.extend_from_slice(b"maxp");
        sfnt.extend_from_slice(&0u32.to_be_bytes());
        sfnt.extend_from_slice(&maxp_off.to_be_bytes());
        sfnt.extend_from_slice(&6u32.to_be_bytes());
        sfnt.extend_from_slice(&head);
        sfnt.extend_from_slice(&[0, 0]);
        sfnt.extend_from_slice(&maxp);
        sfnt.extend_from_slice(&[0, 0]);

        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "font")?;
        let inst = font.default_instance();
        let latn_props = ResolvedProperties {
            direction: Direction::Ltr,
            script: Script::from_iso15924(b"Latn"),
            language: None,
        };
        let khmr_props = ResolvedProperties {
            direction: Direction::Ltr,
            script: Script::from_iso15924(b"Khmr"),
            language: None,
        };
        let plan_default = super::ShapePlan::new(inst, latn_props, &[]);
        let plan_khmer = super::ShapePlan::new(inst, khmr_props, &[]);
        let mut plan_indic = plan_default.clone();
        plan_indic.shaper = Shaper::Indic;
        assert_eq!(plan_default.shaper, Shaper::Default);
        assert_eq!(plan_khmer.shaper, Shaper::Khmer);

        for cp in 0u32..=0x10_FFFF {
            let base = sofel_unicode::decompose(cp).is_some();
            assert_eq!(
                super::may_decompose_for_plan(&plan_default, cp),
                base,
                "default mismatch at U+{cp:04X}"
            );
            let expected_khmer = matches!(cp, 0x17BE | 0x17BF | 0x17C0 | 0x17C4 | 0x17C5) || base;
            assert_eq!(
                super::may_decompose_for_plan(&plan_khmer, cp),
                expected_khmer,
                "khmer mismatch at U+{cp:04X}"
            );
            let expected_indic = !matches!(cp, 0x0931 | 0x09DC | 0x09DD | 0x0B94) && base;
            assert_eq!(
                super::may_decompose_for_plan(&plan_indic, cp),
                expected_indic,
                "indic mismatch at U+{cp:04X}"
            );
        }
        Ok(())
    }
}
