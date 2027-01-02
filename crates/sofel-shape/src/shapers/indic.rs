//! The Indic shaper (ADR 0024, indic): the nine scripts' settings, the
//! old (`deva`) and new (`dev2`) specifications, the syllables of
//! [`crate::tables::INDIC_MACHINE`], the initial reordering (base
//! consonant, reph, pre-base-reordering consonants, matras) before the
//! basic features and the final reordering after them, the feature
//! masks, and the decomposition and composition rules.
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-ot-shaper-indic.cc` and
//! `src/hb-ot-shaper-indic.hh`, MIT; see THIRD_PARTY_NOTICES.md.

use alloc::boxed::Box;
use alloc::vec::Vec;

use sofel_font::Font;
use sofel_font::read::Tag;

use super::syllabic::{clear_syllables, for_each_syllable, insert_dotted_circles};
use super::vowel_constraints;
use crate::buffer::{Buffer, IndicPosEntry, Mask, SoaColumns, scratch};
use crate::font::ShapeFont;
use crate::layout::GSUB;
use crate::layout::map::{Map, flags};
use crate::layout::would::{WouldApply, lookup_would_substitute};
use crate::normalize::NormalizeContext;
use crate::plan::{NormalizationMode, Planner, ShapePlan, ShaperData, ShaperFuncs, ZeroWidthMarks};
use crate::tables::INDIC_MACHINE;
use crate::tables::indic::indic_categories;

/// The categories of the Indic machine (`indic_syllable_machine_ex_*`,
/// `I_Cat`), in `shaper_category`.
#[allow(dead_code)] // Not every category is named in the code.
pub(crate) mod cat {
    pub(crate) const X: u8 = 0;
    pub(crate) const C: u8 = 1;
    pub(crate) const V: u8 = 2;
    pub(crate) const N: u8 = 3;
    pub(crate) const H: u8 = 4;
    pub(crate) const ZWNJ: u8 = 5;
    pub(crate) const ZWJ: u8 = 6;
    pub(crate) const M: u8 = 7;
    pub(crate) const SM: u8 = 8;
    pub(crate) const A: u8 = 9;
    pub(crate) const VD: u8 = 9;
    pub(crate) const PLACEHOLDER: u8 = 10;
    pub(crate) const DOTTED_CIRCLE: u8 = 11;
    pub(crate) const RS: u8 = 12;
    pub(crate) const MPST: u8 = 13;
    pub(crate) const REPHA: u8 = 14;
    pub(crate) const RA: u8 = 15;
    pub(crate) const CM: u8 = 16;
    pub(crate) const SYMBOL: u8 = 17;
    pub(crate) const CS: u8 = 18;
    pub(crate) const SMPST: u8 = 57;
}

/// The visual positions in a syllable, left to right (`ot_position_t`),
/// in `shaper_position`.
#[allow(dead_code)] // Not every position is named in the code.
pub(crate) mod pos {
    pub(crate) const START: u8 = 0;
    pub(crate) const RA_TO_BECOME_REPH: u8 = 1;
    pub(crate) const PRE_M: u8 = 2;
    pub(crate) const PRE_C: u8 = 3;
    pub(crate) const BASE_C: u8 = 4;
    pub(crate) const AFTER_MAIN: u8 = 5;
    pub(crate) const ABOVE_C: u8 = 6;
    pub(crate) const BEFORE_SUB: u8 = 7;
    pub(crate) const BELOW_C: u8 = 8;
    pub(crate) const AFTER_SUB: u8 = 9;
    pub(crate) const BEFORE_POST: u8 = 10;
    pub(crate) const POST_C: u8 = 11;
    pub(crate) const AFTER_POST: u8 = 12;
    pub(crate) const SMVD: u8 = 13;
    pub(crate) const END: u8 = 14;
}

/// The syllable types of the Indic machine (`indic_syllable_type_t`).
mod syllable {
    pub(crate) const CONSONANT: u8 = 0;
    pub(crate) const VOWEL: u8 = 1;
    pub(crate) const STANDALONE: u8 = 2;
    pub(crate) const BROKEN: u8 = 4;
}

/// `FLAG_UNSAFE`: the bit of a value below 32, none otherwise.
pub(crate) fn flag(v: u8) -> u32 {
    1u32.checked_shl(u32::from(v)).unwrap_or(0)
}

/// `CONSONANT_FLAGS_INDIC`: vowels and placeholders count as consonants.
const CONSONANT_FLAGS: u32 = (1 << cat::C)
    | (1 << cat::CS)
    | (1 << cat::RA)
    | (1 << cat::CM)
    | (1 << cat::V)
    | (1 << cat::PLACEHOLDER)
    | (1 << cat::DOTTED_CIRCLE);
/// `JOINER_FLAGS`.
const JOINER_FLAGS: u32 = (1 << cat::ZWJ) | (1 << cat::ZWNJ);
const MATRA_FLAGS: u32 = (1 << cat::M) | (1 << cat::MPST);

/// `is_one_of`: never for a glyph that ligated.
fn is_one_of(soa: &SoaColumns, i: usize, flags: u32) -> bool {
    !soa.ligated_at(i) && flag(soa.shaper_category_at(i)) & flags != 0
}
fn is_consonant(soa: &SoaColumns, i: usize) -> bool {
    is_one_of(soa, i, CONSONANT_FLAGS)
}
fn is_joiner(soa: &SoaColumns, i: usize) -> bool {
    is_one_of(soa, i, JOINER_FLAGS)
}
fn is_halant(soa: &SoaColumns, i: usize) -> bool {
    is_one_of(soa, i, flag(cat::H))
}

/// `reph_mode_t`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum RephMode {
    /// Reph formed out of an initial Ra, H.
    Implicit,
    /// Reph formed out of an initial Ra, H, ZWJ.
    Explicit,
    /// An encoded repha character, to be reordered.
    LogRepha,
}

/// `blwf_mode_t`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum BlwfMode {
    /// `blwf` applies to pre-base and post-base consonants.
    PreAndPost,
    /// `blwf` applies to post-base consonants only.
    PostOnly,
}

/// `indic_config_t`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct IndicConfig {
    script: [u8; 4],
    has_old_spec: bool,
    virama: u32,
    /// `reph_position_t`, a [`pos`] value.
    reph_pos: u8,
    reph_mode: RephMode,
    blwf_mode: BlwfMode,
}

/// The first of `indic_configs`, for the other scripts.
const DEFAULT_CONFIG: IndicConfig = IndicConfig {
    script: [0; 4],
    has_old_spec: false,
    virama: 0,
    reph_pos: pos::BEFORE_POST,
    reph_mode: RephMode::Implicit,
    blwf_mode: BlwfMode::PreAndPost,
};

/// The rest of `indic_configs`.
const CONFIGS: [IndicConfig; 9] = {
    const fn c(
        script: &[u8; 4],
        has_old_spec: bool,
        virama: u32,
        reph_pos: u8,
        reph_mode: RephMode,
        blwf_mode: BlwfMode,
    ) -> IndicConfig {
        IndicConfig {
            script: *script,
            has_old_spec,
            virama,
            reph_pos,
            reph_mode,
            blwf_mode,
        }
    }
    use BlwfMode::{PostOnly, PreAndPost};
    use RephMode::{Explicit, Implicit, LogRepha};
    [
        c(
            b"Deva",
            true,
            0x094D,
            pos::BEFORE_POST,
            Implicit,
            PreAndPost,
        ),
        c(b"Beng", true, 0x09CD, pos::AFTER_SUB, Implicit, PreAndPost),
        c(b"Guru", true, 0x0A4D, pos::BEFORE_SUB, Implicit, PreAndPost),
        c(
            b"Gujr",
            true,
            0x0ACD,
            pos::BEFORE_POST,
            Implicit,
            PreAndPost,
        ),
        c(b"Orya", true, 0x0B4D, pos::AFTER_MAIN, Implicit, PreAndPost),
        c(b"Taml", true, 0x0BCD, pos::AFTER_POST, Implicit, PreAndPost),
        c(b"Telu", true, 0x0C4D, pos::AFTER_POST, Explicit, PostOnly),
        c(b"Knda", true, 0x0CCD, pos::AFTER_POST, Implicit, PostOnly),
        c(b"Mlym", true, 0x0D4D, pos::AFTER_MAIN, LogRepha, PreAndPost),
    ]
};

/// `indic_features`: the basic features, applied one at a time after
/// the initial reordering, then the others, applied together after the
/// final reordering; all per syllable.
const FEATURES: [([u8; 4], u32); 17] = {
    const G: u32 = flags::GLOBAL_MANUAL_JOINERS | flags::PER_SYLLABLE;
    const M: u32 = flags::MANUAL_JOINERS | flags::PER_SYLLABLE;
    [
        (*b"nukt", G),
        (*b"akhn", G),
        (*b"rphf", M),
        (*b"rkrf", G),
        (*b"pref", M),
        (*b"blwf", M),
        (*b"abvf", M),
        (*b"half", M),
        (*b"pstf", M),
        (*b"vatu", G),
        (*b"cjct", G),
        (*b"init", M),
        (*b"pres", G),
        (*b"abvs", G),
        (*b"blws", G),
        (*b"psts", G),
        (*b"haln", G),
    ]
};

/// Indices into [`FEATURES`] and [`IndicPlan::mask_array`].
const RPHF: usize = 2;
const PREF: usize = 4;
const BLWF: usize = 5;
const ABVF: usize = 6;
const HALF: usize = 7;
const PSTF: usize = 8;
const INIT: usize = 11;
/// `INDIC_BASIC_FEATURES`.
const BASIC_FEATURES: usize = INIT;

/// `hb_indic_would_substitute_feature_t`: the lookups of a feature's
/// `GSUB` stage, asked whether they would substitute a glyph sequence.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct WouldSubstituteFeature {
    lookups: Vec<u16>,
    zero_context: bool,
}

impl WouldSubstituteFeature {
    /// `init`: the lookups of the stage of `tag`.
    pub(crate) fn new(map: &Map, tag: Tag, zero_context: bool) -> WouldSubstituteFeature {
        WouldSubstituteFeature {
            lookups: map
                .stage_lookups(GSUB, map.feature_stage(GSUB, tag))
                .iter()
                .map(|l| l.index)
                .collect(),
            zero_context,
        }
    }

    /// Whether any lookup in `self` may match at least one glyph currently in `buffer.digest`.
    pub(crate) fn may_intersect(
        &self,
        layout: &crate::layout::Layout<'_>,
        buffer: &Buffer,
    ) -> bool {
        if self.lookups.is_empty() || !buffer.successful {
            return false;
        }
        let lc = buffer
            .lazy_cache
            .as_deref()
            .filter(|lc| lc.layout_serial() == layout.font_serial);
        self.lookups.iter().any(|&l| {
            let idx = usize::from(l);
            if let Some(accel) = layout.gsub.lookup(idx) {
                accel.digest.may_intersect(&buffer.digest)
            } else if let Some(entry) = lc.and_then(|lc| lc.gsub.get(idx).and_then(Option::as_ref))
            {
                entry.digest.may_intersect(&buffer.digest)
            } else {
                true
            }
        })
    }

    /// `would_substitute`, the work charged to `buffer`.
    pub(crate) fn would_substitute(
        &self,
        layout: &crate::layout::Layout<'_>,
        glyphs: &[u32],
        buffer: &mut Buffer,
    ) -> bool {
        if !buffer.successful {
            return false;
        }
        self.lookups.iter().any(|&l| {
            let mut c = WouldApply {
                glyphs,
                zero_context: self.zero_context,
                buffer: Some(&mut *buffer),
                layout_serial: layout.font_serial,
            };
            lookup_would_substitute(&layout.gsub, l, &mut c)
        })
    }
}

/// `indic_shape_plan_t`, with the virama glyph found when the plan is
/// made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IndicPlan {
    config: IndicConfig,
    is_old_spec: bool,
    /// The glyph of the script's virama; 0 for none.
    virama_glyph: u32,
    rphf: WouldSubstituteFeature,
    pref: WouldSubstituteFeature,
    blwf: WouldSubstituteFeature,
    pstf: WouldSubstituteFeature,
    vatu: WouldSubstituteFeature,
    /// Stable hash of positioning-relevant plan state for `LazyLayoutCache::indic_pos`.
    pos_sig: u64,
    /// The masks of [`FEATURES`]; 0 for the global ones.
    mask_array: [Mask; 17],
}

fn fnv1a_step(mut h: u64, v: u64) -> u64 {
    h ^= v;
    h.wrapping_mul(0x100_0000_01B3)
}

fn hash_would_feat(mut h: u64, f: &WouldSubstituteFeature) -> u64 {
    h = fnv1a_step(h, u64::from(f.zero_context));
    h = fnv1a_step(h, f.lookups.len() as u64);
    for &idx in &f.lookups {
        h = fnv1a_step(h, u64::from(idx));
    }
    h
}

impl IndicPlan {
    fn mask(&self, i: usize) -> Mask {
        self.mask_array.get(i).copied().unwrap_or(0)
    }

    fn has_consonant_positions(&self) -> bool {
        self.virama_glyph != 0
            && (!self.blwf.lookups.is_empty()
                || !self.vatu.lookups.is_empty()
                || !self.pstf.lookups.is_empty()
                || !self.pref.lookups.is_empty())
    }
}

/// `collect_features_indic`.
fn collect_features(planner: &mut Planner<'_, '_>) {
    let map = &mut planner.map;
    map.add_gsub_pause_pure(Some(setup_syllables));
    map.enable_feature(Tag(*b"locl"), flags::PER_SYLLABLE, 1);
    map.enable_feature(Tag(*b"ccmp"), flags::PER_SYLLABLE, 1);
    map.add_gsub_pause(Some(initial_reordering));
    let req = map.gsub_required_tag();
    for (tag, f) in FEATURES.iter().take(BASIC_FEATURES) {
        let t = Tag(*tag);
        map.add_feature(t, *f, 1);
        if map.has_feature(t) || req == Some(t) {
            map.add_gsub_pause(None);
        }
    }
    map.add_gsub_pause(Some(final_reordering));
    for (tag, f) in FEATURES.iter().skip(BASIC_FEATURES) {
        map.add_feature(Tag(*tag), *f, 1);
    }
}

/// `override_features_indic`.
fn override_features(planner: &mut Planner<'_, '_>) {
    planner.map.disable_feature(Tag(*b"liga"));
    planner.map.add_gsub_pause_pure(Some(clear_syllables));
}

/// `data_create_indic`, with the virama glyph looked up in `font`.
pub(crate) fn plan_data(plan: &ShapePlan<'_>, font: &Font<'_>) -> IndicPlan {
    let script = plan.props.script.map(|s| s.tag());
    let config = CONFIGS
        .iter()
        .find(|c| Some(c.script) == script)
        .copied()
        .unwrap_or(DEFAULT_CONFIG);
    let chosen = plan.map.chosen_script[GSUB].map_or(0, Tag::to_u32);
    let is_old_spec = config.has_old_spec && chosen & 0xFF != u32::from(b'2');
    // Zero-context matching for the new specifications, except
    // Malayalam's (HarfBuzz's heuristic after Windows).
    let zero_context = !is_old_spec && script != Some(*b"Mlym");
    let feature = |tag: &[u8; 4]| WouldSubstituteFeature::new(&plan.map, Tag(*tag), zero_context);
    let mut mask_array = [0; 17];
    for (m, (tag, f)) in mask_array.iter_mut().zip(FEATURES) {
        *m = if f & flags::GLOBAL != 0 {
            0
        } else {
            plan.map.one_mask(Tag(tag))
        };
    }
    let virama_glyph = if config.virama == 0 {
        0
    } else {
        font.nominal_glyph_raw(config.virama).map_or(0, |g| g.0)
    };
    let rphf = feature(b"rphf");
    let pref = feature(b"pref");
    let blwf = feature(b"blwf");
    let pstf = feature(b"pstf");
    let vatu = feature(b"vatu");
    let mut pos_sig = 0xCBF2_9CE4_8422_2325u64;
    pos_sig = fnv1a_step(pos_sig, u64::from(u32::from_be_bytes(config.script)));
    pos_sig = fnv1a_step(pos_sig, u64::from(virama_glyph));
    pos_sig = hash_would_feat(pos_sig, &blwf);
    pos_sig = hash_would_feat(pos_sig, &vatu);
    pos_sig = hash_would_feat(pos_sig, &pstf);
    pos_sig = hash_would_feat(pos_sig, &pref);
    if pos_sig == 0 {
        pos_sig = 1;
    }
    IndicPlan {
        config,
        is_old_spec,
        virama_glyph,
        rphf,
        pref,
        blwf,
        pstf,
        vatu,
        pos_sig,
        mask_array,
    }
}

fn data_create(plan: &ShapePlan<'_>, font: &Font<'_>) -> ShaperData {
    ShaperData::Indic(plan_data(plan, font))
}

fn indic_plan<'p>(plan: &'p ShapePlan<'_>) -> Option<&'p IndicPlan> {
    match &plan.data {
        ShaperData::Indic(ip) => Some(ip),
        _ => None,
    }
}

fn script_is(plan: &ShapePlan<'_>, tag: &[u8; 4]) -> bool {
    plan.props.script.is_some_and(|s| s.tag() == *tag)
}

/// `consonant_position_from_face`: below-base, post-base or base, by
/// what the font's `blwf`, `vatu`, `pstf` and `pref` would form from
/// the consonant with a virama, in either order.
fn consonant_position_from_face(
    ip: &IndicPlan,
    layout: &crate::layout::Layout<'_>,
    consonant: u32,
    virama: u32,
    buffer: &mut Buffer,
) -> u8 {
    let glyphs = [virama, consonant, virama];
    let (a, b) = (
        glyphs.get(..2).unwrap_or(&[]),
        glyphs.get(1..).unwrap_or(&[]),
    );
    let mut either = |f: &WouldSubstituteFeature| {
        f.would_substitute(layout, a, buffer) || f.would_substitute(layout, b, buffer)
    };
    if either(&ip.blwf) || either(&ip.vatu) {
        pos::BELOW_C
    } else if either(&ip.pstf) || either(&ip.pref) {
        pos::POST_C
    } else {
        pos::BASE_C
    }
}

/// `setup_masks_indic`: the category and position of each character.
fn setup_masks(_: &ShapePlan<'_>, buffer: &mut Buffer, _: &ShapeFont<'_, '_, '_, '_, '_>) {
    let mut trigger = false;
    let len = buffer.len;
    if let (Some(cps), Some(colds)) = (
        buffer.soa.codepoints.get(..len),
        buffer.soa.cold.get_mut(..len),
    ) {
        for (&cp, cold) in cps.iter().zip(colds.iter_mut()) {
            let [category, position] = indic_categories(cp).to_le_bytes();
            cold.shaper_category = category;
            cold.shaper_position = position;
            trigger |= matches!(
                category,
                cat::H | cat::REPHA | cat::CM | cat::CS | cat::ZWJ | cat::ZWNJ
            ) || position == pos::PRE_M;
        }
    }
    if trigger {
        buffer.scratch_flags |= scratch::SHAPER0;
    }
}

/// `setup_syllables_indic`.
fn setup_syllables(
    _: &ShapePlan<'_>,
    _: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
) -> bool {
    super::syllabic::find_syllables_from_cold(buffer, &INDIC_MACHINE, syllable::BROKEN, true);
    false
}

/// Resolves a base consonant's position via `lazy_cache.indic_pos` or
/// `consonant_position_from_face`.
#[inline(always)]
fn resolve_consonant_pos(
    plan: &ShapePlan<'_>,
    ip: &IndicPlan,
    buffer: &mut Buffer,
    consonant: u32,
    virama: u32,
    has_cache: bool,
    has_indic_pos: &mut bool,
) -> u8 {
    let sig = ip.pos_sig;
    let idx = ((consonant ^ virama) as usize) & 63;
    let cached = if *has_indic_pos {
        buffer.lazy_cache.as_deref().and_then(|lc| {
            let entry = lc.indic_pos.as_deref()?.get(idx)?;
            (entry.plan_sig == sig && entry.virama == virama && entry.consonant == consonant)
                .then_some((entry.pos, entry.ops_cost))
        })
    } else {
        None
    };
    if let Some((pos, ops_cost)) = cached
        && buffer.max_ops >= ops_cost
    {
        buffer.max_ops = buffer.max_ops.saturating_sub(ops_cost);
        return pos;
    }
    let before_ops = buffer.max_ops;
    let p = consonant_position_from_face(ip, &plan.layout, consonant, virama, buffer);
    let ops_cost = before_ops.saturating_sub(buffer.max_ops);
    if buffer.successful
        && has_cache
        && let Some(lc) = buffer.lazy_cache.as_deref_mut()
    {
        let table = lc.indic_pos.get_or_insert_with(|| {
            *has_indic_pos = true;
            Box::new([IndicPosEntry::default(); 64])
        });
        if let Some(entry) = table.get_mut(idx) {
            *entry = IndicPosEntry {
                plan_sig: sig,
                virama,
                consonant,
                pos: p,
                ops_cost,
            };
        }
    }
    p
}

/// `update_consonant_positions_indic` over `start..end`.
#[inline(never)]
fn update_consonant_positions_range(
    plan: &ShapePlan<'_>,
    ip: &IndicPlan,
    buffer: &mut Buffer,
    start: usize,
    end: usize,
) {
    let virama = ip.virama_glyph;
    if virama == 0 || start >= end {
        return;
    }
    let font_serial = plan.layout.font_serial;
    let sig = ip.pos_sig;
    let use_known = end.wrapping_sub(start) > 8;
    let mut known = [None::<(u32, u8)>; 32];
    let mut resume = start;
    let mut has_cache = false;
    let mut has_indic_pos = false;
    if let Some(lc) = buffer.lazy_cache.as_deref()
        && lc.layout_serial() == font_serial
    {
        has_cache = true;
        if let Some(table) = lc.indic_pos.as_deref() {
            has_indic_pos = true;
            if let (Some(cps), Some(colds)) = (
                buffer.soa.codepoints.get(start..end),
                buffer.soa.cold.get_mut(start..end),
            ) {
                let max_ops = &mut buffer.max_ops;
                resume = end;
                for (rel, (&consonant, cold)) in cps.iter().zip(colds.iter_mut()).enumerate() {
                    if cold.shaper_position == pos::BASE_C {
                        if use_known
                            && let Some(Some((glyph, p))) = known.get((consonant & 31) as usize)
                            && *glyph == consonant
                        {
                            cold.shaper_position = *p;
                            continue;
                        }
                        let idx = ((consonant ^ virama) as usize) & 63;
                        if let Some(entry) = table.get(idx)
                            && entry.plan_sig == sig
                            && entry.virama == virama
                            && entry.consonant == consonant
                            && *max_ops >= entry.ops_cost
                        {
                            *max_ops = max_ops.saturating_sub(entry.ops_cost);
                            cold.shaper_position = entry.pos;
                            if use_known
                                && let Some(slot) = known.get_mut((consonant & 31) as usize)
                            {
                                *slot = Some((consonant, entry.pos));
                            }
                        } else {
                            resume = start.wrapping_add(rel);
                            break;
                        }
                    }
                }
            }
        }
    }
    if resume >= end {
        return;
    }
    // The answers for the consonants met last, by glyph.
    for i in resume..end {
        if buffer.soa.shaper_position_at(i) == pos::BASE_C {
            let consonant = buffer.soa.codepoint_at(i);
            let p = match known.get_mut((consonant & 31) as usize) {
                Some(Some((glyph, p))) if *glyph == consonant => *p,
                slot => {
                    let p = resolve_consonant_pos(
                        plan,
                        ip,
                        buffer,
                        consonant,
                        virama,
                        has_cache,
                        &mut has_indic_pos,
                    );
                    if let Some(slot) = slot {
                        *slot = Some((consonant, p));
                    }
                    p
                }
            };
            buffer.soa.set_shaper_position_at(i, p);
        }
    }
}

/// Moves item `from` to `to`, shifting the items between by one
/// (HarfBuzz's `memmove` with a saved item).
fn move_item(buffer: &mut Buffer, from: usize, to: usize) {
    if from < to {
        buffer.soa.rotate_left(from, to.wrapping_add(1), 1);
    } else if to < from {
        buffer.soa.rotate_right(to, from.wrapping_add(1), 1);
    }
}

/// `initial_reordering_consonant_syllable`: also for vowel syllables,
/// standalone clusters and broken clusters with their dotted circle.
fn initial_reordering_consonant_syllable(
    plan: &ShapePlan<'_>,
    ip: &IndicPlan,
    buffer: &mut Buffer,
    start: usize,
    end: usize,
) {
    if end <= start {
        return;
    }
    if end.wrapping_sub(start) == 1 {
        let c = buffer.soa.shaper_category_at(start);
        if c != cat::REPHA {
            if let Some(cold) = buffer.soa.cold.get_mut(start) {
                if (flag(c) & CONSONANT_FLAGS) != 0 {
                    cold.shaper_position = pos::BASE_C;
                    return;
                }
                if flag(c)
                    & (JOINER_FLAGS | flag(cat::N) | flag(cat::RS) | flag(cat::CM) | flag(cat::H))
                    != 0
                {
                    cold.shaper_position = pos::START;
                } else {
                    cold.shaper_position = cold.shaper_position.min(pos::PRE_C);
                }
            }
            let mut pre = ip.mask(HALF);
            if !ip.is_old_spec && ip.config.blwf_mode == BlwfMode::PreAndPost {
                pre |= ip.mask(BLWF);
            }
            if let Some(m) = buffer.soa.masks.get_mut(start) {
                *m |= pre;
            }
            return;
        }
    }

    let has_trigger = buffer.scratch_flags & scratch::SHAPER0 != 0;
    let layout = &plan.layout;
    let category = |b: &Buffer, i: usize| b.soa.shaper_category_at(i);

    // For compatibility with legacy usage in Kannada, Ra, H, ZWJ must
    // behave like Ra, ZWJ, H.
    if has_trigger
        && script_is(plan, b"Knda")
        && start.wrapping_add(3) <= end
        && is_one_of(&buffer.soa, start, flag(cat::RA))
        && is_one_of(&buffer.soa, start.wrapping_add(1), flag(cat::H))
        && is_one_of(&buffer.soa, start.wrapping_add(2), flag(cat::ZWJ))
    {
        buffer.merge_clusters(start.wrapping_add(1), start.wrapping_add(3));
        buffer
            .soa
            .swap_items(start.wrapping_add(1), start.wrapping_add(2));
    }

    // 1. Find the base consonant.
    let mut base = end;
    let mut has_reph = false;
    let mut limit = start;
    let mode = ip.config.reph_mode;
    if has_trigger
        && ip.mask(RPHF) != 0
        && start.wrapping_add(3) <= end
        && ((mode == RephMode::Implicit && !is_joiner(&buffer.soa, start.wrapping_add(2)))
            || (mode == RephMode::Explicit && category(buffer, start.wrapping_add(2)) == cat::ZWJ))
    {
        // See whether it matches the `rphf` feature.
        let glyphs = [
            buffer.soa.codepoint_at(start),
            buffer.soa.codepoint_at(start.wrapping_add(1)),
            if mode == RephMode::Explicit {
                buffer.soa.codepoint_at(start.wrapping_add(2))
            } else {
                0
            },
        ];
        if ip
            .rphf
            .would_substitute(layout, glyphs.get(..2).unwrap_or(&[]), buffer)
            || (mode == RephMode::Explicit && ip.rphf.would_substitute(layout, &glyphs, buffer))
        {
            limit = limit.wrapping_add(2);
            while limit < end && is_joiner(&buffer.soa, limit) {
                limit = limit.wrapping_add(1);
            }
            base = start;
            has_reph = true;
        }
    } else if has_trigger && mode == RephMode::LogRepha && category(buffer, start) == cat::REPHA {
        limit = limit.wrapping_add(1);
        while limit < end && is_joiner(&buffer.soa, limit) {
            limit = limit.wrapping_add(1);
        }
        base = start;
        has_reph = true;
    }

    let mut skip_back_scan = false;
    if ip.has_consonant_positions() {
        let mut cons = 0usize;
        let mut last_cons = None;
        let mut any_halant_zwj = false;
        let colds = buffer.soa.cold.get(start..end).unwrap_or_default();
        let rel_limit = limit.saturating_sub(start);
        for (rel_off, c) in colds
            .get(rel_limit..)
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let rel = rel_limit.wrapping_add(rel_off);
            if (flag(c.shaper_category) & CONSONANT_FLAGS) != 0 {
                cons = cons.wrapping_add(1);
                last_cons = Some(start.wrapping_add(rel));
            } else if c.shaper_category == cat::ZWJ
                && rel > 0
                && colds
                    .get(rel.wrapping_sub(1))
                    .is_some_and(|p| p.shaper_category == cat::H)
            {
                any_halant_zwj = true;
            }
        }
        if cons >= 2 || (has_reph && cons == 1 && any_halant_zwj) {
            update_consonant_positions_range(plan, ip, buffer, limit, end);
        } else if !any_halant_zwj && limit < end {
            if let Some(lc) = last_cons {
                base = lc;
            }
            skip_back_scan = true;
        }
    }

    if !skip_back_scan {
        // Starting from the end of the syllable, move backwards until a
        // consonant without a below-base or post-base form (post-base
        // forms have to follow below-base forms) is found, or the first
        // consonant.
        let colds = buffer.soa.cold.get(start..end).unwrap_or_default();
        let mut rel = colds.len();
        let mut seen_below = false;
        while rel > 0 {
            rel = rel.wrapping_sub(1);
            let Some(c) = colds.get(rel) else {
                break;
            };
            let sc = c.shaper_category;
            let sp = c.shaper_position;
            let i = start.wrapping_add(rel);
            if (flag(sc) & CONSONANT_FLAGS) != 0 {
                if sp != pos::BELOW_C && (sp != pos::POST_C || seen_below) {
                    base = i;
                    break;
                }
                if sp == pos::BELOW_C {
                    seen_below = true;
                }
                base = i;
            } else if rel > 0
                && sc == cat::ZWJ
                && colds
                    .get(rel.wrapping_sub(1))
                    .is_some_and(|p| p.shaper_category == cat::H)
            {
                // A ZWJ after a halant stops the search and asks for an
                // explicit half form.
                break;
            }
            if i <= limit {
                break;
            }
        }
    }

    // A Ra, H with no other consonant does not form a reph: the Ra is the
    // base.
    if has_reph && base == start && limit.wrapping_sub(base) <= 2 {
        has_reph = false;
    }

    // Reorder characters.
    for c in buffer.soa.cold.get_mut(start..base).unwrap_or_default() {
        c.shaper_position = c.shaper_position.min(pos::PRE_C);
    }
    if base < end {
        buffer.soa.set_shaper_position_at(base, pos::BASE_C);
    }
    if has_reph {
        buffer
            .soa
            .set_shaper_position_at(start, pos::RA_TO_BECOME_REPH);
    }

    // For the old specifications, move the first post-base halant after
    // the last consonant (not in Kannada when a halant follows the last
    // consonant already).
    if has_trigger && ip.is_old_spec {
        let disallow_double_halants = script_is(plan, b"Knda");
        if let Some(i) = (base.wrapping_add(1)..end).find(|&i| category(buffer, i) == cat::H) {
            let mut j = end.wrapping_sub(1);
            while j > i {
                if is_consonant(&buffer.soa, j)
                    || (disallow_double_halants && category(buffer, j) == cat::H)
                {
                    break;
                }
                j = j.wrapping_sub(1);
            }
            if category(buffer, j) != cat::H && j > i {
                move_item(buffer, i, j);
            }
        }
    }

    // Attach misc marks to the previous character to move with them, and
    // post-base consonants own anything before them since the last
    // consonant or matra.
    if let Some(colds) = buffer.soa.cold.get_mut(start..end) {
        let mut last_pos = pos::START;
        for i in 0..colds.len() {
            let Some(cur) = colds.get(i) else {
                break;
            };
            let c = cur.shaper_category;
            let sp = cur.shaper_position;
            if flag(c)
                & (JOINER_FLAGS | flag(cat::N) | flag(cat::RS) | flag(cat::CM) | flag(cat::H))
                != 0
            {
                let mut new_pos = last_pos;
                if c == cat::H && new_pos == pos::PRE_M {
                    // Uniscribe doesn't move the halant with a left matra.
                    if let Some(p) = colds
                        .get(..i)
                        .and_then(|prevs| {
                            prevs.iter().rev().find(|p| p.shaper_position != pos::PRE_M)
                        })
                        .map(|p| p.shaper_position)
                    {
                        new_pos = p;
                    }
                }
                if let Some(slot) = colds.get_mut(i) {
                    slot.shaper_position = new_pos;
                }
            } else if sp != pos::SMVD {
                if c == cat::MPST
                    && i > 0
                    && colds
                        .get(i.wrapping_sub(1))
                        .is_some_and(|prev| prev.shaper_category == cat::SM)
                    && let Some(prev_slot) = colds.get_mut(i.wrapping_sub(1))
                {
                    prev_slot.shaper_position = sp;
                }
                last_pos = sp;
            }
        }

        let rel_base = base.saturating_sub(start);
        let mut last = rel_base;
        for i in rel_base.wrapping_add(1)..colds.len() {
            let Some(cur) = colds.get(i) else {
                break;
            };
            let sc = cur.shaper_category;
            if (flag(sc) & CONSONANT_FLAGS) != 0 {
                let p = cur.shaper_position;
                for c in colds.get_mut(last.wrapping_add(1)..i).unwrap_or_default() {
                    if c.shaper_position < pos::SMVD {
                        c.shaper_position = p;
                    }
                }
                last = i;
            } else if flag(sc) & MATRA_FLAGS != 0 {
                last = i;
            }
        }
    }

    {
        let sorted = buffer
            .soa
            .cold
            .get(start..end)
            .is_some_and(|colds| colds.iter().is_sorted_by_key(|c| c.shaper_position));
        // Use `syllable` for the sort accounting for a while when sorting.
        let syllable = if !sorted {
            let syllable = buffer.soa.syllable_at(start);
            for (rel, slot) in buffer
                .soa
                .syllables
                .get_mut(start..end)
                .unwrap_or_default()
                .iter_mut()
                .enumerate()
            {
                *slot = u8::try_from(rel & 0xFF).unwrap_or(0);
            }
            buffer.soa.sort_by_shaper_position(start, end);
            syllable
        } else {
            0
        };

        // Find the base again; also flip the left matra sequence.
        let mut first_left_matra = end;
        let mut last_left_matra = end;
        base = end;
        for (rel, cold) in buffer
            .soa
            .cold
            .get(start..end)
            .unwrap_or_default()
            .iter()
            .enumerate()
        {
            let i = start.wrapping_add(rel);
            let p = cold.shaper_position;
            if p == pos::BASE_C {
                base = i;
                break;
            } else if p == pos::PRE_M {
                if first_left_matra == end {
                    first_left_matra = i;
                }
                last_left_matra = i;
            }
        }
        if first_left_matra < last_left_matra {
            buffer.reverse_range(first_left_matra, last_left_matra.wrapping_add(1));
            // Reverse back nuktas, etc.
            let mut i = first_left_matra;
            for j in first_left_matra..=last_left_matra {
                if flag(category(buffer, j)) & MATRA_FLAGS != 0 {
                    buffer.reverse_range(i, j.wrapping_add(1));
                    i = j.wrapping_add(1);
                }
            }
        }

        // Merge the clusters of what moved after the base; everything
        // after it with the old specifications.
        if ip.is_old_spec || end.wrapping_sub(start) > 127 {
            buffer.merge_clusters(base, end);
        } else if !sorted {
            for i in base..end {
                let syl = buffer.soa.syllable_at(i);
                if syl == 255 {
                    continue;
                }
                let mut min = i;
                let mut max = i;
                let mut j = start.wrapping_add(usize::from(syl));
                let mut steps = end.wrapping_sub(start);
                while j != i && steps > 0 {
                    min = min.min(j);
                    max = max.max(j);
                    let next = start.wrapping_add(usize::from(buffer.soa.syllable_at(j)));
                    buffer.soa.set_syllable_at(j, 255);
                    j = next;
                    steps = steps.wrapping_sub(1);
                }
                buffer.merge_clusters(base.max(min), max.wrapping_add(1));
            }
        }

        if !sorted {
            for slot in buffer.soa.syllables.get_mut(start..end).unwrap_or_default() {
                *slot = syllable;
            }
        }
    }

    // Set up the masks.
    if let (Some(colds), Some(masks)) = (
        buffer.soa.cold.get(start..end),
        buffer.soa.masks.get_mut(start..end),
    ) {
        let reph_n = colds
            .iter()
            .take_while(|c| c.shaper_position == pos::RA_TO_BECOME_REPH)
            .count();
        let rphf_mask = ip.mask(RPHF);
        for m in masks.get_mut(..reph_n).unwrap_or_default() {
            *m |= rphf_mask;
        }
        let mut pre = ip.mask(HALF);
        if !ip.is_old_spec && ip.config.blwf_mode == BlwfMode::PreAndPost {
            pre |= ip.mask(BLWF);
        }
        let rel_base = base.saturating_sub(start).min(masks.len());
        for m in masks.get_mut(..rel_base).unwrap_or_default() {
            *m |= pre;
        }
        let post = ip.mask(BLWF) | ip.mask(ABVF) | ip.mask(PSTF);
        for m in masks
            .get_mut(rel_base.wrapping_add(1)..)
            .unwrap_or_default()
        {
            *m |= post;
        }
    }

    if has_trigger && ip.is_old_spec && script_is(plan, b"Deva") {
        // The old specification's eyelash Ra: `blwf` also applies to a
        // Ra, H before the base unless a ZWJ follows (Ra, H, ZWJ asks for
        // the eyelash form).
        let mut i = start;
        while i.wrapping_add(1) < base {
            if category(buffer, i) == cat::RA
                && category(buffer, i.wrapping_add(1)) == cat::H
                && (i.wrapping_add(2) == base || category(buffer, i.wrapping_add(2)) != cat::ZWJ)
            {
                buffer.soa.or_mask_at(i, ip.mask(BLWF));
                buffer.soa.or_mask_at(i.wrapping_add(1), ip.mask(BLWF));
            }
            i = i.wrapping_add(1);
        }
    }

    // Find a halant, Ra sequence and mark it for pre-base reordering.
    let pref_len = 2usize;
    if has_trigger
        && ip.mask(PREF) != 0
        && base.wrapping_add(pref_len) < end
        && ip.pref.may_intersect(layout, buffer)
    {
        let mut i = base.wrapping_add(1);
        while i.wrapping_add(pref_len).wrapping_sub(1) < end {
            let glyphs = [
                buffer.soa.codepoint_at(i),
                buffer.soa.codepoint_at(i.wrapping_add(1)),
            ];
            if ip.pref.would_substitute(layout, &glyphs, buffer) {
                buffer.soa.or_mask_at(i, ip.mask(PREF));
                buffer.soa.or_mask_at(i.wrapping_add(1), ip.mask(PREF));
                break;
            }
            i = i.wrapping_add(1);
        }
    }

    // Apply the ZWJ and ZWNJ effects: a ZWNJ disables `half`.
    if has_trigger
        && let (Some(colds), Some(masks)) = (
            buffer.soa.cold.get(start..end),
            buffer.soa.masks.get_mut(start..end),
        )
    {
        let not_half = !ip.mask(HALF);
        for i in 1..colds.len() {
            if colds.get(i).is_some_and(|c| c.shaper_category == cat::ZWNJ) {
                let mut j = i;
                loop {
                    j = j.wrapping_sub(1);
                    if let Some(m) = masks.get_mut(j) {
                        *m &= not_half;
                    }
                    if j == 0
                        || colds
                            .get(j)
                            .is_some_and(|c| (flag(c.shaper_category) & CONSONANT_FLAGS) != 0)
                    {
                        break;
                    }
                }
            }
        }
    }
}

/// `initial_reordering_syllable_indic`.
fn initial_reordering_syllable(
    plan: &ShapePlan<'_>,
    ip: &IndicPlan,
    buffer: &mut Buffer,
    start: usize,
    end: usize,
) {
    match buffer.soa.syllable_at(start) & 0x0F {
        syllable::CONSONANT | syllable::VOWEL | syllable::STANDALONE | syllable::BROKEN => {
            initial_reordering_consonant_syllable(plan, ip, buffer, start, end);
        }
        _ => {}
    }
}

/// `initial_reordering_indic`.
fn initial_reordering(
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
) -> bool {
    let Some(ip) = indic_plan(plan) else {
        return false;
    };
    if buffer.scratch_flags & (scratch::SHAPER0 | scratch::HAS_BROKEN_SYLLABLE) == 0 {
        let virama_may_appear = ip.virama_glyph != 0 && buffer.digest.may_have(ip.virama_glyph);
        let post = ip.mask(BLWF) | ip.mask(ABVF) | ip.mask(PSTF);
        for_each_syllable(buffer, |b, start, end| {
            let ty = b.soa.syllable_at(start) & 0x0F;
            if !matches!(
                ty,
                syllable::CONSONANT | syllable::VOWEL | syllable::STANDALONE
            ) {
                return;
            }
            if end.wrapping_sub(start) == 1 && is_consonant(&b.soa, start) {
                if virama_may_appear {
                    b.soa.set_shaper_position_at(start, pos::BASE_C);
                }
                return;
            }
            if end.wrapping_sub(start) > 1 && is_consonant(&b.soa, start) {
                let mut prev_pos = pos::BASE_C;
                let mut simple = true;
                for i in start.wrapping_add(1)..end {
                    let c = b.soa.shaper_category_at(i);
                    let p = b.soa.shaper_position_at(i);
                    if is_consonant(&b.soa, i)
                        || matches!(c, cat::N | cat::RS | cat::MPST)
                        || p < prev_pos
                    {
                        simple = false;
                        break;
                    }
                    prev_pos = p;
                }
                if simple {
                    if virama_may_appear {
                        b.soa.set_shaper_position_at(start, pos::BASE_C);
                    }
                    if post != 0 {
                        for m in b
                            .soa
                            .masks
                            .get_mut(start.wrapping_add(1)..end)
                            .unwrap_or_default()
                        {
                            *m |= post;
                        }
                    }
                    return;
                }
            }
            initial_reordering_consonant_syllable(plan, ip, b, start, end);
        });
        return false;
    }
    let ret = insert_dotted_circles(
        font,
        buffer,
        syllable::BROKEN,
        cat::DOTTED_CIRCLE,
        Some(cat::REPHA),
        Some(pos::END),
    );
    for_each_syllable(buffer, |b, start, end| {
        initial_reordering_syllable(plan, ip, b, start, end);
    });
    ret
}

/// The step 2 of the reph positioning, also its step 5: after the first
/// explicit halant between the first post-reph consonant and the base,
/// and after a joiner that follows it.
fn reph_after_halant(buffer: &Buffer, start: usize, base: usize) -> Option<usize> {
    let mut p = start.wrapping_add(1);
    while p < base && !is_halant(&buffer.soa, p) {
        p = p.wrapping_add(1);
    }
    if p < base && is_halant(&buffer.soa, p) {
        if p.wrapping_add(1) < base && is_joiner(&buffer.soa, p.wrapping_add(1)) {
            p = p.wrapping_add(1);
        }
        Some(p)
    } else {
        None
    }
}

/// Where the reph moves to (steps 1 to 6 of the specification).
fn new_reph_position(
    ip: &IndicPlan,
    buffer: &Buffer,
    start: usize,
    end: usize,
    base: usize,
) -> usize {
    let reph_pos = ip.config.reph_pos;
    if reph_pos != pos::AFTER_POST {
        if let Some(p) = reph_after_halant(buffer, start, base) {
            return p;
        }
        // 3. After the main consonant.
        if reph_pos == pos::AFTER_MAIN {
            let mut p = base;
            while p.wrapping_add(1) < end
                && buffer.soa.shaper_position_at(p.wrapping_add(1)) <= pos::AFTER_MAIN
            {
                p = p.wrapping_add(1);
            }
            if p < end {
                return p;
            }
        }
        // 4. Before the post-base consonants.
        if reph_pos == pos::AFTER_SUB {
            let mut p = base;
            while p.wrapping_add(1) < end
                && flag(buffer.soa.shaper_position_at(p.wrapping_add(1)))
                    & (flag(pos::POST_C) | flag(pos::AFTER_POST) | flag(pos::SMVD))
                    == 0
            {
                p = p.wrapping_add(1);
            }
            if p < end {
                return p;
            }
        }
    }
    // 5. As step 2.
    if let Some(p) = reph_after_halant(buffer, start, base) {
        return p;
    }
    // 6. The end of the syllable, before the syllable modifiers and
    // Vedic signs, and before the halant of a matra, halant.
    let mut p = end.wrapping_sub(1);
    while p > start && buffer.soa.shaper_position_at(p) == pos::SMVD {
        p = p.wrapping_sub(1);
    }
    if is_halant(&buffer.soa, p) {
        let mut i = base.wrapping_add(1);
        while i < p {
            if flag(buffer.soa.shaper_category_at(i)) & MATRA_FLAGS != 0 {
                p = p.wrapping_sub(1);
            }
            i = i.wrapping_add(1);
        }
    }
    p
}

/// `final_reordering_syllable_indic`.
fn final_reordering_syllable(
    plan: &ShapePlan<'_>,
    ip: &IndicPlan,
    buffer: &mut Buffer,
    start: usize,
    end: usize,
) {
    let not_mlym_or_taml = !script_is(plan, b"Mlym") && !script_is(plan, b"Taml");

    // Recover the halant category of a virama glyph that a ligature or a
    // multiple substitution lost.
    let virama = ip.virama_glyph;
    if virama != 0 {
        for i in start..end {
            if buffer.soa.codepoint_at(i) == virama
                && buffer.soa.ligated_at(i)
                && buffer.soa.multiplied_at(i)
            {
                buffer.soa.set_shaper_category_at(i, cat::H);
                buffer.soa.clear_ligated_and_multiplied_at(i);
            }
        }
    }

    let mut try_pref = ip.mask(PREF) != 0;

    // Find the base again.
    let mut base = start;
    while base < end {
        if buffer.soa.shaper_position_at(base) >= pos::BASE_C {
            if try_pref
                && base.wrapping_add(1) < end
                && let Some(i) = (base.wrapping_add(1)..end)
                    .find(|&i| buffer.soa.mask_at(i) & ip.mask(PREF) != 0)
                && !(buffer.soa.substituted_at(i) && buffer.soa.ligated_and_didnt_multiply_at(i))
            {
                // A `pref` candidate that formed nothing: the base
                // is around here.
                base = i;
                while base < end && is_halant(&buffer.soa, base) {
                    base = base.wrapping_add(1);
                }
                if base < end {
                    buffer.soa.set_shaper_position_at(base, pos::BASE_C);
                }
                try_pref = false;
            }
            if try_pref && base == end {
                break;
            }
            // For Malayalam, skip over unformed below- (but not post-)
            // forms.
            if script_is(plan, b"Mlym") {
                let mut i = base.wrapping_add(1);
                while i < end {
                    while i < end && is_joiner(&buffer.soa, i) {
                        i = i.wrapping_add(1);
                    }
                    if i == end || !is_halant(&buffer.soa, i) {
                        break;
                    }
                    i = i.wrapping_add(1);
                    while i < end && is_joiner(&buffer.soa, i) {
                        i = i.wrapping_add(1);
                    }
                    if i < end
                        && is_consonant(&buffer.soa, i)
                        && buffer.soa.shaper_position_at(i) == pos::BELOW_C
                    {
                        base = i;
                        buffer.soa.set_shaper_position_at(base, pos::BASE_C);
                    }
                    i = i.wrapping_add(1);
                }
            }
            if start < base && buffer.soa.shaper_position_at(base) > pos::BASE_C {
                base = base.wrapping_sub(1);
            }
            break;
        }
        base = base.wrapping_add(1);
    }
    if base == end && start < base && is_one_of(&buffer.soa, base.wrapping_sub(1), flag(cat::ZWJ)) {
        base = base.wrapping_sub(1);
    }
    if base < end {
        while start < base && is_one_of(&buffer.soa, base, flag(cat::N) | flag(cat::H)) {
            base = base.wrapping_sub(1);
        }
    }

    // Reorder the matras: a pre-base matra moves after the last standalone
    // halant (not one followed by a ZWJ) before the main consonant.
    if start.wrapping_add(1) < end && start < base {
        // If the base was lost, before the last thing.
        let mut new_pos = if base == end {
            base.wrapping_sub(2)
        } else {
            base.wrapping_sub(1)
        };
        // Malayalam and Tamil have no half forms or explicit viramas;
        // the glyphs `half` forms are chillus or ligated explicit
        // viramas, and the matra goes after them.
        if not_mlym_or_taml {
            loop {
                while new_pos > start
                    && !is_one_of(&buffer.soa, new_pos, MATRA_FLAGS | flag(cat::H))
                {
                    new_pos = new_pos.wrapping_sub(1);
                }
                // Only a halant that does not belong to the matra.
                if is_halant(&buffer.soa, new_pos)
                    && buffer.soa.shaper_position_at(new_pos) != pos::PRE_M
                {
                    // A ZWJ after the halant: keep searching.
                    if new_pos.wrapping_add(1) < end
                        && buffer.soa.shaper_category_at(new_pos.wrapping_add(1)) == cat::ZWJ
                        && new_pos > start
                    {
                        new_pos = new_pos.wrapping_sub(1);
                        continue;
                    }
                } else {
                    new_pos = start;
                }
                break;
            }
        }

        if start < new_pos && buffer.soa.shaper_position_at(new_pos) != pos::PRE_M {
            // See whether there are matras to move.
            let mut i = new_pos;
            while i > start {
                if buffer.soa.shaper_position_at(i.wrapping_sub(1)) == pos::PRE_M {
                    let old_pos = i.wrapping_sub(1);
                    if old_pos < base && base <= new_pos {
                        base = base.wrapping_sub(1);
                    }
                    move_item(buffer, old_pos, new_pos);
                    // The merge is after the move on purpose.
                    buffer.merge_clusters(new_pos, end.min(base.wrapping_add(1)));
                    new_pos = new_pos.wrapping_sub(1);
                }
                i = i.wrapping_sub(1);
            }
        } else if let Some(i) =
            (start..base).find(|&i| buffer.soa.shaper_position_at(i) == pos::PRE_M)
        {
            buffer.merge_clusters(i, end.min(base.wrapping_add(1)));
        }
    }

    // Reorder the reph: a reph from Ra, H (or Ra, H, ZWJ) moves only if it
    // ligated, an encoded repha only if it did not.
    if start.wrapping_add(1) < end
        && buffer.soa.shaper_position_at(start) == pos::RA_TO_BECOME_REPH
        && ((buffer.soa.shaper_category_at(start) == cat::REPHA)
            ^ buffer.soa.ligated_and_didnt_multiply_at(start))
    {
        let new_reph_pos = new_reph_position(ip, buffer, start, end, base);
        buffer.merge_clusters(start, new_reph_pos.wrapping_add(1));
        move_item(buffer, start, new_reph_pos);
        if start < base && base <= new_reph_pos {
            base = base.wrapping_sub(1);
        }
    }

    // Reorder a pre-base-reordering consonant that `pref` formed: to the
    // position of a pre-base matra, or before the main consonant.
    if try_pref
        && base.wrapping_add(1) < end
        && let Some(i) =
            (base.wrapping_add(1)..end).find(|&i| buffer.soa.mask_at(i) & ip.mask(PREF) != 0)
        && buffer.soa.ligated_and_didnt_multiply_at(i)
    {
        let mut new_pos = base;
        if not_mlym_or_taml {
            while new_pos > start
                && !is_one_of(
                    &buffer.soa,
                    new_pos.wrapping_sub(1),
                    MATRA_FLAGS | flag(cat::H),
                )
            {
                new_pos = new_pos.wrapping_sub(1);
            }
        }
        if new_pos > start
            && is_halant(&buffer.soa, new_pos.wrapping_sub(1))
            && new_pos < end
            && is_joiner(&buffer.soa, new_pos)
        {
            new_pos = new_pos.wrapping_add(1);
        }
        let old_pos = i;
        buffer.merge_clusters(new_pos, old_pos.wrapping_add(1));
        move_item(buffer, old_pos, new_pos);
        // HarfBuzz moves the base along here, but nothing after reads it.
    }

    // Apply `init` to a left matra at the start of a word.
    if buffer.soa.shaper_position_at(start) == pos::PRE_M {
        let word_start = start == 0
            || !(1..=12).contains(&(buffer.soa.general_category_at(start.wrapping_sub(1)) as u8));
        if word_start {
            buffer.soa.or_mask_at(start, ip.mask(INIT));
        } else {
            buffer.unsafe_to_break(start.wrapping_sub(1), start.wrapping_add(1));
        }
    }
}

/// `final_reordering_indic`.
fn final_reordering(
    plan: &ShapePlan<'_>,
    _: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
) -> bool {
    if buffer.len == 0 {
        return false;
    }
    if let Some(ip) = indic_plan(plan) {
        if buffer.scratch_flags & scratch::SHAPER0 == 0
            && (ip.virama_glyph == 0 || !buffer.digest.may_have(ip.virama_glyph))
        {
            return false;
        }
        for_each_syllable(buffer, |b, start, end| {
            final_reordering_syllable(plan, ip, b, start, end);
        });
    }
    false
}

/// `decompose_indic`: some letters stay whole.
fn decompose(_: &NormalizeContext<'_, '_, '_, '_, '_, '_>, ab: u32) -> Option<(u32, u32)> {
    match ab {
        // DEVANAGARI LETTER RRA, BENGALI LETTER RRA and RHA, TAMIL
        // LETTER AU.
        0x0931 | 0x09DC | 0x09DD | 0x0B94 => None,
        _ => sofel_unicode::decompose(ab),
    }
}

/// `compose_indic`: split matras are not recomposed; BENGALI LETTER YYA
/// is, despite the composition exclusion.
fn compose(_: &NormalizeContext<'_, '_, '_, '_, '_, '_>, a: u32, b: u32) -> Option<u32> {
    if crate::unicode::is_mark_category(sofel_unicode::general_category(a)) {
        return None;
    }
    if a == 0x09AF && b == 0x09BC {
        return Some(0x09DF);
    }
    sofel_unicode::compose(a, b)
}

/// `_hb_ot_shaper_indic`.
pub(crate) static INDIC: ShaperFuncs = ShaperFuncs {
    collect_features: Some(collect_features),
    override_features: Some(override_features),
    data_create: Some(data_create),
    preprocess_text: Some(vowel_constraints::preprocess_text),
    postprocess_glyphs: None,
    decompose: Some(decompose),
    compose: Some(compose),
    setup_masks: Some(setup_masks),
    reorder_marks: None,
    gpos_tag: None,
    normalization_preference: NormalizationMode::ComposedDiacriticsNoShortCircuit,
    zero_width_marks: ZeroWidthMarks::None,
    fallback_position: false,
};
