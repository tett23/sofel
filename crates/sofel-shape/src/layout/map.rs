//! The feature map of a plan (`hb_ot_map_t`, `hb_ot_map_builder_t`):
//! which features a font has for the chosen script and language, the
//! mask bits each gets, and the lookups of each stage of `GSUB` and
//! `GPOS` in the order they are applied.
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-ot-map.hh` and `src/hb-ot-map.cc`,
//! MIT; see THIRD_PARTY_NOTICES.md.

use alloc::vec::Vec;

use sofel_font::read::Tag;

use super::{GPOS, GSUB, Layout};
use crate::buffer::{Buffer, Mask};
use crate::font::ShapeFont;
use crate::plan::{ShapePlan, VariationSelection};

/// `HB_OT_MAP_MAX_BITS`.
pub(crate) const MAX_BITS: u32 = 8;
/// `HB_OT_MAP_MAX_VALUE`.
pub(crate) const MAX_VALUE: u32 = (1 << MAX_BITS) - 1;

/// `hb_ot_map_feature_flags_t`.
pub(crate) mod flags {
    pub(crate) const NONE: u32 = 0x0000;
    pub(crate) const GLOBAL: u32 = 0x0001;
    pub(crate) const HAS_FALLBACK: u32 = 0x0002;
    pub(crate) const MANUAL_ZWNJ: u32 = 0x0004;
    pub(crate) const MANUAL_ZWJ: u32 = 0x0008;
    pub(crate) const MANUAL_JOINERS: u32 = MANUAL_ZWNJ | MANUAL_ZWJ;
    pub(crate) const GLOBAL_MANUAL_JOINERS: u32 = GLOBAL | MANUAL_JOINERS;
    pub(crate) const GLOBAL_HAS_FALLBACK: u32 = GLOBAL | HAS_FALLBACK;
    pub(crate) const GLOBAL_SEARCH: u32 = 0x0010;
    pub(crate) const RANDOM: u32 = 0x0020;
    pub(crate) const PER_SYLLABLE: u32 = 0x0040;
}

/// A pause between stages (`pause_func_t`): returns whether glyphs
/// may have been added, so that the buffer digest is refreshed.
pub(crate) type PauseFn = fn(&ShapePlan<'_>, &ShapeFont<'_, '_, '_, '_, '_>, &mut Buffer) -> bool;

/// `feature_map_t`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct FeatureMap {
    pub(crate) tag: Tag,
    pub(crate) index: [Option<u16>; 2],
    pub(crate) stage: [usize; 2],
    pub(crate) shift: u32,
    pub(crate) mask: Mask,
    pub(crate) one_mask: Mask,
    pub(crate) needs_fallback: bool,
    pub(crate) auto_zwnj: bool,
    pub(crate) auto_zwj: bool,
    pub(crate) random: bool,
    pub(crate) per_syllable: bool,
}

/// `lookup_map_t`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LookupMap {
    pub(crate) index: u16,
    pub(crate) auto_zwnj: bool,
    pub(crate) auto_zwj: bool,
    pub(crate) random: bool,
    pub(crate) per_syllable: bool,
    pub(crate) mask: Mask,
    pub(crate) feature_tag: Tag,
}

/// `stage_map_t`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StageMap {
    /// The number of lookups up to the end of this stage.
    pub(crate) last_lookup: usize,
    pub(crate) pause: Option<PauseFn>,
    pub(crate) pause_changes_masks: bool,
}

/// Flattened `apply_present` operation with monotonic `pause == None` stage fusion
/// and `bits == 0` word elimination.
#[derive(Clone, Copy, Debug)]
pub(crate) enum PresentOp {
    WordMask {
        word: u16,
        bits: u64,
        first_lookup: u32,
    },
    Pause {
        func: PauseFn,
        #[allow(dead_code)]
        changes_masks: bool,
    },
}

/// O(1) value-based key for lazy-compiled `present_ops` in
/// `LazyLayoutCache` (no pointer addresses; ADR 0003).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OpsKey {
    pub(crate) layout_serial: u64,
    pub(crate) table: u8,
    pub(crate) shaper: u8,
    pub(crate) ops_sig: u64,
    pub(crate) stages_len: usize,
    pub(crate) lookups_len: usize,
}

/// `hb_ot_map_t`.
#[derive(Clone, Debug, Default)]
#[allow(dead_code)] // Some items serve the shapers of ADR 0024.
pub(crate) struct Map {
    pub(crate) global_mask: Mask,
    /// Sorted by tag.
    pub(crate) features: Vec<FeatureMap>,
    pub(crate) lookups: [Vec<LookupMap>; 2],
    pub(crate) stages: [Vec<StageMap>; 2],
    pub(crate) has_pause: [bool; 2],
    pub(crate) ops_sig: [u64; 2],
    /// The lookups of each table as bits by lookup index: all of them,
    /// then those of each stage. Empty when a stage is not in the order of
    /// the indexes.
    pub(crate) lookup_bits: [Vec<u64>; 2],
    pub(crate) chosen_script: [Option<Tag>; 2],
    pub(crate) found_script: [bool; 2],
}

#[allow(dead_code)] // Some items serve the shapers of ADR 0024.
impl Map {
    pub(crate) fn feature(&self, tag: Tag) -> Option<&FeatureMap> {
        self.features
            .binary_search_by(|f| f.tag.cmp(&tag))
            .ok()
            .and_then(|i| self.features.get(i))
    }
    /// `get_mask`: the mask and the shift of a feature.
    pub(crate) fn mask(&self, tag: Tag) -> (Mask, u32) {
        self.feature(tag).map_or((0, 0), |f| (f.mask, f.shift))
    }
    /// `get_1_mask`.
    pub(crate) fn one_mask(&self, tag: Tag) -> Mask {
        self.feature(tag).map_or(0, |f| f.one_mask)
    }
    /// `needs_fallback`.
    pub(crate) fn needs_fallback(&self, tag: Tag) -> bool {
        self.feature(tag).is_some_and(|f| f.needs_fallback)
    }
    /// `get_feature_index`.
    pub(crate) fn feature_index(&self, table: usize, tag: Tag) -> Option<u16> {
        self.feature(tag)
            .and_then(|f| f.index.get(table).copied().flatten())
    }
    /// `get_feature_stage`.
    pub(crate) fn feature_stage(&self, table: usize, tag: Tag) -> Option<usize> {
        self.feature(tag).and_then(|f| f.stage.get(table).copied())
    }
    /// `get_stage_lookups`: the lookups of stage `stage` of `table`;
    /// none for `None` (HarfBuzz's `UINT_MAX` of a missing feature) or a
    /// stage past the end.
    pub(crate) fn stage_lookups(&self, table: usize, stage: Option<usize>) -> &[LookupMap] {
        let (Some(stage), Some(stages), Some(lookups)) =
            (stage, self.stages.get(table), self.lookups.get(table))
        else {
            return &[];
        };
        if stage > stages.len() {
            return &[];
        }
        let start = stage
            .checked_sub(1)
            .and_then(|s| stages.get(s))
            .map_or(0, |s| s.last_lookup);
        let end = stages.get(stage).map_or(lookups.len(), |s| s.last_lookup);
        lookups.get(start..end).unwrap_or_default()
    }
}

/// `feature_info_t`.
#[derive(Clone, Copy, Debug)]
struct FeatureInfo {
    tag: Tag,
    seq: usize,
    max_value: u32,
    flags: u32,
    default_value: u32,
    stage: [usize; 2],
}

/// `stage_info_t`.
#[derive(Clone, Copy, Debug)]
struct StageInfo {
    index: usize,
    pause: Option<PauseFn>,
    pause_changes_masks: bool,
}

/// `hb_ot_map_builder_t`.
#[derive(Debug)]
pub(crate) struct MapBuilder<'l, 'a> {
    layout: &'l Layout<'a>,
    pub(crate) is_simple: bool,
    pub(crate) chosen_script: [Option<Tag>; 2],
    pub(crate) found_script: [bool; 2],
    pub(crate) script_index: [Option<usize>; 2],
    pub(crate) language_index: [Option<usize>; 2],
    pub(crate) variations_index: [VariationSelection; 2],
    feature_indices: [Option<Vec<(Tag, u16)>>; 2],
    current_stage: [usize; 2],
    feature_infos: Vec<FeatureInfo>,
    stages: [Vec<StageInfo>; 2],
}

/// `bits_needed` for a value: `hb_bit_storage`.
fn bit_storage(v: u32) -> u32 {
    32u32.saturating_sub(v.leading_zeros())
}

#[allow(dead_code)] // Some items serve the shapers of ADR 0024.
impl<'l, 'a> MapBuilder<'l, 'a> {
    /// The builder for the script and language tags (in preference
    /// order) of the segment.
    pub(crate) fn new(
        layout: &'l Layout<'a>,
        script_tags: &[Tag],
        language_tags: &[Tag],
    ) -> MapBuilder<'l, 'a> {
        let (found0, script0, chosen0) = layout.gsub.select_script(script_tags);
        let (found1, script1, chosen1) = layout.gpos.select_script(script_tags);
        MapBuilder {
            layout,
            is_simple: false,
            chosen_script: [chosen0, chosen1],
            found_script: [found0, found1],
            script_index: [script0, script1],
            language_index: [
                layout.gsub.select_language(script0, language_tags),
                layout.gpos.select_language(script1, language_tags),
            ],
            variations_index: [VariationSelection::default(), VariationSelection::default()],
            feature_indices: [None, None],
            current_stage: [0, 0],
            feature_infos: Vec::with_capacity(64),
            stages: [Vec::new(), Vec::new()],
        }
    }

    /// `add_feature`.
    pub(crate) fn add_feature(&mut self, tag: Tag, flags: u32, value: u32) {
        self.add_feature_at_stage(tag, flags, value, self.current_stage);
    }
    pub(crate) fn add_feature_at_stage(
        &mut self,
        tag: Tag,
        flags: u32,
        value: u32,
        stage: [usize; 2],
    ) {
        if tag.0 == [0; 4] {
            return;
        }
        let seq = self.feature_infos.len().wrapping_add(1);
        self.feature_infos.push(FeatureInfo {
            tag,
            seq,
            max_value: value,
            flags,
            default_value: if flags & flags::GLOBAL != 0 { value } else { 0 },
            stage,
        });
    }
    /// `enable_feature`.
    pub(crate) fn enable_feature(&mut self, tag: Tag, flags: u32, value: u32) {
        self.add_feature(tag, flags::GLOBAL | flags, value);
    }
    /// `disable_feature`.
    pub(crate) fn disable_feature(&mut self, tag: Tag) {
        self.add_feature(tag, flags::GLOBAL, 0);
    }
    /// `add_gsub_pause`.
    pub(crate) fn add_gsub_pause(&mut self, pause: Option<PauseFn>) {
        self.add_pause(GSUB, pause, true);
    }
    /// `add_gsub_pause` for a pause callback that never edits glyph masks
    /// unless it alters buffer glyphs (`changed == true`).
    pub(crate) fn add_gsub_pause_pure(&mut self, pause: Option<PauseFn>) {
        self.add_pause(GSUB, pause, false);
    }
    /// `add_gpos_pause`.
    pub(crate) fn add_gpos_pause(&mut self, pause: Option<PauseFn>) {
        self.add_pause(GPOS, pause, true);
    }
    fn add_pause(&mut self, table: usize, pause: Option<PauseFn>, pause_changes_masks: bool) {
        let Some(cur) = self.current_stage.get_mut(table) else {
            return;
        };
        let index = *cur;
        *cur = index.wrapping_add(1);
        if let Some(s) = self.stages.get_mut(table) {
            if s.is_empty() && pause.is_some() {
                s.reserve(if table == GSUB { 16 } else { 4 });
            }
            s.push(StageInfo {
                index,
                pause,
                pause_changes_masks,
            });
        }
    }

    fn ensure_feature_indices(&mut self, table: usize) -> &[(Tag, u16)] {
        let slot = if table == GSUB {
            &mut self.feature_indices[0]
        } else {
            &mut self.feature_indices[1]
        };
        slot.get_or_insert_with(|| {
            if table == GSUB {
                self.layout
                    .gsub
                    .features_map(self.script_index[0], self.language_index[0])
            } else {
                self.layout
                    .gpos
                    .features_map(self.script_index[1], self.language_index[1])
            }
        })
    }

    /// `has_feature`.
    pub(crate) fn has_feature(&mut self, tag: Tag) -> bool {
        self.has_gsub_feature(tag)
            || self
                .ensure_feature_indices(GPOS)
                .binary_search_by_key(&tag, |f| f.0)
                .is_ok()
    }

    /// Whether `GSUB` has `tag` in the selected script and language.
    pub(crate) fn has_gsub_feature(&mut self, tag: Tag) -> bool {
        self.ensure_feature_indices(GSUB)
            .binary_search_by_key(&tag, |f| f.0)
            .is_ok()
    }

    /// Tag of `GSUB`'s required feature, if any.
    pub(crate) fn gsub_required_tag(&self) -> Option<Tag> {
        self.table_required(GSUB).1
    }

    fn table_required(&self, table: usize) -> (Option<u16>, Option<Tag>) {
        if table == GSUB {
            let i = self
                .layout
                .gsub
                .required_feature(self.script_index[0], self.language_index[0]);
            (i, i.and_then(|i| self.layout.gsub.feature_tag(i)))
        } else {
            let i = self
                .layout
                .gpos
                .required_feature(self.script_index[1], self.language_index[1]);
            (i, i.and_then(|i| self.layout.gpos.feature_tag(i)))
        }
    }

    fn lookup_count(&self, table: usize) -> usize {
        if table == GSUB {
            self.layout.gsub.lookup_count()
        } else {
            self.layout.gpos.lookup_count()
        }
    }

    /// `add_lookups`.
    #[allow(clippy::too_many_arguments)]
    fn add_lookups(
        &self,
        m: &mut Map,
        table: usize,
        feature_index: Option<u16>,
        mask: Mask,
        auto_zwnj: bool,
        auto_zwj: bool,
        random: bool,
        per_syllable: bool,
        feature_tag: Tag,
    ) {
        let Some(index) = feature_index else { return };
        let Some(selected) = self.variations_index.get(table) else {
            return;
        };
        let count = self.lookup_count(table);
        let Some(lookups) = m.lookups.get_mut(table) else {
            return;
        };
        let variations = if table == GSUB {
            self.layout.gsub.variations
        } else {
            self.layout.gpos.variations
        };
        let mut push_lookup = |l: u16| {
            if usize::from(l) < count {
                lookups.push(LookupMap {
                    index: l,
                    auto_zwnj,
                    auto_zwj,
                    random,
                    per_syllable,
                    mask,
                    feature_tag,
                });
            }
        };
        if let Some((include_base, extra)) = variations
            .filter(|fv| fv.lookup_record_count() > 0)
            .and_then(|fv| {
                super::variations::lookup_variation_lookups(fv, index, &selected.lookup_conditions)
            })
        {
            if include_base {
                if table == GSUB {
                    self.layout
                        .gsub
                        .push_feature_lookups(index, selected.index, &mut push_lookup);
                } else {
                    self.layout
                        .gpos
                        .push_feature_lookups(index, selected.index, &mut push_lookup);
                }
            }
            for l in extra {
                push_lookup(l);
            }
        } else if table == GSUB {
            self.layout
                .gsub
                .push_feature_lookups(index, selected.index, push_lookup);
        } else {
            self.layout
                .gpos
                .push_feature_lookups(index, selected.index, push_lookup);
        }
    }

    /// `compile`.
    pub(crate) fn compile(mut self) -> (Map, [VariationSelection; 2]) {
        let global_bit_shift: u32 = 31;
        let global_bit_mask: Mask = 1 << global_bit_shift;
        let mut m = Map {
            global_mask: global_bit_mask,
            chosen_script: self.chosen_script,
            found_script: self.found_script,
            ..Map::default()
        };
        let required = [self.table_required(GSUB), self.table_required(GPOS)];
        let mut required_stage = [0usize; 2];

        // Sort features and merge duplicates in place.
        let mut merged = core::mem::take(&mut self.feature_infos);
        if self.is_simple {
            if !merged.is_sorted_by_key(|a| a.tag) {
                merged.sort_unstable_by_key(|a| a.tag);
            }
        } else {
            merged.sort_unstable_by(|a, b| a.tag.cmp(&b.tag).then(a.seq.cmp(&b.seq)));
            if !merged.is_empty() {
                let mut kept = 0usize;
                for i in 1..merged.len() {
                    let Some(&f) = merged.get(i) else { break };
                    match merged.get_mut(kept) {
                        Some(j) if j.tag == f.tag => {
                            if f.flags & flags::GLOBAL != 0 {
                                j.flags |= flags::GLOBAL;
                                j.max_value = f.max_value;
                                j.default_value = f.default_value;
                            } else {
                                j.flags &= !flags::GLOBAL;
                                j.max_value = j.max_value.max(f.max_value);
                            }
                            j.flags |= f.flags & flags::HAS_FALLBACK;
                            j.stage[0] = j.stage[0].min(f.stage[0]);
                            j.stage[1] = j.stage[1].min(f.stage[1]);
                        }
                        _ => {
                            kept = kept.wrapping_add(1);
                            if let Some(slot) = merged.get_mut(kept) {
                                *slot = f;
                            }
                        }
                    }
                }
                merged.truncate(kept.wrapping_add(1));
            }
        }

        let feature_indices = [
            self.feature_indices[0].take().unwrap_or_else(|| {
                self.layout
                    .gsub
                    .features_map(self.script_index[0], self.language_index[0])
            }),
            self.feature_indices[1].take().unwrap_or_else(|| {
                self.layout
                    .gpos
                    .features_map(self.script_index[1], self.language_index[1])
            }),
        ];

        // Allocate bits now; the low bits hold the glyph flags.
        let mut next_bit: u32 = 3 + 1;
        let mut cursors = [0usize; 2];
        let mut active_features = [0usize; 2];
        m.features.reserve(merged.len());
        for info in &merged {
            let global_one = info.flags & flags::GLOBAL != 0 && info.max_value == 1;
            let bits_needed = if global_one {
                0
            } else {
                MAX_BITS.min(bit_storage(info.max_value))
            };
            if info.max_value == 0 || next_bit.saturating_add(bits_needed) >= global_bit_shift {
                continue;
            }
            let mut found = false;
            let mut feature_index = [None, None];
            for (((req, stage), ((index, map), cursor)), info_stage) in required
                .iter()
                .zip(required_stage.iter_mut())
                .zip(
                    feature_index
                        .iter_mut()
                        .zip(feature_indices.iter())
                        .zip(cursors.iter_mut()),
                )
                .zip(info.stage)
            {
                if req.1 == Some(info.tag) {
                    *stage = info_stage;
                }
                *index = {
                    let mut i = *cursor;
                    let mut found_idx = None;
                    while let Some(&(tag, idx)) = map.get(i) {
                        if tag < info.tag {
                            i = i.saturating_add(1);
                            continue;
                        }
                        if tag == info.tag {
                            found_idx = Some(idx);
                            i = i.saturating_add(1);
                        }
                        break;
                    }
                    *cursor = i;
                    found_idx
                };
                found |= index.is_some();
            }
            if !found && info.flags & flags::GLOBAL_SEARCH != 0 {
                feature_index = [
                    self.layout.gsub.find_feature(info.tag),
                    self.layout.gpos.find_feature(info.tag),
                ];
                found = feature_index.iter().any(Option::is_some);
            }
            if !found && info.flags & flags::HAS_FALLBACK == 0 {
                continue;
            }
            let (shift, mask) = if global_one {
                (global_bit_shift, global_bit_mask)
            } else {
                let mask =
                    (1u32 << next_bit.saturating_add(bits_needed)).wrapping_sub(1u32 << next_bit);
                (next_bit, mask)
            };
            if !global_one {
                next_bit = next_bit.saturating_add(bits_needed);
                m.global_mask |= info.default_value.wrapping_shl(shift) & mask;
            }
            active_features[0] =
                active_features[0].saturating_add(usize::from(feature_index[0].is_some()));
            active_features[1] =
                active_features[1].saturating_add(usize::from(feature_index[1].is_some()));
            m.features.push(FeatureMap {
                tag: info.tag,
                index: feature_index,
                stage: info.stage,
                shift,
                mask,
                one_mask: (1u32 << shift) & mask,
                needs_fallback: !found,
                auto_zwnj: info.flags & flags::MANUAL_ZWNJ == 0,
                auto_zwj: info.flags & flags::MANUAL_ZWJ == 0,
                random: info.flags & flags::RANDOM != 0,
                per_syllable: info.flags & flags::PER_SYLLABLE != 0,
            });
        }

        self.add_gsub_pause(None);
        self.add_gpos_pause(None);

        let mut features = core::mem::take(&mut m.features);
        for t in [GSUB, GPOS] {
            let mut stage_index = 0usize;
            let mut last_num_lookups = 0usize;
            let (req, req_stage) = (
                required.get(t).and_then(|r| r.0),
                required_stage.get(t).copied().unwrap_or(0),
            );
            if let Some(stages) = m.stages.get_mut(t) {
                stages.reserve(self.stages.get(t).map_or(0, Vec::len));
            }
            let est_lookups = active_features
                .get(t)
                .copied()
                .unwrap_or(0)
                .saturating_add(usize::from(req.is_some()))
                .saturating_mul(2);
            if est_lookups > 0
                && let Some(lookups) = m.lookups.get_mut(t)
            {
                let max_lookups = if t == GSUB {
                    self.layout.gsub.lookup_count()
                } else {
                    self.layout.gpos.lookup_count()
                };
                lookups.reserve(est_lookups.min(max_lookups));
            }
            let current = self.current_stage.get(t).copied().unwrap_or(0);
            let mut remap_stack = [usize::MAX; 32];
            let mut remap_heap = if current > remap_stack.len() {
                alloc::vec![usize::MAX; current]
            } else {
                Vec::new()
            };
            let stage_remap = if current > remap_stack.len() {
                remap_heap.as_mut_slice()
            } else {
                remap_stack.get_mut(..current).unwrap_or_default()
            };
            for stage in 0..current {
                if let (Some(index), true) = (req, req_stage == stage) {
                    self.add_lookups(
                        &mut m,
                        t,
                        Some(index),
                        global_bit_mask,
                        true,
                        true,
                        false,
                        false,
                        Tag(*b"    "),
                    );
                }
                for f in features
                    .iter()
                    .filter(|f| f.stage.get(t).copied() == Some(stage))
                {
                    self.add_lookups(
                        &mut m,
                        t,
                        f.index.get(t).copied().flatten(),
                        f.mask,
                        f.auto_zwnj,
                        f.auto_zwj,
                        f.random,
                        f.per_syllable,
                        f.tag,
                    );
                }
                // Sort lookups and merge duplicates.
                if let Some(lookups) = m.lookups.get_mut(t) {
                    if last_num_lookups.wrapping_add(1) < lookups.len() {
                        let tail = lookups.get_mut(last_num_lookups..).unwrap_or_default();
                        if !tail.is_sorted_by(|a, b| a.index < b.index) {
                            if !tail.is_sorted_by_key(|l| l.index) {
                                tail.sort_by_key(|l| l.index);
                            }
                            let mut kept = 0usize;
                            for i in 1..tail.len() {
                                let Some(&l) = tail.get(i) else { break };
                                match tail.get_mut(kept) {
                                    Some(j) if j.index == l.index => {
                                        j.mask |= l.mask;
                                        j.auto_zwnj &= l.auto_zwnj;
                                        j.auto_zwj &= l.auto_zwj;
                                    }
                                    _ => {
                                        kept = kept.wrapping_add(1);
                                        if let Some(to) = tail.get_mut(kept) {
                                            *to = l;
                                        }
                                    }
                                }
                            }
                            lookups.truncate(last_num_lookups.wrapping_add(kept).wrapping_add(1));
                        }
                    }
                    last_num_lookups = lookups.len();
                }
                if let Some(s) = self.stages.get(t).and_then(|v| v.get(stage_index))
                    && s.index == stage
                {
                    if let Some(stages) = m.stages.get_mut(t) {
                        let keep = s.pause.is_some()
                            || stages.last().map_or(0, |prev| prev.last_lookup) != last_num_lookups;
                        if keep {
                            let idx = stages.len();
                            stages.push(StageMap {
                                last_lookup: last_num_lookups,
                                pause: s.pause,
                                pause_changes_masks: s.pause_changes_masks,
                            });
                            if let Some(slot) = stage_remap.get_mut(stage) {
                                *slot = idx;
                            }
                        }
                    }
                    stage_index = stage_index.wrapping_add(1);
                }
            }
            for f in &mut features {
                if let Some(fs) = f.stage.get_mut(t)
                    && let Some(&mapped) = stage_remap.get(*fs)
                {
                    *fs = mapped;
                }
            }
        }
        m.features = features;
        for t in 0..2 {
            let lk = m.lookups.get(t).map_or(&[][..], Vec::as_slice);
            let st = m.stages.get(t).map_or(&[][..], Vec::as_slice);
            let count = if t == GSUB {
                self.layout.gsub.lookup_count()
            } else {
                self.layout.gpos.lookup_count()
            };
            let bits = lookup_bits(lk, st, count);
            if let Some(b) = m.lookup_bits.get_mut(t) {
                *b = bits;
            }
            let has_pause = st.iter().any(|s| s.pause.is_some());
            if let Some(hp) = m.has_pause.get_mut(t) {
                *hp = has_pause;
            }
            if (st.len() > 1 || has_pause)
                && let Some(sig) = m.ops_sig.get_mut(t)
            {
                *sig = compute_ops_sig(st, lk, count);
            }
        }
        let variations_index = core::mem::take(&mut self.variations_index);
        (m, variations_index)
    }
}

pub(crate) fn compute_ops_sig(stages: &[StageMap], lookups: &[LookupMap], count: usize) -> u64 {
    let mut h = 0xCBF2_9CE4_8422_2325u64;
    let mut step = |v: u64| {
        h ^= v;
        h = h.wrapping_mul(0x0100_0000_01B3);
    };
    step(u64::try_from(count).unwrap_or(0));
    step(u64::try_from(stages.len()).unwrap_or(0));
    step(u64::try_from(lookups.len()).unwrap_or(0));
    for s in stages {
        let meta = u64::try_from(s.last_lookup)
            .unwrap_or(u64::MAX)
            .wrapping_shl(2)
            | (u64::from(s.pause.is_some()) << 1)
            | u64::from(s.pause_changes_masks);
        step(meta);
    }
    for l in lookups {
        let packed = u64::from(l.index)
            | (u64::from(l.mask) << 16)
            | (u64::from(l.auto_zwnj) << 48)
            | (u64::from(l.auto_zwj) << 49)
            | (u64::from(l.random) << 50)
            | (u64::from(l.per_syllable) << 51);
        step(packed);
        step(u64::from(u32::from_be_bytes(l.feature_tag.0)));
    }
    h
}

fn emit_word_masks(
    ops: &mut Vec<PresentOp>,
    lookups: &[LookupMap],
    start: usize,
    end: usize,
    words: usize,
) {
    let mut i = start;
    while i < end {
        let Some(first) = lookups.get(i) else {
            break;
        };
        let word = first.index >> 6;
        if usize::from(word) >= words {
            i = i.wrapping_add(1);
            continue;
        }
        let first_lookup = u32::try_from(i).unwrap_or(u32::MAX);
        let mut bits = 0u64;
        while let Some(l) = lookups.get(i) {
            if i >= end || (l.index >> 6) != word {
                break;
            }
            bits |= 1u64 << (l.index & 63);
            i = i.wrapping_add(1);
        }
        if bits != 0 {
            ops.push(PresentOp::WordMask {
                word,
                bits,
                first_lookup,
            });
        }
    }
}

pub(crate) fn compile_present_ops_into(
    stages: &[StageMap],
    lookups: &[LookupMap],
    count: usize,
    ops: &mut Vec<PresentOp>,
) {
    ops.clear();
    if lookups.is_empty() && stages.iter().all(|s| s.pause.is_none()) {
        return;
    }
    let words = count.div_ceil(64);
    let mut group_start = 0usize;
    let mut prev_max: Option<u16> = None;
    let mut stage_start = 0usize;
    for stage in stages {
        let stage_list = if stage.last_lookup <= lookups.len() {
            lookups.get(stage_start..stage.last_lookup)
        } else {
            None
        };
        let Some(stage_list) = stage_list else {
            emit_word_masks(ops, lookups, group_start, stage_start, words);
            group_start = stage.last_lookup;
            stage_start = stage.last_lookup;
            prev_max = None;
            if let Some(func) = stage.pause {
                ops.push(PresentOp::Pause {
                    func,
                    changes_masks: stage.pause_changes_masks,
                });
            }
            continue;
        };
        if !stage_list.is_sorted_by(|a, b| a.index < b.index) {
            ops.clear();
            return;
        }
        if let (Some(pmax), Some(first)) = (prev_max, stage_list.first())
            && pmax >= first.index
        {
            emit_word_masks(ops, lookups, group_start, stage_start, words);
            group_start = stage_start;
            prev_max = None;
        }
        if let Some(last) = stage_list.last() {
            prev_max = Some(last.index);
        }
        let stage_end = stage.last_lookup;
        stage_start = stage_end;
        if let Some(func) = stage.pause {
            emit_word_masks(ops, lookups, group_start, stage_end, words);
            ops.push(PresentOp::Pause {
                func,
                changes_masks: stage.pause_changes_masks,
            });
            group_start = stage_end;
            prev_max = None;
        }
    }
    emit_word_masks(ops, lookups, group_start, stage_start, words);
}

#[allow(dead_code)] // Used by unit tests.
pub(crate) fn compile_present_ops(
    stages: &[StageMap],
    lookups: &[LookupMap],
    count: usize,
) -> Vec<PresentOp> {
    let mut ops = Vec::new();
    compile_present_ops_into(stages, lookups, count, &mut ops);
    ops
}

fn lookup_bits(lookups: &[LookupMap], stages: &[StageMap], count: usize) -> Vec<u64> {
    if lookups.is_empty() {
        return Vec::new();
    }
    let words = count.div_ceil(64);
    let mut bits = alloc::vec![0u64; words.saturating_mul(stages.len().saturating_add(1))];
    let mut start = 0usize;
    for (n, stage) in stages.iter().enumerate() {
        let list = lookups.get(start..stage.last_lookup).unwrap_or_default();
        if !list.is_sorted_by(|a, b| a.index < b.index) {
            return Vec::new();
        }
        for l in list {
            let (word, bit) = (usize::from(l.index >> 6), 1u64 << (l.index & 63));
            let at = words
                .saturating_mul(n.saturating_add(1))
                .saturating_add(word);
            for at in [word, at] {
                if word < words
                    && let Some(w) = bits.get_mut(at)
                {
                    *w |= bit;
                }
            }
        }
        start = stage.last_lookup;
    }
    bits
}

#[cfg(test)]
mod adr0473_tests {
    use super::*;
    use crate::layout::Layout;
    use alloc::vec;
    use sofel_font::Font;

    fn tag_bytes(t: &[u8; 4]) -> [u8; 4] {
        *t
    }

    fn build_layout_bytes(features: &[(&[u8; 4], &[u16])], lang_features: &[u16]) -> Vec<u8> {
        // Minimal GSUB v1.0 header(10) + ScriptList + FeatureList + LookupList
        let mut lang = Vec::new();
        lang.extend_from_slice(&0u16.to_be_bytes()); // lookupOrder
        lang.extend_from_slice(&0xFFFFu16.to_be_bytes()); // reqFeatureIndex
        let lang_count = u16::try_from(lang_features.len()).unwrap_or(0);
        lang.extend_from_slice(&lang_count.to_be_bytes());
        for &idx in lang_features {
            lang.extend_from_slice(&idx.to_be_bytes());
        }

        // Script: defaultLangSysOffset = 4, langSysCount = 0
        let mut script = Vec::new();
        script.extend_from_slice(&4u16.to_be_bytes());
        script.extend_from_slice(&0u16.to_be_bytes());
        script.extend_from_slice(&lang);

        // ScriptList: 1 script ("DFLT") at offset 8
        let mut script_list = Vec::new();
        script_list.extend_from_slice(&1u16.to_be_bytes());
        script_list.extend_from_slice(&tag_bytes(b"DFLT"));
        script_list.extend_from_slice(&8u16.to_be_bytes());
        script_list.extend_from_slice(&script);

        // FeatureList: header + records + feature bodies
        let mut feat_records = Vec::new();
        let mut feat_bodies = Vec::new();
        let feat_base = 2usize.saturating_add(features.len().saturating_mul(6));
        let fcount = u16::try_from(features.len()).unwrap_or(0);
        feat_records.extend_from_slice(&fcount.to_be_bytes());
        for &(tag, lookups) in features {
            let off = u16::try_from(feat_base.saturating_add(feat_bodies.len())).unwrap_or(0);
            feat_records.extend_from_slice(tag);
            feat_records.extend_from_slice(&off.to_be_bytes());
            feat_bodies.extend_from_slice(&0u16.to_be_bytes()); // featureParams
            let lcount = u16::try_from(lookups.len()).unwrap_or(0);
            feat_bodies.extend_from_slice(&lcount.to_be_bytes());
            for &l in lookups {
                feat_bodies.extend_from_slice(&l.to_be_bytes());
            }
        }
        feat_records.extend_from_slice(&feat_bodies);

        // Empty LookupList: 2 bytes
        let lookup_list = [0u8, 0u8];

        let scripts_off = 10u16;
        let features_off =
            scripts_off.saturating_add(u16::try_from(script_list.len()).unwrap_or(0));
        let lookups_off =
            features_off.saturating_add(u16::try_from(feat_records.len()).unwrap_or(0));
        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&scripts_off.to_be_bytes());
        out.extend_from_slice(&features_off.to_be_bytes());
        out.extend_from_slice(&lookups_off.to_be_bytes());
        out.extend_from_slice(&script_list);
        out.extend_from_slice(&feat_records);
        out.extend_from_slice(&lookup_list);
        out
    }

    fn build_sfnt_with_gsub(gsub: Vec<u8>) -> Vec<u8> {
        let head = vec![0u8; 54];
        let mut hhea = vec![0u8; 36];
        if let Some(s) = hhea.get_mut(34..36) {
            s.copy_from_slice(&1u16.to_be_bytes());
        }
        let hmtx = vec![0u8; 64];
        let mut maxp = vec![0u8; 6];
        if let Some(s) = maxp.get_mut(..6) {
            s.copy_from_slice(&[0x00, 0x00, 0x50, 0x00, 0x00, 0x10]);
        }
        let tables: &[(&[u8; 4], &[u8])] = &[
            (b"GSUB", &gsub),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let num = u16::try_from(tables.len()).unwrap_or(0);
        let dir_end = 12usize.saturating_add(tables.len().saturating_mul(16));
        let mut out = Vec::new();
        out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        out.extend_from_slice(&num.to_be_bytes());
        out.extend_from_slice(&[0u8; 6]);
        let mut offset = dir_end;
        for &(tag, data) in tables {
            out.extend_from_slice(tag);
            out.extend_from_slice(&0u32.to_be_bytes());
            out.extend_from_slice(&u32::try_from(offset).unwrap_or(0).to_be_bytes());
            out.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
            let padded = (data.len().saturating_add(3)) & !3;
            offset = offset.saturating_add(padded);
        }
        for &(_, data) in tables {
            out.extend_from_slice(data);
            while out.len() & 3 != 0 {
                out.push(0);
            }
        }
        out
    }

    #[test]
    fn adr0473_i3_features_map_single_pass_sort_dedup_and_oob() {
        // Strictly sorted
        let gsub_strict = build_layout_bytes(
            &[(b"calt", &[]), (b"dlig", &[]), (b"liga", &[])],
            &[0, 1, 2],
        );
        let sfnt_strict = build_sfnt_with_gsub(gsub_strict);
        let font = Font::for_shaping(&sfnt_strict, 0);
        assert!(font.is_ok());
        if let Ok(fr) = font {
            let layout = Layout::new(&fr);
            assert_eq!(
                layout.gsub.features_map(Some(0), None),
                alloc::vec![
                    (Tag::new(b"calt"), 0),
                    (Tag::new(b"dlig"), 1),
                    (Tag::new(b"liga"), 2),
                ]
            );
        }

        // Duplicate tag (weakly sorted, first index 0 must win over 1), plus OOB index 99 -> Tag([0;4])
        let gsub_dup_oob = build_layout_bytes(
            &[(b"calt", &[]), (b"calt", &[]), (b"liga", &[])],
            &[99, 0, 1, 2],
        );
        let sfnt_dup_oob = build_sfnt_with_gsub(gsub_dup_oob);
        if let Ok(fr) = Font::for_shaping(&sfnt_dup_oob, 0) {
            let layout = Layout::new(&fr);
            assert_eq!(
                layout.gsub.features_map(Some(0), None),
                alloc::vec![
                    (Tag::new(&[0; 4]), 99),
                    (Tag::new(b"calt"), 0),
                    (Tag::new(b"liga"), 2),
                ]
            );
        }

        // Unsorted (p > tag)
        let gsub_unsorted = build_layout_bytes(&[(b"calt", &[]), (b"liga", &[])], &[1, 0]);
        let sfnt_unsorted = build_sfnt_with_gsub(gsub_unsorted);
        if let Ok(fr) = Font::for_shaping(&sfnt_unsorted, 0) {
            let layout = Layout::new(&fr);
            assert_eq!(
                layout.gsub.features_map(Some(0), None),
                alloc::vec![(Tag::new(b"calt"), 0), (Tag::new(b"liga"), 1)]
            );
        }

        // Empty LangSys
        let gsub_empty = build_layout_bytes(&[(b"calt", &[])], &[]);
        let sfnt_empty = build_sfnt_with_gsub(gsub_empty);
        if let Ok(fr) = Font::for_shaping(&sfnt_empty, 0) {
            let layout = Layout::new(&fr);
            assert!(layout.gsub.features_map(Some(0), None).is_empty());
        }
    }

    #[test]
    fn adr0473_i3_compile_two_pointer_merge_matches_binary_search() {
        let tags: &[&[u8; 4]] = &[
            b"abvm", b"blwm", b"ccmp", b"dlig", b"fina", b"init", b"liga", b"rlig",
        ];
        let features: Vec<(&[u8; 4], &[u16])> = tags.iter().map(|&t| (t, &[][..])).collect();
        let indices: Vec<u16> = (0..u16::try_from(tags.len()).unwrap_or(0)).collect();
        let gsub = build_layout_bytes(&features, &indices);
        let sfnt = build_sfnt_with_gsub(gsub);
        if let Ok(fr) = Font::for_shaping(&sfnt, 0) {
            let layout = Layout::new(&fr);
            let mut b = MapBuilder::new(&layout, &[Tag::new(b"arab")], &[]);
            b.enable_feature(Tag::new(b"aaaa"), flags::NONE, 1);
            b.enable_feature(Tag::new(b"init"), flags::NONE, 1);
            b.enable_feature(Tag::new(b"ccmp"), flags::NONE, 1);
            b.enable_feature(Tag::new(b"zzzz"), flags::NONE, 1);
            b.enable_feature(Tag::new(b"blwm"), flags::NONE, 1);
            let (map, _) = b.compile();
            let got: Vec<(Tag, Option<u16>)> =
                map.features.iter().map(|f| (f.tag, f.index[0])).collect();
            assert_eq!(
                got,
                alloc::vec![
                    (Tag::new(b"blwm"), Some(1)),
                    (Tag::new(b"ccmp"), Some(2)),
                    (Tag::new(b"init"), Some(5)),
                ]
            );
        }
    }

    #[test]
    fn af1b_compile_present_ops_fusion_and_single_stage_zero_sig() {
        fn mk_l(index: u16) -> LookupMap {
            LookupMap {
                index,
                auto_zwnj: true,
                auto_zwj: true,
                random: false,
                per_syllable: false,
                mask: 1,
                feature_tag: Tag::new(b"liga"),
            }
        }
        fn dummy_pause(
            _: &ShapePlan<'_>,
            _: &ShapeFont<'_, '_, '_, '_, '_>,
            _: &mut Buffer,
        ) -> bool {
            false
        }

        let lookups = alloc::vec![
            mk_l(1),
            mk_l(5),  // stage 0: max 5
            mk_l(10), // stage 1 (pause=None, 5 < 10 -> fused with stage 0)
            mk_l(65), // stage 1 word 1
            mk_l(64), // stage 2 (pause=None, 65 >= 64 -> NOT fused with stage 1)
            mk_l(70), // stage 2 (pause=Some)
            mk_l(2),  // stage 3 after Pause
        ];
        let stages = alloc::vec![
            StageMap {
                last_lookup: 2,
                pause: None,
                pause_changes_masks: true,
            },
            StageMap {
                last_lookup: 4,
                pause: None,
                pause_changes_masks: true,
            },
            StageMap {
                last_lookup: 6,
                pause: Some(dummy_pause),
                pause_changes_masks: false,
            },
            StageMap {
                last_lookup: 7,
                pause: None,
                pause_changes_masks: true,
            },
        ];

        let present_ops = compile_present_ops(&stages, &lookups, 128);
        assert_eq!(present_ops.len(), 5);
        assert!(matches!(
            present_ops.first(),
            Some(PresentOp::WordMask {
                word: 0,
                bits,
                first_lookup: 0,
            }) if *bits == ((1u64 << 1) | (1u64 << 5) | (1u64 << 10))
        ));
        assert!(matches!(
            present_ops.get(1),
            Some(PresentOp::WordMask {
                word: 1,
                bits,
                first_lookup: 3,
            }) if *bits == (1u64 << 1)
        ));
        assert!(matches!(
            present_ops.get(2),
            Some(PresentOp::WordMask {
                word: 1,
                bits,
                first_lookup: 4,
            }) if *bits == ((1u64 << 0) | (1u64 << 6))
        ));
        assert!(matches!(
            present_ops.get(3),
            Some(PresentOp::Pause {
                changes_masks: false,
                ..
            })
        ));
        assert!(matches!(
            present_ops.get(4),
            Some(PresentOp::WordMask {
                word: 0,
                bits,
                first_lookup: 6,
            }) if *bits == (1u64 << 2)
        ));

        let clipped = compile_present_ops(&stages, &lookups, 64);
        assert!(clipped.iter().all(|op| !matches!(
            op,
            PresentOp::WordMask { word, .. } if *word >= 1
        )));
        let oob_stages = [StageMap {
            last_lookup: lookups.len().saturating_add(1),
            pause: None,
            pause_changes_masks: false,
        }];
        let oob_ops = compile_present_ops(&oob_stages, &lookups, 128);
        assert!(oob_ops.is_empty());
        assert!(
            lookup_bits(&lookups, &oob_stages, 128)
                .iter()
                .all(|&w| w == 0)
        );

        let sig0 = compute_ops_sig(&stages, &lookups, 128);
        assert_eq!(
            sig0,
            compute_ops_sig(&stages.clone(), &lookups.clone(), 128)
        );
        assert_ne!(sig0, compute_ops_sig(&stages, &lookups, 64));

        // 1-stage no-pause map keeps `ops_sig == 0` (zero COLD cost).
        let gsub = build_layout_bytes(&[(b"liga", &[])], &[0]);
        let sfnt = build_sfnt_with_gsub(gsub);
        if let Ok(fr) = Font::for_shaping(&sfnt, 0) {
            let layout = Layout::new(&fr);
            let b = MapBuilder::new(&layout, &[Tag::new(b"DFLT")], &[]);
            let (map, _) = b.compile();
            assert!(!map.has_pause[GSUB]);
            assert!(!map.has_pause[GPOS]);
            assert_eq!(map.ops_sig, [0, 0]);
        }
    }

    fn dummy_pause(
        _plan: &crate::plan::ShapePlan<'_>,
        _font: &crate::font::ShapeFont<'_, '_, '_, '_, '_>,
        _buffer: &mut crate::buffer::Buffer,
    ) -> bool {
        false
    }

    #[test]
    fn ae4_compile_omits_empty_non_pause_stages() {
        let mut gsub = build_layout_bytes(&[(b"calt", &[0]), (b"liga", &[1])], &[0, 1]);
        gsub.truncate(gsub.len().saturating_sub(2));
        gsub.extend_from_slice(&[0, 2, 0, 6, 0, 28]);
        gsub.extend_from_slice(&[
            0, 1, 0, 0, 0, 1, 0, 8, 0, 1, 0, 6, 0, 1, 0, 1, 0, 1, 0, 1, 0, 10,
        ]);
        gsub.extend_from_slice(&[
            0, 1, 0, 0, 0, 1, 0, 8, 0, 1, 0, 6, 0, 1, 0, 1, 0, 1, 0, 1, 0, 11,
        ]);
        let sfnt = build_sfnt_with_gsub(gsub);
        let Ok(fr) = Font::for_shaping(&sfnt, 0) else {
            return;
        };
        let layout = Layout::new(&fr);

        let mut b = MapBuilder::new(&layout, &[Tag::new(b"DFLT")], &[]);
        b.add_gsub_pause(None);
        b.enable_feature(Tag::new(b"calt"), flags::GLOBAL, 1);
        b.add_gsub_pause(None);
        b.add_gsub_pause(None);
        b.add_gsub_pause(Some(dummy_pause));
        b.enable_feature(Tag::new(b"liga"), flags::GLOBAL, 1);
        let (map, _) = b.compile();
        let stages: Vec<(usize, bool)> = map.stages[GSUB]
            .iter()
            .map(|s| (s.last_lookup, s.pause.is_some()))
            .collect();
        assert_eq!(stages, alloc::vec![(1, false), (1, true), (2, false)]);
        let calt_lk: Vec<u16> = map
            .stage_lookups(GSUB, map.feature_stage(GSUB, Tag::new(b"calt")))
            .iter()
            .map(|l| l.index)
            .collect();
        let liga_lk: Vec<u16> = map
            .stage_lookups(GSUB, map.feature_stage(GSUB, Tag::new(b"liga")))
            .iter()
            .map(|l| l.index)
            .collect();
        assert_eq!(calt_lk, alloc::vec![0]);
        assert_eq!(liga_lk, alloc::vec![1]);
        assert!(map.stages[GPOS].is_empty());

        let mut deva_gsub = Vec::new();
        deva_gsub.extend_from_slice(&[0, 1, 0, 0, 0, 10, 0, 34, 0, 64]);
        deva_gsub.extend_from_slice(&[0, 1, b'd', b'e', b'v', b'a', 0, 8, 0, 4, 0, 0]);
        deva_gsub.extend_from_slice(&[0, 0, 255, 255, 0, 3, 0, 0, 0, 1, 0, 2]);
        deva_gsub.extend_from_slice(&[0, 3]);
        deva_gsub.extend_from_slice(&[b'a', b'k', b'h', b'n', 0, 20]);
        deva_gsub.extend_from_slice(&[b'n', b'u', b'k', b't', 0, 20]);
        deva_gsub.extend_from_slice(&[b'r', b'p', b'h', b'f', 0, 24]);
        deva_gsub.extend_from_slice(&[0, 0, 0, 0]);
        deva_gsub.extend_from_slice(&[0, 0, 0, 1, 0, 0]);
        deva_gsub.extend_from_slice(&[0, 1, 0, 4, 0, 4, 0, 0, 0, 1, 0, 8]);
        deva_gsub.extend_from_slice(&[0, 1, 0, 8, 0, 1, 0, 14]);
        deva_gsub.extend_from_slice(&[0, 1, 0, 1, 0, 11]);
        deva_gsub.extend_from_slice(&[0, 1, 0, 4, 0, 13, 0, 2, 0, 12]);

        let mut cmap = Vec::new();
        cmap.extend_from_slice(&[0, 0, 0, 1, 0, 3, 0, 1, 0, 0, 0, 12]);
        cmap.extend_from_slice(&[0, 4, 0, 48, 0, 0, 0, 8, 0, 8, 0, 2, 0, 0]);
        cmap.extend_from_slice(&[0x09, 0x15, 0x09, 0x30, 0x09, 0x4D, 0xFF, 0xFF]);
        cmap.extend_from_slice(&[0, 0]);
        cmap.extend_from_slice(&[0x09, 0x15, 0x09, 0x30, 0x09, 0x4D, 0xFF, 0xFF]);
        cmap.extend_from_slice(&[0xF6, 0xF5, 0xF6, 0xDB, 0xF6, 0xBF, 0x00, 0x01]);
        cmap.extend_from_slice(&[0; 8]);

        let head = vec![0u8; 54];
        let mut hhea = vec![0u8; 36];
        if let Some(s) = hhea.get_mut(34..36) {
            s.copy_from_slice(&1u16.to_be_bytes());
        }
        let hmtx = vec![0u8; 64];
        let mut maxp = vec![0u8; 6];
        if let Some(s) = maxp.get_mut(..6) {
            s.copy_from_slice(&[0x00, 0x00, 0x50, 0x00, 0x00, 0x10]);
        }
        let tables: &[(&[u8; 4], &[u8])] = &[
            (b"GSUB", &deva_gsub),
            (b"cmap", &cmap),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let num = u16::try_from(tables.len()).unwrap_or(0);
        let dir_end = 12usize.saturating_add(tables.len().saturating_mul(16));
        let mut deva_sfnt = Vec::new();
        deva_sfnt.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        deva_sfnt.extend_from_slice(&num.to_be_bytes());
        deva_sfnt.extend_from_slice(&[0u8; 6]);
        let mut offset = dir_end;
        for &(tag, data) in tables {
            deva_sfnt.extend_from_slice(tag);
            deva_sfnt.extend_from_slice(&0u32.to_be_bytes());
            deva_sfnt.extend_from_slice(&u32::try_from(offset).unwrap_or(0).to_be_bytes());
            deva_sfnt.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
            offset = offset.saturating_add((data.len().saturating_add(3)) & !3);
        }
        for &(_, data) in tables {
            deva_sfnt.extend_from_slice(data);
            while deva_sfnt.len() & 3 != 0 {
                deva_sfnt.push(0);
            }
        }

        let Ok(deva_fr) = Font::for_shaping(&deva_sfnt, 0) else {
            return;
        };
        let deva_layout = Layout::new(&deva_fr);
        let mut db = MapBuilder::new(&deva_layout, &[Tag::new(b"deva")], &[]);
        db.enable_feature(Tag::new(b"akhn"), flags::NONE, 1);
        db.add_gsub_pause(None);
        db.enable_feature(Tag::new(b"nukt"), flags::NONE, 1);
        db.add_gsub_pause(None);
        db.enable_feature(Tag::new(b"rphf"), flags::NONE, 1);
        let (deva_map, _) = db.compile();
        assert!(
            deva_map
                .stage_lookups(GSUB, deva_map.feature_stage(GSUB, Tag::new(b"nukt")))
                .is_empty()
        );
        let rphf_lk: Vec<u16> = deva_map
            .stage_lookups(GSUB, deva_map.feature_stage(GSUB, Tag::new(b"rphf")))
            .iter()
            .map(|l| l.index)
            .collect();
        assert_eq!(rphf_lk, alloc::vec![0]);

        let inst = deva_fr.default_instance();
        let scale = crate::Scale::unscaled(&deva_fr);
        let props = crate::props::ResolvedProperties {
            direction: crate::Direction::Ltr,
            script: Some(crate::Script::from_raw_tag(*b"Deva")),
            language: None,
        };
        let plan = crate::ShapePlan::new(inst, props, &[]);
        let eager_plan = plan.clone().with_eager_lookups();
        let push_reph_ka = |buf: &mut crate::UnicodeBuffer| {
            buf.push(0x0930, 0);
            buf.push(0x094D, 1);
            buf.push(0x0915, 2);
        };
        let mut ubuf = crate::UnicodeBuffer::new();
        push_reph_ka(&mut ubuf);
        let cold = crate::shape(inst, &scale, &plan, ubuf);
        let cold_ids: Vec<u32> = cold.glyph_infos().iter().map(|i| i.glyph).collect();
        let mut ubuf2 = cold.into_unicode();
        push_reph_ka(&mut ubuf2);
        let warm = crate::shape(inst, &scale, &plan, ubuf2);
        let warm_ids: Vec<u32> = warm.glyph_infos().iter().map(|i| i.glyph).collect();
        let mut ubuf_e = warm.into_unicode();
        push_reph_ka(&mut ubuf_e);
        let eager = crate::shape(inst, &scale, &eager_plan, ubuf_e);
        let eager_ids: Vec<u32> = eager.glyph_infos().iter().map(|i| i.glyph).collect();
        assert_eq!(cold_ids, alloc::vec![10, 13]);
        assert_eq!(warm_ids, eager_ids);
    }
}
