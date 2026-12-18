//! Normalization before glyph mapping (ADR 0020, シェーピングの手順):
//! decomposition with the font's glyphs in mind, reordering by combining
//! class, and recomposition (`_hb_ot_shape_normalize`).
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-ot-shape-normalize.cc`, and
//! HarfRust 0.15.0 `src/normalize.rs`, MIT; see THIRD_PARTY_NOTICES.md.

use crate::buffer::{ASCII_CMAP_MISS, Buffer, Info, LazyLayoutCache, SoaColumns, scratch, uprops};
use crate::font::ShapeFont;
use crate::plan::{NormalizationMode, ShapePlan};
use crate::unicode;
use alloc::boxed::Box;

/// `HB_OT_SHAPE_MAX_COMBINING_MARKS`.
const MAX_COMBINING_MARKS: usize = 32;

const NOMINAL_GLYPH_CACHE_SLOTS: usize = 512;
const MIN_NOMINAL_GLYPH_CACHE_RUN: usize = 256;
const MIN_NOMINAL_GLYPH_PROBE_RUN: usize = 1024;
const NOMINAL_GLYPH_PROBE_SLOTS: usize = 64;
const MIN_NOMINAL_GLYPH_PROBE_HITS: usize = 8;

fn use_nominal_glyph_cache(buffer: &Buffer, has_subfont: bool) -> bool {
    buffer.len >= MIN_NOMINAL_GLYPH_CACHE_RUN
        && !has_subfont
        && (buffer.len < MIN_NOMINAL_GLYPH_PROBE_RUN || nominal_glyph_probe(buffer))
}

// Keep the probe off the short path and finish it before allocating the cache.
#[inline(never)]
fn nominal_glyph_probe(buffer: &Buffer) -> bool {
    let mut seen = [u32::MAX; NOMINAL_GLYPH_PROBE_SLOTS];
    let mut hits = 0usize;
    let end = NOMINAL_GLYPH_PROBE_SLOTS.min(buffer.len);
    for &codepoint in buffer.soa.codepoints.get(..end).unwrap_or_default() {
        if char::from_u32(codepoint).is_none() {
            continue;
        }
        let index = (codepoint as usize) & NOMINAL_GLYPH_PROBE_SLOTS.wrapping_sub(1);
        let Some(slot) = seen.get_mut(index) else {
            continue;
        };
        if *slot == codepoint {
            hits = hits.wrapping_add(1);
            if hits == MIN_NOMINAL_GLYPH_PROBE_HITS {
                return true;
            }
        } else {
            *slot = codepoint;
        }
    }
    false
}

/// A fixed-size cmap cache owned by one normalization call.
struct NominalGlyphCache([u64; NOMINAL_GLYPH_CACHE_SLOTS]);

impl NominalGlyphCache {
    fn new() -> Self {
        Self([0; NOMINAL_GLYPH_CACHE_SLOTS])
    }

    #[inline]
    fn get_or_insert_with(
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
pub(crate) struct NormalizeContext<'p, 'f, 'a, 'l, 's> {
    pub(crate) plan: &'p ShapePlan<'a>,
    pub(crate) font: &'f ShapeFont<'f, 'a, 'l, 's>,
}

/// `decompose_unicode`.
fn decompose_unicode(ab: u32) -> Option<(u32, u32)> {
    sofel_unicode::decompose(ab)
}

/// `compose_unicode`.
fn compose_unicode(a: u32, b: u32) -> Option<u32> {
    sofel_unicode::compose(a, b)
}

impl NormalizeContext<'_, '_, '_, '_, '_> {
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

/// `_hb_glyph_info_set_unicode_props` directly on [`SoaColumns`].
pub(crate) fn set_unicode_props_soa(soa: &mut SoaColumns, i: usize, scratch_flags: &mut u32) {
    let u = soa.codepoint_at(i);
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
            }
        }
        if unicode::is_mark_category(gc) {
            *scratch_flags |= scratch::HAS_CONTINUATIONS;
            props |= uprops::CONTINUATION;
            props |= u16::from(unicode::modified_combining_class(u)) << 8;
        }
    }
    soa.set_unicode_props_at(i, props);
}

/// Fast-path `normalize` for pure-ASCII runs under [`Shaper::Default`].
#[inline]
fn map_ascii_miss(
    soa: &mut SoaColumns,
    scratch_flags: &mut u32,
    invisible: u32,
    not_found: u32,
    i: usize,
    cp: u32,
    space_glyph: Option<u32>,
) -> u32 {
    if cp == 0x20 && soa.is_unicode_space_at(i) {
        let space_type = unicode::space_fallback_type(cp);
        if space_type != unicode::SpaceFallback::NotSpace {
            let sg = space_glyph.unwrap_or(invisible);
            if sg != 0 {
                soa.set_space_fallback_at(i, space_type);
                *scratch_flags |= scratch::HAS_SPACE_FALLBACK;
                return sg;
            }
        }
    }
    not_found
}

#[inline]
fn ascii_cmap_key(font: &ShapeFont<'_, '_, '_, '_>) -> (usize, usize, u32) {
    font.font
        .table(sofel_font::read::Tag::new(b"cmap"))
        .map_or((0, 0, font.font.num_glyphs()), |d| {
            (d.as_ptr().addr(), d.len(), font.font.num_glyphs())
        })
}

pub(crate) fn normalize_ascii_default(buffer: &mut Buffer, font: &ShapeFont<'_, '_, '_, '_>) {
    let len = buffer.len;
    if len == 0 {
        return;
    }
    if !font.has_subfont() && (buffer.lazy_cache.is_some() || buffer.shape_count > 0 || len >= 16) {
        let cmap_key = ascii_cmap_key(font);
        let lc = buffer
            .lazy_cache
            .get_or_insert_with(|| Box::new(LazyLayoutCache::new()));
        lc.sync_cmap(cmap_key);
        let ascii_cmap = &mut lc.ascii_cmap;
        let soa = &mut buffer.soa;
        let scratch_flags = &mut buffer.scratch_flags;
        let invisible = buffer.invisible;
        let not_found = buffer.not_found;
        for i in 0..len {
            let cp = soa.codepoint_at(i);
            let slot = ascii_cmap.get(cp as usize).copied().unwrap_or(u32::MAX);
            let gid = if slot < ASCII_CMAP_MISS {
                slot
            } else if slot == ASCII_CMAP_MISS {
                map_ascii_miss(soa, scratch_flags, invisible, not_found, i, cp, None)
            } else if let Some(g) = font.nominal_glyph(cp) {
                if let Some(entry) = ascii_cmap.get_mut(cp as usize) {
                    *entry = g;
                }
                g
            } else {
                if let Some(entry) = ascii_cmap.get_mut(cp as usize) {
                    *entry = ASCII_CMAP_MISS;
                }
                map_ascii_miss(soa, scratch_flags, invisible, not_found, i, cp, None)
            };
            soa.set_glyph_index_at(i, gid);
        }
    } else if len >= 16 {
        let mut ascii_cmap = [u32::MAX; 128];
        let mut cached_space: Option<Option<u32>> = None;
        let soa = &mut buffer.soa;
        let scratch_flags = &mut buffer.scratch_flags;
        let invisible = buffer.invisible;
        let not_found = buffer.not_found;
        for i in 0..len {
            let cp = soa.codepoint_at(i);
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
                map_ascii_miss(soa, scratch_flags, invisible, not_found, i, cp, sg)
            };
            soa.set_glyph_index_at(i, gid);
        }
    } else {
        let soa = &mut buffer.soa;
        let scratch_flags = &mut buffer.scratch_flags;
        let invisible = buffer.invisible;
        let not_found = buffer.not_found;
        for i in 0..len {
            let cp = soa.codepoint_at(i);
            let gid = if let Some(g) = font.nominal_glyph(cp) {
                g
            } else {
                let sg = if cp == 0x20 {
                    None
                } else {
                    font.nominal_glyph(0x20)
                };
                map_ascii_miss(soa, scratch_flags, invisible, not_found, i, cp, sg)
            };
            soa.set_glyph_index_at(i, gid);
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
            }
        }
        if unicode::is_mark_category(gc) {
            *scratch_flags |= scratch::HAS_CONTINUATIONS;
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
    c: &NormalizeContext<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    shortest: bool,
    ab: u32,
    nominal_glyph: &mut impl FnMut(&ShapeFont<'_, '_, '_, '_>, u32) -> Option<u32>,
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
    c: &NormalizeContext<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    shortest: bool,
    nominal_glyph: &mut impl FnMut(&ShapeFont<'_, '_, '_, '_>, u32) -> Option<u32>,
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
    font: &ShapeFont<'_, '_, '_, '_>,
    nominal_glyph: &mut impl FnMut(&ShapeFont<'_, '_, '_, '_>, u32) -> Option<u32>,
) {
    let idx = buffer.idx;
    let u = buffer.soa.codepoint_at(idx);
    let glyph = nominal_glyph(font, u).unwrap_or(0);
    buffer.soa.set_glyph_index_at(idx, glyph);
}

/// `handle_variation_selector_cluster`.
fn handle_variation_selector_cluster(
    c: &NormalizeContext<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    end: usize,
    nominal_glyph: &mut impl FnMut(&ShapeFont<'_, '_, '_, '_>, u32) -> Option<u32>,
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
    c: &NormalizeContext<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    end: usize,
    short_circuit: bool,
    nominal_glyph: &mut impl FnMut(&ShapeFont<'_, '_, '_, '_>, u32) -> Option<u32>,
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

/// `_hb_ot_shape_normalize`.
pub(crate) fn normalize(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    font: &ShapeFont<'_, '_, '_, '_>,
) {
    if buffer.len == 0 {
        return;
    }
    if use_nominal_glyph_cache(buffer, font.has_subfont()) {
        normalize_cached(plan, buffer, font);
    } else if !font.has_subfont()
        && (buffer.lazy_cache.is_some() || buffer.shape_count > 0 || buffer.len >= 16)
    {
        let cmap_key = ascii_cmap_key(font);
        let lc = buffer
            .lazy_cache
            .get_or_insert_with(|| Box::new(LazyLayoutCache::new()));
        lc.sync_cmap(cmap_key);
        let mut lc_opt = buffer.lazy_cache.take();
        normalize_with(plan, buffer, font, |font, cp| {
            if cp < 0x80
                && let Some(lc) = lc_opt.as_deref_mut()
            {
                let slot = lc.ascii_cmap.get(cp as usize).copied().unwrap_or(u32::MAX);
                if slot < ASCII_CMAP_MISS {
                    return Some(slot);
                }
                if slot == ASCII_CMAP_MISS {
                    return None;
                }
                let res = font.nominal_glyph(cp);
                if let Some(entry) = lc.ascii_cmap.get_mut(cp as usize) {
                    *entry = res.unwrap_or(ASCII_CMAP_MISS);
                }
                return res;
            }
            font.nominal_glyph(cp)
        });
        buffer.lazy_cache = lc_opt;
    } else {
        normalize_with(plan, buffer, font, |font, cp| font.nominal_glyph(cp));
    }
}

// Keep the cache's stack frame out of short runs and SubFont calls.
#[inline(never)]
fn normalize_cached(plan: &ShapePlan<'_>, buffer: &mut Buffer, font: &ShapeFont<'_, '_, '_, '_>) {
    let mut cache = NominalGlyphCache::new();
    normalize_with(plan, buffer, font, |font, cp| {
        cache.get_or_insert_with(cp, |cp| {
            font.font.nominal_glyph_raw(cp).map(|glyph| glyph.0)
        })
    });
}

fn normalize_with(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    font: &ShapeFont<'_, '_, '_, '_>,
    mut nominal_glyph: impl FnMut(&ShapeFont<'_, '_, '_, '_>, u32) -> Option<u32>,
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
    let mut all_simple = true;
    buffer.clear_output();
    let count = buffer.len;
    buffer.idx = 0;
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
        all_simple = false;
        let mut end = buffer.idx.wrapping_add(1);
        while end < count && buffer.soa.is_unicode_mark_at(end) {
            end = end.wrapping_add(1);
        }
        decompose_multi_char_cluster(&c, buffer, end, always_short_circuit, &mut nominal_glyph);
        if !(buffer.idx < count && buffer.successful) {
            break;
        }
    }
    buffer.sync();

    // Second round, reorder.
    if !all_simple {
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
            if end.wrapping_sub(i) <= MAX_COMBINING_MARKS {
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
            }
            i = i.wrapping_add(1);
        }
    }

    // Third round, recompose.
    if !all_simple
        && buffer.successful
        && matches!(
            mode,
            NormalizationMode::ComposedDiacritics
                | NormalizationMode::ComposedDiacriticsNoShortCircuit
        )
    {
        buffer.clear_output();
        let count = buffer.len;
        let mut starter = 0usize;
        let _ = buffer.next_glyph();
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

#[cfg(test)]
mod tests {
    use super::{Buffer, NominalGlyphCache, use_nominal_glyph_cache};
    use core::cell::Cell;
    use core::mem::size_of;

    #[test]
    fn adr0208_i1_i4_caches_raw_results_and_replaces_collisions() {
        let mut cache = NominalGlyphCache::new();
        let lookups = Cell::new(0usize);
        let mut lookup = |codepoint| {
            cache.get_or_insert_with(codepoint, |codepoint| {
                lookups.set(lookups.get().saturating_add(1));
                match codepoint {
                    0 | 0x61 => Some(0),
                    0x261 | 0x10FFFF => Some(u32::MAX),
                    _ => None,
                }
            })
        };
        assert_eq!(size_of::<NominalGlyphCache>(), 4096);
        assert_eq!(lookup(0x61), Some(0));
        assert_eq!(lookup(0x61), Some(0));
        assert_eq!(lookup(0x261), Some(u32::MAX));
        assert_eq!(lookup(0x261), Some(u32::MAX));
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
    fn adr0208_i4_cache_threshold_excludes_short_runs_and_subfonts() {
        for (len, expected) in [
            (0, false),
            (1, false),
            (255, false),
            (256, true),
            (257, true),
        ] {
            let buffer = nominal_glyph_run(len, 0);
            assert_eq!(use_nominal_glyph_cache(&buffer, false), expected);
            assert!(!use_nominal_glyph_cache(&buffer, true));
        }
    }

    // Distinct codepoints collide in the same sample slot.
    fn nominal_glyph_run(len: u32, repeated: u32) -> Buffer {
        let mut buffer = Buffer::new();
        for i in 0..len {
            let codepoint = if i <= repeated {
                0x61
            } else {
                0x4e00u32.wrapping_add(i.wrapping_mul(64))
            };
            buffer.add(codepoint, i);
        }
        buffer
    }

    #[test]
    fn adr0208_a2_little_reuse_in_long_runs_keeps_direct_lookup() {
        assert!(use_nominal_glyph_cache(&nominal_glyph_run(1023, 0), false));
        assert!(!use_nominal_glyph_cache(&nominal_glyph_run(1024, 0), false));
        assert!(!use_nominal_glyph_cache(&nominal_glyph_run(1024, 7), false));
        assert!(use_nominal_glyph_cache(&nominal_glyph_run(1024, 8), false));
        assert!(!use_nominal_glyph_cache(&nominal_glyph_run(1024, 8), true));
    }
}
