//! The buffers (ADR 0020, 入力のバッファ, 出力, データ構造):
//! [`UnicodeBuffer`] goes into shaping, [`GlyphBuffer`] comes out, and
//! both wrap the working [`Buffer`] of HarfBuzz's `hb_buffer_t` so that
//! the memory is handed back and forth.
//!
//! An item of the working buffer is an [`Info`] with named fields
//! instead of HarfBuzz's `var1` and `var2` unions; positions are a
//! separate array of [`Pos`], which also hold the attachment chains of
//! `GPOS`. As in HarfBuzz, substitutions write to an output array that
//! is the input array itself until the output grows past the input
//! (`have_separate_output`).
//!
//! The arrays are [`Items`]: indexing past the end reads a zero item and
//! writes to a scratch item instead of panicking, as HarfBuzz's `Null`
//! and `Crap` objects do. Code paths that would index past the end are
//! bugs or exhausted limits; [`Buffer::successful`] is cleared where
//! HarfBuzz clears it.
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-buffer.hh`, `src/hb-buffer.cc`
//! and `src/hb-ot-layout.hh`, and HarfRust 0.15.0 `src/buffer.rs`, both
//! MIT; see THIRD_PARTY_NOTICES.md.

use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::ops::{Index, IndexMut};

use sofel_font::read::{
    GlyphId,
    layout::{ClassDef, Coverage},
};
use sofel_font::var::Instance;
use sofel_unicode::{GeneralCategory, Script};

use crate::digest::Digest;
use crate::direction::Direction;
use crate::glyph::{GlyphFlags, GlyphInfo, GlyphPosition};
use crate::layout::apply::ClassCache;
use crate::layout::chain_rules::PreparedChainRules;
use crate::layout::context_index;
use crate::layout::glyph_lookups::{Candidates, GlyphLookups};
use crate::layout::pair_cache::PairCache;
use crate::layout::pair_index::{self, ClassValues, CoverageBits, CoverageMap, PairIndex};
use crate::layout::rules::Rules;
use crate::layout::skip_links::SkipLinks;
use crate::layout::{Gdef, MarkSetPages};
use crate::normalize::NominalGlyphCache;
use crate::unicode;
use crate::utf::{self, Utf};

/// A mask of feature bits (`hb_mask_t`).
pub(crate) type Mask = u32;

/// Flags of a buffer (`hb_buffer_flags_t`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct BufferFlags(pub u32);

impl BufferFlags {
    /// No flags (`HB_BUFFER_FLAG_DEFAULT`).
    pub const DEFAULT: BufferFlags = BufferFlags(0);
    /// The text starts the paragraph (`HB_BUFFER_FLAG_BOT`): a mark at
    /// the start gets a dotted circle.
    pub const BOT: BufferFlags = BufferFlags(0x1);
    /// The text ends the paragraph (`HB_BUFFER_FLAG_EOT`).
    pub const EOT: BufferFlags = BufferFlags(0x2);
    /// Keep default-ignorable characters as glyphs
    /// (`HB_BUFFER_FLAG_PRESERVE_DEFAULT_IGNORABLES`).
    pub const PRESERVE_DEFAULT_IGNORABLES: BufferFlags = BufferFlags(0x4);
    /// Remove default-ignorable characters instead of showing them as
    /// the invisible glyph (`HB_BUFFER_FLAG_REMOVE_DEFAULT_IGNORABLES`).
    pub const REMOVE_DEFAULT_IGNORABLES: BufferFlags = BufferFlags(0x8);
    /// Never insert a dotted circle
    /// (`HB_BUFFER_FLAG_DO_NOT_INSERT_DOTTED_CIRCLE`).
    pub const DO_NOT_INSERT_DOTTED_CIRCLE: BufferFlags = BufferFlags(0x10);
    /// Set [`GlyphFlags::UNSAFE_TO_CONCAT`]
    /// (`HB_BUFFER_FLAG_PRODUCE_UNSAFE_TO_CONCAT`).
    pub const PRODUCE_UNSAFE_TO_CONCAT: BufferFlags = BufferFlags(0x40);
    /// Set [`GlyphFlags::SAFE_TO_INSERT_TATWEEL`]
    /// (`HB_BUFFER_FLAG_PRODUCE_SAFE_TO_INSERT_TATWEEL`).
    pub const PRODUCE_SAFE_TO_INSERT_TATWEEL: BufferFlags = BufferFlags(0x80);

    /// Whether every flag of `other` is set.
    pub const fn contains(self, other: BufferFlags) -> bool {
        self.0 & other.0 == other.0
    }
    /// The union.
    pub const fn union(self, other: BufferFlags) -> BufferFlags {
        BufferFlags(self.0 | other.0)
    }
}

/// How characters are grouped into clusters
/// (`hb_buffer_cluster_level_t`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ClusterLevel {
    /// Graphemes, with monotone cluster values
    /// (`HB_BUFFER_CLUSTER_LEVEL_MONOTONE_GRAPHEMES`, the default).
    #[default]
    MonotoneGraphemes,
    /// Characters, with marks merged into their base and monotone
    /// cluster values (`HB_BUFFER_CLUSTER_LEVEL_MONOTONE_CHARACTERS`).
    MonotoneCharacters,
    /// Characters, without merging (`HB_BUFFER_CLUSTER_LEVEL_CHARACTERS`).
    Characters,
    /// Graphemes, with cluster values that need not be monotone
    /// (`HB_BUFFER_CLUSTER_LEVEL_GRAPHEMES`).
    Graphemes,
}

#[allow(dead_code)] // Some items serve the shapers of ADR 0024.
impl ClusterLevel {
    /// `HB_BUFFER_CLUSTER_LEVEL_IS_MONOTONE`.
    pub(crate) fn is_monotone(self) -> bool {
        matches!(
            self,
            ClusterLevel::MonotoneGraphemes | ClusterLevel::MonotoneCharacters
        )
    }
    /// `HB_BUFFER_CLUSTER_LEVEL_IS_GRAPHEMES`.
    pub(crate) fn is_graphemes(self) -> bool {
        matches!(
            self,
            ClusterLevel::MonotoneGraphemes | ClusterLevel::Graphemes
        )
    }
    /// `HB_BUFFER_CLUSTER_LEVEL_IS_CHARACTERS`.
    pub(crate) fn is_characters(self) -> bool {
        !self.is_graphemes()
    }
}

/// The number of context characters kept on each side
/// (`hb_buffer_t::CONTEXT_LENGTH`).
pub(crate) const CONTEXT_LENGTH: usize = 5;
/// The replacement character for ill-formed text
/// (`HB_BUFFER_REPLACEMENT_CODEPOINT_DEFAULT`).
pub const REPLACEMENT_CHARACTER: u32 = 0xFFFD;

/// `HB_BUFFER_MAX_LEN_FACTOR`.
pub const MAX_LEN_FACTOR: usize = 256;
/// `HB_BUFFER_MAX_LEN_MIN`.
pub const MAX_LEN_MIN: usize = 65536;
/// `HB_BUFFER_MAX_LEN_DEFAULT`.
pub const MAX_LEN_DEFAULT: usize = 0x3FFF_FFFF;
/// `HB_BUFFER_MAX_OPS_FACTOR`.
pub const MAX_OPS_FACTOR: i32 = 4096;
/// `HB_BUFFER_MAX_OPS_MIN`.
pub const MAX_OPS_MIN: i32 = 65536;
/// `HB_BUFFER_MAX_OPS_DEFAULT`.
pub const MAX_OPS_DEFAULT: i32 = 0x1FFF_FFFF;

/// `unicode_props` bits (`hb_unicode_props_flags_t`).
pub(crate) mod uprops {
    pub(crate) const GEN_CAT: u16 = 0x001F;
    pub(crate) const IGNORABLE: u16 = 0x0020;
    pub(crate) const HIDDEN: u16 = 0x0040;
    pub(crate) const CONTINUATION: u16 = 0x0080;
    pub(crate) const CF_ZWJ: u16 = 0x0100;
    pub(crate) const CF_ZWNJ: u16 = 0x0200;
    pub(crate) const CF_VS: u16 = 0x0400;
}

/// `glyph_props` bits (`hb_ot_layout_glyph_props_flags_t`).
pub(crate) mod gprops {
    pub(crate) const BASE_GLYPH: u16 = 0x02;
    pub(crate) const LIGATURE: u16 = 0x04;
    pub(crate) const MARK: u16 = 0x08;
    #[allow(dead_code)]
    pub(crate) const CLASS_MASK: u16 = BASE_GLYPH | LIGATURE | MARK;
    pub(crate) const SUBSTITUTED: u16 = 0x10;
    pub(crate) const LIGATED: u16 = 0x20;
    pub(crate) const MULTIPLIED: u16 = 0x40;
    pub(crate) const PRESERVE: u16 = SUBSTITUTED | LIGATED | MULTIPLIED;
}

/// `scratch_flags` bits (`hb_buffer_scratch_flags_t`).
pub(crate) mod scratch {
    pub(crate) const HAS_FRACTION_SLASH: u32 = 0x0000_0001;
    pub(crate) const HAS_DEFAULT_IGNORABLES: u32 = 0x0000_0002;
    pub(crate) const HAS_SPACE_FALLBACK: u32 = 0x0000_0004;
    pub(crate) const HAS_GPOS_ATTACHMENT: u32 = 0x0000_0008;
    pub(crate) const HAS_CGJ: u32 = 0x0000_0010;
    pub(crate) const HAS_VARIATION_SELECTOR_FALLBACK: u32 = 0x0000_0040;
    pub(crate) const HAS_CONTINUATIONS: u32 = 0x0000_0080;
    #[allow(dead_code)] // Used by the shapers of ADR 0024 as they land.
    pub(crate) const HAS_BROKEN_SYLLABLE: u32 = 0x0000_0020;
    pub(crate) const HAS_MARKS: u32 = 0x0000_0100;
    pub(crate) const HAS_COMPOSABLE: u32 = 0x0000_0200;
    pub(crate) const HAS_HEBREW_COMPOSABLE: u32 = 0x0000_0400;
    pub(crate) const HAS_LIG_PROPS: u32 = 0x0000_0800;
    pub(crate) const HAS_GSUB_SKIP_DI: u32 = 0x0000_1000;
    /// The first flag a shaper may use (`HB_BUFFER_SCRATCH_FLAG_SHAPER0`).
    pub(crate) const SHAPER0: u32 = 0x0100_0000;
}

/// `IS_LIG_BASE` of `lig_props`.
pub(crate) const IS_LIG_BASE: u8 = 0x10;

/// An item of the working buffer: a character, later a glyph, with the
/// per-item state of the shaping steps (HarfBuzz's `hb_glyph_info_t`
/// with its `var1` and `var2` unions split into named fields).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Info {
    /// The character, and from the end of normalization on the glyph.
    pub(crate) codepoint: u32,
    /// The feature mask; the low bits are the [`GlyphFlags`].
    pub(crate) mask: Mask,
    /// The cluster value.
    pub(crate) cluster: u32,
    /// The glyph normalization chose (`normalizer_glyph_index`).
    pub(crate) glyph_index: u32,
    /// General category, ignorability, continuation and the combining
    /// class or format flags (`unicode_props`).
    pub(crate) unicode_props: u16,
    /// The GDEF class and substitution marks (`glyph_props`).
    pub(crate) glyph_props: u16,
    /// Ligature id and component (`lig_props`).
    pub(crate) lig_props: u8,
    /// The syllable serial of a shaper (`syllable`).
    pub(crate) syllable: u8,
    /// A shaper's character category (ADR 0024).
    pub(crate) shaper_category: u8,
    /// A shaper's character position (ADR 0024).
    pub(crate) shaper_position: u8,
    /// A shaper's per-item value besides the category and position: the
    /// Hangul jamo feature, the Arabic joining action (HarfBuzz's
    /// `ot_shaper_var_u8_auxiliary`).
    pub(crate) shaper_aux: u8,
}

/// The position of an item, with the attachment chain of `GPOS`
/// (HarfBuzz's `hb_glyph_position_t` with its `var`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Pos {
    pub(crate) x_advance: i32,
    pub(crate) y_advance: i32,
    pub(crate) x_offset: i32,
    pub(crate) y_offset: i32,
    /// The glyph this one attaches to, relative to it; 0 for none.
    pub(crate) attach_chain: i16,
    /// The attachment type (`ATTACH_TYPE_*` of `GPOS`).
    pub(crate) attach_type: u8,
}

#[allow(dead_code)] // Some items serve the shapers of ADR 0024.
impl Info {
    /// The general category (`_hb_glyph_info_get_general_category`).
    pub(crate) fn general_category(&self) -> GeneralCategory {
        let v = self.unicode_props & uprops::GEN_CAT;
        unicode::category_from_u8(u8::try_from(v).unwrap_or(2))
    }
    /// `_hb_glyph_info_set_general_category`: clears the top byte.
    pub(crate) fn set_general_category(&mut self, gc: GeneralCategory) {
        self.unicode_props = u16::from(gc as u8) | (self.unicode_props & (0xFF & !uprops::GEN_CAT));
    }
    /// `_hb_glyph_info_is_unicode_mark`.
    pub(crate) fn is_unicode_mark(&self) -> bool {
        unicode::is_mark_category(self.general_category())
    }
    /// `_hb_glyph_info_set_modified_combining_class`.
    pub(crate) fn set_modified_combining_class(&mut self, class: u8) {
        if !self.is_unicode_mark() {
            return;
        }
        self.unicode_props = (u16::from(class) << 8) | (self.unicode_props & 0xFF);
    }
    /// `_hb_glyph_info_get_modified_combining_class`.
    pub(crate) fn modified_combining_class(&self) -> u8 {
        if self.is_unicode_mark() {
            self.unicode_props.to_be_bytes()[0]
        } else {
            0
        }
    }
    /// `_hb_glyph_info_is_unicode_space`.
    pub(crate) fn is_unicode_space(&self) -> bool {
        self.general_category() == GeneralCategory::SpaceSeparator
    }
    /// `_hb_glyph_info_set_unicode_space_fallback_type`.
    pub(crate) fn set_space_fallback(&mut self, s: unicode::SpaceFallback) {
        if !self.is_unicode_space() {
            return;
        }
        self.unicode_props = (u16::from(s as u8) << 8) | (self.unicode_props & 0xFF);
    }
    /// `_hb_glyph_info_get_unicode_space_fallback_type`.
    pub(crate) fn space_fallback(&self) -> unicode::SpaceFallback {
        if self.is_unicode_space() {
            unicode::SpaceFallback::from_u8(self.unicode_props.to_be_bytes()[0])
        } else {
            unicode::SpaceFallback::NotSpace
        }
    }
    /// `_hb_glyph_info_is_variation_selector`.
    pub(crate) fn is_variation_selector(&self) -> bool {
        self.general_category() == GeneralCategory::Format
            && self.unicode_props & uprops::CF_VS != 0
    }
    /// `_hb_glyph_info_set_variation_selector`.
    pub(crate) fn set_variation_selector(&mut self, customize: bool) {
        if customize {
            self.set_general_category(GeneralCategory::Format);
            self.unicode_props |= uprops::CF_VS;
        } else {
            self.set_general_category(GeneralCategory::NonspacingMark);
        }
    }
    /// `_hb_glyph_info_is_default_ignorable`.
    pub(crate) fn is_default_ignorable(&self) -> bool {
        self.unicode_props & uprops::IGNORABLE != 0 && !self.substituted()
    }
    /// `_hb_glyph_info_clear_default_ignorable`.
    pub(crate) fn clear_default_ignorable(&mut self) {
        self.unicode_props &= !uprops::IGNORABLE;
    }
    /// `_hb_glyph_info_is_hidden`.
    pub(crate) fn is_hidden(&self) -> bool {
        self.unicode_props & uprops::HIDDEN != 0
    }
    /// `_hb_glyph_info_unhide`.
    pub(crate) fn unhide(&mut self) {
        self.unicode_props &= !uprops::HIDDEN;
    }
    /// `_hb_glyph_info_is_continuation`.
    pub(crate) fn is_continuation(&self) -> bool {
        self.unicode_props & uprops::CONTINUATION != 0
    }
    /// `_hb_glyph_info_clear_continuation`.
    pub(crate) fn clear_continuation(&mut self) {
        self.unicode_props &= !uprops::CONTINUATION;
    }
    /// `_hb_glyph_info_is_unicode_format`.
    pub(crate) fn is_unicode_format(&self) -> bool {
        self.general_category() == GeneralCategory::Format
    }
    /// `_hb_glyph_info_is_zwnj`.
    pub(crate) fn is_zwnj(&self) -> bool {
        self.is_unicode_format() && self.unicode_props & uprops::CF_ZWNJ != 0
    }
    /// `_hb_glyph_info_is_zwj`.
    pub(crate) fn is_zwj(&self) -> bool {
        self.is_unicode_format() && self.unicode_props & uprops::CF_ZWJ != 0
    }

    /// `_hb_glyph_info_set_lig_props_for_ligature`.
    pub(crate) fn set_lig_props_for_ligature(&mut self, lig_id: u8, num_comps: u8) {
        self.lig_props = (lig_id << 5) | IS_LIG_BASE | (num_comps & 0x0F);
    }
    /// `_hb_glyph_info_set_lig_props_for_mark`.
    pub(crate) fn set_lig_props_for_mark(&mut self, lig_id: u8, comp: u8) {
        self.lig_props = (lig_id << 5) | (comp & 0x0F);
    }
    /// `_hb_glyph_info_set_lig_props_for_component`.
    pub(crate) fn set_lig_props_for_component(&mut self, comp: u8) {
        self.set_lig_props_for_mark(0, comp);
    }
    /// `_hb_glyph_info_get_lig_id`.
    pub(crate) fn lig_id(&self) -> u8 {
        self.lig_props >> 5
    }
    /// `_hb_glyph_info_ligated_internal`.
    fn ligated_internal(&self) -> bool {
        self.lig_props & IS_LIG_BASE != 0
    }
    /// `_hb_glyph_info_get_lig_comp`.
    pub(crate) fn lig_comp(&self) -> u8 {
        if self.ligated_internal() {
            0
        } else {
            self.lig_props & 0x0F
        }
    }
    /// `_hb_glyph_info_get_lig_num_comps`.
    pub(crate) fn lig_num_comps(&self) -> u8 {
        if self.glyph_props & gprops::LIGATURE != 0 && self.ligated_internal() {
            self.lig_props & 0x0F
        } else {
            1
        }
    }
    /// `_hb_glyph_info_get_lig_num_comps_in_ligation`.
    pub(crate) fn lig_num_comps_in_ligation(&self) -> u8 {
        if self.multiplied() && self.lig_comp() != 0 {
            0
        } else {
            self.lig_num_comps()
        }
    }
    /// `_hb_glyph_info_is_base_glyph`.
    pub(crate) fn is_base_glyph(&self) -> bool {
        self.glyph_props & gprops::BASE_GLYPH != 0
    }
    /// `_hb_glyph_info_is_ligature`.
    pub(crate) fn is_ligature(&self) -> bool {
        self.glyph_props & gprops::LIGATURE != 0
    }
    /// `_hb_glyph_info_is_mark`.
    pub(crate) fn is_mark(&self) -> bool {
        self.glyph_props & gprops::MARK != 0
    }
    /// `_hb_glyph_info_substituted`.
    pub(crate) fn substituted(&self) -> bool {
        self.glyph_props & gprops::SUBSTITUTED != 0
    }
    /// `_hb_glyph_info_ligated`.
    pub(crate) fn ligated(&self) -> bool {
        self.glyph_props & gprops::LIGATED != 0
    }
    /// `_hb_glyph_info_multiplied`.
    pub(crate) fn multiplied(&self) -> bool {
        self.glyph_props & gprops::MULTIPLIED != 0
    }
    /// `_hb_glyph_info_ligated_and_didnt_multiply`.
    pub(crate) fn ligated_and_didnt_multiply(&self) -> bool {
        self.ligated() && !self.multiplied()
    }
    /// `_hb_glyph_info_clear_ligated_and_multiplied`.
    pub(crate) fn clear_ligated_and_multiplied(&mut self) {
        self.glyph_props &= !(gprops::LIGATED | gprops::MULTIPLIED);
    }
    /// `_hb_glyph_info_clear_substituted`.
    pub(crate) fn clear_substituted(&mut self) {
        self.glyph_props &= !gprops::SUBSTITUTED;
    }
}

/// A growable array that reads a zero item and writes to a scratch item
/// past its end instead of panicking (HarfBuzz's `Null` and `Crap`).
#[derive(Clone, Debug, Default)]
pub(crate) struct Items<T> {
    pub(crate) v: Vec<T>,
    null: T,
    crap: T,
}

impl<T: Copy + Default> Items<T> {
    pub(crate) fn new() -> Items<T> {
        Items {
            v: Vec::new(),
            null: T::default(),
            crap: T::default(),
        }
    }
    /// Items `start..end`, clamped to the array.
    pub(crate) fn range(&self, start: usize, end: usize) -> &[T] {
        let end = end.min(self.v.len());
        self.v.get(start.min(end)..end).unwrap_or_default()
    }
    /// Items `start..end`, clamped to the array.
    pub(crate) fn range_mut(&mut self, start: usize, end: usize) -> &mut [T] {
        let end = end.min(self.v.len());
        self.v.get_mut(start.min(end)..end).unwrap_or_default()
    }
}

impl<T> Index<usize> for Items<T> {
    type Output = T;
    fn index(&self, i: usize) -> &T {
        self.v.get(i).unwrap_or(&self.null)
    }
}

impl<T> IndexMut<usize> for Items<T> {
    fn index_mut(&mut self, i: usize) -> &mut T {
        match self.v.get_mut(i) {
            Some(x) => x,
            None => &mut self.crap,
        }
    }
}

/// Cold per-item fields split out of the hot `SoaColumns` arrays (ADR 0256).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct ColdInfo {
    /// The glyph normalization chose (`normalizer_glyph_index`).
    pub(crate) glyph_index: u32,
    /// Ligature id and component (`lig_props`).
    pub(crate) lig_props: u8,
    /// A shaper's character category (ADR 0024).
    pub(crate) shaper_category: u8,
    /// A shaper's character position (ADR 0024).
    pub(crate) shaper_position: u8,
    /// A shaper's per-item value besides the category and position.
    pub(crate) shaper_aux: u8,
}

/// The longest slice rotated in place item by item, and the most steps:
/// what reordering in a syllable needs, for less than a call to `memmove`.
const SHORT_ROTATION: (usize, usize) = (16, 2);

#[cfg(test)]
#[inline(always)]
fn rotate_right_1_short<T: Copy>(s: &mut [T]) {
    let Some(&last) = s.last() else { return };
    let mut carry = last;
    for item in s.iter_mut() {
        core::mem::swap(item, &mut carry);
    }
}

#[cfg(test)]
#[inline(always)]
fn rotate_right_2_short<T: Copy>(s: &mut [T]) {
    let n = s.len();
    let (Some(&a), Some(&b)) = (s.get(n.wrapping_sub(2)), s.get(n.wrapping_sub(1))) else {
        return;
    };
    let (mut c0, mut c1) = (a, b);
    for item in s.iter_mut() {
        core::mem::swap(item, &mut c0);
        core::mem::swap(&mut c0, &mut c1);
    }
}

#[inline(always)]
fn rotate_right_1_long<T: Copy>(s: &mut [T]) {
    let len = s.len();
    let Some(&last) = s.last() else { return };
    s.copy_within(..len.wrapping_sub(1), 1);
    if let Some(first) = s.first_mut() {
        *first = last;
    }
}

/// `<[T]>::rotate_right`, fast for a short slice.
#[cfg(test)]
#[inline]
fn rotate_right<T: Copy>(s: &mut [T], k: usize) {
    let len = s.len();
    if len <= 1 || k == 0 {
        return;
    }
    let k = if k < len {
        k
    } else {
        let Some(r) = k.checked_rem(len) else { return };
        r
    };
    if k == 0 {
        return;
    }
    if k == 1 {
        if len <= SHORT_ROTATION.0 {
            rotate_right_1_short(s);
        } else {
            rotate_right_1_long(s);
        }
        return;
    }
    if k == 2 && len <= SHORT_ROTATION.0 {
        rotate_right_2_short(s);
        return;
    }
    s.rotate_right(k);
}

/// `<[T]>::rotate_left`, fast for a short slice.
#[inline]
fn rotate_left<T: Copy>(s: &mut [T], k: usize) {
    if s.len() > SHORT_ROTATION.0 || k > SHORT_ROTATION.1 {
        s.rotate_left(k);
        return;
    }
    for _ in 0..k {
        let Some(&first) = s.first() else { return };
        let mut carry = first;
        for item in s.iter_mut().rev() {
            core::mem::swap(item, &mut carry);
        }
    }
}

/// Structure-of-Arrays working columns for the shaping buffer (ADR 0256).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub(crate) struct SoaColumns {
    pub(crate) codepoints: Vec<u32>,
    pub(crate) masks: Vec<u32>,
    pub(crate) glyph_props: Vec<u16>,
    pub(crate) unicode_props: Vec<u16>,
    pub(crate) syllables: Vec<u8>,
    pub(crate) clusters: Vec<u32>,
    pub(crate) cold: Vec<ColdInfo>,
    pub(crate) reordered: bool,
}

impl SoaColumns {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub(crate) fn len(&self) -> usize {
        self.codepoints.len()
    }

    /// Makes the columns hold at least `len` items.
    pub(crate) fn grow(&mut self, len: usize) {
        if self.codepoints.len() < len {
            self.resize(len);
        }
    }

    /// Empties items `start..end`, except for their characters and
    /// clusters.
    fn wipe(&mut self, start: usize, end: usize) {
        fn zero<T: Default + Copy>(v: &mut [T], start: usize, end: usize) {
            if let Some(v) = v.get_mut(start..end) {
                v.fill(T::default());
            }
        }
        zero(&mut self.masks, start, end);
        zero(&mut self.glyph_props, start, end);
        zero(&mut self.unicode_props, start, end);
        zero(&mut self.syllables, start, end);
        zero(&mut self.cold, start, end);
    }

    /// Empties only shaper-owned columns (`syllables`, `cold`) for items
    /// `start..end`.
    fn wipe_shaper(&mut self, start: usize, end: usize) {
        if let Some(v) = self.syllables.get_mut(start..end) {
            v.fill(0);
        }
        if let Some(v) = self.cold.get_mut(start..end) {
            v.fill(ColdInfo::default());
        }
    }

    pub(crate) fn resize(&mut self, new_len: usize) {
        self.codepoints.resize(new_len, 0);
        self.masks.resize(new_len, 0);
        self.glyph_props.resize(new_len, 0);
        self.unicode_props.resize(new_len, 0);
        self.syllables.resize(new_len, 0);
        self.clusters.resize(new_len, 0);
        self.cold.resize(new_len, ColdInfo::default());
    }

    #[inline]
    pub(crate) fn get_info(&self, i: usize) -> Info {
        let Some(&codepoint) = self.codepoints.get(i) else {
            return Info::default();
        };
        let cold = self.cold.get(i).copied().unwrap_or_default();
        Info {
            codepoint,
            mask: self.masks.get(i).copied().unwrap_or(0),
            cluster: self.clusters.get(i).copied().unwrap_or(0),
            glyph_index: cold.glyph_index,
            unicode_props: self.unicode_props.get(i).copied().unwrap_or(0),
            glyph_props: self.glyph_props.get(i).copied().unwrap_or(0),
            lig_props: cold.lig_props,
            syllable: self.syllables.get(i).copied().unwrap_or(0),
            shaper_category: cold.shaper_category,
            shaper_position: cold.shaper_position,
            shaper_aux: cold.shaper_aux,
        }
    }

    #[inline]
    pub(crate) fn set_info(&mut self, i: usize, info: Info) {
        let Some(cp) = self.codepoints.get_mut(i) else {
            return;
        };
        *cp = info.codepoint;
        if let Some(v) = self.masks.get_mut(i) {
            *v = info.mask;
        }
        if let Some(v) = self.clusters.get_mut(i) {
            *v = info.cluster;
        }
        if let Some(v) = self.unicode_props.get_mut(i) {
            *v = info.unicode_props;
        }
        if let Some(v) = self.glyph_props.get_mut(i) {
            *v = info.glyph_props;
        }
        if let Some(v) = self.syllables.get_mut(i) {
            *v = info.syllable;
        }
        if let Some(v) = self.cold.get_mut(i) {
            *v = ColdInfo {
                glyph_index: info.glyph_index,
                lig_props: info.lig_props,
                shaper_category: info.shaper_category,
                shaper_position: info.shaper_position,
                shaper_aux: info.shaper_aux,
            };
        }
    }

    #[inline]
    pub(crate) fn copy_item(&mut self, dst: usize, src: usize) {
        if dst == src {
            return;
        }
        fn copy_at<T: Copy>(v: &mut [T], dst: usize, src: usize) {
            if let Some(&val) = v.get(src)
                && let Some(slot) = v.get_mut(dst)
            {
                *slot = val;
            }
        }
        copy_at(&mut self.codepoints, dst, src);
        copy_at(&mut self.masks, dst, src);
        copy_at(&mut self.glyph_props, dst, src);
        copy_at(&mut self.unicode_props, dst, src);
        copy_at(&mut self.syllables, dst, src);
        copy_at(&mut self.clusters, dst, src);
        copy_at(&mut self.cold, dst, src);
    }

    #[inline]
    pub(crate) fn copy_item_from(&mut self, src: &SoaColumns, dst: usize, src_idx: usize) {
        #[inline]
        fn copy_at<T: Copy>(dst_v: &mut [T], src_v: &[T], dst: usize, src_idx: usize) {
            if let Some(&val) = src_v.get(src_idx)
                && let Some(slot) = dst_v.get_mut(dst)
            {
                *slot = val;
            }
        }
        copy_at(&mut self.codepoints, &src.codepoints, dst, src_idx);
        copy_at(&mut self.masks, &src.masks, dst, src_idx);
        copy_at(&mut self.glyph_props, &src.glyph_props, dst, src_idx);
        copy_at(&mut self.unicode_props, &src.unicode_props, dst, src_idx);
        copy_at(&mut self.syllables, &src.syllables, dst, src_idx);
        copy_at(&mut self.clusters, &src.clusters, dst, src_idx);
        copy_at(&mut self.cold, &src.cold, dst, src_idx);
    }

    pub(crate) fn copy_within(&mut self, src_start: usize, src_end: usize, dst: usize) {
        let len = self.codepoints.len();
        let end = src_end.min(len);
        if src_start >= end || dst.saturating_add(end.saturating_sub(src_start)) > len {
            return;
        }
        if dst == src_start {
            return;
        }
        let n = end.wrapping_sub(src_start);
        if n <= 4 {
            if dst < src_start {
                for i in 0..n {
                    self.copy_item(dst.wrapping_add(i), src_start.wrapping_add(i));
                }
            } else {
                let mut i = n;
                while i > 0 {
                    i = i.wrapping_sub(1);
                    self.copy_item(dst.wrapping_add(i), src_start.wrapping_add(i));
                }
            }
            return;
        }
        self.codepoints.copy_within(src_start..end, dst);
        self.masks.copy_within(src_start..end, dst);
        self.glyph_props.copy_within(src_start..end, dst);
        self.unicode_props.copy_within(src_start..end, dst);
        self.syllables.copy_within(src_start..end, dst);
        self.clusters.copy_within(src_start..end, dst);
        self.cold.copy_within(src_start..end, dst);
    }

    pub(crate) fn copy_from(
        &mut self,
        src: &SoaColumns,
        src_start: usize,
        dst_start: usize,
        n: usize,
    ) {
        let s_end = src_start.saturating_add(n).min(src.len());
        let avail = s_end.saturating_sub(src_start);
        let d_end = dst_start.saturating_add(avail).min(self.len());
        let k = d_end.saturating_sub(dst_start);
        if k == 0 {
            return;
        }
        if k == 1 {
            self.copy_item_from(src, dst_start, src_start);
            return;
        }
        fn copy_slice<T: Copy>(dst: &mut [T], d0: usize, src: &[T], s0: usize, k: usize) {
            if let (Some(d), Some(s)) = (
                dst.get_mut(d0..d0.saturating_add(k)),
                src.get(s0..s0.saturating_add(k)),
            ) {
                d.copy_from_slice(s);
            }
        }
        copy_slice(
            &mut self.codepoints,
            dst_start,
            &src.codepoints,
            src_start,
            k,
        );
        copy_slice(&mut self.masks, dst_start, &src.masks, src_start, k);
        copy_slice(
            &mut self.glyph_props,
            dst_start,
            &src.glyph_props,
            src_start,
            k,
        );
        copy_slice(
            &mut self.unicode_props,
            dst_start,
            &src.unicode_props,
            src_start,
            k,
        );
        copy_slice(&mut self.syllables, dst_start, &src.syllables, src_start, k);
        copy_slice(&mut self.clusters, dst_start, &src.clusters, src_start, k);
        copy_slice(&mut self.cold, dst_start, &src.cold, src_start, k);
    }

    pub(crate) fn clear_range(&mut self, start: usize, end: usize) {
        let end = end.min(self.len());
        if start >= end {
            return;
        }
        for v in [&mut self.codepoints, &mut self.masks, &mut self.clusters] {
            if let Some(s) = v.get_mut(start..end) {
                s.fill(0);
            }
        }
        for v in [&mut self.glyph_props, &mut self.unicode_props] {
            if let Some(s) = v.get_mut(start..end) {
                s.fill(0);
            }
        }
        if let Some(s) = self.syllables.get_mut(start..end) {
            s.fill(0);
        }
        if let Some(s) = self.cold.get_mut(start..end) {
            s.fill(ColdInfo::default());
        }
    }

    pub(crate) fn reverse_range(&mut self, start: usize, end: usize) {
        let end = end.min(self.len());
        if start >= end {
            return;
        }
        let len = end.wrapping_sub(start);
        if len <= 1 {
            return;
        }
        self.reordered = true;
        let (Some(cp), Some(mk), Some(cl), Some(gp), Some(up), Some(sy), Some(cd)) = (
            self.codepoints.get_mut(start..end),
            self.masks.get_mut(start..end),
            self.clusters.get_mut(start..end),
            self.glyph_props.get_mut(start..end),
            self.unicode_props.get_mut(start..end),
            self.syllables.get_mut(start..end),
            self.cold.get_mut(start..end),
        ) else {
            return;
        };
        if len <= 32 {
            let mut lo = 0usize;
            let mut hi = len.wrapping_sub(1);
            while lo < hi {
                cp.swap(lo, hi);
                mk.swap(lo, hi);
                cl.swap(lo, hi);
                gp.swap(lo, hi);
                up.swap(lo, hi);
                sy.swap(lo, hi);
                cd.swap(lo, hi);
                lo = lo.wrapping_add(1);
                hi = hi.wrapping_sub(1);
            }
            return;
        }
        cp.reverse();
        mk.reverse();
        cl.reverse();
        gp.reverse();
        up.reverse();
        sy.reverse();
        cd.reverse();
    }

    pub(crate) fn reverse_output(&mut self, len: usize) {
        let len = len.min(self.len());
        if len <= 1 {
            return;
        }
        self.reordered = true;
        let (Some(cp), Some(mk), Some(cl)) = (
            self.codepoints.get_mut(..len),
            self.masks.get_mut(..len),
            self.clusters.get_mut(..len),
        ) else {
            return;
        };
        if len <= 32 {
            let mut lo = 0usize;
            let mut hi = len.wrapping_sub(1);
            while lo < hi {
                cp.swap(lo, hi);
                mk.swap(lo, hi);
                cl.swap(lo, hi);
                lo = lo.wrapping_add(1);
                hi = hi.wrapping_sub(1);
            }
            return;
        }
        cp.reverse();
        mk.reverse();
        cl.reverse();
    }

    pub(crate) fn rotate_left(&mut self, start: usize, end: usize, k: usize) {
        let end = end.min(self.len());
        if start >= end || k == 0 {
            return;
        }
        let len = end.wrapping_sub(start);
        if len > 1 {
            self.reordered = true;
        }
        for v in [&mut self.codepoints, &mut self.masks, &mut self.clusters] {
            if let Some(s) = v.get_mut(start..end) {
                rotate_left(s, k);
            }
        }
        for v in [&mut self.glyph_props, &mut self.unicode_props] {
            if let Some(s) = v.get_mut(start..end) {
                rotate_left(s, k);
            }
        }
        if let Some(s) = self.syllables.get_mut(start..end) {
            rotate_left(s, k);
        }
        if let Some(s) = self.cold.get_mut(start..end) {
            rotate_left(s, k);
        }
    }

    pub(crate) fn rotate_right(&mut self, start: usize, end: usize, k: usize) {
        let end = end.min(self.len());
        if start >= end || k == 0 {
            return;
        }
        let len = end.wrapping_sub(start);
        if len <= 1 {
            return;
        }
        self.reordered = true;
        let k = if k < len {
            k
        } else {
            let Some(r) = k.checked_rem(len) else { return };
            r
        };
        if k == 0 {
            return;
        }
        let (Some(cp), Some(mk), Some(cl), Some(gp), Some(up), Some(sy), Some(cd)) = (
            self.codepoints.get_mut(start..end),
            self.masks.get_mut(start..end),
            self.clusters.get_mut(start..end),
            self.glyph_props.get_mut(start..end),
            self.unicode_props.get_mut(start..end),
            self.syllables.get_mut(start..end),
            self.cold.get_mut(start..end),
        ) else {
            return;
        };
        if k == 1 {
            if len <= SHORT_ROTATION.0 {
                if let (
                    Some(&l_cp),
                    Some(&l_mk),
                    Some(&l_cl),
                    Some(&l_gp),
                    Some(&l_up),
                    Some(&l_sy),
                    Some(&l_cd),
                ) = (
                    cp.last(),
                    mk.last(),
                    cl.last(),
                    gp.last(),
                    up.last(),
                    sy.last(),
                    cd.last(),
                ) {
                    let (mut c_cp, mut c_mk, mut c_cl, mut c_gp, mut c_up, mut c_sy, mut c_cd) =
                        (l_cp, l_mk, l_cl, l_gp, l_up, l_sy, l_cd);
                    for ((((((a, b), c), d), e), f), g) in cp
                        .iter_mut()
                        .zip(mk)
                        .zip(cl)
                        .zip(gp)
                        .zip(up)
                        .zip(sy)
                        .zip(cd)
                    {
                        core::mem::swap(a, &mut c_cp);
                        core::mem::swap(b, &mut c_mk);
                        core::mem::swap(c, &mut c_cl);
                        core::mem::swap(d, &mut c_gp);
                        core::mem::swap(e, &mut c_up);
                        core::mem::swap(f, &mut c_sy);
                        core::mem::swap(g, &mut c_cd);
                    }
                }
            } else {
                rotate_right_1_long(cp);
                rotate_right_1_long(mk);
                rotate_right_1_long(cl);
                rotate_right_1_long(gp);
                rotate_right_1_long(up);
                rotate_right_1_long(sy);
                rotate_right_1_long(cd);
            }
            return;
        }
        if k == 2 && len <= SHORT_ROTATION.0 {
            let n2 = len.wrapping_sub(2);
            let n1 = len.wrapping_sub(1);
            if let (
                Some(&a_cp),
                Some(&b_cp),
                Some(&a_mk),
                Some(&b_mk),
                Some(&a_cl),
                Some(&b_cl),
                Some(&a_gp),
                Some(&b_gp),
                Some(&a_up),
                Some(&b_up),
                Some(&a_sy),
                Some(&b_sy),
                Some(&a_cd),
                Some(&b_cd),
            ) = (
                cp.get(n2),
                cp.get(n1),
                mk.get(n2),
                mk.get(n1),
                cl.get(n2),
                cl.get(n1),
                gp.get(n2),
                gp.get(n1),
                up.get(n2),
                up.get(n1),
                sy.get(n2),
                sy.get(n1),
                cd.get(n2),
                cd.get(n1),
            ) {
                let (mut c0_cp, mut c1_cp) = (a_cp, b_cp);
                let (mut c0_mk, mut c1_mk) = (a_mk, b_mk);
                let (mut c0_cl, mut c1_cl) = (a_cl, b_cl);
                let (mut c0_gp, mut c1_gp) = (a_gp, b_gp);
                let (mut c0_up, mut c1_up) = (a_up, b_up);
                let (mut c0_sy, mut c1_sy) = (a_sy, b_sy);
                let (mut c0_cd, mut c1_cd) = (a_cd, b_cd);
                for ((((((a, b), c), d), e), f), g) in cp
                    .iter_mut()
                    .zip(mk)
                    .zip(cl)
                    .zip(gp)
                    .zip(up)
                    .zip(sy)
                    .zip(cd)
                {
                    core::mem::swap(a, &mut c0_cp);
                    core::mem::swap(&mut c0_cp, &mut c1_cp);
                    core::mem::swap(b, &mut c0_mk);
                    core::mem::swap(&mut c0_mk, &mut c1_mk);
                    core::mem::swap(c, &mut c0_cl);
                    core::mem::swap(&mut c0_cl, &mut c1_cl);
                    core::mem::swap(d, &mut c0_gp);
                    core::mem::swap(&mut c0_gp, &mut c1_gp);
                    core::mem::swap(e, &mut c0_up);
                    core::mem::swap(&mut c0_up, &mut c1_up);
                    core::mem::swap(f, &mut c0_sy);
                    core::mem::swap(&mut c0_sy, &mut c1_sy);
                    core::mem::swap(g, &mut c0_cd);
                    core::mem::swap(&mut c0_cd, &mut c1_cd);
                }
            }
            return;
        }
        cp.rotate_right(k);
        mk.rotate_right(k);
        cl.rotate_right(k);
        gp.rotate_right(k);
        up.rotate_right(k);
        sy.rotate_right(k);
        cd.rotate_right(k);
    }

    pub(crate) fn swap_items(&mut self, a: usize, b: usize) {
        if a >= self.len() || b >= self.len() {
            return;
        }
        if a != b {
            self.reordered = true;
        }
        self.codepoints.swap(a, b);
        self.masks.swap(a, b);
        self.glyph_props.swap(a, b);
        self.unicode_props.swap(a, b);
        self.syllables.swap(a, b);
        self.clusters.swap(a, b);
        self.cold.swap(a, b);
    }

    #[inline]
    pub(crate) fn general_category_at(&self, i: usize) -> GeneralCategory {
        let v = self.unicode_props.get(i).copied().unwrap_or(0) & uprops::GEN_CAT;
        unicode::category_from_u8(u8::try_from(v).unwrap_or(2))
    }

    #[inline]
    pub(crate) fn set_general_category_at(&mut self, i: usize, gc: GeneralCategory) {
        if let Some(u) = self.unicode_props.get_mut(i) {
            *u = u16::from(gc as u8) | (*u & (0xFF & !uprops::GEN_CAT));
        }
    }

    #[inline]
    pub(crate) fn is_unicode_mark_at(&self, i: usize) -> bool {
        unicode::is_mark_category(self.general_category_at(i))
    }

    #[inline]
    pub(crate) fn modified_combining_class_at(&self, i: usize) -> u8 {
        if self.is_unicode_mark_at(i) {
            self.unicode_props
                .get(i)
                .copied()
                .unwrap_or(0)
                .to_be_bytes()[0]
        } else {
            0
        }
    }

    #[inline]
    pub(crate) fn set_modified_combining_class_at(&mut self, i: usize, class: u8) {
        if !self.is_unicode_mark_at(i) {
            return;
        }
        if let Some(u) = self.unicode_props.get_mut(i) {
            *u = (u16::from(class) << 8) | (*u & 0xFF);
        }
    }

    #[inline]
    pub(crate) fn is_default_ignorable_at(&self, i: usize) -> bool {
        let up = self.unicode_props.get(i).copied().unwrap_or(0);
        let gp = self.glyph_props.get(i).copied().unwrap_or(0);
        (up & uprops::IGNORABLE != 0) && (gp & gprops::SUBSTITUTED == 0)
    }

    #[inline]
    pub(crate) fn is_hidden_at(&self, i: usize) -> bool {
        self.unicode_props.get(i).copied().unwrap_or(0) & uprops::HIDDEN != 0
    }

    #[inline]
    pub(crate) fn is_continuation_at(&self, i: usize) -> bool {
        self.unicode_props.get(i).copied().unwrap_or(0) & uprops::CONTINUATION != 0
    }

    #[inline]
    pub(crate) fn is_mark_at(&self, i: usize) -> bool {
        self.glyph_props.get(i).copied().unwrap_or(0) & gprops::MARK != 0
    }

    #[inline]
    pub(crate) fn is_base_glyph_at(&self, i: usize) -> bool {
        self.glyph_props.get(i).copied().unwrap_or(0) & gprops::BASE_GLYPH != 0
    }

    #[inline]
    pub(crate) fn is_ligature_at(&self, i: usize) -> bool {
        self.glyph_props.get(i).copied().unwrap_or(0) & gprops::LIGATURE != 0
    }

    #[inline]
    pub(crate) fn substituted_at(&self, i: usize) -> bool {
        self.glyph_props.get(i).copied().unwrap_or(0) & gprops::SUBSTITUTED != 0
    }

    #[inline]
    pub(crate) fn clear_substituted_at(&mut self, i: usize) {
        if let Some(gp) = self.glyph_props.get_mut(i) {
            *gp &= !gprops::SUBSTITUTED;
        }
    }

    #[inline]
    pub(crate) fn clear_ligated_and_multiplied_at(&mut self, i: usize) {
        if let Some(gp) = self.glyph_props.get_mut(i) {
            *gp &= !(gprops::LIGATED | gprops::MULTIPLIED);
        }
    }

    pub(crate) fn sort_by_shaper_position(&mut self, start: usize, end: usize) {
        let end = end.min(self.len());
        if start.wrapping_add(1) >= end {
            return;
        }
        for i in start.wrapping_add(1)..end {
            let mut j = i;
            while j > start
                && self
                    .cold
                    .get(j.wrapping_sub(1))
                    .map_or(0, |c| c.shaper_position)
                    > self.cold.get(j).map_or(0, |c| c.shaper_position)
            {
                self.swap_items(j.wrapping_sub(1), j);
                j = j.wrapping_sub(1);
            }
        }
    }

    #[inline]
    pub(crate) fn multiplied_at(&self, i: usize) -> bool {
        self.glyph_props.get(i).copied().unwrap_or(0) & gprops::MULTIPLIED != 0
    }

    #[inline]
    pub(crate) fn ligated_at(&self, i: usize) -> bool {
        self.glyph_props.get(i).copied().unwrap_or(0) & gprops::LIGATED != 0
    }

    #[inline]
    pub(crate) fn ligated_and_didnt_multiply_at(&self, i: usize) -> bool {
        let gp = self.glyph_props.get(i).copied().unwrap_or(0);
        (gp & gprops::LIGATED != 0) && (gp & gprops::MULTIPLIED == 0)
    }

    #[inline(always)]
    pub(crate) fn lig_props_at(&self, i: usize) -> u8 {
        self.cold.get(i).map_or(0, |c| c.lig_props)
    }

    #[inline]
    pub(crate) fn lig_id_at(&self, i: usize) -> u8 {
        self.cold.get(i).map_or(0, |c| c.lig_props >> 5)
    }

    #[inline]
    pub(crate) fn lig_comp_at(&self, i: usize) -> u8 {
        let lp = self.cold.get(i).map_or(0, |c| c.lig_props);
        if lp & IS_LIG_BASE != 0 { 0 } else { lp & 0x0F }
    }

    #[inline]
    pub(crate) fn lig_num_comps_at(&self, i: usize) -> u8 {
        let lp = self.cold.get(i).map_or(0, |c| c.lig_props);
        if self.is_ligature_at(i) && (lp & IS_LIG_BASE != 0) {
            lp & 0x0F
        } else {
            1
        }
    }

    #[inline]
    pub(crate) fn lig_num_comps_in_ligation_at(&self, i: usize) -> u8 {
        if self.multiplied_at(i) && self.lig_comp_at(i) != 0 {
            0
        } else {
            self.lig_num_comps_at(i)
        }
    }

    #[inline]
    pub(crate) fn set_lig_props_for_ligature_at(&mut self, i: usize, lig_id: u8, num_comps: u8) {
        if let Some(c) = self.cold.get_mut(i) {
            c.lig_props = (lig_id << 5) | IS_LIG_BASE | (num_comps & 0x0F);
        }
    }

    #[inline]
    pub(crate) fn set_lig_props_for_mark_at(&mut self, i: usize, lig_id: u8, comp: u8) {
        if let Some(c) = self.cold.get_mut(i) {
            c.lig_props = (lig_id << 5) | (comp & 0x0F);
        }
    }

    #[inline]
    pub(crate) fn set_lig_props_for_component_at(&mut self, i: usize, comp: u8) {
        self.set_lig_props_for_mark_at(i, 0, comp);
    }

    #[inline]
    pub(crate) fn is_unicode_space_at(&self, i: usize) -> bool {
        self.general_category_at(i) == GeneralCategory::SpaceSeparator
    }

    #[inline]
    pub(crate) fn set_space_fallback_at(&mut self, i: usize, s: unicode::SpaceFallback) {
        if !self.is_unicode_space_at(i) {
            return;
        }
        if let Some(u) = self.unicode_props.get_mut(i) {
            *u = (u16::from(s as u8) << 8) | (*u & 0xFF);
        }
    }

    #[inline]
    pub(crate) fn space_fallback_at(&self, i: usize) -> unicode::SpaceFallback {
        if self.is_unicode_space_at(i) {
            unicode::SpaceFallback::from_u8(
                self.unicode_props
                    .get(i)
                    .copied()
                    .unwrap_or(0)
                    .to_be_bytes()[0],
            )
        } else {
            unicode::SpaceFallback::NotSpace
        }
    }

    #[inline]
    pub(crate) fn is_variation_selector_at(&self, i: usize) -> bool {
        self.general_category_at(i) == GeneralCategory::Format
            && (self.unicode_props.get(i).copied().unwrap_or(0) & uprops::CF_VS != 0)
    }

    #[inline]
    pub(crate) fn set_variation_selector_at(&mut self, i: usize, customize: bool) {
        if customize {
            self.set_general_category_at(i, GeneralCategory::Format);
            if let Some(u) = self.unicode_props.get_mut(i) {
                *u |= uprops::CF_VS;
            }
        } else {
            self.set_general_category_at(i, GeneralCategory::NonspacingMark);
        }
    }

    #[inline]
    pub(crate) fn clear_default_ignorable_at(&mut self, i: usize) {
        if let Some(u) = self.unicode_props.get_mut(i) {
            *u &= !uprops::IGNORABLE;
        }
    }

    #[inline]
    pub(crate) fn unhide_at(&mut self, i: usize) {
        if let Some(u) = self.unicode_props.get_mut(i) {
            *u &= !uprops::HIDDEN;
        }
    }

    #[inline]
    pub(crate) fn clear_continuation_at(&mut self, i: usize) {
        if let Some(u) = self.unicode_props.get_mut(i) {
            *u &= !uprops::CONTINUATION;
        }
    }

    #[inline(always)]
    pub(crate) fn codepoint_at(&self, i: usize) -> u32 {
        self.codepoints.get(i).copied().unwrap_or(0)
    }

    #[inline(always)]
    pub(crate) fn set_codepoint_at(&mut self, i: usize, v: u32) {
        if let Some(slot) = self.codepoints.get_mut(i) {
            *slot = v;
        }
    }

    #[inline(always)]
    pub(crate) fn mask_at(&self, i: usize) -> Mask {
        self.masks.get(i).copied().unwrap_or(0)
    }

    #[inline(always)]
    pub(crate) fn or_mask_at(&mut self, i: usize, v: Mask) {
        if let Some(slot) = self.masks.get_mut(i) {
            *slot |= v;
        }
    }

    #[inline(always)]
    pub(crate) fn and_mask_at(&mut self, i: usize, v: Mask) {
        if let Some(slot) = self.masks.get_mut(i) {
            *slot &= v;
        }
    }

    #[inline(always)]
    pub(crate) fn syllable_at(&self, i: usize) -> u8 {
        self.syllables.get(i).copied().unwrap_or(0)
    }

    #[inline(always)]
    pub(crate) fn set_syllable_at(&mut self, i: usize, v: u8) {
        if let Some(slot) = self.syllables.get_mut(i) {
            *slot = v;
        }
    }

    #[inline(always)]
    pub(crate) fn cluster_at(&self, i: usize) -> u32 {
        self.clusters.get(i).copied().unwrap_or(0)
    }

    #[inline(always)]
    pub(crate) fn set_cluster_val_at(&mut self, i: usize, v: u32) {
        if let Some(slot) = self.clusters.get_mut(i) {
            *slot = v;
        }
    }

    #[inline(always)]
    pub(crate) fn set_glyph_props_at(&mut self, i: usize, v: u16) {
        if let Some(slot) = self.glyph_props.get_mut(i) {
            *slot = v;
        }
    }

    #[inline(always)]
    pub(crate) fn set_unicode_props_at(&mut self, i: usize, v: u16) {
        if let Some(slot) = self.unicode_props.get_mut(i) {
            *slot = v;
        }
    }

    #[inline(always)]
    pub(crate) fn or_unicode_props_at(&mut self, i: usize, v: u16) {
        if let Some(slot) = self.unicode_props.get_mut(i) {
            *slot |= v;
        }
    }

    #[inline(always)]
    pub(crate) fn set_glyph_index_at(&mut self, i: usize, v: u32) {
        if let Some(c) = self.cold.get_mut(i) {
            c.glyph_index = v;
        }
    }

    #[inline(always)]
    pub(crate) fn shaper_category_at(&self, i: usize) -> u8 {
        self.cold.get(i).map_or(0, |c| c.shaper_category)
    }

    #[inline(always)]
    pub(crate) fn set_shaper_category_at(&mut self, i: usize, v: u8) {
        if let Some(c) = self.cold.get_mut(i) {
            c.shaper_category = v;
        }
    }

    #[inline(always)]
    pub(crate) fn shaper_position_at(&self, i: usize) -> u8 {
        self.cold.get(i).map_or(0, |c| c.shaper_position)
    }

    #[inline(always)]
    pub(crate) fn set_shaper_position_at(&mut self, i: usize, v: u8) {
        if let Some(c) = self.cold.get_mut(i) {
            c.shaper_position = v;
        }
    }

    #[inline(always)]
    pub(crate) fn shaper_aux_at(&self, i: usize) -> u8 {
        self.cold.get(i).map_or(0, |c| c.shaper_aux)
    }

    #[inline(always)]
    pub(crate) fn set_shaper_aux_at(&mut self, i: usize, v: u8) {
        if let Some(c) = self.cold.get_mut(i) {
            c.shaper_aux = v;
        }
    }

    #[inline]
    pub(crate) fn set_cluster_at(&mut self, i: usize, cluster: u32, mask: Mask) {
        let Some(c) = self.clusters.get_mut(i) else {
            return;
        };
        if *c != cluster
            && let Some(m) = self.masks.get_mut(i)
        {
            *m = (*m & !GlyphFlags::DEFINED.0) | (mask & GlyphFlags::DEFINED.0);
        }
        *c = cluster;
    }
}

/// Number of glyphs at or below which a first shaping call skips building full lookup digests (ADR 0256, ADR 0480).
pub(crate) const LAZY_DIGEST_THRESHOLD: usize = 16;

#[derive(Clone, Debug)]
pub(crate) struct LazyLookupEntry {
    pub(crate) props: u32,
    pub(crate) reverse: bool,
    pub(crate) use_rules: bool,
    pub(crate) accel_built: bool,
    /// `0`: mixed/other, `1`: all subtables are `GSUB` Single, `2`: all are `GSUB` Multiple.
    pub(crate) simple_type: u8,
    pub(crate) digest: Digest,
    pub(crate) digest_second: Digest,
    pub(crate) sub_start: u32,
    pub(crate) sub_len: u32,
}

pub(crate) const RULE_META_UNSET: u32 = 0;
pub(crate) const RULE_META_GLYPHS: u32 = 1;
pub(crate) const RULE_META_COVERAGES: u32 = 2;
pub(crate) const RULE_META_CLASSES_BASE: u32 = 3;

#[derive(Clone, Copy, Debug)]
pub(crate) struct RuleClassMeta {
    pub(crate) bt_off: u32,
    pub(crate) bt_len: u32,
    pub(crate) in_off: u32,
    pub(crate) in_len: u32,
    pub(crate) la_off: u32,
    pub(crate) la_len: u32,
    pub(crate) bt_cd_idx: Option<u16>,
    pub(crate) in_cd_idx: Option<u16>,
    pub(crate) la_cd_idx: Option<u16>,
}

pub(crate) const PARSED_SUB_BUDGET_BYTES: usize = 512 * 1024;
pub(crate) const PARSED_SUB_UNSET: u32 = u32::MAX;
pub(crate) const PARSED_SUB_FALLBACK: u32 = u32::MAX - 1;
pub(crate) const PARSED_SUB_INVALID: u32 = u32::MAX - 2;

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RawSlice {
    pub(crate) off: u32,
    pub(crate) len: u32,
}

impl RawSlice {
    #[inline(always)]
    pub(crate) const fn empty() -> Self {
        Self {
            off: u32::MAX,
            len: 0,
        }
    }

    #[inline(always)]
    pub(crate) fn from_slice(base: &[u8], slice: &[u8]) -> Option<Self> {
        let off = slice.as_ptr().addr().checked_sub(base.as_ptr().addr())?;
        if off.saturating_add(slice.len()) <= base.len() {
            Some(Self {
                off: u32::try_from(off).ok()?,
                len: u32::try_from(slice.len()).ok()?,
            })
        } else {
            None
        }
    }

    #[inline(always)]
    pub(crate) fn get(self, raw: &[u8]) -> Option<&[u8]> {
        if self.off == u32::MAX {
            return None;
        }
        let off = usize::try_from(self.off).ok()?;
        let len = usize::try_from(self.len).ok()?;
        let end = off.checked_add(len)?;
        raw.get(off..end)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RawCov {
    pub(crate) data: RawSlice,
    pub(crate) records: RawSlice,
    pub(crate) format: u16,
}

impl RawCov {
    #[inline(always)]
    pub(crate) const fn empty() -> Self {
        Self {
            data: RawSlice::empty(),
            records: RawSlice::empty(),
            format: 0,
        }
    }

    pub(crate) fn from_coverage(raw: &[u8], cov: &Coverage<'_>) -> Self {
        let format = cov.format();
        if format == 0 {
            return Self::empty();
        }
        let Some(data) = RawSlice::from_slice(raw, cov.data()) else {
            return Self::empty();
        };
        let Some(records) = RawSlice::from_slice(raw, cov.records_bytes()) else {
            return Self::empty();
        };
        Self {
            data,
            records,
            format,
        }
    }

    #[inline]
    pub(crate) fn get(&self, raw: &[u8], glyph: u32) -> Option<u32> {
        match self.format {
            1 => {
                let g16 = u16::try_from(glyph).ok()?;
                let rec = self.records.get(raw)?;
                let chunks = rec.as_chunks::<2>().0;
                if let [only] = chunks {
                    return (u16::from_be_bytes(*only) == g16).then_some(0);
                }
                let (mut lo, mut hi) = (0usize, chunks.len());
                while lo < hi {
                    let mid = lo.wrapping_add(hi.wrapping_sub(lo).wrapping_sub(1) >> 1);
                    let &b = chunks.get(mid)?;
                    match g16.cmp(&u16::from_be_bytes(b)) {
                        core::cmp::Ordering::Less => hi = mid,
                        core::cmp::Ordering::Greater => lo = mid.wrapping_add(1),
                        core::cmp::Ordering::Equal => return u32::try_from(mid).ok(),
                    }
                }
                None
            }
            2 => {
                let g16 = u16::try_from(glyph).ok()?;
                let rec = self.records.get(raw)?;
                let chunks = rec.as_chunks::<6>().0;
                if let [[a, b, c, d, e, f]] = chunks {
                    let first = u16::from_be_bytes([*a, *b]);
                    let last = u16::from_be_bytes([*c, *d]);
                    if g16 >= first && g16 <= last {
                        let start = u32::from(u16::from_be_bytes([*e, *f]));
                        return Some(start.wrapping_add(u32::from(g16.wrapping_sub(first))));
                    }
                    return None;
                }
                let (mut lo, mut hi) = (0usize, chunks.len());
                while lo < hi {
                    let mid = lo.wrapping_add(hi.wrapping_sub(lo).wrapping_sub(1) >> 1);
                    let &[a, b, c, d, e, f] = chunks.get(mid)?;
                    let first = u16::from_be_bytes([a, b]);
                    let last = u16::from_be_bytes([c, d]);
                    if g16 < first {
                        hi = mid;
                    } else if g16 > last {
                        lo = mid.wrapping_add(1);
                    } else if first <= last {
                        let start = u32::from(u16::from_be_bytes([e, f]));
                        return Some(start.wrapping_add(u32::from(g16.wrapping_sub(first))));
                    } else {
                        return None;
                    }
                }
                None
            }
            3 | 4 => self
                .data
                .get(raw)
                .and_then(|d| Coverage::new(d).ok())
                .and_then(|c| c.get(GlyphId(glyph))),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct RawClassDef {
    pub(crate) data: RawSlice,
    pub(crate) records: RawSlice,
    pub(crate) start: u32,
    pub(crate) format: u16,
}

impl RawClassDef {
    #[inline(always)]
    pub(crate) const fn empty() -> Self {
        Self {
            data: RawSlice::empty(),
            records: RawSlice::empty(),
            start: 0,
            format: 0,
        }
    }

    pub(crate) fn from_class_def(raw: &[u8], cd: &ClassDef<'_>) -> Self {
        let format = cd.format();
        if format == 0 {
            return Self::empty();
        }
        let Some(data) = RawSlice::from_slice(raw, cd.data()) else {
            return Self::empty();
        };
        let start = cd.start_glyph().0;
        let records = match format {
            1 => RawSlice {
                off: data.off.saturating_add(6),
                len: u32::try_from(cd.num_records().saturating_mul(2)).unwrap_or(0),
            },
            2 => RawSlice {
                off: data.off.saturating_add(4),
                len: u32::try_from(cd.num_records().saturating_mul(6)).unwrap_or(0),
            },
            _ => RawSlice::empty(),
        };
        Self {
            data,
            records,
            start,
            format,
        }
    }

    #[inline]
    pub(crate) fn get(&self, raw: &[u8], glyph: u32) -> u32 {
        match self.format {
            1 => {
                let Some(rec) = self.records.get(raw) else {
                    return 0;
                };
                let Some(idx) = glyph
                    .checked_sub(self.start)
                    .and_then(|rel| usize::try_from(rel).ok())
                else {
                    return 0;
                };
                rec.as_chunks::<2>()
                    .0
                    .get(idx)
                    .map_or(0, |&r| u32::from(u16::from_be_bytes(r)))
            }
            2 => {
                let Some(rec) = self.records.get(raw) else {
                    return 0;
                };
                let chunks = rec.as_chunks::<6>().0;
                let (mut lo, mut hi) = (0usize, chunks.len());
                while lo < hi {
                    let mid = lo.wrapping_add(hi.wrapping_sub(lo).wrapping_sub(1) >> 1);
                    let Some(&[a, b, c, d, e, f]) = chunks.get(mid) else {
                        break;
                    };
                    let first = u32::from(u16::from_be_bytes([a, b]));
                    let last = u32::from(u16::from_be_bytes([c, d]));
                    if glyph < first {
                        hi = mid;
                    } else if glyph > last {
                        lo = mid.wrapping_add(1);
                    } else {
                        return u32::from(u16::from_be_bytes([e, f]));
                    }
                }
                0
            }
            3 | 4 => self
                .data
                .get(raw)
                .and_then(|d| ClassDef::new(d).ok())
                .map_or(0, |cd| cd.get(GlyphId(glyph))),
            _ => 0,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum ParsedSub {
    Invalid,
    GsubSingleDelta {
        cov: RawCov,
        delta: u32,
        mask: u32,
    },
    GsubSingleList {
        cov: RawCov,
        subs: RawSlice,
        width: u8,
    },
    GsubMultiple {
        cov: RawCov,
        base: RawSlice,
        offsets: RawSlice,
        width: u8,
    },
    GsubAlternate {
        cov: RawCov,
        base: RawSlice,
        offsets: RawSlice,
        width: u8,
    },
    GsubLigature {
        cov: RawCov,
        base: RawSlice,
        offsets: RawSlice,
        width: u8,
    },
    GsubReverseChain {
        cov: RawCov,
        base: RawSlice,
        bt: RawSlice,
        la: RawSlice,
        subs: RawSlice,
        width: u8,
    },
    GposSingle {
        cov: RawCov,
        base: RawSlice,
        val_off: u32,
        val_format: u16,
    },
    GposSingleArray {
        cov: RawCov,
        base: RawSlice,
        values: RawSlice,
        count: u32,
        val_format: u16,
    },
    GposPairGlyphs {
        cov: RawCov,
        base: RawSlice,
        offsets: RawSlice,
        width: u8,
        format1: u16,
        format2: u16,
    },
    GposPairClasses {
        cov: RawCov,
        cd1: RawClassDef,
        cd2: RawClassDef,
        base: RawSlice,
        values: RawSlice,
        c1: u16,
        c2: u16,
        format1: u16,
        format2: u16,
    },
    GposCursive {
        cov: RawCov,
        base: RawSlice,
        records: RawSlice,
        width: u8,
    },
    GposMark {
        cov1: RawCov,
        cov2: RawCov,
        marks: RawSlice,
        second: RawSlice,
        class_count: u16,
        width: u8,
        kind: u8,
    },
    ContextCoverages {
        base: RawSlice,
        offsets: RawSlice,
        lookups: RawSlice,
        width: u8,
    },
    ChainCoverages {
        base: RawSlice,
        bt: RawSlice,
        inp: RawSlice,
        la: RawSlice,
        lookups: RawSlice,
    },
    ContextRulePrimary {
        cov: RawCov,
        sub: RawSlice,
    },
    ChainRulePrimary {
        cov: RawCov,
        sub: RawSlice,
    },
}

#[derive(Clone, Debug, Default)]
pub(crate) struct ParsedSubCache {
    entries: Vec<ParsedSub>,
}

impl ParsedSubCache {
    pub(crate) fn clear(&mut self) {
        self.entries.clear();
    }

    #[inline(always)]
    pub(crate) fn get(&self, id: u32) -> Option<ParsedSub> {
        if id >= PARSED_SUB_INVALID {
            return None;
        }
        self.entries.get(id as usize).copied()
    }

    pub(crate) fn push(&mut self, entry: ParsedSub) -> Option<u32> {
        let next_bytes = self
            .entries
            .len()
            .saturating_add(1)
            .saturating_mul(core::mem::size_of::<ParsedSub>());
        if next_bytes > PARSED_SUB_BUDGET_BYTES {
            return None;
        }
        let idx = u32::try_from(self.entries.len()).ok()?;
        if idx >= PARSED_SUB_INVALID {
            return None;
        }
        self.entries.push(entry);
        Some(idx)
    }

    #[cfg(test)]
    pub(crate) fn byte_usage(&self) -> usize {
        self.entries
            .len()
            .saturating_mul(core::mem::size_of::<ParsedSub>())
    }

    #[cfg(test)]
    pub(crate) fn capacity(&self) -> usize {
        self.entries.capacity()
    }
}

#[derive(Clone, Debug)]
pub(crate) struct LazySubtableCache {
    pub(crate) digest: Digest,
    pub(crate) digest_second: Digest,
    pub(crate) raw_off: u32,
    pub(crate) raw_len: u32,
    pub(crate) effective_type: u16,
    pub(crate) pair_index: Option<u32>,
    pub(crate) pair_cov_map: Option<u32>,
    pub(crate) context_id: Option<context_index::ContextSubtableId>,
    pub(crate) context_records_off: u32,
    pub(crate) context_records_len: u32,
    pub(crate) rule_meta: u32,
    pub(crate) chain_set_off: u32,
    pub(crate) chain_set_len: u32,
    pub(crate) ab1_off: u32,
    pub(crate) ab1_len: u32,
    pub(crate) parsed_sub: u32,
}

#[derive(Clone, Debug)]
pub(crate) enum LazyCoverageEntry {
    Empty,
    Single(u32),
    Bits(CoverageBits),
    TableSlice {
        table_kind: u8,
        offset: u32,
        len: u32,
    },
}

#[inline]
pub(crate) fn single_coverage_glyph(cov: &sofel_font::read::layout::Coverage<'_>) -> Option<u32> {
    if cov.num_records() != 1 {
        return None;
    }
    match cov.format() {
        1 | 3 => cov.glyph(0).map(|g| g.0),
        2 | 4 => cov.range(0).and_then(|(a, b, _)| (a == b).then_some(a.0)),
        _ => None,
    }
}

pub(crate) const LAZY_CLASS_BUDGET: usize = 128 * 1024;
pub(crate) const LAZY_CLASS_MAX_SPAN: usize = 8192;
pub(crate) const ASCII_CMAP_MISS: u32 = u32::MAX - 1;
const GDEF_VAR_CACHE_SLOTS: usize = 512;

#[cfg(test)]
mod cache_discard_counter {
    extern crate std;
    use core::cell::Cell;

    std::thread_local! {
        static DISCARDS: Cell<usize> = const { Cell::new(0) };
    }

    pub(super) fn record() {
        DISCARDS.with(|c| c.set(c.get().saturating_add(1)));
    }

    pub(super) fn reset() {
        DISCARDS.with(|c| c.set(0));
    }

    pub(super) fn get() -> usize {
        DISCARDS.with(Cell::get)
    }
}

#[inline(always)]
pub(crate) fn context_covers_in(
    entries: &[LazyCoverageEntry],
    slot: u32,
    glyph: GlyphId,
    gsub_bytes: Option<&[u8]>,
    gpos_bytes: Option<&[u8]>,
) -> bool {
    let Some(entry) = entries.get(slot as usize) else {
        return false;
    };
    match entry {
        LazyCoverageEntry::Empty => false,
        LazyCoverageEntry::Single(g) => *g == glyph.0,
        LazyCoverageEntry::Bits(bits) => bits.has(glyph),
        LazyCoverageEntry::TableSlice {
            table_kind,
            offset,
            len,
        } => {
            let bytes = if *table_kind == 0 {
                gsub_bytes
            } else {
                gpos_bytes
            };
            bytes
                .and_then(|b| {
                    b.get(*offset as usize..(*offset as usize).saturating_add(*len as usize))
                })
                .and_then(|s| sofel_font::read::layout::Coverage::new(s).ok())
                .is_some_and(|cov| cov.get(glyph).is_some())
        }
    }
}

#[inline(always)]
fn context_subtable_in(
    subtables: &[context_index::ContextSubtable],
    id: context_index::ContextSubtableId,
) -> Option<context_index::ContextSubtable> {
    let index = usize::try_from(id.0.get()).ok()?.checked_sub(1)?;
    subtables.get(index).copied()
}

#[inline(always)]
fn context_slice_in(slots: &[u32], start: u32, len: u32) -> Option<&[u32]> {
    let start = usize::try_from(start).ok()?;
    let len = usize::try_from(len).ok()?;
    let end = start.checked_add(len)?;
    slots.get(start..end)
}

#[inline(always)]
pub(crate) fn context_sequence_in<'a>(
    subtables: &[context_index::ContextSubtable],
    slots: &'a [u32],
    id: context_index::ContextSubtableId,
) -> Option<&'a [u32]> {
    let context_index::ContextSubtable::Sequence { start, len } =
        context_subtable_in(subtables, id)?
    else {
        return None;
    };
    context_slice_in(slots, start, len)
}

#[inline(always)]
pub(crate) fn context_chained_in<'a>(
    subtables: &[context_index::ContextSubtable],
    slots: &'a [u32],
    id: context_index::ContextSubtableId,
) -> Option<(&'a [u32], &'a [u32], &'a [u32])> {
    let (bt, in_slots, la, _, _) = context_chained_with_anchor_in(subtables, slots, id)?;
    Some((bt, in_slots, la))
}

pub(crate) type ChainedContextSlots<'a> = (&'a [u32], &'a [u32], &'a [u32], u8, u8);

#[inline(always)]
pub(crate) fn context_chained_with_anchor_in<'a>(
    subtables: &[context_index::ContextSubtable],
    slots: &'a [u32],
    id: context_index::ContextSubtableId,
) -> Option<ChainedContextSlots<'a>> {
    let context_index::ContextSubtable::Chained {
        start,
        bt_len,
        in_len,
        la_len,
        anchor_part,
        anchor_idx,
    } = context_subtable_in(subtables, id)?
    else {
        return None;
    };
    let bt_len = u32::from(bt_len);
    let in_len = u32::from(in_len);
    let la_len = u32::from(la_len);
    let bt = context_slice_in(slots, start, bt_len)?;
    let in_start = start.checked_add(bt_len)?;
    let in_slots = context_slice_in(slots, in_start, in_len)?;
    let la_start = in_start.checked_add(in_len)?;
    let la = context_slice_in(slots, la_start, la_len)?;
    Some((bt, in_slots, la, anchor_part, anchor_idx))
}

#[inline(always)]
pub(crate) fn context_reverse_chain_in<'a>(
    subtables: &[context_index::ContextSubtable],
    slots: &'a [u32],
    id: context_index::ContextSubtableId,
) -> Option<(&'a [u32], &'a [u32])> {
    let context_index::ContextSubtable::ReverseChain {
        start,
        bt_len,
        la_len,
    } = context_subtable_in(subtables, id)?
    else {
        return None;
    };
    let bt = context_slice_in(slots, start, bt_len)?;
    let la_start = start.checked_add(bt_len)?;
    let la = context_slice_in(slots, la_start, la_len)?;
    Some((bt, la))
}

/// Buffer-owned, lifetime-free cache for lazily built lookup digests, `PairIndex`,
/// `ContextSubtable`s, `MarkSetPages`, `ChainRuleTrie`, and `ClassCache` (ADR 0256).
#[derive(Clone, Debug)]
pub(crate) struct LazyLayoutCache {
    layout_serial: u64,
    cmap_serial: u64,
    pub(crate) ascii_cmap: [u32; 128],
    /// Whether the tables that a single short run does not repay are used.
    pub(crate) warm: bool,
    /// Whether `layout_serial`, `gsub`, `gpos`, and `mark_pages` are synced.
    pub(crate) tables_synced: bool,
    /// Bit `i` is set once `GPOS` lookup `i` (< 64) has been inspected for `len == 1`.
    pub(crate) gpos_len1_known: u64,
    /// Bit `i` is set when `GPOS` lookup `i` (< 64) has effective type `1`, `7`, or `8`.
    pub(crate) gpos_len1_possible: u64,
    /// Cached `(lookup_indices, len, union_digest)` for Hebrew GSUB `<= 4` lookups.
    pub(crate) hebrew_gsub_union: Option<([u16; 4], u8, Digest)>,
    /// The nominal glyphs of the other characters.
    pub(crate) wide_cmap: Option<Box<NominalGlyphCache>>,
    pub(crate) gdef_var_coords: Vec<i32>,
    pub(crate) gdef_var_keys: Vec<u64>,
    pub(crate) gdef_var_vals: Vec<f32>,
    pub(crate) gdef_glyph_classes: Option<Option<ClassValues>>,
    pub(crate) gdef_mark_attach: Option<Option<ClassValues>>,
    /// Which lookups can start at each glyph, for `GSUB` and `GPOS`.
    pub(crate) glyph_lookups: [GlyphLookups; 2],
    /// The lookups that can start at some glyph of the buffer, for the
    /// table being applied; empty when the bits are not used.
    pub(crate) present: Vec<u64>,
    /// The bits of one word of lookups for each glyph of the buffer, as it
    /// was when they were read, and that word (`usize::MAX` for none).
    pub(crate) column: Vec<u64>,
    pub(crate) column_len: usize,
    pub(crate) column_word: usize,
    pub(crate) column_tail_only: bool,
    /// The bits of the glyph being filled.
    pub(crate) row: Vec<u64>,
    pub(crate) candidates: Candidates,
    pub(crate) rules: Rules,
    pub(crate) pairs: PairCache,
    pub(crate) gsub: Vec<Option<LazyLookupEntry>>,
    pub(crate) gpos: Vec<Option<LazyLookupEntry>>,
    pub(crate) subtables: Vec<LazySubtableCache>,
    pub(crate) parsed_subs: ParsedSubCache,
    pub(crate) pair_indexes: Vec<PairIndex>,
    pub(crate) pair_cov_maps: Vec<CoverageMap>,
    pub(crate) pair_budget: usize,
    pub(crate) context_entries: Vec<LazyCoverageEntry>,
    pub(crate) context_seen: BTreeMap<(u8, u32, u32), u32>,
    pub(crate) context_slots: Vec<u32>,
    pub(crate) context_subtables: Vec<context_index::ContextSubtable>,
    pub(crate) context_budget: usize,
    pub(crate) mark_pages: MarkSetPages,
    pub(crate) chain_rules: PreparedChainRules<'static>,
    pub(crate) chain_set_indices: Vec<u32>,
    pub(crate) chain_scratch: Vec<u32>,
    pub(crate) chain_failed: Vec<(u8, u16, u32, u32)>,
    pub(crate) ab1: crate::layout::context_trie::Ab1Cache,
    pub(crate) class_cache: Option<Box<ClassCache>>,
    pub(crate) class_defs: Vec<((usize, usize), Option<ClassValues>)>,
    pub(crate) class_def_budget: usize,
    pub(crate) rule_class_metas: Vec<RuleClassMeta>,
    pub(crate) make_room_seq: u32,
    pub(crate) indic_pos: Option<Box<[IndicPosEntry; 64]>>,
    pub(crate) would_subst: Option<Box<[WouldSubstEntry; 128]>>,
    pub(crate) present_ops_key: [Option<crate::layout::map::OpsKey>; 2],
    pub(crate) present_ops: [Vec<crate::layout::map::PresentOp>; 2],
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct WouldSubstEntry {
    pub(crate) lookup_index: u16,
    pub(crate) zero_context: bool,
    pub(crate) len: u8,
    pub(crate) result: bool,
    pub(crate) ops_cost: i32,
    pub(crate) g0: u32,
    pub(crate) g1: u32,
    pub(crate) g2: u32,
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct IndicPosEntry {
    pub(crate) plan_sig: u64,
    pub(crate) virama: u32,
    pub(crate) consonant: u32,
    pub(crate) pos: u8,
    pub(crate) ops_cost: i32,
}

impl Default for LazyLayoutCache {
    fn default() -> Self {
        Self::new()
    }
}

impl LazyLayoutCache {
    pub(crate) fn new() -> Self {
        Self {
            layout_serial: 0,
            cmap_serial: 0,
            ascii_cmap: [u32::MAX; 128],
            warm: false,
            tables_synced: false,
            gpos_len1_known: 0,
            gpos_len1_possible: 0,
            hebrew_gsub_union: None,
            wide_cmap: None,
            gdef_var_coords: Vec::new(),
            gdef_var_keys: Vec::new(),
            gdef_var_vals: Vec::new(),
            gdef_glyph_classes: None,
            gdef_mark_attach: None,
            glyph_lookups: Default::default(),
            present: Vec::new(),
            column: Vec::new(),
            column_len: 0,
            column_word: usize::MAX,
            column_tail_only: false,
            row: Vec::new(),
            candidates: Candidates::default(),
            rules: Rules::default(),
            pairs: PairCache::default(),
            gsub: Vec::new(),
            gpos: Vec::new(),
            subtables: Vec::new(),
            parsed_subs: ParsedSubCache::default(),
            pair_indexes: Vec::new(),
            pair_cov_maps: Vec::new(),
            pair_budget: pair_index::LAZY_PAIR_BUDGET,
            context_entries: alloc::vec![LazyCoverageEntry::Empty],
            context_seen: BTreeMap::new(),
            context_slots: Vec::new(),
            context_subtables: Vec::new(),
            context_budget: context_index::CONTEXT_BITS_BUDGET,
            mark_pages: MarkSetPages::default(),
            chain_rules: PreparedChainRules::default(),
            chain_set_indices: Vec::new(),
            chain_scratch: Vec::new(),
            chain_failed: Vec::new(),
            ab1: crate::layout::context_trie::Ab1Cache::default(),
            class_cache: None,
            class_defs: Vec::new(),
            class_def_budget: LAZY_CLASS_BUDGET,
            rule_class_metas: Vec::new(),
            make_room_seq: u32::MAX,
            indic_pos: None,
            would_subst: None,
            present_ops_key: [None, None],
            present_ops: [Vec::new(), Vec::new()],
        }
    }

    #[inline(always)]
    pub(crate) fn layout_serial(&self) -> u64 {
        self.layout_serial
    }

    #[inline(always)]
    pub(crate) fn sync_cmap(&mut self, font_serial: u64) {
        if self.cmap_serial != font_serial {
            self.sync_cmap_slow(font_serial);
        }
    }

    #[cold]
    #[inline(never)]
    fn sync_cmap_slow(&mut self, font_serial: u64) {
        #[cfg(test)]
        if self.cmap_serial != 0 {
            cache_discard_counter::record();
        }
        self.cmap_serial = font_serial;
        self.ascii_cmap.fill(u32::MAX);
        if let Some(c) = &mut self.wide_cmap {
            c.clear();
        }
    }

    /// The nominal glyph of `cp` in the font of the last [`Self::sync_cmap`].
    #[inline]
    pub(crate) fn nominal_glyph(
        &mut self,
        cp: u32,
        lookup: impl FnOnce(u32) -> Option<u32>,
    ) -> Option<u32> {
        Self::nominal_glyph_parts(&mut self.ascii_cmap, &mut self.wide_cmap, cp, lookup)
    }

    #[cold]
    #[inline(never)]
    fn alloc_wide_cmap(wide_cmap: &mut Option<Box<NominalGlyphCache>>) -> &mut NominalGlyphCache {
        wide_cmap.get_or_insert_with(|| Box::new(NominalGlyphCache::new()))
    }

    #[inline(always)]
    pub(crate) fn ensure_wide_cmap(
        wide_cmap: &mut Option<Box<NominalGlyphCache>>,
    ) -> &mut NominalGlyphCache {
        match wide_cmap {
            Some(w) => w,
            None => Self::alloc_wide_cmap(wide_cmap),
        }
    }

    #[inline(always)]
    pub(crate) fn nominal_glyph_parts(
        ascii_cmap: &mut [u32; 128],
        wide_cmap: &mut Option<Box<NominalGlyphCache>>,
        cp: u32,
        lookup: impl FnOnce(u32) -> Option<u32>,
    ) -> Option<u32> {
        let Some(slot) = ascii_cmap.get_mut(cp as usize) else {
            return wide_cmap
                .get_or_insert_with(|| Box::new(NominalGlyphCache::new()))
                .get_or_insert_with(cp, lookup);
        };
        if *slot < ASCII_CMAP_MISS {
            return Some(*slot);
        }
        if *slot == ASCII_CMAP_MISS {
            return None;
        }
        let glyph = lookup(cp);
        *slot = glyph.unwrap_or(ASCII_CMAP_MISS);
        glyph
    }

    #[inline(always)]
    pub(crate) fn nominal_glyph_parts_wide(
        ascii_cmap: &mut [u32; 128],
        wide_cmap: &mut NominalGlyphCache,
        cp: u32,
        lookup: impl FnOnce(u32) -> Option<u32>,
    ) -> Option<u32> {
        let Some(slot) = ascii_cmap.get_mut(cp as usize) else {
            return wide_cmap.get_or_insert_with(cp, lookup);
        };
        if *slot < ASCII_CMAP_MISS {
            return Some(*slot);
        }
        if *slot == ASCII_CMAP_MISS {
            return None;
        }
        let glyph = lookup(cp);
        *slot = glyph.unwrap_or(ASCII_CMAP_MISS);
        glyph
    }

    #[inline(always)]
    pub(crate) fn sync_gdef_key(&mut self, layout_serial: u64, mark_set_count: usize) {
        if self.tables_synced && self.layout_serial == layout_serial {
            return;
        }
        self.sync_gdef_key_slow(layout_serial, mark_set_count);
    }

    #[cold]
    #[inline(never)]
    fn sync_gdef_key_slow(&mut self, layout_serial: u64, mark_set_count: usize) {
        if self.layout_serial != layout_serial {
            self.reset_layout(layout_serial);
        }
        if self.mark_pages.set_count() != mark_set_count {
            self.mark_pages.reset(mark_set_count);
        }
    }

    #[inline(always)]
    pub(crate) fn sync_gdef_for_shape(&mut self, layout_serial: u64, gdef: &Gdef<'_>) {
        if !self.tables_synced || self.layout_serial != layout_serial {
            self.sync_gdef_key_slow(layout_serial, gdef.mark_set_count());
        }
        if self.gdef_glyph_classes.is_none() || self.gdef_mark_attach.is_none() {
            self.build_gdef_classes(gdef);
        }
    }

    #[inline]
    pub(crate) fn ensure_gdef_classes(&mut self, gdef: &Gdef<'_>) {
        if self.gdef_glyph_classes.is_some() && self.gdef_mark_attach.is_some() {
            return;
        }
        self.build_gdef_classes(gdef);
    }

    #[cold]
    #[inline(never)]
    fn build_gdef_classes(&mut self, gdef: &Gdef<'_>) {
        if self.gdef_glyph_classes.is_none() {
            let built = gdef.glyph_classes.and_then(|classes| {
                let mut budget = pair_index::GDEF_BUDGET;
                ClassValues::new_any(&classes, &mut budget, pair_index::GDEF_MAX_SPAN)
            });
            self.gdef_glyph_classes = Some(built);
        }
        if self.gdef_mark_attach.is_none() {
            let built = gdef.mark_attach.and_then(|classes| {
                let mut budget = pair_index::GDEF_BUDGET;
                ClassValues::new_any(&classes, &mut budget, pair_index::GDEF_MAX_SPAN)
            });
            self.gdef_mark_attach = Some(built);
        }
    }

    #[inline(always)]
    pub(crate) fn gdef_glyph_props(&self, gdef: &Gdef<'_>, glyph: u32) -> u16 {
        let gid = GlyphId(glyph);
        let class = match &self.gdef_glyph_classes {
            Some(Some(index)) => index.get(gid),
            _ => match &gdef.glyph_class_index {
                Some(index) => index.get(gid),
                None => gdef.glyph_classes.map_or(0, |c| c.get(gid)),
            },
        };
        match class {
            1 => gprops::BASE_GLYPH,
            2 => gprops::LIGATURE,
            3 => {
                let attach = match &self.gdef_mark_attach {
                    Some(Some(index)) => index.get(gid),
                    _ => gdef.mark_attach.map_or(0, |c| c.get(gid)),
                };
                let low = u16::try_from(attach & 0xFF).unwrap_or(0);
                gprops::MARK | (low << 8)
            }
            _ => 0,
        }
    }

    #[inline(always)]
    fn coords_match(a: &[i32], b: &[i32]) -> bool {
        (a.is_empty() && b.is_empty()) || a == b
    }

    #[inline]
    pub(crate) fn sync_gdef_var(&mut self, layout_serial: u64, coords: &[i32]) {
        if self.layout_serial != layout_serial {
            self.reset_layout(layout_serial);
            self.gdef_var_coords.clear();
            self.gdef_var_coords.extend_from_slice(coords);
        } else if !Self::coords_match(self.gdef_var_coords.as_slice(), coords) {
            self.gdef_var_coords.clear();
            self.gdef_var_coords.extend_from_slice(coords);
            self.gdef_var_keys.fill(u64::MAX);
        }
        if self.gdef_var_keys.is_empty() {
            self.gdef_var_keys.resize(GDEF_VAR_CACHE_SLOTS, u64::MAX);
            self.gdef_var_vals.resize(GDEF_VAR_CACHE_SLOTS, 0.0);
        }
    }

    #[inline(always)]
    pub(crate) fn lookup_gdef_var(&self, outer: u16, inner: u16) -> Option<f32> {
        let slot =
            ((outer as usize) ^ (inner as usize).wrapping_mul(31)) & (GDEF_VAR_CACHE_SLOTS - 1);
        let key = (u64::from(outer) << 16) | u64::from(inner);
        if self.gdef_var_keys.get(slot).copied() == Some(key) {
            return self.gdef_var_vals.get(slot).copied();
        }
        None
    }

    #[inline]
    pub(crate) fn store_gdef_var(&mut self, outer: u16, inner: u16, val: f32) {
        let slot =
            ((outer as usize) ^ (inner as usize).wrapping_mul(31)) & (GDEF_VAR_CACHE_SLOTS - 1);
        let key = (u64::from(outer) << 16) | u64::from(inner);
        if let (Some(k), Some(v)) = (
            self.gdef_var_keys.get_mut(slot),
            self.gdef_var_vals.get_mut(slot),
        ) {
            *k = key;
            *v = val;
        }
    }

    fn reset_layout(&mut self, layout_serial: u64) {
        #[cfg(test)]
        if self.layout_serial != 0 {
            cache_discard_counter::record();
        }
        self.reset_tables();
        self.mark_pages.reset(0);
        self.gdef_var_keys.fill(u64::MAX);
        self.gdef_glyph_classes = None;
        self.gdef_mark_attach = None;
        self.layout_serial = layout_serial;
    }

    fn reset_tables(&mut self) {
        self.tables_synced = false;
        self.gpos_len1_known = 0;
        self.gpos_len1_possible = 0;
        self.hebrew_gsub_union = None;
        for g in &mut self.glyph_lookups {
            g.clear();
        }
        self.present.clear();
        self.column_len = 0;
        self.column_word = usize::MAX;
        self.column_tail_only = false;
        self.candidates.clear();
        self.rules.clear();
        self.pairs.clear();
        self.gsub.clear();
        self.gpos.clear();
        self.subtables.clear();
        self.parsed_subs.clear();
        self.pair_indexes.clear();
        self.pair_cov_maps.clear();
        self.pair_budget = pair_index::LAZY_PAIR_BUDGET;
        self.context_entries.clear();
        self.context_entries.push(LazyCoverageEntry::Empty);
        self.context_seen.clear();
        self.context_slots.clear();
        self.context_subtables.clear();
        self.context_budget = context_index::CONTEXT_BITS_BUDGET;
        self.chain_rules.clear();
        self.chain_set_indices.clear();
        self.chain_failed.clear();
        self.ab1.clear();
        self.class_defs.clear();
        self.class_def_budget = LAZY_CLASS_BUDGET;
        self.rule_class_metas.clear();
        if let Some(ip) = self.indic_pos.as_deref_mut() {
            ip.fill(IndicPosEntry::default());
        }
        if let Some(ws) = self.would_subst.as_deref_mut() {
            ws.fill(WouldSubstEntry::default());
        }
        if let Some(cc) = self.class_cache.as_deref_mut() {
            cc.clear();
        }
        self.present_ops_key = [None, None];
        for ops in &mut self.present_ops {
            ops.clear();
        }
    }

    pub(crate) fn sync_gsub_only(&mut self, layout_serial: u64, gsub_count: usize) {
        if self.layout_serial != layout_serial {
            self.reset_layout(layout_serial);
        }
        if self.gsub.len() != gsub_count {
            self.tables_synced = false;
            self.gsub.resize_with(gsub_count, || None);
        }
    }

    #[inline]
    pub(crate) fn sync_tables(
        &mut self,
        layout_serial: u64,
        gsub_count: usize,
        gpos_count: usize,
        mark_set_count: usize,
    ) {
        if self.tables_synced && self.layout_serial == layout_serial {
            return;
        }
        if self.layout_serial != layout_serial {
            self.reset_layout(layout_serial);
        }
        if self.gsub.len() != gsub_count {
            self.gsub.resize_with(gsub_count, || None);
        }
        if self.gpos.len() != gpos_count {
            self.gpos.resize_with(gpos_count, || None);
            self.gpos_len1_known = 0;
            self.gpos_len1_possible = 0;
        }
        if self.mark_pages.set_count() != mark_set_count {
            self.mark_pages.reset(mark_set_count);
        }
        self.tables_synced = true;
    }

    #[inline]
    pub(crate) fn ensure_class_def(&mut self, cd: &ClassDef<'_>) -> Option<u16> {
        let data = cd.data();
        if data.is_empty() {
            return None;
        }
        let key = (data.as_ptr().addr(), data.len());
        if let Some((pos, (_, val))) = self
            .class_defs
            .iter()
            .enumerate()
            .find(|(_, (k, _))| *k == key)
        {
            return val.as_ref().and_then(|_| u16::try_from(pos).ok());
        }
        let val = ClassValues::new_any(cd, &mut self.class_def_budget, LAZY_CLASS_MAX_SPAN);
        let ok = val.is_some();
        let idx = self.class_defs.len();
        self.class_defs.push((key, val));
        ok.then(|| u16::try_from(idx).ok()).flatten()
    }

    #[inline(always)]
    pub(crate) fn class_def_get(&self, idx: u16, cd: &ClassDef<'_>, glyph: GlyphId) -> u32 {
        match self
            .class_defs
            .get(idx as usize)
            .and_then(|(_, v)| v.as_ref())
        {
            Some(cv) => cv.get(glyph),
            None => cd.get(glyph),
        }
    }

    #[inline(always)]
    pub(crate) fn mark_set_covers(&mut self, gdef: &Gdef<'_>, set: u32, glyph: u32) -> bool {
        self.mark_pages.covers(gdef.mark_sets(), set, glyph)
    }

    #[inline(always)]
    pub(crate) fn context_covers(
        &self,
        slot: u32,
        glyph: GlyphId,
        gsub_bytes: Option<&[u8]>,
        gpos_bytes: Option<&[u8]>,
    ) -> bool {
        context_covers_in(&self.context_entries, slot, glyph, gsub_bytes, gpos_bytes)
    }

    #[inline(always)]
    pub(crate) fn context_sequence(&self, id: context_index::ContextSubtableId) -> Option<&[u32]> {
        context_sequence_in(&self.context_subtables, &self.context_slots, id)
    }

    #[inline(always)]
    pub(crate) fn context_chained(
        &self,
        id: context_index::ContextSubtableId,
    ) -> Option<(&[u32], &[u32], &[u32])> {
        context_chained_in(&self.context_subtables, &self.context_slots, id)
    }

    #[inline(always)]
    pub(crate) fn context_chained_with_anchor(
        &self,
        id: context_index::ContextSubtableId,
    ) -> Option<ChainedContextSlots<'_>> {
        context_chained_with_anchor_in(&self.context_subtables, &self.context_slots, id)
    }

    #[inline(always)]
    pub(crate) fn context_reverse_chain(
        &self,
        id: context_index::ContextSubtableId,
    ) -> Option<(&[u32], &[u32])> {
        context_reverse_chain_in(&self.context_subtables, &self.context_slots, id)
    }

    pub(crate) fn push_coverage_array(
        &mut self,
        table_kind: u8,
        table_bytes: Option<&[u8]>,
        array: sofel_font::read::layout::CoverageArray<'_>,
    ) -> Option<u32> {
        let len = array.len();
        if self
            .context_slots
            .len()
            .checked_add(len)
            .is_none_or(|t| t > context_index::MAX_CONTEXT_SLOTS)
        {
            return None;
        }
        let base_addr = table_bytes.map_or(0, |b| b.as_ptr().addr());
        let base_len = table_bytes.map_or(0, <[u8]>::len);
        for i in 0..len {
            let Ok(Some(cov)) = array.get(i) else {
                self.context_slots.push(0);
                continue;
            };
            if cov.num_records() == 0 {
                self.context_slots.push(0);
                continue;
            }
            let cov_data = cov.data();
            let offset = cov_data.as_ptr().addr().wrapping_sub(base_addr);
            if table_bytes.is_none() || offset.saturating_add(cov_data.len()) > base_len {
                self.context_slots.push(0);
                continue;
            }
            let Ok(off_u32) = u32::try_from(offset) else {
                return None;
            };
            let Ok(len_u32) = u32::try_from(cov_data.len()) else {
                return None;
            };
            let key = (table_kind, off_u32, len_u32);
            let entry_idx = if let Some(&existing) = self.context_seen.get(&key) {
                existing
            } else {
                if self.context_entries.len() >= context_index::MAX_UNIQUE_COVERAGES {
                    return None;
                }
                let idx = u32::try_from(self.context_entries.len()).ok()?;
                let entry = if let Some(g) = single_coverage_glyph(&cov) {
                    LazyCoverageEntry::Single(g)
                } else {
                    match CoverageBits::new_all(&cov, &mut self.context_budget) {
                        Some(bits) => LazyCoverageEntry::Bits(bits),
                        None => LazyCoverageEntry::TableSlice {
                            table_kind,
                            offset: off_u32,
                            len: len_u32,
                        },
                    }
                };
                self.context_entries.push(entry);
                self.context_seen.insert(key, idx);
                idx
            };
            self.context_slots.push(entry_idx);
        }
        u32::try_from(len).ok()
    }

    pub(crate) fn add_sequence_context(
        &mut self,
        table_kind: u8,
        table_bytes: Option<&[u8]>,
        coverages: sofel_font::read::layout::CoverageArray<'_>,
    ) -> Option<context_index::ContextSubtableId> {
        let start_usize = self.context_slots.len();
        let start = u32::try_from(start_usize).ok()?;
        let Some(len) = self.push_coverage_array(table_kind, table_bytes, coverages) else {
            self.context_slots.truncate(start_usize);
            return None;
        };
        self.push_context_subtable(
            start_usize,
            context_index::ContextSubtable::Sequence { start, len },
        )
    }

    #[inline]
    fn coverage_weight(&self, slot: u32) -> usize {
        match self.context_entries.get(slot as usize) {
            Some(LazyCoverageEntry::Empty) => 0,
            Some(LazyCoverageEntry::Single(_)) => 1,
            Some(LazyCoverageEntry::Bits(bits)) => bits.word_len().saturating_add(1),
            _ => usize::MAX / 2,
        }
    }

    pub(crate) fn add_chained_context(
        &mut self,
        table_kind: u8,
        table_bytes: Option<&[u8]>,
        backtrack: sofel_font::read::layout::CoverageArray<'_>,
        input: sofel_font::read::layout::CoverageArray<'_>,
        lookahead: sofel_font::read::layout::CoverageArray<'_>,
    ) -> Option<context_index::ContextSubtableId> {
        let start_usize = self.context_slots.len();
        let start = u32::try_from(start_usize).ok()?;
        let Some(bt_len_u32) = self.push_coverage_array(table_kind, table_bytes, backtrack) else {
            self.context_slots.truncate(start_usize);
            return None;
        };
        let Some(in_len_u32) = self.push_coverage_array(table_kind, table_bytes, input) else {
            self.context_slots.truncate(start_usize);
            return None;
        };
        let Some(la_len_u32) = self.push_coverage_array(table_kind, table_bytes, lookahead) else {
            self.context_slots.truncate(start_usize);
            return None;
        };
        let (Ok(bt_len), Ok(in_len), Ok(la_len)) = (
            u16::try_from(bt_len_u32),
            u16::try_from(in_len_u32),
            u16::try_from(la_len_u32),
        ) else {
            self.context_slots.truncate(start_usize);
            return None;
        };
        let mut anchor_part = context_index::ANCHOR_NONE;
        let mut anchor_idx = 0u8;
        let mut best_weight = usize::MAX;
        let bt_s = start_usize;
        let in_s = bt_s.saturating_add(bt_len_u32 as usize);
        let la_s = in_s.saturating_add(in_len_u32 as usize);
        for k in (0..bt_len_u32 as usize).rev() {
            let Ok(k_u8) = u8::try_from(k) else {
                continue;
            };
            if let Some(&slot) = self.context_slots.get(bt_s.wrapping_add(k)) {
                let w = self.coverage_weight(slot);
                if w < best_weight {
                    best_weight = w;
                    anchor_part = context_index::ANCHOR_BT;
                    anchor_idx = k_u8;
                    if w <= 1 {
                        break;
                    }
                }
            }
        }
        if best_weight > 1 {
            for k in (0..la_len_u32 as usize).rev() {
                let Ok(k_u8) = u8::try_from(k) else {
                    continue;
                };
                if let Some(&slot) = self.context_slots.get(la_s.wrapping_add(k)) {
                    let w = self.coverage_weight(slot);
                    if w < best_weight {
                        best_weight = w;
                        anchor_part = context_index::ANCHOR_LA;
                        anchor_idx = k_u8;
                        if w <= 1 {
                            break;
                        }
                    }
                }
            }
        }
        if best_weight > 1 {
            for k in (1..in_len_u32 as usize).rev() {
                let Ok(rel_u8) = u8::try_from(k.wrapping_sub(1)) else {
                    continue;
                };
                if let Some(&slot) = self.context_slots.get(in_s.wrapping_add(k)) {
                    let w = self.coverage_weight(slot);
                    if w < best_weight {
                        best_weight = w;
                        anchor_part = context_index::ANCHOR_IN;
                        anchor_idx = rel_u8;
                        if w <= 1 {
                            break;
                        }
                    }
                }
            }
        }
        self.push_context_subtable(
            start_usize,
            context_index::ContextSubtable::Chained {
                start,
                bt_len,
                in_len,
                la_len,
                anchor_part,
                anchor_idx,
            },
        )
    }

    pub(crate) fn add_reverse_chain_context(
        &mut self,
        table_kind: u8,
        table_bytes: Option<&[u8]>,
        backtrack: sofel_font::read::layout::CoverageArray<'_>,
        lookahead: sofel_font::read::layout::CoverageArray<'_>,
    ) -> Option<context_index::ContextSubtableId> {
        let start_usize = self.context_slots.len();
        let start = u32::try_from(start_usize).ok()?;
        let Some(bt_len) = self.push_coverage_array(table_kind, table_bytes, backtrack) else {
            self.context_slots.truncate(start_usize);
            return None;
        };
        let Some(la_len) = self.push_coverage_array(table_kind, table_bytes, lookahead) else {
            self.context_slots.truncate(start_usize);
            return None;
        };
        self.push_context_subtable(
            start_usize,
            context_index::ContextSubtable::ReverseChain {
                start,
                bt_len,
                la_len,
            },
        )
    }

    fn push_context_subtable(
        &mut self,
        start_usize: usize,
        sub: context_index::ContextSubtable,
    ) -> Option<context_index::ContextSubtableId> {
        let next = self.context_subtables.len().checked_add(1)?;
        let id = u32::try_from(next)
            .ok()
            .and_then(core::num::NonZeroU32::new);
        let Some(id) = id else {
            self.context_slots.truncate(start_usize);
            return None;
        };
        self.context_subtables.push(sub);
        Some(context_index::ContextSubtableId(id))
    }
}

/// Buffer-owned horizontal advance cache and variation scratch reused across
/// `shape` / `into_unicode` calls (ADR 0256).
const VERTICAL_CACHE_SLOTS: usize = 512;

#[derive(Clone, Copy)]
struct VerticalSlot {
    v_adv_glyph: u32,
    v_advance: i32,
    v_org_glyph: u32,
    x_origin: i32,
    y_origin: i32,
}

impl Default for VerticalSlot {
    fn default() -> Self {
        Self {
            v_adv_glyph: u32::MAX,
            v_advance: 0,
            v_org_glyph: u32::MAX,
            x_origin: 0,
            y_origin: 0,
        }
    }
}

#[derive(Clone)]
pub(crate) struct VerticalCache {
    font_serial: u64,
    x_scale: i32,
    y_scale: i32,
    coords: Vec<i32>,
    slots: [VerticalSlot; VERTICAL_CACHE_SLOTS],
}

impl VerticalCache {
    fn new() -> Self {
        Self {
            font_serial: 0,
            x_scale: 0,
            y_scale: 0,
            coords: Vec::new(),
            slots: [VerticalSlot::default(); VERTICAL_CACHE_SLOTS],
        }
    }

    fn bind(&mut self, font_serial: u64, x_scale: i32, y_scale: i32, coords: &[i32]) {
        let same_coords =
            (self.coords.is_empty() && coords.is_empty()) || self.coords.as_slice() == coords;
        if self.font_serial != font_serial
            || self.x_scale != x_scale
            || self.y_scale != y_scale
            || !same_coords
        {
            self.font_serial = font_serial;
            self.x_scale = x_scale;
            self.y_scale = y_scale;
            self.coords.clear();
            self.coords.extend_from_slice(coords);
            self.slots.fill(VerticalSlot::default());
        }
    }

    #[inline]
    pub(crate) fn v_metrics(&self, glyph: u32) -> Option<(i32, (i32, i32))> {
        if glyph == u32::MAX {
            return None;
        }
        let idx = usize::try_from(glyph & 511).ok()?;
        let slot = self.slots.get(idx)?;
        (slot.v_adv_glyph == glyph && slot.v_org_glyph == glyph)
            .then_some((slot.v_advance, (slot.x_origin, slot.y_origin)))
    }

    #[inline]
    pub(crate) fn v_advance(&self, glyph: u32) -> Option<i32> {
        if glyph == u32::MAX {
            return None;
        }
        let idx = usize::try_from(glyph & 511).ok()?;
        let slot = self.slots.get(idx)?;
        (slot.v_adv_glyph == glyph).then_some(slot.v_advance)
    }

    #[inline]
    pub(crate) fn put_v_advance(&mut self, glyph: u32, adv: i32) {
        if glyph == u32::MAX {
            return;
        }
        if let Some(slot) = usize::try_from(glyph & 511)
            .ok()
            .and_then(|idx| self.slots.get_mut(idx))
        {
            slot.v_adv_glyph = glyph;
            slot.v_advance = adv;
        }
    }

    #[inline]
    pub(crate) fn v_origin(&self, glyph: u32) -> Option<(i32, i32)> {
        if glyph == u32::MAX {
            return None;
        }
        let idx = usize::try_from(glyph & 511).ok()?;
        let slot = self.slots.get(idx)?;
        (slot.v_org_glyph == glyph).then_some((slot.x_origin, slot.y_origin))
    }

    #[inline]
    pub(crate) fn put_v_origin(&mut self, glyph: u32, x: i32, y: i32) {
        if glyph == u32::MAX {
            return;
        }
        if let Some(slot) = usize::try_from(glyph & 511)
            .ok()
            .and_then(|idx| self.slots.get_mut(idx))
        {
            slot.v_org_glyph = glyph;
            slot.x_origin = x;
            slot.y_origin = y;
        }
    }
}

pub(crate) struct RecycledAdvanceCache {
    font_serial: u64,
    coords: Vec<i32>,
    slots: [u64; 128],
    pub(crate) scratch: sofel_font::GlyphScratch,
    pub(crate) vertical: Option<Box<VerticalCache>>,
}

impl Clone for RecycledAdvanceCache {
    fn clone(&self) -> Self {
        Self {
            font_serial: self.font_serial,
            coords: self.coords.clone(),
            slots: self.slots,
            scratch: sofel_font::GlyphScratch::default(),
            vertical: self.vertical.clone(),
        }
    }
}

impl core::fmt::Debug for RecycledAdvanceCache {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("RecycledAdvanceCache")
            .field("font_serial", &self.font_serial)
            .field("coords", &self.coords)
            .finish()
    }
}

impl RecycledAdvanceCache {
    pub(crate) fn new() -> Self {
        Self {
            font_serial: 0,
            coords: Vec::new(),
            slots: [u64::MAX; 128],
            scratch: sofel_font::GlyphScratch::default(),
            vertical: None,
        }
    }

    pub(crate) fn bind(&mut self, instance: &Instance<'_, '_, '_, '_>) {
        let font_serial = instance.font().serial();
        let coords = instance.location().coords_normalized();
        let same_coords =
            (self.coords.is_empty() && coords.is_empty()) || self.coords.as_slice() == coords;
        if self.font_serial != font_serial || !same_coords {
            #[cfg(test)]
            if self.font_serial != 0 {
                cache_discard_counter::record();
            }
            self.font_serial = font_serial;
            self.coords.clear();
            self.coords.extend_from_slice(coords);
            self.slots.fill(u64::MAX);
        }
    }

    pub(crate) fn ensure_vertical(
        &mut self,
        instance: &Instance<'_, '_, '_, '_>,
        x_scale: i32,
        y_scale: i32,
    ) {
        let vc = self
            .vertical
            .get_or_insert_with(|| Box::new(VerticalCache::new()));
        vc.bind(
            instance.font().serial(),
            x_scale,
            y_scale,
            instance.location().coords_normalized(),
        );
    }

    #[inline]
    pub(crate) fn advance(&mut self, instance: &Instance<'_, '_, '_, '_>, glyph: u32) -> u32 {
        if glyph == u32::MAX {
            return instance.advance_with_scratch(GlyphId(glyph), &mut self.scratch);
        }
        let idx = usize::try_from(glyph & 127).unwrap_or(0);
        let cached = self.slots.get(idx).copied().unwrap_or(u64::MAX);
        if u32::try_from(cached >> 32).unwrap_or(u32::MAX) == glyph {
            return u32::try_from(cached & u64::from(u32::MAX)).unwrap_or(0);
        }
        let adv = instance.advance_with_scratch(GlyphId(glyph), &mut self.scratch);
        if let Some(slot) = self.slots.get_mut(idx) {
            *slot = (u64::from(glyph) << 32) | u64::from(adv);
        }
        adv
    }
}

/// The working buffer (`hb_buffer_t`).
#[derive(Clone, Debug)]
pub(crate) struct Buffer {
    pub(crate) flags: BufferFlags,
    pub(crate) cluster_level: ClusterLevel,
    pub(crate) replacement: u32,
    pub(crate) invisible: u32,
    pub(crate) not_found: u32,
    pub(crate) not_found_variation_selector: Option<u32>,
    pub(crate) random_state: u32,

    /// The direction while shaping.
    pub(crate) direction: Direction,
    /// The script while shaping; `None` is `HB_SCRIPT_INVALID`.
    pub(crate) script: Option<Script>,

    pub(crate) successful: bool,
    pub(crate) have_output: bool,
    pub(crate) have_separate_output: bool,
    pub(crate) have_positions: bool,

    pub(crate) idx: usize,
    pub(crate) len: usize,
    pub(crate) out_len: usize,

    /// How many items the buffer has room for (`allocated`). The arrays may
    /// be longer, from the text before.
    pub(crate) room: usize,
    pub(crate) soa: SoaColumns,
    /// The output columns while separate from `soa`.
    pub(crate) out_soa: SoaColumns,
    pub(crate) pos: Items<Pos>,
    pub(crate) recycled_infos: Vec<GlyphInfo>,
    pub(crate) recycled_positions: Vec<GlyphPosition>,
    pub(crate) lazy_cache: Option<Box<LazyLayoutCache>>,
    pub(crate) recycled_advance_cache: Option<Box<RecycledAdvanceCache>>,
    pub(crate) shape_count: u32,

    /// Pre-context (outward, index 0 nearest) and post-context.
    pub(crate) context: [[u32; CONTEXT_LENGTH]; 2],
    pub(crate) context_len: [usize; 2],

    pub(crate) serial: u8,
    pub(crate) scratch_flags: u32,
    pub(crate) max_len: usize,
    pub(crate) max_ops: i32,
    /// The digest of the glyphs in the buffer (`digest`).
    pub(crate) digest: Digest,
    /// Where walks over ignored glyphs ended, for the lookup being applied.
    pub(crate) skip_links: SkipLinks,
    /// Set by `unsafe_to_break`, for who wants to know whether it ran.
    pub(crate) broke: bool,
    /// The glyphs at the end of the buffer that were never output since the
    /// lookup began.
    pub(crate) clean_tail: usize,
    /// Set during shaping when a non-Default/non-Dumber shaper or callback
    /// writes `syllables` or shaper `cold` fields.
    pub(crate) shaper_dirty: bool,
    /// Prefix length in `soa` whose `syllables` and `cold` may carry stale
    /// shaper fields across `Buffer::clear`.
    pub(crate) shaper_dirty_len: usize,
    /// Reusable scratch indices for USE syllable segmentation (`len > 64`).
    pub(crate) use_kept: Vec<usize>,
}

impl Default for Buffer {
    fn default() -> Buffer {
        Buffer::new()
    }
}

#[allow(dead_code)] // Some items serve the shapers of ADR 0024.
impl Buffer {
    pub(crate) fn new() -> Buffer {
        Buffer {
            flags: BufferFlags::DEFAULT,
            cluster_level: ClusterLevel::MonotoneGraphemes,
            replacement: REPLACEMENT_CHARACTER,
            invisible: 0,
            not_found: 0,
            not_found_variation_selector: None,
            random_state: 1,
            direction: Direction::Ltr,
            script: None,
            successful: true,
            have_output: false,
            have_separate_output: false,
            have_positions: false,
            idx: 0,
            len: 0,
            out_len: 0,
            room: 0,
            soa: SoaColumns::new(),
            out_soa: SoaColumns::new(),
            pos: Items::new(),
            recycled_infos: Vec::new(),
            recycled_positions: Vec::new(),
            lazy_cache: None,
            recycled_advance_cache: None,
            shape_count: 0,
            context: [[0; CONTEXT_LENGTH]; 2],
            context_len: [0; 2],
            serial: 0,
            scratch_flags: 0,
            max_len: MAX_LEN_DEFAULT,
            max_ops: MAX_OPS_DEFAULT,
            digest: Digest::default(),
            skip_links: SkipLinks::default(),
            broke: false,
            clean_tail: 0,
            shaper_dirty: false,
            shaper_dirty_len: 0,
            use_kept: Vec::new(),
        }
    }

    /// `hb_buffer_t::clear`: the contents go, the settings and caches stay.
    pub(crate) fn clear(&mut self) {
        self.direction = Direction::Ltr;
        self.script = None;
        self.successful = true;
        self.have_output = false;
        self.have_separate_output = false;
        self.have_positions = false;
        self.idx = 0;
        self.len = 0;
        self.out_len = 0;
        self.room = self.soa.len().min(self.pos.v.len());
        self.shaper_dirty = false;
        self.recycled_infos.clear();
        self.recycled_positions.clear();
        self.context_len = [0; 2];
        self.serial = 0;
        self.random_state = 1;
        self.scratch_flags = 0;
    }

    #[inline]
    pub(crate) fn info_at(&self, i: usize) -> Info {
        self.soa.get_info(i)
    }

    #[inline]
    pub(crate) fn set_info_at(&mut self, i: usize, info: Info) {
        if info.lig_props != 0 {
            self.scratch_flags |= scratch::HAS_LIG_PROPS;
        }
        self.soa.set_info(i, info);
    }

    #[inline]
    pub(crate) fn out_soa(&self) -> &SoaColumns {
        if self.have_separate_output {
            &self.out_soa
        } else {
            &self.soa
        }
    }

    #[inline]
    pub(crate) fn out_soa_mut(&mut self) -> &mut SoaColumns {
        if self.have_separate_output {
            &mut self.out_soa
        } else {
            &mut self.soa
        }
    }

    #[inline]
    pub(crate) fn out_info_at(&self, i: usize) -> Info {
        self.out_soa().get_info(i)
    }

    #[inline]
    pub(crate) fn set_out_info_at(&mut self, i: usize, info: Info) {
        if info.lig_props != 0 {
            self.scratch_flags |= scratch::HAS_LIG_PROPS;
        }
        self.out_soa_mut().set_info(i, info);
    }

    #[inline]
    pub(crate) fn cur_info(&self, i: usize) -> Info {
        self.soa.get_info(self.idx.wrapping_add(i))
    }

    #[inline]
    pub(crate) fn cur_pos_mut(&mut self) -> &mut Pos {
        let at = self.idx;
        &mut self.pos[at]
    }

    #[inline]
    pub(crate) fn prev_info(&self) -> Info {
        self.out_soa().get_info(self.out_len.wrapping_sub(1))
    }

    /// The positions `0..len`.
    pub(crate) fn positions_mut(&mut self) -> &mut [Pos] {
        let len = self.len;
        self.pos.range_mut(0, len)
    }

    /// `backtrack_len`.
    pub(crate) fn backtrack_len(&self) -> usize {
        if self.have_output {
            self.out_len
        } else {
            self.idx
        }
    }
    /// `lookahead_len`.
    pub(crate) fn lookahead_len(&self) -> usize {
        self.len.saturating_sub(self.idx)
    }

    /// `next_serial`.
    pub(crate) fn next_serial(&mut self) -> u8 {
        self.serial = self.serial.wrapping_add(1);
        if self.serial == 0 {
            self.serial = 1;
        }
        self.serial
    }

    /// `_hb_allocate_lig_id`.
    pub(crate) fn allocate_lig_id(&mut self) -> u8 {
        loop {
            let id = self.next_serial() & 0x07;
            if id != 0 {
                return id;
            }
        }
    }

    /// `hb_buffer_t::add`.
    pub(crate) fn add(&mut self, codepoint: u32, cluster: u32) {
        if !self.ensure(self.len.wrapping_add(1)) {
            return;
        }
        let at = self.len;
        self.soa.set_codepoint_at(at, codepoint);
        self.soa.set_cluster_val_at(at, cluster);
        self.soa.wipe(at, at.wrapping_add(1));
        self.len = at.wrapping_add(1);
    }

    /// `hb_buffer_t::add_info`.
    pub(crate) fn add_info(&mut self, info: Info) {
        if !self.ensure(self.len.wrapping_add(1)) {
            return;
        }
        if info.lig_props != 0 {
            self.scratch_flags |= scratch::HAS_LIG_PROPS;
        }
        let at = self.len;
        self.soa.set_info(at, info);
        self.len = at.wrapping_add(1);
    }

    /// Adds text as `hb_buffer_add_utf` does.
    pub(crate) fn add_utf<U: Utf>(
        &mut self,
        text: &[U::Unit],
        item_offset: usize,
        item_len: Option<usize>,
    ) {
        let text_len = text.len();
        let item_offset = item_offset.min(text_len);
        let item_len = item_len
            .unwrap_or(usize::MAX)
            .min(text_len.wrapping_sub(item_offset));
        if item_len > 0x7FFF_FFFF / 8 {
            return;
        }
        let replacement = self.replacement;
        let next = if self.len == 0
            && item_offset == 0
            && item_len < self.room
            && let (Some(tail), Some(cps), Some(clusters)) = (
                text.get(..item_len),
                self.soa.codepoints.get_mut(..self.room.saturating_sub(1)),
                self.soa.clusters.get_mut(..self.room.saturating_sub(1)),
            ) {
            let (consumed, n_added) = U::add_chunk(tail, replacement, cps, clusters, 0);
            self.len = n_added;
            if self.shaper_dirty_len > 0 {
                self.soa.wipe_shaper(0, n_added.min(self.shaper_dirty_len));
            }
            consumed
        } else {
            let unit = core::mem::size_of::<U::Unit>();
            if !self.ensure(self.len.wrapping_add(item_len.wrapping_mul(unit) / 4)) {
                return;
            }
            if self.len == 0 && item_offset > 0 {
                self.context_len[0] = 0;
                let mut prev = item_offset;
                while prev > 0 && self.context_len[0] < CONTEXT_LENGTH {
                    let Some((u, n)) = text.get(..prev).and_then(|t| U::prev(t, replacement))
                    else {
                        break;
                    };
                    prev = prev.saturating_sub(n);
                    let k = self.context_len[0];
                    if let Some(slot) = self.context[0].get_mut(k) {
                        *slot = u;
                    }
                    self.context_len[0] = k.wrapping_add(1);
                }
            }
            let end = item_offset.wrapping_add(item_len);
            let mut next = item_offset;
            let first = self.len;
            while next < end {
                // As many as fit without growing; `ensure` keeps one item free.
                let at = self.len;
                let most = self.room.saturating_sub(1).max(at);
                let (Some(tail), Some(cps), Some(clusters)) = (
                    text.get(next..end),
                    self.soa.codepoints.get_mut(at..most),
                    self.soa.clusters.get_mut(at..most),
                ) else {
                    break;
                };
                let (consumed, n_added) = U::add_chunk(tail, replacement, cps, clusters, next);
                next = next.wrapping_add(consumed);
                self.len = at.wrapping_add(n_added);
                if next < end && !self.ensure(self.len.wrapping_add(1)) {
                    // Nothing more fits; the rest is read for the context.
                    next = end;
                }
            }
            if self.shaper_dirty_len > 0 && first < self.shaper_dirty_len {
                self.soa
                    .wipe_shaper(first, self.len.min(self.shaper_dirty_len));
            }
            next
        };
        self.context_len[1] = if next < text_len {
            text.get(next..)
                .map_or(0, |t| U::add_context(t, replacement, &mut self.context[1]))
        } else {
            0
        };
    }

    /// `ensure`: room for `size` items.
    #[must_use]
    pub(crate) fn ensure(&mut self, size: usize) -> bool {
        if size == 0 || size < self.room {
            return true;
        }
        self.enlarge(size)
    }

    /// `enlarge`: grows the arrays as HarfBuzz does, failing past
    /// `max_len`.
    #[must_use]
    fn enlarge(&mut self, size: usize) -> bool {
        if size > self.max_len {
            self.successful = false;
            return false;
        }
        if !self.successful {
            return false;
        }
        let mut allocated = self.room;
        while size >= allocated {
            allocated = allocated.saturating_add((allocated >> 1).saturating_add(32));
        }
        self.room = allocated;
        self.soa.grow(allocated);
        if self.pos.v.len() < allocated {
            self.pos.v.resize(allocated, Pos::default());
        }
        if self.have_separate_output {
            self.out_soa.grow(allocated);
        }
        true
    }

    #[inline(always)]
    fn ensure_output(&mut self) {
        if !self.have_output {
            self.have_output = true;
            self.out_len = self.idx;
        }
    }

    /// `make_room_for`.
    #[must_use]
    pub(crate) fn make_room_for(&mut self, num_in: usize, num_out: usize) -> bool {
        self.ensure_output();
        if !self.ensure(self.out_len.wrapping_add(num_out)) {
            return false;
        }
        if !self.have_separate_output
            && self.out_len.wrapping_add(num_out) > self.idx.wrapping_add(num_in)
        {
            self.have_separate_output = true;
            self.out_soa.grow(self.room);
            let out_len = self.out_len;
            self.out_soa.copy_from(&self.soa, 0, 0, out_len);
            if let Some(lc) = self.lazy_cache.as_deref_mut()
                && lc.column_word != usize::MAX
            {
                lc.column_tail_only = true;
            }
        }
        true
    }

    /// `shift_forward`.
    #[must_use]
    fn shift_forward(&mut self, count: usize) -> bool {
        if !self.ensure(self.len.wrapping_add(count)) {
            return false;
        }
        self.charge(self.len.wrapping_sub(self.idx));
        if self.max_ops < 0 {
            self.successful = false;
            return false;
        }
        let (idx, len) = (self.idx, self.len);
        let end = len.wrapping_add(count);
        if idx <= len && end <= self.room {
            self.soa.copy_within(idx, len, idx.wrapping_add(count));
        }
        if idx.wrapping_add(count) > len {
            self.soa.clear_range(len, idx.wrapping_add(count));
        }
        self.len = end;
        self.idx = idx.wrapping_add(count);
        self.skip_links.forget_all_fore();
        if let Some(lc) = self.lazy_cache.as_deref_mut()
            && lc.column_word != usize::MAX
        {
            lc.column_tail_only = true;
        }
        true
    }

    /// Lowers `max_ops` by `n`.
    pub(crate) fn charge(&mut self, n: usize) {
        let n = i32::try_from(n).unwrap_or(i32::MAX);
        self.max_ops = self.max_ops.saturating_sub(n);
    }

    /// `clear_output`.
    pub(crate) fn clear_output(&mut self) {
        self.have_output = true;
        self.have_positions = false;
        self.idx = 0;
        self.out_len = 0;
        self.have_separate_output = false;
        self.skip_links.reset();
    }

    /// `clear_output` preserving valid `skip_links` across in-order GSUB passes,
    /// deferring `have_output` until the first substitution writes to the buffer.
    pub(crate) fn prepare_deferred_output(&mut self) {
        self.have_output = false;
        self.have_positions = false;
        self.idx = 0;
        self.out_len = 0;
        self.have_separate_output = false;
    }

    /// `clear_output` preserving valid `skip_links` across in-order GSUB passes.
    pub(crate) fn clear_output_preserving_links(&mut self) {
        self.have_output = true;
        self.have_positions = false;
        self.idx = 0;
        self.out_len = 0;
        self.have_separate_output = false;
    }

    /// `clear_positions` flags without zeroing `pos`.
    #[inline]
    pub(crate) fn prepare_positions(&mut self) {
        self.have_output = false;
        self.have_positions = true;
        self.out_len = 0;
        self.have_separate_output = false;
    }

    /// `clear_positions`.
    pub(crate) fn clear_positions(&mut self) {
        self.have_output = false;
        self.have_positions = true;
        self.out_len = 0;
        self.have_separate_output = false;
        let len = self.len;
        for p in self.pos.range_mut(0, len) {
            *p = Pos::default();
        }
    }

    /// `sync`.
    pub(crate) fn sync(&mut self) -> bool {
        self.sync_with_links(true)
    }

    /// `sync`, resetting `skip_links` only when requested (e.g. when a lookup modified the buffer).
    #[inline]
    pub(crate) fn sync_with_links(&mut self, reset_links: bool) -> bool {
        if !self.have_output {
            if reset_links || !self.successful {
                self.skip_links.reset();
            }
            self.idx = 0;
            self.out_len = 0;
            self.have_separate_output = false;
            return self.successful;
        }
        if !reset_links
            && self.successful
            && self.have_output
            && !self.have_separate_output
            && self.out_len == self.idx
        {
            self.have_output = false;
            self.out_len = 0;
            self.idx = 0;
            if let Some(lc) = self.lazy_cache.as_deref_mut()
                && lc.column_tail_only
            {
                lc.column_word = usize::MAX;
                lc.column_tail_only = false;
            }
            return true;
        }
        self.sync_with_links_slow(reset_links)
    }

    fn sync_with_links_slow(&mut self, reset_links: bool) -> bool {
        let ok = self.successful && self.next_glyphs(self.len.wrapping_sub(self.idx));
        if reset_links || ok != self.successful || self.have_separate_output {
            self.skip_links.reset();
        }
        if ok {
            if self.have_separate_output {
                core::mem::swap(&mut self.soa, &mut self.out_soa);
            }
            self.len = self.out_len;
        }
        self.have_output = false;
        self.have_separate_output = false;
        self.out_len = 0;
        self.idx = 0;
        if let Some(lc) = self.lazy_cache.as_deref_mut()
            && lc.column_tail_only
        {
            lc.column_word = usize::MAX;
            lc.column_tail_only = false;
        }
        ok
    }

    /// `next_glyph`.
    pub(crate) fn next_glyph(&mut self) -> bool {
        if self.have_output {
            if self.have_separate_output || self.out_len != self.idx {
                if !self.ensure(self.out_len.wrapping_add(1)) {
                    return false;
                }
                let src = self.idx;
                let dst = self.out_len;
                if self.have_separate_output {
                    self.out_soa.copy_item_from(&self.soa, dst, src);
                } else {
                    self.soa.copy_item(dst, src);
                }
            }
            self.out_len = self.out_len.wrapping_add(1);
        }
        self.idx = self.idx.wrapping_add(1);
        true
    }

    /// `next_glyphs`.
    pub(crate) fn next_glyphs(&mut self, n: usize) -> bool {
        if self.have_output {
            if self.have_separate_output || self.out_len != self.idx {
                if !self.ensure(self.out_len.wrapping_add(n)) {
                    return false;
                }
                self.copy_to_out(self.idx, self.out_len, n);
            }
            self.out_len = self.out_len.wrapping_add(n);
        }
        self.idx = self.idx.wrapping_add(n);
        true
    }

    /// Copies `soa[src..src + n]` to `out_soa[dst..dst + n]` (memmove).
    fn copy_to_out(&mut self, src: usize, dst: usize, n: usize) {
        if self.have_separate_output {
            self.out_soa.copy_from(&self.soa, src, dst, n);
        } else {
            self.soa.copy_within(src, src.saturating_add(n), dst);
        }
    }

    /// Copies `out_soa[src..src + n]` to `soa[dst..dst + n]` (memmove).
    fn copy_from_out(&mut self, src: usize, dst: usize, n: usize) {
        if self.have_separate_output {
            self.soa.copy_from(&self.out_soa, src, dst, n);
        } else {
            self.soa.copy_within(src, src.saturating_add(n), dst);
        }
    }

    /// `skip_glyph`.
    pub(crate) fn skip_glyph(&mut self) {
        self.idx = self.idx.wrapping_add(1);
    }

    /// `replace_glyphs`.
    pub(crate) fn replace_glyphs(&mut self, num_in: usize, num_out: usize, glyphs: &[u32]) -> bool {
        if !self.make_room_for(num_in, num_out) {
            return false;
        }
        if (num_in != num_out || self.have_separate_output)
            && let Some(lc) = self.lazy_cache.as_deref_mut()
            && lc.column_word != usize::MAX
        {
            lc.column_tail_only = true;
        }
        self.merge_clusters(self.idx, self.idx.wrapping_add(num_in));
        let orig = if self.idx < self.len {
            self.cur_info(0)
        } else {
            self.prev_info()
        };
        // Invariant: `orig` is copied from an existing buffer slot whose
        // `HAS_LIG_PROPS` flag is already tracked when `orig.lig_props != 0`.
        debug_assert!(orig.lig_props == 0 || (self.scratch_flags & scratch::HAS_LIG_PROPS) != 0);
        let out_len = self.out_len;
        for (k, &g) in glyphs.iter().take(num_out).enumerate() {
            let mut item = orig;
            item.codepoint = g;
            self.out_soa_mut().set_info(out_len.wrapping_add(k), item);
        }
        self.idx = self.idx.wrapping_add(num_in);
        self.out_len = out_len.wrapping_add(num_out);
        true
    }

    /// `replace_glyph`.
    #[inline]
    pub(crate) fn replace_glyph(&mut self, glyph: u32) -> bool {
        self.ensure_output();
        if !self.have_separate_output
            && self.out_len == self.idx
            && self.idx < self.len
            && self.out_len < self.room
            && self.out_len < self.max_len
        {
            if let Some(slot) = self.soa.codepoints.get_mut(self.out_len) {
                *slot = glyph;
            }
            self.idx = self.idx.wrapping_add(1);
            self.out_len = self.out_len.wrapping_add(1);
            return true;
        }
        self.replace_glyphs(1, 1, &[glyph])
    }

    /// `output_glyph`.
    #[inline]
    pub(crate) fn output_glyph(&mut self, glyph: u32) -> bool {
        if self.idx < self.len {
            if !self.make_room_for(0, 1) {
                return false;
            }
            let at = self.out_len;
            let src = self.idx;
            if self.have_separate_output {
                self.out_soa.copy_item_from(&self.soa, at, src);
                if let Some(cp) = self.out_soa.codepoints.get_mut(at) {
                    *cp = glyph;
                }
            } else {
                self.soa.copy_item(at, src);
                if let Some(cp) = self.soa.codepoints.get_mut(at) {
                    *cp = glyph;
                }
            }
            self.out_len = at.wrapping_add(1);
            return true;
        }
        self.replace_glyphs(0, 1, &[glyph])
    }

    /// `output_info`.
    pub(crate) fn output_info(&mut self, info: Info) -> bool {
        // Invariant: callers pass either `lig_props == 0` items or copies of
        // existing buffer items whose `HAS_LIG_PROPS` flag is already tracked.
        debug_assert!(info.lig_props == 0 || (self.scratch_flags & scratch::HAS_LIG_PROPS) != 0);
        if !self.make_room_for(0, 1) {
            return false;
        }
        let at = self.out_len;
        self.out_soa_mut().set_info(at, info);
        self.out_len = at.wrapping_add(1);
        true
    }

    /// `copy_glyph`.
    pub(crate) fn copy_glyph(&mut self) -> bool {
        let item = self.cur_info(0);
        self.output_info(item)
    }

    /// `move_to`: `i` is an output index.
    pub(crate) fn move_to(&mut self, i: usize) -> bool {
        if !self.successful {
            return false;
        }
        if !self.have_output {
            self.idx = i;
            return true;
        }
        if self.out_len < i {
            let count = i.wrapping_sub(self.out_len);
            if !self.make_room_for(count, count) {
                return false;
            }
            self.charge(count);
            if self.max_ops < 0 {
                self.successful = false;
                return false;
            }
            self.copy_to_out(self.idx, self.out_len, count);
            self.idx = self.idx.wrapping_add(count);
            self.out_len = self.out_len.wrapping_add(count);
        } else if self.out_len > i {
            let count = self.out_len.wrapping_sub(i);
            if self.idx < count && !self.shift_forward(count.wrapping_sub(self.idx)) {
                return false;
            }
            self.charge(count);
            if self.max_ops < 0 {
                self.successful = false;
                return false;
            }
            self.clean_tail = self.clean_tail.min(self.len.saturating_sub(self.idx));
            self.idx = self.idx.wrapping_sub(count);
            self.out_len = self.out_len.wrapping_sub(count);
            self.copy_from_out(self.out_len, self.idx, count);
            self.skip_links.forget_back(self.out_len);
            self.skip_links
                .forget_fore(self.idx, self.idx.wrapping_add(count));
        }
        true
    }

    /// `sync_so_far`.
    pub(crate) fn sync_so_far(&mut self) -> isize {
        let had_output = self.have_output;
        let out_i = self.out_len;
        let i = self.idx;
        let old_idx = self.idx;
        self.idx = if self.sync() { out_i } else { i };
        if had_output {
            self.have_output = true;
            self.out_len = self.idx;
        }
        isize::try_from(self.idx)
            .unwrap_or(0)
            .wrapping_sub(isize::try_from(old_idx).unwrap_or(0))
    }

    /// `set_masks`.
    pub(crate) fn set_masks(&mut self, value: Mask, mask: Mask, start: u32, end: u32) {
        if mask == 0 {
            return;
        }
        let not_mask = !mask;
        let value = value & mask;
        self.charge(self.len);
        if self.max_ops < 0 {
            self.successful = false;
        }
        let global = start == 0 && end == u32::MAX;
        let len = self.len;
        if global {
            for m in self.soa.masks.get_mut(..len).unwrap_or_default() {
                *m = (*m & not_mask) | value;
            }
        } else if let (Some(masks), Some(clusters)) =
            (self.soa.masks.get_mut(..len), self.soa.clusters.get(..len))
        {
            for (m, &c) in masks.iter_mut().zip(clusters) {
                if start <= c && c < end {
                    *m = (*m & not_mask) | value;
                }
            }
        }
    }

    /// `update_digest`.
    pub(crate) fn update_digest(&mut self) {
        let mut d = Digest::default();
        for &cp in self.soa.codepoints.get(..self.len).unwrap_or_default() {
            d.add(cp);
        }
        self.digest = d;
    }

    /// `clear_glyph_flags`.
    pub(crate) fn clear_glyph_flags(&mut self) {
        for m in self.soa.masks.get_mut(..self.len).unwrap_or_default() {
            *m &= !GlyphFlags::DEFINED.0;
        }
    }

    /// `add_masks`.
    pub(crate) fn add_masks(&mut self, mask: Mask) {
        for m in self.soa.masks.get_mut(..self.len).unwrap_or_default() {
            *m |= mask;
        }
    }

    /// `set_cluster`.
    pub(crate) fn set_cluster(info: &mut Info, cluster: u32, mask: Mask) {
        if info.cluster != cluster {
            info.mask = (info.mask & !GlyphFlags::DEFINED.0) | (mask & GlyphFlags::DEFINED.0);
        }
        info.cluster = cluster;
    }

    /// `merge_clusters`.
    pub(crate) fn merge_clusters(&mut self, start: usize, end: usize) {
        if end.wrapping_sub(start) < 2 || end < start {
            return;
        }
        if !self.cluster_level.is_monotone() {
            self.unsafe_to_break(start, end);
            return;
        }
        self.merge_clusters_impl(start, end);
    }

    /// `merge_grapheme_clusters`.
    pub(crate) fn merge_grapheme_clusters(&mut self, start: usize, end: usize) {
        if end.wrapping_sub(start) < 2 || end < start {
            return;
        }
        if !self.cluster_level.is_graphemes() {
            self.unsafe_to_break(start, end);
            return;
        }
        self.merge_clusters_impl(start, end);
    }

    fn merge_clusters_impl(&mut self, mut start: usize, mut end: usize) {
        let (first_c, last_c, cluster) = if let Some(cs) = self.soa.clusters.get(start..end)
            && let (Some(&first), Some(&last)) = (cs.first(), cs.last())
        {
            let mut min_c = first;
            for &c in cs.get(1..).unwrap_or(&[]) {
                min_c = min_c.min(c);
            }
            (first, last, min_c)
        } else {
            let first = self.soa.clusters.get(start).copied().unwrap_or(0);
            let last = self
                .soa
                .clusters
                .get(end.wrapping_sub(1))
                .copied()
                .unwrap_or(0);
            let mut min_c = first;
            for &c in self
                .soa
                .clusters
                .get(start.wrapping_add(1)..end)
                .unwrap_or(&[])
            {
                min_c = min_c.min(c);
            }
            (first, last, min_c)
        };
        if self.successful {
            if cluster != last_c {
                while end < self.len
                    && self
                        .soa
                        .clusters
                        .get(end.wrapping_sub(1))
                        .copied()
                        .unwrap_or(0)
                        == self.soa.clusters.get(end).copied().unwrap_or(0)
                {
                    end = end.wrapping_add(1);
                }
            }
            if cluster != first_c {
                while self.idx < start
                    && self
                        .soa
                        .clusters
                        .get(start.wrapping_sub(1))
                        .copied()
                        .unwrap_or(0)
                        == self.soa.clusters.get(start).copied().unwrap_or(0)
                {
                    start = start.wrapping_sub(1);
                }
            }
            if self.idx == start && first_c != cluster {
                let bt_len = self.backtrack_len();
                let mut i = bt_len;
                while i > 0
                    && self
                        .out_soa()
                        .clusters
                        .get(i.wrapping_sub(1))
                        .copied()
                        .unwrap_or(0)
                        == first_c
                {
                    let at = i.wrapping_sub(1);
                    self.out_soa_mut().set_cluster_at(at, cluster, 0);
                    i = at;
                }
                self.charge(bt_len.wrapping_sub(i));
            }
        }
        self.charge(end.wrapping_sub(start));
        if self.max_ops < 0 {
            self.successful = false;
        }
        for i in start..end {
            self.soa.set_cluster_at(i, cluster, 0);
        }
    }

    /// `merge_out_clusters`.
    pub(crate) fn merge_out_clusters(&mut self, start: usize, end: usize) {
        if end.wrapping_sub(start) < 2 || end < start {
            return;
        }
        if !self.cluster_level.is_monotone() {
            return;
        }
        self.merge_out_clusters_impl(start, end);
    }

    /// `merge_out_grapheme_clusters`.
    pub(crate) fn merge_out_grapheme_clusters(&mut self, start: usize, end: usize) {
        if end.wrapping_sub(start) < 2 || end < start {
            return;
        }
        if !self.cluster_level.is_graphemes() {
            return;
        }
        self.merge_out_clusters_impl(start, end);
    }

    fn merge_out_clusters_impl(&mut self, mut start: usize, mut end: usize) {
        let mut cluster = self.out_soa().clusters.get(start).copied().unwrap_or(0);
        for &c in self
            .out_soa()
            .clusters
            .get(start.wrapping_add(1)..end)
            .unwrap_or(&[])
        {
            cluster = cluster.min(c);
        }
        if self.successful {
            if cluster != self.out_soa().clusters.get(start).copied().unwrap_or(0) {
                while start > 0
                    && self
                        .out_soa()
                        .clusters
                        .get(start.wrapping_sub(1))
                        .copied()
                        .unwrap_or(0)
                        == self.out_soa().clusters.get(start).copied().unwrap_or(0)
                {
                    start = start.wrapping_sub(1);
                }
            }
            if cluster
                != self
                    .out_soa()
                    .clusters
                    .get(end.wrapping_sub(1))
                    .copied()
                    .unwrap_or(0)
            {
                while end < self.out_len
                    && self
                        .out_soa()
                        .clusters
                        .get(end.wrapping_sub(1))
                        .copied()
                        .unwrap_or(0)
                        == self.out_soa().clusters.get(end).copied().unwrap_or(0)
                {
                    end = end.wrapping_add(1);
                }
            }
            if end == self.out_len
                && self
                    .out_soa()
                    .clusters
                    .get(end.wrapping_sub(1))
                    .copied()
                    .unwrap_or(0)
                    != cluster
            {
                let target = self
                    .out_soa()
                    .clusters
                    .get(end.wrapping_sub(1))
                    .copied()
                    .unwrap_or(0);
                let mut i = self.idx;
                while i < self.len && self.soa.clusters.get(i).copied().unwrap_or(0) == target {
                    self.soa.set_cluster_at(i, cluster, 0);
                    i = i.wrapping_add(1);
                }
                self.charge(i.wrapping_sub(self.idx));
            }
        }
        self.charge(end.wrapping_sub(start));
        if self.max_ops < 0 {
            self.successful = false;
        }
        for i in start..end {
            self.out_soa_mut().set_cluster_at(i, cluster, 0);
        }
    }

    /// `delete_glyph`.
    pub(crate) fn delete_glyph(&mut self) {
        self.ensure_output();
        let cluster = self.soa.clusters.get(self.idx).copied().unwrap_or(0);
        let survives = (self.idx.wrapping_add(1) < self.len
            && cluster
                == self
                    .soa
                    .clusters
                    .get(self.idx.wrapping_add(1))
                    .copied()
                    .unwrap_or(0))
            || (self.out_len > 0 && cluster == self.prev_info().cluster);
        if !survives {
            if self.out_len > 0 {
                if cluster < self.prev_info().cluster && self.successful {
                    let mask = self.soa.masks.get(self.idx).copied().unwrap_or(0);
                    let old = self.prev_info().cluster;
                    let mut i = self.out_len;
                    while i > 0
                        && self
                            .out_soa()
                            .clusters
                            .get(i.wrapping_sub(1))
                            .copied()
                            .unwrap_or(0)
                            == old
                    {
                        let at = i.wrapping_sub(1);
                        self.out_soa_mut().set_cluster_at(at, cluster, mask);
                        i = at;
                    }
                    self.charge(self.out_len.wrapping_sub(i));
                    if self.max_ops < 0 {
                        self.successful = false;
                    }
                }
            } else if self.idx.wrapping_add(1) < self.len {
                self.merge_clusters(self.idx, self.idx.wrapping_add(2));
            }
        }
        if let Some(lc) = self.lazy_cache.as_deref_mut()
            && lc.column_word != usize::MAX
        {
            lc.column_tail_only = true;
        }
        self.skip_glyph();
    }

    /// `delete_glyphs_inplace`.
    pub(crate) fn delete_glyphs_inplace(&mut self, filter: impl Fn(&Info) -> bool) {
        self.delete_glyphs_inplace_soa(|soa, i| filter(&soa.get_info(i)));
    }

    pub(crate) fn delete_glyphs_inplace_soa(
        &mut self,
        filter: impl Fn(&SoaColumns, usize) -> bool,
    ) {
        let mut j = 0usize;
        let count = self.len;
        for i in 0..count {
            if filter(&self.soa, i) {
                let cluster = self.soa.cluster_at(i);
                if i.wrapping_add(1) < count && cluster == self.soa.cluster_at(i.wrapping_add(1)) {
                    continue;
                }
                if j > 0 {
                    if cluster < self.soa.cluster_at(j.wrapping_sub(1)) && self.successful {
                        let mask = self.soa.mask_at(i);
                        let old = self.soa.cluster_at(j.wrapping_sub(1));
                        let mut k = j;
                        while k > 0 && self.soa.cluster_at(k.wrapping_sub(1)) == old {
                            let at = k.wrapping_sub(1);
                            self.soa.set_cluster_at(at, cluster, mask);
                            k = at;
                        }
                        self.charge(j.wrapping_sub(k));
                        if self.max_ops < 0 {
                            self.successful = false;
                        }
                    }
                    continue;
                }
                if i.wrapping_add(1) < count {
                    self.merge_clusters(i, i.wrapping_add(2));
                }
                continue;
            }
            if j != i {
                self.soa.copy_item(j, i);
                if let Some(&p) = self.pos.v.get(i)
                    && let Some(slot) = self.pos.v.get_mut(j)
                {
                    *slot = p;
                }
            }
            j = j.wrapping_add(1);
        }
        self.len = j;
    }

    /// `reverse_range`.
    pub(crate) fn reverse_range(&mut self, start: usize, end: usize) {
        self.soa.reverse_range(start, end);
        if self.have_positions {
            self.pos.range_mut(start, end).reverse();
        }
    }

    /// `reverse`.
    pub(crate) fn reverse(&mut self) {
        self.reverse_range(0, self.len);
    }

    /// Reverses only the columns read by post-position final output (`ShapedBuffer`).
    pub(crate) fn reverse_output(&mut self) {
        self.soa.reverse_output(self.len);
        if self.have_positions {
            self.pos.range_mut(0, self.len).reverse();
        }
    }

    /// `reverse_groups`.
    pub(crate) fn reverse_groups(
        &mut self,
        group: impl Fn(&SoaColumns, usize, usize) -> bool,
        merge: bool,
    ) {
        if self.len == 0 {
            return;
        }
        let mut start = 0usize;
        let mut i = 1usize;
        while i < self.len {
            if !group(&self.soa, i.wrapping_sub(1), i) {
                if merge {
                    self.merge_clusters(start, i);
                }
                self.reverse_range(start, i);
                start = i;
            }
            i = i.wrapping_add(1);
        }
        if merge {
            self.merge_clusters(start, i);
        }
        self.reverse_range(start, i);
        self.reverse();
    }

    /// `reverse_clusters`.
    pub(crate) fn reverse_clusters(&mut self) {
        self.reverse_groups(|soa, a, b| soa.cluster_at(a) == soa.cluster_at(b), false);
    }

    /// `group_end`.
    pub(crate) fn group_end(
        &self,
        mut start: usize,
        group: impl Fn(&SoaColumns, usize, usize) -> bool,
    ) -> usize {
        start = start.wrapping_add(1);
        while start < self.len && group(&self.soa, start.wrapping_sub(1), start) {
            start = start.wrapping_add(1);
        }
        start
    }

    /// Visits each group `(start, end)` of `foreach_group` in forward order without allocating.
    pub(crate) fn for_each_group(
        &mut self,
        group: impl Fn(&SoaColumns, usize, usize) -> bool,
        mut f: impl FnMut(&mut Self, usize, usize),
    ) {
        let mut start = 0usize;
        while start < self.len {
            let end = self.group_end(start, &group);
            f(self, start, end);
            start = end;
        }
    }

    /// `sort`: an insertion sort of `start..end` that merges the
    /// clusters it moves items across.
    pub(crate) fn sort(
        &mut self,
        start: usize,
        end: usize,
        cmp: impl Fn(&SoaColumns, usize, usize) -> i32,
    ) {
        for i in start.wrapping_add(1)..end {
            let mut j = i;
            while j > start && cmp(&self.soa, j.wrapping_sub(1), i) > 0 {
                j = j.wrapping_sub(1);
            }
            if i == j {
                continue;
            }
            self.merge_clusters(j, i.wrapping_add(1));
            self.soa.rotate_right(j, i.wrapping_add(1), 1);
        }
    }

    /// `_set_glyph_flags`.
    fn set_glyph_flags(
        &mut self,
        mask: Mask,
        start: usize,
        end: Option<usize>,
        interior: bool,
        from_out_buffer: bool,
    ) {
        if let Some(e) = end
            && e.wrapping_sub(start) > 255
        {
            return;
        }
        let end = end.unwrap_or(usize::MAX).min(self.len);
        if interior && !from_out_buffer && end.wrapping_sub(start) < 2 {
            return;
        }
        if !from_out_buffer || !self.have_output {
            if !interior {
                for m in self.soa.masks.get_mut(start..end).unwrap_or_default() {
                    *m |= mask;
                }
            } else {
                let cluster = self.find_min_cluster(false, start, end, u32::MAX);
                self.infos_set_glyph_flags(false, start, end, cluster, mask);
            }
        } else if !interior {
            let out_len = self.out_len;
            let out_masks = &mut self.out_soa_mut().masks;
            let out_end = out_len.min(out_masks.len());
            for m in out_masks.get_mut(start..out_end).unwrap_or_default() {
                *m |= mask;
            }
            let idx = self.idx;
            for m in self.soa.masks.get_mut(idx..end).unwrap_or_default() {
                *m |= mask;
            }
        } else {
            let cluster = self.find_min_cluster(false, self.idx, end, u32::MAX);
            let cluster = self.find_min_cluster(true, start, self.out_len, cluster);
            self.infos_set_glyph_flags(true, start, self.out_len, cluster, mask);
            self.infos_set_glyph_flags(false, self.idx, end, cluster, mask);
        }
    }

    fn array(&self, out: bool) -> &SoaColumns {
        if out { self.out_soa() } else { &self.soa }
    }
    fn array_mut(&mut self, out: bool) -> &mut SoaColumns {
        if out {
            self.out_soa_mut()
        } else {
            &mut self.soa
        }
    }

    /// `_infos_find_min_cluster`.
    fn find_min_cluster(&self, out: bool, start: usize, end: usize, cluster: u32) -> u32 {
        let a = self.array(out);
        let end = end.min(a.len());
        if start >= end {
            return cluster;
        }
        if self.cluster_level == ClusterLevel::Characters {
            return a
                .clusters
                .get(start..end)
                .unwrap_or_default()
                .iter()
                .fold(cluster, |c, &x| c.min(x));
        }
        cluster.min(a.cluster_at(start).min(a.cluster_at(end.wrapping_sub(1))))
    }

    /// `_infos_set_glyph_flags`.
    fn infos_set_glyph_flags(
        &mut self,
        out: bool,
        start: usize,
        end: usize,
        cluster: u32,
        mask: Mask,
    ) {
        if start >= end {
            return;
        }
        self.charge(end.wrapping_sub(start));
        if self.max_ops < 0 {
            self.successful = false;
        }
        let level = self.cluster_level;
        let a = self.array_mut(out);
        let end = end.min(a.len());
        if start >= end {
            return;
        }
        let first = a.cluster_at(start);
        let last = a.cluster_at(end.wrapping_sub(1));
        if level == ClusterLevel::Characters || (cluster != first && cluster != last) {
            if let (Some(masks), Some(clusters)) =
                (a.masks.get_mut(start..end), a.clusters.get(start..end))
            {
                for (m, &c) in masks.iter_mut().zip(clusters) {
                    if cluster != c {
                        *m |= mask;
                    }
                }
            }
            return;
        }
        if cluster == first {
            let mut i = end;
            while start < i && a.cluster_at(i.wrapping_sub(1)) != first {
                a.or_mask_at(i.wrapping_sub(1), mask);
                i = i.wrapping_sub(1);
            }
        } else {
            let mut i = start;
            while i < end && a.cluster_at(i) != last {
                a.or_mask_at(i, mask);
                i = i.wrapping_add(1);
            }
        }
    }

    /// `unsafe_to_break`.
    pub(crate) fn unsafe_to_break(&mut self, start: usize, end: usize) {
        self.broke = true;
        self.set_glyph_flags(
            GlyphFlags::UNSAFE_TO_BREAK.0 | GlyphFlags::UNSAFE_TO_CONCAT.0,
            start,
            Some(end),
            true,
            false,
        );
    }

    /// `unsafe_to_break` of the whole buffer.
    pub(crate) fn unsafe_to_break_all(&mut self) {
        self.set_glyph_flags(
            GlyphFlags::UNSAFE_TO_BREAK.0 | GlyphFlags::UNSAFE_TO_CONCAT.0,
            0,
            None,
            true,
            false,
        );
    }

    /// `safe_to_insert_tatweel`.
    pub(crate) fn safe_to_insert_tatweel(&mut self, start: usize, end: usize) {
        if !self
            .flags
            .contains(BufferFlags::PRODUCE_SAFE_TO_INSERT_TATWEEL)
        {
            self.unsafe_to_break(start, end);
            return;
        }
        self.set_glyph_flags(
            GlyphFlags::SAFE_TO_INSERT_TATWEEL.0,
            start,
            Some(end),
            true,
            false,
        );
    }

    /// HarfBuzz's argument-free unsafe_to_concat covers the entire buffer,
    /// including runs longer than the limit for explicit lookup ranges.
    pub(crate) fn unsafe_to_concat_all(&mut self) {
        if self.flags.contains(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT) {
            self.set_glyph_flags(GlyphFlags::UNSAFE_TO_CONCAT.0, 0, None, false, false);
        }
    }

    /// `unsafe_to_concat`.
    pub(crate) fn unsafe_to_concat(&mut self, start: usize, end: usize) {
        if !self.flags.contains(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT) {
            return;
        }
        self.set_glyph_flags(
            GlyphFlags::UNSAFE_TO_CONCAT.0,
            start,
            Some(end),
            false,
            false,
        );
    }

    /// `unsafe_to_break_from_outbuffer`.
    pub(crate) fn unsafe_to_break_from_outbuffer(&mut self, start: usize, end: usize) {
        self.set_glyph_flags(
            GlyphFlags::UNSAFE_TO_BREAK.0 | GlyphFlags::UNSAFE_TO_CONCAT.0,
            start,
            Some(end),
            true,
            true,
        );
    }

    /// `unsafe_to_concat_from_outbuffer`.
    pub(crate) fn unsafe_to_concat_from_outbuffer(&mut self, start: usize, end: usize) {
        if !self.flags.contains(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT) {
            return;
        }
        self.set_glyph_flags(
            GlyphFlags::UNSAFE_TO_CONCAT.0,
            start,
            Some(end),
            false,
            true,
        );
    }

    /// `_hb_next_syllable`.
    pub(crate) fn next_syllable(&self, start: usize) -> usize {
        let count = start.wrapping_add(self.len.saturating_sub(start).min(MAX_SYLLABLE_LENGTH));
        let syllable = self.soa.syllables.get(start).copied().unwrap_or(0);
        let mut i = start.wrapping_add(1);
        while i < count && self.soa.syllables.get(i).copied().unwrap_or(0) == syllable {
            i = i.wrapping_add(1);
        }
        i
    }

    /// `enter`: sets the limits for a shaping call.
    #[inline(always)]
    pub(crate) fn enter(&mut self) {
        self.serial = 0;
        self.scratch_flags = 0;
        if self.len <= 16 && self.max_len >= MAX_LEN_MIN && self.max_ops >= 65536 {
            self.max_len = MAX_LEN_MIN;
            self.max_ops = 65536;
            return;
        }
        self.enter_slow();
    }

    #[cold]
    #[inline(never)]
    fn enter_slow(&mut self) {
        let len = u32::try_from(self.len).ok();
        if let Some(mul) = len.and_then(|l| l.checked_mul(256)) {
            let limit = usize::try_from(mul).unwrap_or(usize::MAX).max(MAX_LEN_MIN);
            self.max_len = if self.max_len < MAX_LEN_DEFAULT {
                self.max_len.min(limit)
            } else {
                limit
            };
        }
        if let Some(mul) = len.and_then(|l| l.checked_mul(4096)) {
            // `(int) hb_max (mul, HB_BUFFER_MAX_OPS_MIN)`.
            let limit = i32::from_ne_bytes(mul.max(65536).to_ne_bytes());
            self.max_ops = if self.max_ops < MAX_OPS_DEFAULT {
                self.max_ops.min(limit)
            } else {
                limit
            };
        }
    }

    /// `leave`.
    #[inline(always)]
    pub(crate) fn leave(&mut self) {
        if self.shaper_dirty {
            self.shaper_dirty_len = self.shaper_dirty_len.max(self.soa.len());
            self.shaper_dirty = false;
        }
        self.max_len = MAX_LEN_DEFAULT;
        self.max_ops = MAX_OPS_DEFAULT;
        self.serial = 0;
    }
}

/// `HB_MAX_SYLLABLE_LENGTH`.
#[allow(dead_code)] // Some items serve the shapers of ADR 0024.
pub(crate) const MAX_SYLLABLE_LENGTH: usize = 64;

/// Text to shape (`hb_buffer_t` holding Unicode): characters with their
/// cluster values, the context around them, and the settings of the
/// buffer.
#[derive(Clone, Debug, Default)]
pub struct UnicodeBuffer {
    pub(crate) buf: Box<Buffer>,
}

impl UnicodeBuffer {
    /// An empty buffer with the default settings (`hb_buffer_create`).
    pub fn new() -> UnicodeBuffer {
        UnicodeBuffer {
            buf: Box::new(Buffer::new()),
        }
    }

    /// Removes the characters and the context, keeping the settings
    /// (`hb_buffer_clear_contents`). The random state goes back to 1.
    pub fn clear(&mut self) {
        self.buf.clear();
    }

    /// The number of characters.
    pub fn len(&self) -> usize {
        self.buf.len
    }
    /// Whether there are no characters.
    pub fn is_empty(&self) -> bool {
        self.buf.len == 0
    }
    /// The code points.
    pub fn codepoints(&self) -> impl ExactSizeIterator<Item = u32> + '_ {
        self.buf
            .soa
            .codepoints
            .get(..self.buf.len)
            .unwrap_or_default()
            .iter()
            .copied()
    }
    /// The cluster values.
    pub fn clusters(&self) -> impl ExactSizeIterator<Item = u32> + '_ {
        self.buf
            .soa
            .clusters
            .get(..self.buf.len)
            .unwrap_or_default()
            .iter()
            .copied()
    }
    /// The pre-context, nearest character first.
    pub fn pre_context(&self) -> &[u32] {
        self.buf.context[0]
            .get(..self.buf.context_len[0])
            .unwrap_or_default()
    }
    /// The post-context, nearest character first.
    pub fn post_context(&self) -> &[u32] {
        self.buf.context[1]
            .get(..self.buf.context_len[1])
            .unwrap_or_default()
    }

    /// Adds one character with a cluster value (`hb_buffer_add`).
    pub fn push(&mut self, codepoint: u32, cluster: u32) {
        self.buf.add(codepoint, cluster);
    }

    /// Adds the characters `start..end` of `source` with their cluster
    /// values (`hb_buffer_append` of Unicode buffers; both clamped to
    /// `source`; nothing happens for an empty range). When this buffer
    /// was empty, the characters of `source` before `start` and then the
    /// pre-context of `source` become the pre-context, up to five; the
    /// characters after `end` and then the post-context of `source`
    /// always become the post-context. The settings stay.
    pub fn append(&mut self, source: &UnicodeBuffer, start: usize, end: usize) {
        let src = &source.buf;
        let end = end.min(src.len);
        let start = start.min(end);
        if start == end {
            return;
        }
        let orig_len = self.buf.len;
        if let (Some(cps), Some(cls)) = (
            src.soa.codepoints.get(start..end),
            src.soa.clusters.get(start..end),
        ) {
            for (&cp, &cl) in cps.iter().zip(cls) {
                self.buf.add(cp, cl);
            }
        }
        let push = |ctx: &mut [u32; CONTEXT_LENGTH], n: &mut usize, u: u32| {
            if let Some(slot) = ctx.get_mut(*n) {
                *slot = u;
                *n = n.wrapping_add(1);
            }
        };
        let codepoint = |i: usize| src.soa.codepoints.get(i).copied().unwrap_or(0);
        if orig_len == 0 && start.saturating_add(src.context_len[0]) > 0 {
            let mut n = 0;
            let mut ctx = [0; CONTEXT_LENGTH];
            for i in (0..start).rev().take(CONTEXT_LENGTH) {
                push(&mut ctx, &mut n, codepoint(i));
            }
            for &u in source.pre_context() {
                push(&mut ctx, &mut n, u);
            }
            self.buf.context[0] = ctx;
            self.buf.context_len[0] = n;
        }
        let mut n = 0;
        let mut ctx = [0; CONTEXT_LENGTH];
        for i in (end..src.len).take(CONTEXT_LENGTH) {
            push(&mut ctx, &mut n, codepoint(i));
        }
        for &u in source.post_context() {
            push(&mut ctx, &mut n, u);
        }
        self.buf.context[1] = ctx;
        self.buf.context_len[1] = n;
    }

    /// Sets the cluster value of every character to its index, as
    /// `hb-shape` does without `--utf8-clusters`.
    pub fn number_clusters(&mut self) {
        if let Some(cls) = self.buf.soa.clusters.get_mut(..self.buf.len) {
            for (i, c) in (0u32..).zip(cls) {
                *c = i;
            }
        }
    }

    /// A buffer with this one's settings and no characters
    /// (`hb_buffer_create_similar`): the flags, cluster level,
    /// replacement character and the invisible, not-found and
    /// not-found variation selector glyphs. The random state is 1.
    pub fn similar(&self) -> UnicodeBuffer {
        let mut b = UnicodeBuffer::new();
        b.buf.flags = self.buf.flags;
        b.buf.cluster_level = self.buf.cluster_level;
        b.buf.replacement = self.buf.replacement;
        b.buf.invisible = self.buf.invisible;
        b.buf.not_found = self.buf.not_found;
        b.buf.not_found_variation_selector = self.buf.not_found_variation_selector;
        b
    }

    /// Adds UTF-8 text (`hb_buffer_add_utf8`): the characters of
    /// `text[item_offset..item_offset + item_len]` (to the end for
    /// `None`; both clamped to the text) with their byte positions in
    /// `text` as cluster values. Up to five characters before the item
    /// become the pre-context when the buffer is empty, and up to five
    /// after it the post-context. Each ill-formed byte becomes the
    /// replacement character (`src/hb-utf.hh`).
    pub fn push_utf8(&mut self, text: &[u8], item_offset: usize, item_len: Option<usize>) {
        self.buf.add_utf::<utf::Utf8>(text, item_offset, item_len);
    }
    /// Adds UTF-16 text (`hb_buffer_add_utf16`), as [`Self::push_utf8`]
    /// with code unit positions; lone surrogates become the replacement
    /// character.
    pub fn push_utf16(&mut self, text: &[u16], item_offset: usize, item_len: Option<usize>) {
        self.buf.add_utf::<utf::Utf16>(text, item_offset, item_len);
    }
    /// Adds UTF-32 text (`hb_buffer_add_utf32`), as [`Self::push_utf8`]
    /// with indices; surrogates and values past U+10FFFF become the
    /// replacement character.
    pub fn push_utf32(&mut self, text: &[u32], item_offset: usize, item_len: Option<usize>) {
        self.buf.add_utf::<utf::Utf32>(text, item_offset, item_len);
    }
    /// Adds code points as they are (`hb_buffer_add_codepoints`), as
    /// [`Self::push_utf32`] without the replacement.
    pub fn push_codepoints(&mut self, text: &[u32], item_offset: usize, item_len: Option<usize>) {
        self.buf
            .add_utf::<utf::Codepoints>(text, item_offset, item_len);
    }
    /// Adds Latin-1 text (`hb_buffer_add_latin1`), each byte one
    /// character.
    pub fn push_latin1(&mut self, text: &[u8], item_offset: usize, item_len: Option<usize>) {
        self.buf.add_utf::<utf::Latin1>(text, item_offset, item_len);
    }

    /// The flags.
    pub fn flags(&self) -> BufferFlags {
        self.buf.flags
    }
    /// Sets the flags (`hb_buffer_set_flags`).
    pub fn set_flags(&mut self, flags: BufferFlags) {
        self.buf.flags = flags;
    }
    /// The cluster level.
    pub fn cluster_level(&self) -> ClusterLevel {
        self.buf.cluster_level
    }
    /// Sets the cluster level (`hb_buffer_set_cluster_level`).
    pub fn set_cluster_level(&mut self, level: ClusterLevel) {
        self.buf.cluster_level = level;
    }
    /// The replacement character for ill-formed text.
    pub fn replacement_codepoint(&self) -> u32 {
        self.buf.replacement
    }
    /// Sets the replacement character for ill-formed text
    /// (`hb_buffer_set_replacement_codepoint`); U+FFFD by default.
    pub fn set_replacement_codepoint(&mut self, c: u32) {
        self.buf.replacement = c;
    }
    /// The glyph for default-ignorable characters; 0 for the font's
    /// space glyph.
    pub fn invisible_glyph(&self) -> u32 {
        self.buf.invisible
    }
    /// Sets the glyph that replaces default-ignorable characters
    /// (`hb_buffer_set_invisible_glyph`); 0 uses the font's space glyph.
    pub fn set_invisible_glyph(&mut self, glyph: u32) {
        self.buf.invisible = glyph;
    }
    /// The glyph for characters the font does not have.
    pub fn not_found_glyph(&self) -> u32 {
        self.buf.not_found
    }
    /// Sets the glyph for characters the font does not have
    /// (`hb_buffer_set_not_found_glyph`); 0 by default.
    pub fn set_not_found_glyph(&mut self, glyph: u32) {
        self.buf.not_found = glyph;
    }
    /// The glyph for variation selectors the font does not support.
    pub fn not_found_variation_selector_glyph(&self) -> Option<u32> {
        self.buf.not_found_variation_selector
    }
    /// Sets the glyph for variation selectors the font has no variant
    /// for (`hb_buffer_set_not_found_variation_selector_glyph`); `None`
    /// (the default) treats them as default-ignorable.
    pub fn set_not_found_variation_selector_glyph(&mut self, glyph: Option<u32>) {
        self.buf.not_found_variation_selector = glyph;
    }
    /// The state of the random numbers of the `rand` feature.
    pub fn random_state(&self) -> u32 {
        self.buf.random_state
    }
    /// Sets the state of the random numbers of the `rand` feature
    /// (`hb_buffer_set_random_state`); 1 after [`Self::new`] and
    /// [`Self::clear`]. HarfBuzz's generator is `state × 48271 mod
    /// 2³¹ − 1`.
    pub fn set_random_state(&mut self, state: u32) {
        self.buf.random_state = state;
    }
}

impl UnicodeBuffer {
    /// Builds a glyph buffer from decoded parts, retaining the working buffer
    /// and its settings for a later call to [`GlyphBuffer::into_unicode`].
    pub fn into_glyphs(
        self,
        direction: Direction,
        mut infos: Vec<GlyphInfo>,
        mut positions: Vec<GlyphPosition>,
    ) -> GlyphBuffer {
        let n = infos.len().max(positions.len());
        infos.resize(n, GlyphInfo::default());
        positions.resize(n, GlyphPosition::default());
        GlyphBuffer {
            infos,
            positions,
            direction,
            spare: self.buf,
        }
    }
}

/// The result of shaping: glyphs with their cluster values, flags and
/// positions, in visual order (`hb_buffer_t` holding glyphs).
#[derive(Clone, Debug)]
pub struct GlyphBuffer {
    pub(crate) infos: Vec<GlyphInfo>,
    pub(crate) positions: Vec<GlyphPosition>,
    pub(crate) direction: Direction,
    /// The working buffer, emptied, kept for [`GlyphBuffer::into_unicode`].
    pub(crate) spare: Box<Buffer>,
}

impl GlyphBuffer {
    /// A glyph buffer from its parts, as deserialization reads them;
    /// the shorter of `infos` and `positions` is padded with zeros.
    pub fn from_parts(
        direction: Direction,
        infos: Vec<GlyphInfo>,
        positions: Vec<GlyphPosition>,
    ) -> GlyphBuffer {
        UnicodeBuffer::new().into_glyphs(direction, infos, positions)
    }
    /// The glyphs.
    pub fn glyph_infos(&self) -> &[GlyphInfo] {
        &self.infos
    }
    /// The positions, one per glyph.
    pub fn glyph_positions(&self) -> &[GlyphPosition] {
        &self.positions
    }
    /// The number of glyphs.
    pub fn len(&self) -> usize {
        self.infos.len()
    }
    /// Whether there are no glyphs.
    pub fn is_empty(&self) -> bool {
        self.infos.is_empty()
    }
    /// The direction the glyphs were shaped in.
    pub fn direction(&self) -> Direction {
        self.direction
    }
    /// An empty [`UnicodeBuffer`] with the settings of the buffer that
    /// was shaped and the memory of this one (`hb_buffer_clear_contents`
    /// on the same `hb_buffer_t`).
    pub fn into_unicode(mut self) -> UnicodeBuffer {
        let mut buf = self.spare;
        self.infos.clear();
        if self.infos.capacity() >= buf.recycled_infos.capacity() {
            buf.recycled_infos = self.infos;
        }
        self.positions.clear();
        if self.positions.capacity() >= buf.recycled_positions.capacity() {
            buf.recycled_positions = self.positions;
        }
        buf.clear();
        UnicodeBuffer { buf }
    }

    /// Reorders the glyphs of each cluster into a canonical order and
    /// moves the cluster's advance onto one glyph, so that buffers that
    /// differ only in that compare equal (`hb_buffer_normalize_glyphs`).
    pub fn normalize_glyphs(&mut self) {
        let backward = self.direction.is_backward();
        let n = self.infos.len().min(self.positions.len());
        let mut start = 0usize;
        while start < n {
            let cluster = self.infos.get(start).map_or(0, |i| i.cluster);
            let mut end = start.wrapping_add(1);
            while end < n && self.infos.get(end).is_some_and(|i| i.cluster == cluster) {
                end = end.wrapping_add(1);
            }
            normalize_cluster(
                self.infos.get_mut(start..end).unwrap_or_default(),
                self.positions.get_mut(start..end).unwrap_or_default(),
                backward,
            );
            start = end;
        }
    }
}

/// `normalize_glyphs_cluster`.
fn normalize_cluster(infos: &mut [GlyphInfo], pos: &mut [GlyphPosition], backward: bool) {
    let (total_x, total_y) = pos.iter().fold((0i32, 0i32), |(x, y), p| {
        (x.saturating_add(p.x_advance), y.saturating_add(p.y_advance))
    });
    let (mut x, mut y) = (0i32, 0i32);
    for p in pos.iter_mut() {
        p.x_offset = p.x_offset.saturating_add(x);
        p.y_offset = p.y_offset.saturating_add(y);
        x = x.saturating_add(p.x_advance);
        y = y.saturating_add(p.y_advance);
        p.x_advance = 0;
        p.y_advance = 0;
    }
    let n = infos.len();
    if backward {
        if let Some(last) = pos.last_mut() {
            last.x_advance = total_x;
            last.y_advance = total_y;
        }
        stable_sort(
            infos.get_mut(..n.saturating_sub(1)).unwrap_or_default(),
            pos.get_mut(..n.saturating_sub(1)).unwrap_or_default(),
        );
    } else {
        if let Some(first) = pos.first_mut() {
            first.x_advance = first.x_advance.saturating_add(total_x);
            first.y_advance = first.y_advance.saturating_add(total_y);
        }
        for p in pos.iter_mut().skip(1) {
            p.x_offset = p.x_offset.saturating_sub(total_x);
            p.y_offset = p.y_offset.saturating_sub(total_y);
        }
        stable_sort(
            infos.get_mut(1..).unwrap_or_default(),
            pos.get_mut(1..).unwrap_or_default(),
        );
    }
}

/// `hb_stable_sort` with `compare_info_codepoint` (`(int) b - (int) a`),
/// moving the positions along.
fn stable_sort(infos: &mut [GlyphInfo], pos: &mut [GlyphPosition]) {
    let cmp = |a: &GlyphInfo, b: &GlyphInfo| {
        i32::from_ne_bytes(b.glyph.to_ne_bytes())
            .wrapping_sub(i32::from_ne_bytes(a.glyph.to_ne_bytes()))
    };
    for i in 1..infos.len() {
        let Some(&item) = infos.get(i) else { break };
        let mut j = i;
        while j > 0
            && infos
                .get(j.wrapping_sub(1))
                .is_some_and(|p| cmp(p, &item) > 0)
        {
            j = j.wrapping_sub(1);
        }
        if i == j {
            continue;
        }
        if let Some(s) = infos.get_mut(j..=i) {
            s.rotate_right(1);
        }
        if let Some(s) = pos.get_mut(j..=i) {
            s.rotate_right(1);
        }
    }
}

/// The zero-copy SoA result of shaping: glyphs with their cluster values,
/// flags and positions, in visual order, backed directly by the working
/// buffer (`hb_buffer_t` holding glyphs).
#[derive(Clone, Debug)]
pub struct ShapedBuffer {
    pub(crate) buf: Box<Buffer>,
    pub(crate) direction: Direction,
    pub(crate) flag_mask: u32,
}

impl ShapedBuffer {
    /// Wraps a finished working buffer without copying its SoA columns.
    #[inline]
    pub(crate) fn from_buffer(
        mut buf: Box<Buffer>,
        direction: Direction,
        flag_mask: u32,
    ) -> ShapedBuffer {
        if buf.len > 0 && !buf.have_positions {
            if buf.pos.v.len() < buf.len {
                buf.pos.v.resize(buf.len, Pos::default());
            }
            buf.clear_positions();
        }
        debug_assert!(buf.soa.codepoints.len() >= buf.len);
        debug_assert!(buf.soa.clusters.len() >= buf.len);
        debug_assert!(buf.soa.masks.len() >= buf.len);
        debug_assert!(buf.pos.v.len() >= buf.len);
        ShapedBuffer {
            buf,
            direction,
            flag_mask,
        }
    }

    /// The number of glyphs.
    #[inline]
    pub fn len(&self) -> usize {
        self.buf.len
    }

    /// Whether there are no glyphs.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.buf.len == 0
    }

    /// The direction the glyphs were shaped in.
    #[inline]
    pub fn direction(&self) -> Direction {
        self.direction
    }

    /// The shaped glyph ids in visual order.
    #[inline]
    pub fn glyph_ids(&self) -> &[u32] {
        self.buf
            .soa
            .codepoints
            .get(..self.buf.len)
            .unwrap_or_default()
    }

    /// The cluster values in visual order.
    #[inline]
    pub fn clusters(&self) -> &[u32] {
        self.buf
            .soa
            .clusters
            .get(..self.buf.len)
            .unwrap_or_default()
    }

    /// The flags of the glyph at `index`.
    #[inline]
    pub fn glyph_flags(&self, index: usize) -> Option<GlyphFlags> {
        if index >= self.buf.len {
            return None;
        }
        let mask = self.flag_mask;
        self.buf.soa.masks.get(index).map(|&m| GlyphFlags(m & mask))
    }

    /// Iterates over the glyph flags in visual order.
    #[inline]
    pub fn flags_iter(&self) -> impl ExactSizeIterator<Item = GlyphFlags> + '_ {
        let mask = self.flag_mask;
        self.buf
            .soa
            .masks
            .get(..self.buf.len)
            .unwrap_or_default()
            .iter()
            .map(move |&m| GlyphFlags(m & mask))
    }

    /// The position of the glyph at `index`.
    #[inline]
    pub fn position(&self, index: usize) -> Option<GlyphPosition> {
        if index >= self.buf.len {
            return None;
        }
        self.buf.pos.v.get(index).map(|p| GlyphPosition {
            x_advance: p.x_advance,
            y_advance: p.y_advance,
            x_offset: p.x_offset,
            y_offset: p.y_offset,
        })
    }

    /// Iterates over the glyph positions in visual order.
    #[inline]
    pub fn positions_iter(&self) -> impl ExactSizeIterator<Item = GlyphPosition> + '_ {
        self.buf
            .pos
            .v
            .get(..self.buf.len)
            .unwrap_or_default()
            .iter()
            .map(|p| GlyphPosition {
                x_advance: p.x_advance,
                y_advance: p.y_advance,
                x_offset: p.x_offset,
                y_offset: p.y_offset,
            })
    }

    /// The glyph id, cluster, and flags of the glyph at `index`.
    #[inline]
    pub fn glyph_info(&self, index: usize) -> Option<GlyphInfo> {
        if index >= self.buf.len {
            return None;
        }
        let glyph = *self.buf.soa.codepoints.get(index)?;
        let cluster = *self.buf.soa.clusters.get(index)?;
        let mask = *self.buf.soa.masks.get(index)?;
        Some(GlyphInfo {
            glyph,
            cluster,
            flags: GlyphFlags(mask & self.flag_mask),
        })
    }

    /// An empty [`UnicodeBuffer`] with the settings of the buffer that
    /// was shaped and the memory of this one (`hb_buffer_clear_contents`
    /// on the same `hb_buffer_t`).
    #[inline]
    pub fn into_unicode(mut self) -> UnicodeBuffer {
        self.buf.clear();
        UnicodeBuffer { buf: self.buf }
    }
}

#[cfg(test)]
mod tests {
    use super::{Info, Pos, Vec, rotate_left, rotate_right};

    #[test]
    fn adr0408_i1_short_rotations_are_those_of_slices() {
        for len in 1..20usize {
            for k in 0..=len.min(3) {
                let items: Vec<usize> = (0..len).collect();
                let (mut a, mut b) = (items.clone(), items.clone());
                rotate_right(&mut a, k);
                b.rotate_right(k);
                assert_eq!(a, b);
                let (mut a, mut b) = (items.clone(), items);
                rotate_left(&mut a, k);
                b.rotate_left(k);
                assert_eq!(a, b);
            }
        }
    }

    #[test]
    fn adr0492_i3_soa_columns_rotate_reverse_copy_within_parity() {
        use super::{ColdInfo, SoaColumns};

        let make_soa = |n: usize| -> SoaColumns {
            let mut soa = SoaColumns::default();
            for i in 0..n {
                let v = u32::try_from(i).unwrap_or(0);
                let b = u8::try_from(i & 0xFF).unwrap_or(0);
                let h = u16::try_from(i & 0xFFFF).unwrap_or(0);
                soa.codepoints.push(1000u32.wrapping_add(v));
                soa.masks.push(0x1000_0000u32.wrapping_add(v));
                soa.clusters.push(2000u32.wrapping_add(v));
                soa.glyph_props.push(h);
                soa.unicode_props.push(h.wrapping_add(100));
                soa.syllables.push(b);
                soa.cold.push(ColdInfo {
                    glyph_index: v.wrapping_add(3000),
                    lig_props: b.wrapping_add(1),
                    shaper_category: b.wrapping_add(2),
                    shaper_position: b.wrapping_add(3),
                    shaper_aux: b.wrapping_add(4),
                });
            }
            soa
        };

        let snapshot = |soa: &SoaColumns| -> Vec<(u32, u32, u32, u16, u16, u8, ColdInfo)> {
            (0..soa.len())
                .map(|i| {
                    (
                        soa.codepoints.get(i).copied().unwrap_or(0),
                        soa.masks.get(i).copied().unwrap_or(0),
                        soa.clusters.get(i).copied().unwrap_or(0),
                        soa.glyph_props.get(i).copied().unwrap_or(0),
                        soa.unicode_props.get(i).copied().unwrap_or(0),
                        soa.syllables.get(i).copied().unwrap_or(0),
                        soa.cold.get(i).copied().unwrap_or_default(),
                    )
                })
                .collect()
        };

        for len in [0usize, 1, 2, 3, 15, 16, 17] {
            for k in [0usize, 1, 2, 3, len, len.wrapping_add(1)] {
                let mut soa = make_soa(len);
                let mut expected = snapshot(&soa);
                soa.rotate_right(0, len, k);
                if len > 0 {
                    expected.rotate_right(k.checked_rem(len).unwrap_or(0));
                }
                assert_eq!(snapshot(&soa), expected, "rotate_right len={len} k={k}");
            }
        }

        // Subrange rotate_right inside larger buffer, plus end > soa.len() clamping and reordered flag.
        for (start, end, k) in [
            (2usize, 18, 2),
            (3, 19, 1),
            (1, 18, 2),
            (0, 2, 5),
            (20, 30, 2),
        ] {
            let mut soa = make_soa(24);
            let mut expected = snapshot(&soa);
            soa.rotate_right(start, end, k);
            let clamped_end = end.min(expected.len());
            if let Some(sub) = expected.get_mut(start..clamped_end)
                && !sub.is_empty()
            {
                let slen = sub.len();
                let rem = k.checked_rem(slen).unwrap_or(0);
                sub.rotate_right(rem);
                assert_eq!(soa.reordered, slen > 1 && rem != 0);
            } else {
                assert!(!soa.reordered);
            }
            assert_eq!(snapshot(&soa), expected);
        }

        // reverse_range across short (<= 32) and long (> 32) boundaries and end > soa.len().
        for len in [0usize, 1, 2, 31, 32, 33] {
            let mut soa = make_soa(len.wrapping_add(4));
            let mut expected = snapshot(&soa);
            soa.reverse_range(2, 2usize.wrapping_add(len));
            if let Some(sub) = expected.get_mut(2..2usize.wrapping_add(len)) {
                sub.reverse();
            }
            assert_eq!(snapshot(&soa), expected, "reverse_range len={len}");
            assert_eq!(soa.reordered, len > 1);
        }
        {
            let mut soa = make_soa(10);
            let mut expected = snapshot(&soa);
            soa.reverse_range(6, 20);
            if let Some(sub) = expected.get_mut(6..10) {
                sub.reverse();
            }
            assert_eq!(snapshot(&soa), expected);
            assert!(soa.reordered);
        }

        // copy_within for n = 0..=5 (forward overlap, backward overlap, equal, disjoint, and end > len).
        for n in 0usize..=5 {
            for (src_start, dst) in [(2usize, 0), (2, 1), (2, 2), (2, 3), (2, 4), (0, 6)] {
                let src_end = src_start.wrapping_add(n);
                let mut soa = make_soa(14);
                let mut expected = snapshot(&soa);
                soa.copy_within(src_start, src_end, dst);
                expected.copy_within(src_start..src_end, dst);
                assert_eq!(
                    snapshot(&soa),
                    expected,
                    "copy_within n={n} src={src_start} dst={dst}"
                );
                assert!(!soa.reordered);
            }
        }
        {
            let mut soa = make_soa(8);
            let mut expected = snapshot(&soa);
            soa.copy_within(5, 20, 1);
            expected.copy_within(5..8, 1);
            assert_eq!(snapshot(&soa), expected);
            assert!(!soa.reordered);
        }
    }

    #[test]
    fn adr0497_i3_soa_rotate_right_fused_and_merge_clusters_parity() {
        use super::{Buffer, ColdInfo, SoaColumns};

        let make_soa = |n: usize| -> SoaColumns {
            let mut soa = SoaColumns::default();
            for i in 0..n {
                let v = u32::try_from(i).unwrap_or(0);
                let b = u8::try_from(i & 0xFF).unwrap_or(0);
                let h = u16::try_from(i & 0xFFFF).unwrap_or(0);
                soa.codepoints.push(500u32.wrapping_add(v));
                soa.masks.push(0x2000_0000u32.wrapping_add(v));
                soa.clusters.push(100u32.wrapping_add(v));
                soa.glyph_props.push(h.wrapping_add(3));
                soa.unicode_props.push(h.wrapping_add(7));
                soa.syllables.push(b.wrapping_add(11));
                soa.cold.push(ColdInfo {
                    glyph_index: v.wrapping_add(900),
                    lig_props: b.wrapping_add(5),
                    shaper_category: b.wrapping_add(6),
                    shaper_position: b.wrapping_add(7),
                    shaper_aux: b.wrapping_add(8),
                });
            }
            soa
        };
        let snapshot = |soa: &SoaColumns| -> Vec<(u32, u32, u32, u16, u16, u8, ColdInfo)> {
            (0..soa.len())
                .map(|i| {
                    (
                        soa.codepoints.get(i).copied().unwrap_or(0),
                        soa.masks.get(i).copied().unwrap_or(0),
                        soa.clusters.get(i).copied().unwrap_or(0),
                        soa.glyph_props.get(i).copied().unwrap_or(0),
                        soa.unicode_props.get(i).copied().unwrap_or(0),
                        soa.syllables.get(i).copied().unwrap_or(0),
                        soa.cold.get(i).copied().unwrap_or_default(),
                    )
                })
                .collect()
        };

        for len in [0usize, 1, 2, 16, 17] {
            for k in [0usize, 1, 2] {
                let mut soa = make_soa(len);
                let mut expected = snapshot(&soa);
                soa.rotate_right(0, len, k);
                if len > 0 {
                    expected.rotate_right(k.checked_rem(len).unwrap_or(0));
                }
                let expected_reordered = len > 1 && k != 0;
                assert_eq!(
                    soa.reordered, expected_reordered,
                    "reordered len={len} k={k}"
                );
                assert_eq!(snapshot(&soa), expected, "fused rotate len={len} k={k}");
            }
        }
        // Subrange rotate_right with end > soa.len() clamping and reordered flag.
        {
            let mut soa = make_soa(10);
            let mut expected = snapshot(&soa);
            soa.rotate_right(4, 20, 2);
            if let Some(sub) = expected.get_mut(4..10) {
                sub.rotate_right(2);
            }
            assert!(soa.reordered);
            assert_eq!(snapshot(&soa), expected);
        }

        // merge_clusters_impl: out_soa backtrack propagation + start/end neighbor expansion.
        let mut buf = Buffer::new();
        assert!(buf.ensure(8));
        buf.len = 6;
        buf.idx = 2;
        buf.out_len = 2;
        buf.have_output = true;
        buf.max_ops = 10;
        buf.successful = true;
        if let Some(cls) = buf.soa.clusters.get_mut(..6) {
            cls.copy_from_slice(&[5, 5, 5, 2, 7, 7]);
        }
        buf.merge_clusters(2, 5);
        assert!(buf.successful);
        assert_eq!(buf.soa.clusters.get(..6), Some(&[2, 2, 2, 2, 2, 2][..]));

        // merge_clusters_impl: max_ops exhaustion (< 0) marks !successful after expansion.
        let mut low = Buffer::new();
        assert!(low.ensure(6));
        low.len = 5;
        low.idx = 1;
        low.max_ops = 1;
        low.successful = true;
        if let Some(cls) = low.soa.clusters.get_mut(..5) {
            cls.copy_from_slice(&[9, 4, 1, 8, 8]);
        }
        low.merge_clusters(1, 4);
        assert!(!low.successful);
        assert!(low.max_ops < 0);
        assert_eq!(low.soa.clusters.get(..5), Some(&[9, 1, 1, 1, 1][..]));

        // When already !successful, merge_clusters_impl skips neighbor expansion.
        let mut not_ok = Buffer::new();
        assert!(not_ok.ensure(6));
        not_ok.len = 5;
        not_ok.idx = 1;
        not_ok.max_ops = -1;
        not_ok.successful = false;
        if let Some(cls) = not_ok.soa.clusters.get_mut(..5) {
            cls.copy_from_slice(&[9, 4, 1, 8, 8]);
        }
        not_ok.merge_clusters(1, 4);
        assert!(!not_ok.successful);
        assert_eq!(not_ok.soa.clusters.get(..5), Some(&[9, 1, 1, 1, 8][..]));
    }

    /// The measured sizes (ADR 0020, データ構造): HarfBuzz's 20 bytes plus
    /// the normalizer's glyph index, which HarfBuzz overlays on
    /// `glyph_props`, `lig_props` and `syllable`.
    #[test]
    fn item_sizes() {
        assert_eq!(core::mem::size_of::<Info>(), 28);
        assert_eq!(core::mem::size_of::<Pos>(), 20);
    }

    #[test]
    fn adr0256_i5_soa_buffer_sync_and_separate_output_consistency() {
        use super::{Buffer, ColdInfo, Info};

        let mut buf = Buffer::new();
        for (i, cp) in [10u32, 20, 30, 40].iter().enumerate() {
            let idx_u32 = u32::try_from(i).unwrap_or(0);
            let mut info = Info {
                codepoint: *cp,
                cluster: idx_u32,
                mask: 0xAA00 | idx_u32,
                glyph_props: 0x02,
                unicode_props: 0x03,
                syllable: u8::try_from(i.wrapping_add(1)).unwrap_or(0),
                glyph_index: cp.wrapping_add(100),
                lig_props: 0x12,
                shaper_category: 3,
                shaper_position: 4,
                shaper_aux: 5,
            };
            if i == 2 {
                info.set_lig_props_for_ligature(2, 3);
            }
            buf.add_info(info);
        }
        buf.clear_output();
        assert!(buf.next_glyph());
        // Expand glyph 1 -> 3 glyphs (forces have_separate_output = true).
        assert!(buf.replace_glyphs(1, 3, &[201, 202, 203]));
        assert!(buf.have_separate_output);
        // Move back into out_buffer, then forward again.
        assert!(buf.move_to(2));
        assert!(buf.move_to(4));
        assert!(buf.next_glyph());
        // Delete last glyph via replace_glyphs(1, 0, &[]) (ligature contraction).
        assert!(buf.replace_glyphs(1, 0, &[]));
        assert!(buf.sync());

        assert_eq!(buf.len, 5);
        assert!(!buf.have_separate_output);
        // All SoA columns must have identical lengths >= buf.len and consistent values.
        assert_eq!(
            buf.soa.codepoints.get(..buf.len),
            Some([10, 201, 202, 203, 30].as_slice())
        );
        assert_eq!(buf.soa.masks.len(), buf.soa.codepoints.len());
        assert_eq!(buf.soa.glyph_props.len(), buf.soa.codepoints.len());
        assert_eq!(buf.soa.unicode_props.len(), buf.soa.codepoints.len());
        assert_eq!(buf.soa.syllables.len(), buf.soa.codepoints.len());
        assert_eq!(buf.soa.clusters.len(), buf.soa.codepoints.len());
        assert_eq!(buf.soa.cold.len(), buf.soa.codepoints.len());
        assert_eq!(buf.soa.syllables.first().copied(), Some(1));
        assert_eq!(buf.soa.syllables.get(1).copied(), Some(2));
        assert_eq!(buf.soa.cold.get(1).map(|c| c.shaper_category), Some(3));
        let _: ColdInfo = buf.soa.cold.first().copied().unwrap_or_default();

        // delete_glyphs_inplace keeps all columns synchronized.
        buf.delete_glyphs_inplace(|info| info.codepoint == 202);
        assert_eq!(buf.len, 4);
        assert_eq!(
            buf.soa.codepoints.get(..buf.len),
            Some([10, 201, 203, 30].as_slice())
        );
        assert_eq!(
            buf.soa.clusters.get(..buf.len),
            Some([0, 1, 1, 2].as_slice())
        );
    }

    #[test]
    #[allow(
        clippy::unwrap_used,
        clippy::indexing_slicing,
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation
    )]
    fn adr0418_i3_same_font_and_plan_reuses_caches_without_discard() {
        use alloc::vec;
        use alloc::vec::Vec;

        use sofel_font::Font;
        use sofel_font::read::Tag;
        use sofel_font::var::{Location, Variation};
        use sofel_unicode::Script;

        use super::cache_discard_counter;
        use crate::{Direction, ResolvedProperties, Scale, ShapePlan, UnicodeBuffer, shape};

        fn be(words: &[u16]) -> Vec<u8> {
            words.iter().flat_map(|w| w.to_be_bytes()).collect()
        }

        fn build_var_sfnt(adv_1: u16) -> Vec<u8> {
            let head = [
                0, 1, 0, 0, 0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0x5f, 0x0f, 0x3c, 0xf5, 0, 0, 3,
                0xe8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 3, 0xe8, 0,
                0, 0, 0, 0, 0,
            ];
            let maxp = be(&[0x0000, 0x5000, 4]);
            let hhea = [
                0, 1, 0, 0, 3, 0x20, 0xff, 0x38, 0, 0, 3, 0xe8, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0,
                0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 4,
            ];
            let hmtx = be(&[500, 0, adv_1, 0, 520, 0, 530, 0]);
            // cmap format 4 mapping 'a' (0x61)->1, 'b' (0x62)->2.
            let mut cmap = be(&[0, 1, 3, 1, 0, 0, 0, 12]);
            cmap.extend(be(&[
                4, 32, 0, 4, 4, 1, 0, 0x62, 0xFFFF, 0, 0x61, 0xFFFF, 0xFFA0, 1, 0, 0,
            ]));
            // GSUB SingleSubst: glyph 1 -> 3 under DFLT/ccmp.
            let mut gsub = be(&[1, 0, 10, 26, 40]);
            gsub.extend([b'D', b'F', b'L', b'T', 0, 4, 0, 0, 0xFF, 0xFF, 0, 1, 0, 0]); // ScriptList (16 bytes? No: 2+6+8=16)
            // Rewrite layout cleanly using explicit sections.
            let script_list = {
                let mut s = be(&[1]);
                s.extend_from_slice(b"DFLT");
                s.extend(be(&[8, 4, 0, 0, 0xFF, 0xFF, 1, 0]));
                s
            };
            let feature_list = {
                let mut f = be(&[1]);
                f.extend_from_slice(b"ccmp");
                f.extend(be(&[8, 0, 1, 0]));
                f
            };
            let lookup_list = {
                // SingleSubst format 2: cov=[1], subst=[3].
                let sub = be(&[2, 8, 1, 3, 1, 1, 1]);
                let lookup = [be(&[1, 0, 1, 8]), sub].concat();
                let mut l = be(&[1, 4]);
                l.extend_from_slice(&lookup);
                l
            };
            gsub.clear();
            let s_off = 10u16;
            let f_off = s_off + script_list.len() as u16;
            let l_off = f_off + feature_list.len() as u16;
            gsub.extend(be(&[1, 0, s_off, f_off, l_off]));
            gsub.extend_from_slice(&script_list);
            gsub.extend_from_slice(&feature_list);
            gsub.extend_from_slice(&lookup_list);

            let gdef = be(&[1, 0, 12, 0, 0, 0, 2, 1, 1, 1, 1, 2, 2, 1]);
            let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
            fvar.extend_from_slice(b"wght");
            for value in [0i32, 400 << 16, 900 << 16] {
                fvar.extend_from_slice(&value.to_be_bytes());
            }
            fvar.extend_from_slice(&[0, 0, 1, 0]);
            let mut hvar = vec![
                0, 1, 0, 0, 0, 0, 0, 20, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0, 12, 0,
                1, 0, 0, 0, 22, 0, 1, 0, 1, 0, 0, 0x40, 0, 0x40, 0, 0, 2, 0, 1, 0, 1, 0, 0,
            ];
            hvar.extend_from_slice(&0i16.to_be_bytes());
            hvar.extend_from_slice(&40i16.to_be_bytes());

            let tables: [(&[u8; 4], &[u8]); 10] = [
                (b"GDEF", &gdef),
                (b"GSUB", &gsub),
                (b"HVAR", &hvar),
                (b"cmap", &cmap),
                (b"fvar", &fvar),
                (b"head", &head),
                (b"hhea", &hhea),
                (b"hmtx", &hmtx),
                (b"maxp", &maxp),
                (b"name", &[0, 0, 0, 0, 0, 6]),
            ];
            let mut sfnt = Vec::new();
            sfnt.extend(0x0001_0000u32.to_be_bytes());
            sfnt.extend(be(&[tables.len() as u16, 128, 3, 0]));
            let mut body = Vec::new();
            let dir_end = 12 + 16 * tables.len();
            for (tag, data) in tables {
                sfnt.extend(tag);
                sfnt.extend(0u32.to_be_bytes());
                sfnt.extend(((dir_end + body.len()) as u32).to_be_bytes());
                sfnt.extend((data.len() as u32).to_be_bytes());
                body.extend_from_slice(data);
                while !body.len().is_multiple_of(4) {
                    body.push(0);
                }
            }
            sfnt.extend(body);
            sfnt
        }

        let mut bytes = build_var_sfnt(510);
        let font = Font::new(&bytes, 0).unwrap().with_shaping_tables();
        let loc = Location::new(
            &font,
            None,
            &[Variation {
                tag: Tag::new(b"wght"),
                value: 500.0,
            }],
        );
        let instance = font.instance(&loc);
        let scale = Scale::unscaled(&font);
        let props = ResolvedProperties {
            direction: Direction::Ltr,
            script: Some(Script::from_iso15924(b"Latn").unwrap()),
            language: None,
        };
        let plan = ShapePlan::new(instance, props.clone(), &[]);

        let long_line = "ab".repeat(32);
        let lines = [
            long_line.as_str(),
            "a",
            "",
            "abab",
            "b",
            long_line.as_str(),
            "",
            "ab",
        ];

        // Warmup first line.
        let mut buffer = UnicodeBuffer::new();
        buffer.push_utf8(long_line.as_bytes(), 0, None);
        buffer = shape(instance, &scale, &plan, buffer).into_unicode();

        // Subsequent lines with the same Font and ShapePlan must not discard any cache.
        cache_discard_counter::reset();
        for line in lines {
            buffer.push_utf8(line.as_bytes(), 0, None);
            buffer = shape(instance, &scale, &plan, buffer).into_unicode();
        }
        assert_eq!(cache_discard_counter::get(), 0);

        // Overwriting bytes and reopening must trigger cache discard rather than stale reuse.
        let bytes2 = build_var_sfnt(710);
        bytes.copy_from_slice(&bytes2);
        let font2 = Font::new(&bytes, 0).unwrap().with_shaping_tables();
        let loc2 = Location::new(
            &font2,
            None,
            &[Variation {
                tag: Tag::new(b"wght"),
                value: 500.0,
            }],
        );
        let inst2 = font2.instance(&loc2);
        let plan2 = ShapePlan::new(inst2, props, &[]);
        buffer.push_utf8(b"abab", 0, None);
        let _ = shape(inst2, &Scale::unscaled(&font2), &plan2, buffer);
        assert!(cache_discard_counter::get() > 0);
    }

    #[test]
    fn adr0499_i3_reverse_output_preserves_cold_and_matches_output_columns() {
        use super::{Buffer, ColdInfo, Pos};

        for have_positions in [false, true] {
            for len in [0usize, 1, 2, 5] {
                let make_buf = || {
                    let mut b = Buffer::new();
                    b.len = len;
                    b.have_positions = have_positions;
                    for i in 0..len {
                        let v = u32::try_from(i).unwrap_or(0);
                        let u = u16::try_from(i).unwrap_or(0);
                        let byte = u8::try_from(i & 0xFF).unwrap_or(0);
                        b.soa.codepoints.push(100u32.wrapping_add(v));
                        b.soa.masks.push(0x1000u32.wrapping_add(v));
                        b.soa.clusters.push(10u32.wrapping_add(v));
                        b.soa.glyph_props.push(u.wrapping_add(20));
                        b.soa.unicode_props.push(u.wrapping_add(30));
                        b.soa.syllables.push(byte.wrapping_add(40));
                        b.soa.cold.push(ColdInfo {
                            glyph_index: v.wrapping_add(200),
                            lig_props: byte.wrapping_add(50),
                            shaper_category: byte.wrapping_add(60),
                            shaper_position: byte.wrapping_add(70),
                            shaper_aux: byte.wrapping_add(80),
                        });
                        b.pos.v.push(Pos {
                            x_advance: i32::try_from(i).unwrap_or(0).wrapping_add(300),
                            y_advance: i32::try_from(i).unwrap_or(0).wrapping_add(400),
                            x_offset: i32::try_from(i).unwrap_or(0).wrapping_add(500),
                            y_offset: i32::try_from(i).unwrap_or(0).wrapping_add(600),
                            attach_chain: i16::try_from(i).unwrap_or(0),
                            attach_type: byte,
                        });
                    }
                    b
                };

                let mut full = make_buf();
                let mut fast = make_buf();
                let orig_gp = fast.soa.glyph_props.get(..len).unwrap_or_default().to_vec();
                let orig_up = fast
                    .soa
                    .unicode_props
                    .get(..len)
                    .unwrap_or_default()
                    .to_vec();
                let orig_syl = fast.soa.syllables.get(..len).unwrap_or_default().to_vec();
                let orig_cold = fast.soa.cold.get(..len).unwrap_or_default().to_vec();
                let orig_pos = fast.pos.v.get(..len).unwrap_or_default().to_vec();

                full.reverse();
                fast.reverse_output();

                assert_eq!(
                    fast.soa.codepoints.get(..len),
                    full.soa.codepoints.get(..len)
                );
                assert_eq!(fast.soa.masks.get(..len), full.soa.masks.get(..len));
                assert_eq!(fast.soa.clusters.get(..len), full.soa.clusters.get(..len));
                if have_positions {
                    assert_eq!(fast.pos.v.get(..len), full.pos.v.get(..len));
                } else {
                    assert_eq!(
                        fast.pos.v.get(..len).unwrap_or_default(),
                        orig_pos.as_slice()
                    );
                }
                assert_eq!(
                    fast.soa.glyph_props.get(..len).unwrap_or_default(),
                    orig_gp.as_slice()
                );
                assert_eq!(
                    fast.soa.unicode_props.get(..len).unwrap_or_default(),
                    orig_up.as_slice()
                );
                assert_eq!(
                    fast.soa.syllables.get(..len).unwrap_or_default(),
                    orig_syl.as_slice()
                );
                assert_eq!(
                    fast.soa.cold.get(..len).unwrap_or_default(),
                    orig_cold.as_slice()
                );
            }
        }
    }

    #[test]
    fn adr0502_i1_wide_cmap_ascii_boundary_and_ensure_reuse() {
        use crate::buffer::{ASCII_CMAP_MISS, LazyLayoutCache};
        use crate::normalize::NominalGlyphCache;
        let mut cache = LazyLayoutCache::new();
        assert!(cache.wide_cmap.is_none());
        let ptr_first = {
            let wide = LazyLayoutCache::ensure_wide_cmap(&mut cache.wide_cmap);
            core::ptr::from_ref::<NominalGlyphCache>(wide)
        };
        let wide = LazyLayoutCache::ensure_wide_cmap(&mut cache.wide_cmap);
        assert_eq!(core::ptr::from_ref::<NominalGlyphCache>(wide), ptr_first);

        let mut calls = 0usize;
        {
            let mut lookup = |cp: u32| -> Option<u32> {
                calls = calls.wrapping_add(1);
                match cp {
                    0x7E => Some(12),
                    0x80 => Some(34),
                    _ => None,
                }
            };

            assert_eq!(
                LazyLayoutCache::nominal_glyph_parts_wide(
                    &mut cache.ascii_cmap,
                    wide,
                    0x7E,
                    &mut lookup
                ),
                Some(12)
            );
            assert_eq!(
                LazyLayoutCache::nominal_glyph_parts_wide(
                    &mut cache.ascii_cmap,
                    wide,
                    0x7E,
                    &mut lookup
                ),
                Some(12)
            );
            assert_eq!(
                LazyLayoutCache::nominal_glyph_parts_wide(
                    &mut cache.ascii_cmap,
                    wide,
                    0x7F,
                    &mut lookup
                ),
                None
            );
            assert_eq!(
                LazyLayoutCache::nominal_glyph_parts_wide(
                    &mut cache.ascii_cmap,
                    wide,
                    0x7F,
                    &mut lookup
                ),
                None
            );
        }
        assert_eq!(calls, 2);
        assert_eq!(cache.ascii_cmap.get(0x7E).copied(), Some(12));
        assert_eq!(cache.ascii_cmap.get(0x7F).copied(), Some(ASCII_CMAP_MISS));

        {
            let mut lookup = |cp: u32| -> Option<u32> {
                calls = calls.wrapping_add(1);
                match cp {
                    0x7E => Some(12),
                    0x80 => Some(34),
                    _ => None,
                }
            };

            assert_eq!(
                LazyLayoutCache::nominal_glyph_parts_wide(
                    &mut cache.ascii_cmap,
                    wide,
                    0x80,
                    &mut lookup
                ),
                Some(34)
            );
            assert_eq!(
                LazyLayoutCache::nominal_glyph_parts_wide(
                    &mut cache.ascii_cmap,
                    wide,
                    0x80,
                    &mut lookup
                ),
                Some(34)
            );
            assert_eq!(
                LazyLayoutCache::nominal_glyph_parts_wide(
                    &mut cache.ascii_cmap,
                    wide,
                    0x81,
                    &mut lookup
                ),
                None
            );
            assert_eq!(
                LazyLayoutCache::nominal_glyph_parts_wide(
                    &mut cache.ascii_cmap,
                    wide,
                    0x81,
                    &mut lookup
                ),
                None
            );
        }
        assert_eq!(calls, 4);
    }

    #[test]
    fn adr0502_i2_has_lig_props_set_info_and_clear_resets() {
        use crate::buffer::{Buffer, Info, scratch};
        let mut buf = Buffer::new();
        assert_eq!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);
        buf.add(10, 0);

        let clean = Info {
            codepoint: 11,
            lig_props: 0,
            ..Info::default()
        };
        buf.set_info_at(0, clean);
        assert_eq!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);

        let with_lig = Info {
            codepoint: 12,
            lig_props: 0x12,
            ..Info::default()
        };
        buf.set_info_at(0, with_lig);
        assert_ne!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);

        buf.clear();
        assert_eq!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);

        buf.add_info(clean);
        assert_eq!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);
        buf.add_info(with_lig);
        assert_ne!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);

        buf.clear();
        assert_eq!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);
        buf.add(10, 0);
        buf.set_out_info_at(0, clean);
        assert_eq!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);
        buf.set_out_info_at(0, with_lig);
        assert_ne!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);

        buf.clear();
        assert_eq!(buf.scratch_flags & scratch::HAS_LIG_PROPS, 0);
    }

    #[test]
    fn af1a_parsed_sub_cache_budget_512kib_and_reset_tables_preserves_capacity() {
        use super::{LazyLayoutCache, PARSED_SUB_BUDGET_BYTES, ParsedSub, RawClassDef};
        let mut lc = LazyLayoutCache::new();
        let mut count = 0usize;
        while let Some(id) = lc.parsed_subs.push(ParsedSub::Invalid) {
            assert_eq!(id as usize, count);
            count = count.saturating_add(1);
        }
        assert!(count > 0);
        assert!(lc.parsed_subs.byte_usage() <= PARSED_SUB_BUDGET_BYTES);
        assert!(
            lc.parsed_subs
                .byte_usage()
                .saturating_add(core::mem::size_of::<ParsedSub>())
                > PARSED_SUB_BUDGET_BYTES
        );
        let cap = lc.parsed_subs.capacity();
        assert!(cap >= count);
        lc.reset_tables();
        assert_eq!(lc.parsed_subs.byte_usage(), 0);
        assert_eq!(lc.parsed_subs.capacity(), cap);
        assert!(lc.parsed_subs.get(0).is_none());
        assert!(lc.parsed_subs.push(ParsedSub::Invalid).is_some());

        // RawClassDef fmt 1: glyph < start returns 0 via checked_sub.
        let cd_raw: [u8; 10] = [0, 1, 0, 10, 0, 2, 0, 5, 0, 7];
        let cd = RawClassDef {
            data: super::RawSlice { off: 0, len: 10 },
            records: super::RawSlice { off: 6, len: 4 },
            start: 10,
            format: 1,
        };
        assert_eq!(cd.get(&cd_raw, 9), 0);
        assert_eq!(cd.get(&cd_raw, 10), 5);
        assert_eq!(cd.get(&cd_raw, 11), 7);
        assert_eq!(cd.get(&cd_raw, 12), 0);
    }
}
