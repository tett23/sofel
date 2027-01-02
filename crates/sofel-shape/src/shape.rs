//! Shaping (ADR 0020, シェーピングの手順): the steps of HarfBuzz's
//! `hb_ot_shape_internal` in order, and the `fallback` shaper.
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-ot-shape.cc` and
//! `src/hb-fallback-shape.cc`, and HarfRust 0.15.0 `src/shape.rs`, MIT;
//! see THIRD_PARTY_NOTICES.md.

use alloc::boxed::Box;
use sofel_font::read::GlyphId;
use sofel_font::{GlyphExtents, var::Instance};
use sofel_unicode::GeneralCategory;

use crate::buffer::{
    ASCII_CMAP_MISS, Buffer, BufferFlags, ClusterLevel, GlyphBuffer, Info, Mask, ShapedBuffer,
    SoaColumns, UnicodeBuffer, gprops, scratch, uprops,
};
use crate::direction::Direction;
use crate::fallback;
use crate::font::{ShapeFont, SubFont};
use crate::glyph::{GlyphFlags, GlyphInfo, GlyphPosition};
use crate::layout::apply::apply_map;
use crate::layout::gpos;
use crate::layout::{GPOS, GSUB};
use crate::normalize::{compute_unicode_props, map_ascii_miss, normalize, set_unicode_props};
use crate::plan::{NormalizationMode, ShapePlan, Shaper, ZeroWidthMarks};
use crate::props::{ResolvedProperties, script_horizontal_direction};
use crate::scale::Scale;
use crate::unicode;

/// GeneralCategory lookup for ASCII `0x00..=0x7F` (identical to `sofel_unicode::general_category`).
const ASCII_GC: [GeneralCategory; 128] = {
    use GeneralCategory::*;
    [
        Control,
        Control,
        Control,
        Control,
        Control,
        Control,
        Control,
        Control, // 0x00..=0x07
        Control,
        Control,
        Control,
        Control,
        Control,
        Control,
        Control,
        Control, // 0x08..=0x0F
        Control,
        Control,
        Control,
        Control,
        Control,
        Control,
        Control,
        Control, // 0x10..=0x17
        Control,
        Control,
        Control,
        Control,
        Control,
        Control,
        Control,
        Control, // 0x18..=0x1F
        SpaceSeparator,
        OtherPunctuation,
        OtherPunctuation,
        OtherPunctuation, // 0x20..=0x23
        CurrencySymbol,
        OtherPunctuation,
        OtherPunctuation,
        OtherPunctuation, // 0x24..=0x27
        OpenPunctuation,
        ClosePunctuation,
        OtherPunctuation,
        MathSymbol, // 0x28..=0x2B
        OtherPunctuation,
        DashPunctuation,
        OtherPunctuation,
        OtherPunctuation, // 0x2C..=0x2F
        DecimalNumber,
        DecimalNumber,
        DecimalNumber,
        DecimalNumber, // 0x30..=0x33
        DecimalNumber,
        DecimalNumber,
        DecimalNumber,
        DecimalNumber, // 0x34..=0x37
        DecimalNumber,
        DecimalNumber,
        OtherPunctuation,
        OtherPunctuation, // 0x38..=0x3B
        MathSymbol,
        MathSymbol,
        MathSymbol,
        OtherPunctuation, // 0x3C..=0x3F
        OtherPunctuation,
        UppercaseLetter,
        UppercaseLetter,
        UppercaseLetter, // 0x40..=0x43
        UppercaseLetter,
        UppercaseLetter,
        UppercaseLetter,
        UppercaseLetter, // 0x44..=0x47
        UppercaseLetter,
        UppercaseLetter,
        UppercaseLetter,
        UppercaseLetter, // 0x48..=0x4B
        UppercaseLetter,
        UppercaseLetter,
        UppercaseLetter,
        UppercaseLetter, // 0x4C..=0x4F
        UppercaseLetter,
        UppercaseLetter,
        UppercaseLetter,
        UppercaseLetter, // 0x50..=0x53
        UppercaseLetter,
        UppercaseLetter,
        UppercaseLetter,
        UppercaseLetter, // 0x54..=0x57
        UppercaseLetter,
        UppercaseLetter,
        UppercaseLetter,
        OpenPunctuation, // 0x58..=0x5B
        OtherPunctuation,
        ClosePunctuation,
        ModifierSymbol,
        ConnectPunctuation, // 0x5C..=0x5F
        ModifierSymbol,
        LowercaseLetter,
        LowercaseLetter,
        LowercaseLetter, // 0x60..=0x63
        LowercaseLetter,
        LowercaseLetter,
        LowercaseLetter,
        LowercaseLetter, // 0x64..=0x67
        LowercaseLetter,
        LowercaseLetter,
        LowercaseLetter,
        LowercaseLetter, // 0x68..=0x6B
        LowercaseLetter,
        LowercaseLetter,
        LowercaseLetter,
        LowercaseLetter, // 0x6C..=0x6F
        LowercaseLetter,
        LowercaseLetter,
        LowercaseLetter,
        LowercaseLetter, // 0x70..=0x73
        LowercaseLetter,
        LowercaseLetter,
        LowercaseLetter,
        LowercaseLetter, // 0x74..=0x77
        LowercaseLetter,
        LowercaseLetter,
        LowercaseLetter,
        OpenPunctuation, // 0x78..=0x7B
        MathSymbol,
        ClosePunctuation,
        MathSymbol,
        Control, // 0x7C..=0x7F
    ]
};

/// Shapes `buffer` with `font` at `scale` as `plan` says
/// (`hb_shape_plan_execute` with the `ot` shaper), taking glyph boxes for
/// fallback mark positioning and vertical origins from the font's
/// `glyf` table ([`sofel_font::var::Instance::glyf_extents`]).
///
/// The buffer's direction and script are the plan's.
pub fn shape(
    instance: Instance<'_, '_, '_, '_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    buffer: UnicodeBuffer,
) -> GlyphBuffer {
    into_glyph_buffer(shape_core_entry(instance, *scale, plan, buffer, None, None))
}

/// [`shape`] returning a zero-copy SoA [`ShapedBuffer`] directly backed by
/// the working buffer without copying to AoS [`GlyphBuffer`] vectors (root ADR 0489).
#[inline]
pub fn shape_soa(
    instance: Instance<'_, '_, '_, '_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    buffer: UnicodeBuffer,
) -> ShapedBuffer {
    shape_core_entry(instance, *scale, plan, buffer, None, None)
}

/// [`shape`] with glyph boxes in font units from `extents`, for fonts
/// whose boxes do not come from `glyf` (CFF outlines, color glyphs). The
/// boxes are scaled with `HbScale::scale_glyph_extents`.
pub fn shape_with_extents(
    instance: Instance<'_, '_, '_, '_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    buffer: UnicodeBuffer,
    extents: &dyn Fn(GlyphId) -> Option<GlyphExtents>,
) -> GlyphBuffer {
    let mut f = |g| extents(g);
    shape_with_extents_mut(instance, scale, plan, buffer, &mut f)
}

/// [`shape_with_extents`] taking a mutable glyph-box callback (`FnMut`) so
/// callers can defer building expensive glyph-box tables until shaping
/// actually queries glyph extents (root ADR 0488).
pub fn shape_with_extents_mut(
    instance: Instance<'_, '_, '_, '_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    buffer: UnicodeBuffer,
    extents: &mut dyn FnMut(GlyphId) -> Option<GlyphExtents>,
) -> GlyphBuffer {
    into_glyph_buffer(shape_core_entry(
        instance,
        *scale,
        plan,
        buffer,
        Some(extents),
        None,
    ))
}

/// [`shape_with_extents_mut`] returning a zero-copy SoA [`ShapedBuffer`]
/// directly backed by the working buffer without copying to AoS
/// [`GlyphBuffer`] vectors (root ADR 0489).
#[inline]
pub fn shape_with_extents_mut_soa(
    instance: Instance<'_, '_, '_, '_>,
    scale: &Scale,
    plan: &ShapePlan<'_>,
    buffer: UnicodeBuffer,
    extents: &mut dyn FnMut(GlyphId) -> Option<GlyphExtents>,
) -> ShapedBuffer {
    shape_core_entry(instance, *scale, plan, buffer, Some(extents), None)
}

/// Shape with a child font's per-query functions and synthetic settings.
/// Unset functions use its parent, then the built-in OpenType functions.
pub fn shape_with_subfont<'f, 'a, 'l, 's>(
    instance: Instance<'f, 'a, 'l, 's>,
    subfont: &'f SubFont<'f>,
    plan: &ShapePlan<'_>,
    buffer: UnicodeBuffer,
) -> GlyphBuffer {
    into_glyph_buffer(shape_core_entry(
        instance,
        subfont.scale(),
        plan,
        buffer,
        None,
        Some(subfont),
    ))
}

fn shape_core_entry<'e, 'f, 'a, 'l, 's>(
    instance: Instance<'f, 'a, 'l, 's>,
    scale: Scale,
    plan: &ShapePlan<'_>,
    buffer: UnicodeBuffer,
    extents: Option<&'e mut (dyn FnMut(GlyphId) -> Option<GlyphExtents> + 'e)>,
    subfont: Option<&'f SubFont<'f>>,
) -> ShapedBuffer {
    let mut buf = buffer.buf;
    buf.direction = plan.props.direction;
    buf.script = plan.props.script;
    if buf.len == 0 {
        let direction = buf.direction;
        return ShapedBuffer::from_buffer(buf, direction, GlyphFlags::UNSAFE_TO_BREAK.0);
    }
    let track_unsafe = buf.flags.contains(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT)
        || buf
            .flags
            .contains(BufferFlags::PRODUCE_SAFE_TO_INSERT_TATWEEL);
    match (subfont.is_some(), track_unsafe) {
        (false, false) => shape_core::<false, false>(instance, scale, plan, buf, extents, subfont),
        (false, true) => shape_core::<false, true>(instance, scale, plan, buf, extents, subfont),
        (true, false) => shape_core::<true, false>(instance, scale, plan, buf, extents, subfont),
        (true, true) => shape_core::<true, true>(instance, scale, plan, buf, extents, subfont),
    }
}

fn shape_core<'e, 'f, 'a, 'l, 's, const HAS_SUBFONT: bool, const TRACK_UNSAFE: bool>(
    instance: Instance<'f, 'a, 'l, 's>,
    scale: Scale,
    plan: &ShapePlan<'_>,
    mut buf: Box<Buffer>,
    extents: Option<&'e mut (dyn FnMut(GlyphId) -> Option<GlyphExtents> + 'e)>,
    subfont: Option<&'f SubFont<'f>>,
) -> ShapedBuffer {
    let adv_cache = if buf.recycled_advance_cache.is_some() {
        buf.recycled_advance_cache.take()
    } else {
        None
    };
    let mut sf = ShapeFont::new(instance, scale, extents, subfont, adv_cache);
    if !try_shape_ascii_fast::<HAS_SUBFONT>(plan, &mut sf, &mut buf) {
        buf.enter();
        shape_internal::<HAS_SUBFONT, TRACK_UNSAFE>(plan, &mut sf, &mut buf);
        buf.leave();
    }
    let taken = sf.take_advance_cache();
    if taken.is_some() {
        buf.recycled_advance_cache = taken;
    }
    buf.shape_count = buf.shape_count.saturating_add(1);
    let direction = buf.direction;
    let flag_mask = if TRACK_UNSAFE {
        GlyphFlags::DEFINED.0
    } else {
        GlyphFlags::UNSAFE_TO_BREAK.0
    };
    ShapedBuffer::from_buffer(buf, direction, flag_mask)
}

fn try_shape_ascii_fast<const HAS_SUBFONT: bool>(
    plan: &ShapePlan<'_>,
    sf: &mut ShapeFont<'_, '_, '_, '_, '_>,
    buf: &mut Buffer,
) -> bool {
    if HAS_SUBFONT
        || !plan.fast_caps.is_default_ltr
        || !plan.fast_caps.no_gsub_gpos
        || !plan.fast_caps.no_aat_or_origin
        || plan.fast_caps.has_range_user_features
        || plan.has_frac
        || script_horizontal_direction(plan.props.script) == Some(Direction::Rtl)
        || sf.has_h_origin()
    {
        return false;
    }
    let len = buf.len;
    let Some(cps) = buf.soa.codepoints.get(..len) else {
        return false;
    };
    if !cps.iter().all(|&cp| (0x20..=0x7E).contains(&cp)) {
        return false;
    }
    if len >= 16 {
        let mut ascii_cmap = [u32::MAX; 128];
        if let Some(colds) = buf.soa.cold.get_mut(..len) {
            for (&cp, cold) in cps.iter().zip(colds.iter_mut()) {
                let slot = ascii_cmap.get(cp as usize).copied().unwrap_or(u32::MAX);
                let gid = if slot != u32::MAX {
                    slot
                } else {
                    let Some(g) = sf.nominal_glyph(cp) else {
                        return false;
                    };
                    if let Some(entry) = ascii_cmap.get_mut(cp as usize) {
                        *entry = g;
                    }
                    g
                };
                cold.glyph_index = gid;
            }
        }
    } else if let Some(colds) = buf.soa.cold.get_mut(..len) {
        for (&cp, cold) in cps.iter().zip(colds.iter_mut()) {
            let Some(gid) = sf.nominal_glyph(cp) else {
                return false;
            };
            cold.glyph_index = gid;
        }
    }
    sf.ensure_advance_cache(len, buf.shape_count, true);
    buf.clear_positions();
    let check_gdef_mark = plan.zero_marks && !plan.fallback_glyph_classes;
    let gdef = &plan.layout.gdef;
    if let (Some(cps), Some(masks), Some(colds), Some(poss)) = (
        buf.soa.codepoints.get_mut(..len),
        buf.soa.masks.get_mut(..len),
        buf.soa.cold.get(..len),
        buf.pos.v.get_mut(..len),
    ) {
        for (((cp, mask), cold), p) in cps
            .iter_mut()
            .zip(masks.iter_mut())
            .zip(colds.iter())
            .zip(poss.iter_mut())
        {
            let gid = cold.glyph_index;
            *cp = gid;
            *mask = 0;
            p.x_advance = if check_gdef_mark && gdef.glyph_props(gid) == gprops::MARK {
                0
            } else {
                sf.h_advance(gid)
            };
        }
    }
    true
}

/// Moves the working buffer's glyphs out into a [`GlyphBuffer`],
/// reusing recycled output vectors when available.
#[inline]
fn into_glyph_buffer(shaped: ShapedBuffer) -> GlyphBuffer {
    let mut buf = shaped.buf;
    let len = buf.len;
    let flag_mask = shaped.flag_mask;
    let mut infos = core::mem::take(&mut buf.recycled_infos);
    infos.clear();
    if let (Some(cps), Some(cls), Some(masks)) = (
        buf.soa.codepoints.get(..len),
        buf.soa.clusters.get(..len),
        buf.soa.masks.get(..len),
    ) {
        infos.extend(cps.iter().zip(cls.iter()).zip(masks.iter()).map(
            |((&glyph, &cluster), &mask)| GlyphInfo {
                glyph,
                cluster,
                flags: GlyphFlags(mask & flag_mask),
            },
        ));
    }
    let mut positions = core::mem::take(&mut buf.recycled_positions);
    positions.clear();
    if buf.have_positions {
        positions.extend(buf.pos.range(0, len).iter().map(|p| GlyphPosition {
            x_advance: p.x_advance,
            y_advance: p.y_advance,
            x_offset: p.x_offset,
            y_offset: p.y_offset,
        }));
    } else {
        positions.resize(len, GlyphPosition::default());
    }
    let direction = shaped.direction;
    buf.len = 0;
    GlyphBuffer {
        infos,
        positions,
        direction,
        spare: buf,
    }
}

/// `hb_ot_shape_internal`.
fn shape_internal<const HAS_SUBFONT: bool, const TRACK_UNSAFE: bool>(
    plan: &ShapePlan<'_>,
    font: &mut ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
) {
    let target_direction = buffer.direction;
    let fused_ascii = !HAS_SUBFONT
        && plan.fast_caps.is_default_ltr
        && !plan.has_frac
        && !plan.fast_caps.has_range_user_features
        && script_horizontal_direction(plan.props.script) != Some(Direction::Rtl)
        && try_prepare_ascii_default_ltr(plan, font, buffer);
    if fused_ascii {
        substitute_pre_tables::<TRACK_UNSAFE>(plan, font, buffer);
    } else {
        let has_non_ascii = set_unicode_props_all(buffer, plan.map.global_mask);
        if has_non_ascii {
            insert_dotted_circle(buffer, font);
            form_clusters(buffer);
        }
        ensure_native_direction(buffer);
        let funcs = plan.funcs();
        let shaper_dirty = funcs.preprocess_text.is_some()
            || match plan.shaper {
                Shaper::Default | Shaper::Dumber => false,
                Shaper::Hebrew => plan.fallback_mark_positioning,
                Shaper::Arabic => {
                    plan.fallback_mark_positioning
                        || buffer.script.is_some_and(|s| s.tag() == *b"Mong")
                        || matches!(&plan.data, crate::plan::ShaperData::Arabic(ap) if ap.has_stch)
                }
                _ => true,
            };
        if shaper_dirty {
            buffer.shaper_dirty = true;
        }
        if let Some(f) = funcs.preprocess_text {
            f(plan, buffer, font);
        }
        substitute_pre::<HAS_SUBFONT, TRACK_UNSAFE>(
            plan,
            font,
            buffer,
            target_direction,
            has_non_ascii,
        );
    }
    position::<HAS_SUBFONT, TRACK_UNSAFE>(plan, font, buffer);
    substitute_post(plan, font, buffer);
    propagate_flags::<TRACK_UNSAFE>(buffer);
    buffer.direction = target_direction;
}

/// `hb_set_unicode_props`: returns whether any codepoint `>= 0x80` was present.
fn set_unicode_props_all(buffer: &mut Buffer, global_mask: Mask) -> bool {
    let count = buffer.len;
    let mut flags = buffer.scratch_flags;
    let mut has_non_ascii = false;
    let (Some(cps), Some(masks), Some(ups)) = (
        buffer.soa.codepoints.get(..count),
        buffer.soa.masks.get_mut(..count),
        buffer.soa.unicode_props.get_mut(..count),
    ) else {
        return false;
    };
    let mut i = 0usize;
    for ((&cp, mask), up) in cps.iter().zip(masks.iter_mut()).zip(ups.iter_mut()) {
        *mask = global_mask;
        if cp >= 0x80 {
            has_non_ascii = true;
            break;
        }
        let gc = ASCII_GC
            .get(cp as usize)
            .copied()
            .unwrap_or(GeneralCategory::Control);
        *up = u16::from(gc as u8);
        i = i.wrapping_add(1);
    }
    if has_non_ascii {
        while i < count {
            let (Some(&cp), Some(mask)) = (cps.get(i), masks.get_mut(i)) else {
                break;
            };
            *mask = global_mask;
            if cp < 0x80 {
                let gc = ASCII_GC
                    .get(cp as usize)
                    .copied()
                    .unwrap_or(GeneralCategory::Control);
                if let Some(up) = ups.get_mut(i) {
                    *up = u16::from(gc as u8);
                }
                i = i.wrapping_add(1);
                continue;
            }
            let (gc, mut props) = compute_unicode_props(cp, &mut flags);
            if matches!(
                gc,
                GeneralCategory::LowercaseLetter
                    | GeneralCategory::UppercaseLetter
                    | GeneralCategory::TitlecaseLetter
                    | GeneralCategory::OtherLetter
                    | GeneralCategory::SpaceSeparator
            ) {
                if let Some(up) = ups.get_mut(i) {
                    *up = props;
                }
                i = i.wrapping_add(1);
                continue;
            }
            if gc == GeneralCategory::ModifierSymbol && (0x1F3FB..=0x1F3FF).contains(&cp) {
                flags |= scratch::HAS_CONTINUATIONS;
                props |= uprops::CONTINUATION;
                if let Some(up) = ups.get_mut(i) {
                    *up = props;
                }
            } else if i > 0 && unicode::is_regional_indicator(cp) {
                let prev = i.wrapping_sub(1);
                let prev_cp = cps.get(prev).copied().unwrap_or(0);
                let prev_cont = ups.get(prev).copied().unwrap_or(0) & uprops::CONTINUATION != 0;
                if unicode::is_regional_indicator(prev_cp) && !prev_cont {
                    flags |= scratch::HAS_CONTINUATIONS;
                    props |= uprops::CONTINUATION;
                }
                if let Some(up) = ups.get_mut(i) {
                    *up = props;
                }
            } else if gc == GeneralCategory::Format && (props & uprops::CF_ZWJ != 0) {
                flags |= scratch::HAS_CONTINUATIONS;
                props |= uprops::CONTINUATION;
                if let Some(up) = ups.get_mut(i) {
                    *up = props;
                }
                let next = i.wrapping_add(1);
                if next < count
                    && let Some(&next_cp) = cps.get(next)
                    && sofel_unicode::is_extended_pictographic(next_cp)
                    && let (Some(next_mask), Some(next_up)) =
                        (masks.get_mut(next), ups.get_mut(next))
                {
                    i = next;
                    *next_mask = global_mask;
                    let (_, mut next_props) = compute_unicode_props(next_cp, &mut flags);
                    next_props |= uprops::CONTINUATION;
                    *next_up = next_props;
                }
            } else if matches!(cp, 0xFF9E..=0xFF9F | 0xE0020..=0xE007F) {
                flags |= scratch::HAS_CONTINUATIONS;
                props |= uprops::CONTINUATION;
                if let Some(up) = ups.get_mut(i) {
                    *up = props;
                }
            } else {
                if cp == 0x2044 {
                    flags |= scratch::HAS_FRACTION_SLASH;
                }
                if let Some(up) = ups.get_mut(i) {
                    *up = props;
                }
            }
            i = i.wrapping_add(1);
        }
    }
    buffer.scratch_flags = flags;
    has_non_ascii
}

/// `hb_insert_dotted_circle`.
fn insert_dotted_circle(buffer: &mut Buffer, font: &ShapeFont<'_, '_, '_, '_, '_>) {
    if buffer
        .flags
        .contains(BufferFlags::DO_NOT_INSERT_DOTTED_CIRCLE)
        || !buffer.flags.contains(BufferFlags::BOT)
        || buffer.context_len[0] != 0
        || !buffer.soa.is_unicode_mark_at(0)
    {
        return;
    }
    if !font.has_glyph(0x25CC) {
        return;
    }
    let cluster = buffer.soa.cluster_at(0);
    let mask = buffer.soa.mask_at(0);
    let mut dottedcircle = Info {
        codepoint: 0x25CC,
        cluster,
        mask,
        ..Info::default()
    };
    let mut flags = buffer.scratch_flags;
    set_unicode_props(&mut dottedcircle, &mut flags);
    buffer.scratch_flags = flags;
    buffer.clear_output();
    buffer.idx = 0;
    let _ = buffer.output_info(dottedcircle);
    buffer.sync();
}

/// `_hb_grapheme_group_func`.
fn grapheme_group(soa: &SoaColumns, _a: usize, b: usize) -> bool {
    soa.is_continuation_at(b)
}

/// `hb_form_clusters`.
fn form_clusters(buffer: &mut Buffer) {
    if buffer.scratch_flags & scratch::HAS_CONTINUATIONS == 0 {
        return;
    }
    buffer.for_each_group(grapheme_group, |buffer, start, end| {
        buffer.merge_grapheme_clusters(start, end);
    });
}

/// `hb_ensure_native_direction`.
fn ensure_native_direction(buffer: &mut Buffer) {
    let direction = buffer.direction;
    let mut horiz = script_horizontal_direction(buffer.script);
    if horiz == Some(Direction::Rtl) && direction == Direction::Ltr {
        let mut found_number = false;
        let mut found_letter = false;
        let mut found_ri = false;
        for i in 0..buffer.len {
            let gc = buffer.soa.general_category_at(i);
            if gc == GeneralCategory::DecimalNumber {
                found_number = true;
            } else if unicode::is_letter_category(gc) {
                found_letter = true;
                break;
            } else if unicode::is_regional_indicator(buffer.soa.codepoint_at(i)) {
                found_ri = true;
            }
        }
        if (found_number || found_ri) && !found_letter {
            horiz = Some(Direction::Ltr);
        }
    }
    let reverse = (direction.is_horizontal() && horiz.is_some_and(|h| h != direction))
        || (direction.is_vertical() && direction != Direction::Ttb);
    if reverse {
        let merge = buffer.cluster_level == ClusterLevel::MonotoneCharacters;
        buffer.reverse_groups(grapheme_group, merge);
        buffer.direction = direction.reverse();
    }
}

/// `hb_ot_rotate_chars`.
fn rotate_chars(
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    target: Direction,
) {
    let len = buffer.len;
    if target.is_backward() {
        let rtlm_mask = plan.rtlm_mask;
        if rtlm_mask == 0 {
            for cp in buffer.soa.codepoints.get_mut(..len).unwrap_or_default() {
                if (0x0590..=0x06FF).contains(cp) {
                    continue;
                }
                let m = sofel_unicode::mirroring(*cp);
                if m != *cp && font.has_glyph(m) {
                    *cp = m;
                }
            }
        } else if let (Some(cps), Some(masks)) = (
            buffer.soa.codepoints.get_mut(..len),
            buffer.soa.masks.get_mut(..len),
        ) {
            for (cp, mask) in cps.iter_mut().zip(masks.iter_mut()) {
                if (0x0590..=0x06FF).contains(cp) {
                    *mask |= rtlm_mask;
                    continue;
                }
                let m = sofel_unicode::mirroring(*cp);
                if m != *cp && font.has_glyph(m) {
                    *cp = m;
                } else {
                    *mask |= rtlm_mask;
                }
            }
        }
    }
    if target.is_vertical() && !plan.has_vert {
        for cp in buffer.soa.codepoints.get_mut(..len).unwrap_or_default() {
            let v = unicode::vertical_char_for(*cp);
            if v != *cp && font.has_glyph(v) {
                *cp = v;
            }
        }
    }
}

/// `hb_ot_shape_setup_masks_fraction`.
fn setup_masks_fraction(plan: &ShapePlan<'_>, buffer: &mut Buffer) {
    if buffer.scratch_flags & scratch::HAS_FRACTION_SLASH == 0 || !plan.has_frac {
        return;
    }
    let (pre_mask, post_mask) = if buffer.direction.is_forward() {
        (
            plan.numr_mask | plan.frac_mask,
            plan.frac_mask | plan.dnom_mask,
        )
    } else {
        (
            plan.frac_mask | plan.dnom_mask,
            plan.numr_mask | plan.frac_mask,
        )
    };
    let count = buffer.len;
    let mut i = 0usize;
    while i < count {
        if buffer.soa.codepoint_at(i) != 0x2044 {
            i = i.wrapping_add(1);
            continue;
        }
        let is_digit =
            |b: &Buffer, k: usize| b.soa.general_category_at(k) == GeneralCategory::DecimalNumber;
        let mut start = i;
        while start > 0 && is_digit(buffer, start.wrapping_sub(1)) {
            start = start.wrapping_sub(1);
        }
        let mut end = i.wrapping_add(1);
        while end < count && is_digit(buffer, end) {
            end = end.wrapping_add(1);
        }
        if start == i || end == i.wrapping_add(1) {
            if start == i {
                buffer.unsafe_to_concat(start, start.wrapping_add(1));
            }
            if end == i.wrapping_add(1) {
                buffer.unsafe_to_concat(end.wrapping_sub(1), end);
            }
            i = i.wrapping_add(1);
            continue;
        }
        buffer.unsafe_to_break(start, end);
        for m in buffer.soa.masks.get_mut(start..i).unwrap_or_default() {
            *m |= pre_mask;
        }
        buffer.soa.or_mask_at(i, plan.frac_mask);
        for m in buffer
            .soa
            .masks
            .get_mut(i.wrapping_add(1)..end)
            .unwrap_or_default()
        {
            *m |= post_mask;
        }
        i = end;
    }
}

/// `hb_ot_shape_setup_masks`.
fn setup_masks(plan: &ShapePlan<'_>, font: &ShapeFont<'_, '_, '_, '_, '_>, buffer: &mut Buffer) {
    setup_masks_fraction(plan, buffer);
    if let Some(f) = plan.funcs().setup_masks {
        f(plan, buffer, font);
    }
    for f in &plan.user_features {
        if !f.is_global() {
            let (mask, shift) = plan.map.mask(f.tag);
            buffer.set_masks(f.value.wrapping_shl(shift), mask, f.start, f.end);
        }
    }
}

/// `hb_synthesize_glyph_classes`.
fn synthesize_glyph_classes(buffer: &mut Buffer) {
    let len = buffer.len;
    let mut has_mark = false;
    for i in 0..len {
        let gp = if buffer.soa.general_category_at(i) != GeneralCategory::NonspacingMark
            || buffer.soa.is_default_ignorable_at(i)
        {
            gprops::BASE_GLYPH
        } else {
            has_mark = true;
            gprops::MARK
        };
        buffer.soa.set_glyph_props_at(i, gp);
    }
    if has_mark {
        buffer.scratch_flags |= scratch::HAS_MARKS;
    }
}

#[inline(always)]
fn ascii_gid_cached(
    cp: u32,
    up: &mut u16,
    ascii_cmap: &mut [u32; 128],
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    scratch_flags: &mut u32,
    invisible: u32,
    not_found: u32,
) -> u32 {
    let slot = ascii_cmap.get(cp as usize).copied().unwrap_or(u32::MAX);
    if slot < ASCII_CMAP_MISS {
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
    }
}

#[inline(always)]
fn try_prepare_ascii_default_ltr(
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
) -> bool {
    let len = buffer.len;
    let Some(cps) = buffer.soa.codepoints.get(..len) else {
        return false;
    };
    if !cps.iter().all(|&cp| cp < 0x80) {
        return false;
    }
    substitute_pre_ascii_default::<true>(plan, font, buffer);
    true
}

fn substitute_pre_ascii_default<const INIT_PROPS_AND_MASK: bool>(
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
) {
    let len = buffer.len;
    let gdef = &plan.layout.gdef;
    let has_gdef_classes = !plan.fallback_glyph_classes && gdef.has_glyph_classes();
    let default_gp = if plan.fallback_glyph_classes {
        gprops::BASE_GLYPH
    } else {
        0
    };
    let global_mask = plan.map.global_mask;
    let mut digest = crate::digest::Digest::default();
    if len == 0 {
        buffer.digest = digest;
        return;
    }
    let use_lc = buffer.lazy_cache.is_some() || buffer.shape_count > 0 || len >= 16;
    if use_lc {
        let lc = buffer
            .lazy_cache
            .get_or_insert_with(|| Box::new(crate::buffer::LazyLayoutCache::new()));
        lc.sync_cmap(font.font.serial());
        if has_gdef_classes && (buffer.shape_count > 0 || len >= 128 || lc.warm) {
            lc.sync_gdef_for_shape(plan.layout.font_serial, gdef);
        }
        let ascii_cmap = &mut lc.ascii_cmap;
        let class_index = lc
            .gdef_glyph_classes
            .as_ref()
            .and_then(|o| o.as_ref())
            .or(gdef.glyph_class_index.as_ref());
        let mark_index = lc.gdef_mark_attach.as_ref().and_then(|o| o.as_ref());
        let mark_def = gdef.mark_attach;
        let soa = &mut buffer.soa;
        let scratch_flags = &mut buffer.scratch_flags;
        let invisible = buffer.invisible;
        let not_found = buffer.not_found;
        let mut prop_or = 0u16;
        if let (Some(cps), Some(gps), Some(colds), Some(ups), Some(masks)) = (
            soa.codepoints.get_mut(..len),
            soa.glyph_props.get_mut(..len),
            soa.cold.get_mut(..len),
            soa.unicode_props.get_mut(..len),
            soa.masks.get_mut(..len),
        ) {
            if INIT_PROPS_AND_MASK
                && invisible != 0
                && ascii_cmap.get(0x20).copied().unwrap_or(u32::MAX) >= ASCII_CMAP_MISS
            {
                ups.fill(0);
            }
            if has_gdef_classes {
                if let Some(ci) = class_index {
                    if mark_index.is_none() && mark_def.is_none() {
                        for ((((cp, gp), cold), up), mask) in cps
                            .iter_mut()
                            .zip(gps.iter_mut())
                            .zip(colds.iter_mut())
                            .zip(ups.iter_mut())
                            .zip(masks.iter_mut())
                        {
                            let c = *cp;
                            if INIT_PROPS_AND_MASK {
                                *mask = global_mask;
                            }
                            let g = ascii_gid_cached(
                                c,
                                up,
                                ascii_cmap,
                                font,
                                scratch_flags,
                                invisible,
                                not_found,
                            );
                            *cp = g;
                            digest.add(g);
                            let p = match ci.get(GlyphId(g)) {
                                1 => gprops::BASE_GLYPH,
                                2 => gprops::LIGATURE,
                                3 => gprops::MARK,
                                _ => 0,
                            };
                            *gp = p;
                            prop_or |= p;
                            cold.lig_props = 0;
                        }
                    } else {
                        for ((((cp, gp), cold), up), mask) in cps
                            .iter_mut()
                            .zip(gps.iter_mut())
                            .zip(colds.iter_mut())
                            .zip(ups.iter_mut())
                            .zip(masks.iter_mut())
                        {
                            let c = *cp;
                            if INIT_PROPS_AND_MASK {
                                *mask = global_mask;
                            }
                            let g = ascii_gid_cached(
                                c,
                                up,
                                ascii_cmap,
                                font,
                                scratch_flags,
                                invisible,
                                not_found,
                            );
                            *cp = g;
                            digest.add(g);
                            let gid = GlyphId(g);
                            let p = match ci.get(gid) {
                                1 => gprops::BASE_GLYPH,
                                2 => gprops::LIGATURE,
                                3 => {
                                    let attach = match mark_index {
                                        Some(idx) => idx.get(gid),
                                        None => mark_def.map_or(0, |c| c.get(gid)),
                                    };
                                    let low = u16::try_from(attach & 0xFF).unwrap_or(0);
                                    gprops::MARK | (low << 8)
                                }
                                _ => 0,
                            };
                            *gp = p;
                            prop_or |= p;
                            cold.lig_props = 0;
                        }
                    }
                } else {
                    for ((((cp, gp), cold), up), mask) in cps
                        .iter_mut()
                        .zip(gps.iter_mut())
                        .zip(colds.iter_mut())
                        .zip(ups.iter_mut())
                        .zip(masks.iter_mut())
                    {
                        let c = *cp;
                        if INIT_PROPS_AND_MASK {
                            *mask = global_mask;
                        }
                        let g = ascii_gid_cached(
                            c,
                            up,
                            ascii_cmap,
                            font,
                            scratch_flags,
                            invisible,
                            not_found,
                        );
                        *cp = g;
                        digest.add(g);
                        let p = gdef.glyph_props(g);
                        *gp = p;
                        prop_or |= p;
                        cold.lig_props = 0;
                    }
                }
            } else {
                for ((((cp, gp), cold), up), mask) in cps
                    .iter_mut()
                    .zip(gps.iter_mut())
                    .zip(colds.iter_mut())
                    .zip(ups.iter_mut())
                    .zip(masks.iter_mut())
                {
                    let c = *cp;
                    if INIT_PROPS_AND_MASK {
                        *mask = global_mask;
                    }
                    let g = ascii_gid_cached(
                        c,
                        up,
                        ascii_cmap,
                        font,
                        scratch_flags,
                        invisible,
                        not_found,
                    );
                    *cp = g;
                    digest.add(g);
                    *gp = default_gp;
                    cold.lig_props = 0;
                }
            }
        }
        if prop_or & gprops::MARK != 0 {
            *scratch_flags |= scratch::HAS_MARKS;
        }
    } else {
        let soa = &mut buffer.soa;
        let scratch_flags = &mut buffer.scratch_flags;
        let invisible = buffer.invisible;
        let not_found = buffer.not_found;
        let mut prop_or = 0u16;
        if let (Some(cps), Some(gps), Some(colds), Some(ups), Some(masks)) = (
            soa.codepoints.get_mut(..len),
            soa.glyph_props.get_mut(..len),
            soa.cold.get_mut(..len),
            soa.unicode_props.get_mut(..len),
            soa.masks.get_mut(..len),
        ) {
            if INIT_PROPS_AND_MASK && invisible != 0 && font.nominal_glyph(0x20).is_none() {
                ups.fill(0);
            }
            for ((((cp, gp), cold), up), mask) in cps
                .iter_mut()
                .zip(gps.iter_mut())
                .zip(colds.iter_mut())
                .zip(ups.iter_mut())
                .zip(masks.iter_mut())
            {
                let c = *cp;
                if INIT_PROPS_AND_MASK {
                    *mask = global_mask;
                }
                let g = if let Some(g) = font.nominal_glyph(c) {
                    g
                } else {
                    let sg = if c == 0x20 {
                        None
                    } else {
                        font.nominal_glyph(0x20)
                    };
                    map_ascii_miss(up, scratch_flags, invisible, not_found, c, sg)
                };
                *cp = g;
                digest.add(g);
                let p = if has_gdef_classes {
                    gdef.glyph_props(g)
                } else {
                    default_gp
                };
                *gp = p;
                prop_or |= p;
                cold.lig_props = 0;
            }
        }
        if prop_or & gprops::MARK != 0 {
            *scratch_flags |= scratch::HAS_MARKS;
        }
    }
    buffer.digest = digest;
}

#[inline(always)]
fn finish_substitute_pre_glyphs(
    plan: &ShapePlan<'_>,
    buffer: &mut Buffer,
    gdef: &crate::layout::Gdef<'_>,
) {
    let len = buffer.len;
    let has_gdef_classes = !plan.fallback_glyph_classes && gdef.has_glyph_classes();
    if has_gdef_classes
        && (buffer.shape_count > 0
            || len >= 128
            || buffer.lazy_cache.as_deref().is_some_and(|lc| lc.warm))
    {
        let lc = buffer
            .lazy_cache
            .get_or_insert_with(|| alloc::boxed::Box::new(crate::buffer::LazyLayoutCache::new()));
        lc.sync_gdef_key(plan.layout.font_serial, gdef.mark_set_count());
        lc.ensure_gdef_classes(gdef);
    }
    let mut digest = crate::digest::Digest::default();
    let mut prop_or = 0u16;
    if has_gdef_classes {
        let (class_index, mark_index) = if let Some(lc) = buffer.lazy_cache.as_deref() {
            (
                lc.gdef_glyph_classes
                    .as_ref()
                    .and_then(|o| o.as_ref())
                    .or(gdef.glyph_class_index.as_ref()),
                lc.gdef_mark_attach.as_ref().and_then(|o| o.as_ref()),
            )
        } else {
            (gdef.glyph_class_index.as_ref(), None)
        };
        let mark_def = gdef.mark_attach;
        let soa = &mut buffer.soa;
        if let (Some(cps), Some(gps), Some(colds)) = (
            soa.codepoints.get_mut(..len),
            soa.glyph_props.get_mut(..len),
            soa.cold.get_mut(..len),
        ) {
            if let Some(ci) = class_index {
                if mark_index.is_none() && mark_def.is_none() {
                    for ((cp, gp), cold) in cps.iter_mut().zip(gps.iter_mut()).zip(colds.iter_mut())
                    {
                        let g = cold.glyph_index;
                        *cp = g;
                        digest.add(g);
                        let p = match ci.get(GlyphId(g)) {
                            1 => gprops::BASE_GLYPH,
                            2 => gprops::LIGATURE,
                            3 => gprops::MARK,
                            _ => 0,
                        };
                        *gp = p;
                        prop_or |= p;
                        cold.lig_props = 0;
                    }
                } else {
                    for ((cp, gp), cold) in cps.iter_mut().zip(gps.iter_mut()).zip(colds.iter_mut())
                    {
                        let g = cold.glyph_index;
                        *cp = g;
                        digest.add(g);
                        let gid = GlyphId(g);
                        let p = match ci.get(gid) {
                            1 => gprops::BASE_GLYPH,
                            2 => gprops::LIGATURE,
                            3 => {
                                let attach = match mark_index {
                                    Some(idx) => idx.get(gid),
                                    None => mark_def.map_or(0, |c| c.get(gid)),
                                };
                                let low = u16::try_from(attach & 0xFF).unwrap_or(0);
                                gprops::MARK | (low << 8)
                            }
                            _ => 0,
                        };
                        *gp = p;
                        prop_or |= p;
                        cold.lig_props = 0;
                    }
                }
            } else {
                for ((cp, gp), cold) in cps.iter_mut().zip(gps.iter_mut()).zip(colds.iter_mut()) {
                    let g = cold.glyph_index;
                    *cp = g;
                    digest.add(g);
                    let p = gdef.glyph_props(g);
                    *gp = p;
                    prop_or |= p;
                    cold.lig_props = 0;
                }
            }
        }
    } else {
        let soa = &mut buffer.soa;
        if let (Some(cps), Some(gps), Some(colds)) = (
            soa.codepoints.get_mut(..len),
            soa.glyph_props.get_mut(..len),
            soa.cold.get_mut(..len),
        ) {
            for ((cp, gp), cold) in cps.iter_mut().zip(gps.iter_mut()).zip(colds.iter_mut()) {
                let g = cold.glyph_index;
                *cp = g;
                digest.add(g);
                *gp = 0;
                cold.lig_props = 0;
            }
        }
    }
    if prop_or & gprops::MARK != 0 {
        buffer.scratch_flags |= scratch::HAS_MARKS;
    }
    buffer.digest = digest;
    if plan.fallback_glyph_classes {
        synthesize_glyph_classes(buffer);
    }
}

#[inline]
fn substitute_pre_short_cached(
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    gdef: &crate::layout::Gdef<'_>,
) {
    let ran_setup_masks =
        plan.funcs().setup_masks.is_some() || plan.fast_caps.has_range_user_features;
    if ran_setup_masks {
        setup_masks(plan, font, buffer);
    }
    let has_cont = (buffer.scratch_flags & scratch::HAS_CONTINUATIONS) != 0;
    let short_circuit = crate::normalize::might_short_circuit_plan(plan);
    if has_cont {
        if short_circuit {
            if plan.shaper == Shaper::Hebrew {
                substitute_pre_short_cached_inner::<true, true, true, true>(
                    plan, font, buffer, gdef,
                );
            } else {
                substitute_pre_short_cached_inner::<true, true, true, false>(
                    plan, font, buffer, gdef,
                );
            }
        } else {
            substitute_pre_short_cached_inner::<false, true, true, false>(plan, font, buffer, gdef);
        }
    } else {
        match (short_circuit, ran_setup_masks) {
            (true, false) => substitute_pre_short_cached_inner::<true, false, false, false>(
                plan, font, buffer, gdef,
            ),
            (true, true) => substitute_pre_short_cached_inner::<true, true, false, false>(
                plan, font, buffer, gdef,
            ),
            (false, _) => substitute_pre_short_cached_inner::<false, true, false, false>(
                plan, font, buffer, gdef,
            ),
        }
    }
}

#[inline(always)]
#[allow(clippy::too_many_arguments)]
fn allow_short_char<const SHORT_CIRCUIT: bool, const HAS_CONT: bool, const HEBREW_SWAP: bool>(
    plan: &ShapePlan<'_>,
    orig_cp: u32,
    up: u16,
    check_decompose: bool,
    prev_mcc: &mut u8,
    mcc_run_len: &mut usize,
    pending_swap: &mut bool,
) -> (bool, bool) {
    if HAS_CONT {
        if (orig_cp >= 0xFE00 && unicode::is_variation_selector(orig_cp))
            || (check_decompose
                && !(HEBREW_SWAP && (orig_cp < 0x00C0 || (0x04FA..=0x0621).contains(&orig_cp)))
                && crate::normalize::may_decompose_for_plan(plan, orig_cp))
        {
            return (false, false);
        }
        let cur_mcc = up.to_be_bytes()[0];
        if cur_mcc == 0 {
            let flush = HEBREW_SWAP && *pending_swap;
            *pending_swap = false;
            *prev_mcc = 0;
            *mcc_run_len = 0;
            return (true, flush);
        }
        if cur_mcc < *prev_mcc {
            if HEBREW_SWAP && *mcc_run_len == 1 {
                *pending_swap = true;
                *mcc_run_len = 2;
                return (true, false);
            }
            return (false, false);
        }
        *prev_mcc = cur_mcc;
        *mcc_run_len = mcc_run_len.wrapping_add(1);
        if (plan.shaper == Shaper::Arabic && *mcc_run_len >= 2)
            || (plan.shaper == Shaper::Hebrew && *mcc_run_len >= 3)
        {
            *pending_swap = false;
            return (false, false);
        }
    } else if !SHORT_CIRCUIT && crate::normalize::may_decompose_for_plan(plan, orig_cp) {
        return (false, false);
    }
    (true, false)
}

#[cold]
#[inline(never)]
fn apply_hebrew_two_mark_swap(buffer: &mut Buffer, at: usize) {
    if at >= 2 && at <= buffer.len {
        let a = at.wrapping_sub(2);
        let b = at.wrapping_sub(1);
        buffer.merge_clusters(a, at);
        buffer.soa.swap_items(a, b);
    }
}

#[inline(never)]
fn substitute_pre_short_cached_inner<
    const SHORT_CIRCUIT: bool,
    const SAVE_ORIG_CP: bool,
    const HAS_CONT: bool,
    const HEBREW_SWAP: bool,
>(
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    gdef: &crate::layout::Gdef<'_>,
) {
    let len = buffer.len;
    let has_gdef_classes = !plan.fallback_glyph_classes && gdef.has_glyph_classes();
    let default_gp = if plan.fallback_glyph_classes {
        gprops::BASE_GLYPH
    } else {
        0
    };
    let check_decompose = !SHORT_CIRCUIT
        || (HAS_CONT && plan.funcs().normalization_preference != NormalizationMode::None);
    let mark_def = gdef.mark_attach;
    let mut digest = crate::digest::Digest::default();
    let mut done = 0usize;
    let mut prop_or = 0u16;
    let mut prev_mcc = 0u8;
    let mut mcc_run_len = 0usize;
    let mut pending_swap = false;
    let stack_save = HAS_CONT && len <= 32;
    let mut saved_cps = [0u32; 32];
    if HEBREW_SWAP {
        let mut lc_box = buffer
            .lazy_cache
            .take()
            .unwrap_or_else(|| alloc::boxed::Box::new(crate::buffer::LazyLayoutCache::new()));
        lc_box.sync_cmap(font.font.serial());
        if has_gdef_classes && (buffer.shape_count > 0 || len >= 128 || lc_box.warm) {
            lc_box.sync_gdef_for_shape(plan.layout.font_serial, gdef);
        }
        let mut aborted = false;
        {
            let class_index = lc_box
                .gdef_glyph_classes
                .as_ref()
                .and_then(|o| o.as_ref())
                .or(gdef.glyph_class_index.as_ref());
            let mark_index = lc_box.gdef_mark_attach.as_ref().and_then(|o| o.as_ref());
            let ascii_cmap = &mut lc_box.ascii_cmap;
            let wide_cmap = crate::buffer::LazyLayoutCache::ensure_wide_cmap(&mut lc_box.wide_cmap);
            let no_mark_attach = mark_index.is_none() && mark_def.is_none();
            loop {
                let mut swap_at: Option<usize> = None;
                {
                    let soa = &mut buffer.soa;
                    if let (Some(cps), Some(gps), Some(colds), Some(ups)) = (
                        soa.codepoints.get_mut(done..len),
                        soa.glyph_props.get_mut(done..len),
                        soa.cold.get_mut(done..len),
                        soa.unicode_props.get(done..len),
                    ) {
                        for (((cp, gp), cold), &up) in cps
                            .iter_mut()
                            .zip(gps.iter_mut())
                            .zip(colds.iter_mut())
                            .zip(ups.iter())
                        {
                            let orig_cp = *cp;
                            let (ok, flush) = allow_short_char::<SHORT_CIRCUIT, HAS_CONT, true>(
                                plan,
                                orig_cp,
                                up,
                                check_decompose,
                                &mut prev_mcc,
                                &mut mcc_run_len,
                                &mut pending_swap,
                            );
                            if !ok {
                                aborted = true;
                                break;
                            }
                            let Some(g) = crate::buffer::LazyLayoutCache::nominal_glyph_parts_wide(
                                ascii_cmap,
                                wide_cmap,
                                orig_cp,
                                |cp| font.nominal_glyph(cp),
                            ) else {
                                aborted = true;
                                break;
                            };
                            *cp = g;
                            digest.add(g);
                            let p = if has_gdef_classes {
                                if let Some(ci) = class_index {
                                    let gid = GlyphId(g);
                                    match ci.get(gid) {
                                        1 => gprops::BASE_GLYPH,
                                        2 => gprops::LIGATURE,
                                        3 => {
                                            if no_mark_attach {
                                                gprops::MARK
                                            } else {
                                                let attach = match mark_index {
                                                    Some(idx) => idx.get(gid),
                                                    None => mark_def.map_or(0, |c| c.get(gid)),
                                                };
                                                let low = u16::try_from(attach & 0xFF).unwrap_or(0);
                                                gprops::MARK | (low << 8)
                                            }
                                        }
                                        _ => 0,
                                    }
                                } else {
                                    gdef.glyph_props(g)
                                }
                            } else {
                                default_gp
                            };
                            *gp = p;
                            prop_or |= p;
                            if stack_save {
                                if let Some(slot) = saved_cps.get_mut(done) {
                                    *slot = orig_cp;
                                }
                            } else if SAVE_ORIG_CP {
                                cold.glyph_index = orig_cp;
                            }
                            cold.lig_props = 0;
                            let cur = done;
                            done = done.wrapping_add(1);
                            if flush {
                                swap_at = Some(cur);
                                break;
                            }
                        }
                    } else {
                        aborted = true;
                    }
                }
                if let Some(at) = swap_at {
                    apply_hebrew_two_mark_swap(buffer, at);
                    if stack_save && (2..32).contains(&at) {
                        saved_cps.swap(at.wrapping_sub(2), at.wrapping_sub(1));
                    }
                    if done < len && !aborted {
                        continue;
                    }
                }
                break;
            }
        }
        buffer.lazy_cache = Some(lc_box);
        if done == len && pending_swap {
            apply_hebrew_two_mark_swap(buffer, done);
        }
    } else {
        let lc = buffer
            .lazy_cache
            .get_or_insert_with(|| alloc::boxed::Box::new(crate::buffer::LazyLayoutCache::new()));
        lc.sync_cmap(font.font.serial());
        if has_gdef_classes && (buffer.shape_count > 0 || len >= 128 || lc.warm) {
            lc.sync_gdef_for_shape(plan.layout.font_serial, gdef);
        }
        let class_index = lc
            .gdef_glyph_classes
            .as_ref()
            .and_then(|o| o.as_ref())
            .or(gdef.glyph_class_index.as_ref());
        let mark_index = lc.gdef_mark_attach.as_ref().and_then(|o| o.as_ref());
        let ascii_cmap = &mut lc.ascii_cmap;
        let wide_cmap = crate::buffer::LazyLayoutCache::ensure_wide_cmap(&mut lc.wide_cmap);
        let soa = &mut buffer.soa;
        if let (Some(cps), Some(gps), Some(colds), Some(ups)) = (
            soa.codepoints.get_mut(..len),
            soa.glyph_props.get_mut(..len),
            soa.cold.get_mut(..len),
            soa.unicode_props.get(..len),
        ) {
            if has_gdef_classes {
                if let Some(ci) = class_index {
                    if mark_index.is_none() && mark_def.is_none() {
                        for (((cp, gp), cold), &up) in cps
                            .iter_mut()
                            .zip(gps.iter_mut())
                            .zip(colds.iter_mut())
                            .zip(ups.iter())
                        {
                            let orig_cp = *cp;
                            if !allow_short_char::<SHORT_CIRCUIT, HAS_CONT, false>(
                                plan,
                                orig_cp,
                                up,
                                check_decompose,
                                &mut prev_mcc,
                                &mut mcc_run_len,
                                &mut pending_swap,
                            )
                            .0
                            {
                                break;
                            }
                            let Some(g) = crate::buffer::LazyLayoutCache::nominal_glyph_parts_wide(
                                ascii_cmap,
                                wide_cmap,
                                orig_cp,
                                |cp| font.nominal_glyph(cp),
                            ) else {
                                break;
                            };
                            *cp = g;
                            digest.add(g);
                            let p = match ci.get(GlyphId(g)) {
                                1 => gprops::BASE_GLYPH,
                                2 => gprops::LIGATURE,
                                3 => gprops::MARK,
                                _ => 0,
                            };
                            *gp = p;
                            prop_or |= p;
                            if stack_save {
                                if let Some(slot) = saved_cps.get_mut(done) {
                                    *slot = orig_cp;
                                }
                            } else if SAVE_ORIG_CP {
                                cold.glyph_index = orig_cp;
                            }
                            cold.lig_props = 0;
                            done = done.wrapping_add(1);
                        }
                    } else {
                        for (((cp, gp), cold), &up) in cps
                            .iter_mut()
                            .zip(gps.iter_mut())
                            .zip(colds.iter_mut())
                            .zip(ups.iter())
                        {
                            let orig_cp = *cp;
                            if !allow_short_char::<SHORT_CIRCUIT, HAS_CONT, false>(
                                plan,
                                orig_cp,
                                up,
                                check_decompose,
                                &mut prev_mcc,
                                &mut mcc_run_len,
                                &mut pending_swap,
                            )
                            .0
                            {
                                break;
                            }
                            let Some(g) = crate::buffer::LazyLayoutCache::nominal_glyph_parts_wide(
                                ascii_cmap,
                                wide_cmap,
                                orig_cp,
                                |cp| font.nominal_glyph(cp),
                            ) else {
                                break;
                            };
                            *cp = g;
                            digest.add(g);
                            let gid = GlyphId(g);
                            let p = match ci.get(gid) {
                                1 => gprops::BASE_GLYPH,
                                2 => gprops::LIGATURE,
                                3 => {
                                    let attach = match mark_index {
                                        Some(idx) => idx.get(gid),
                                        None => mark_def.map_or(0, |c| c.get(gid)),
                                    };
                                    let low = u16::try_from(attach & 0xFF).unwrap_or(0);
                                    gprops::MARK | (low << 8)
                                }
                                _ => 0,
                            };
                            *gp = p;
                            prop_or |= p;
                            if stack_save {
                                if let Some(slot) = saved_cps.get_mut(done) {
                                    *slot = orig_cp;
                                }
                            } else if SAVE_ORIG_CP {
                                cold.glyph_index = orig_cp;
                            }
                            cold.lig_props = 0;
                            done = done.wrapping_add(1);
                        }
                    }
                } else {
                    for (((cp, gp), cold), &up) in cps
                        .iter_mut()
                        .zip(gps.iter_mut())
                        .zip(colds.iter_mut())
                        .zip(ups.iter())
                    {
                        let orig_cp = *cp;
                        if !allow_short_char::<SHORT_CIRCUIT, HAS_CONT, false>(
                            plan,
                            orig_cp,
                            up,
                            check_decompose,
                            &mut prev_mcc,
                            &mut mcc_run_len,
                            &mut pending_swap,
                        )
                        .0
                        {
                            break;
                        }
                        let Some(g) = crate::buffer::LazyLayoutCache::nominal_glyph_parts_wide(
                            ascii_cmap,
                            wide_cmap,
                            orig_cp,
                            |cp| font.nominal_glyph(cp),
                        ) else {
                            break;
                        };
                        *cp = g;
                        digest.add(g);
                        let p = gdef.glyph_props(g);
                        *gp = p;
                        prop_or |= p;
                        if stack_save {
                            if let Some(slot) = saved_cps.get_mut(done) {
                                *slot = orig_cp;
                            }
                        } else if SAVE_ORIG_CP {
                            cold.glyph_index = orig_cp;
                        }
                        cold.lig_props = 0;
                        done = done.wrapping_add(1);
                    }
                }
            } else {
                for (((cp, gp), cold), &up) in cps
                    .iter_mut()
                    .zip(gps.iter_mut())
                    .zip(colds.iter_mut())
                    .zip(ups.iter())
                {
                    let orig_cp = *cp;
                    if !allow_short_char::<SHORT_CIRCUIT, HAS_CONT, false>(
                        plan,
                        orig_cp,
                        up,
                        check_decompose,
                        &mut prev_mcc,
                        &mut mcc_run_len,
                        &mut pending_swap,
                    )
                    .0
                    {
                        break;
                    }
                    let Some(g) = crate::buffer::LazyLayoutCache::nominal_glyph_parts_wide(
                        ascii_cmap,
                        wide_cmap,
                        orig_cp,
                        |cp| font.nominal_glyph(cp),
                    ) else {
                        break;
                    };
                    *cp = g;
                    digest.add(g);
                    *gp = default_gp;
                    if stack_save {
                        if let Some(slot) = saved_cps.get_mut(done) {
                            *slot = orig_cp;
                        }
                    } else if SAVE_ORIG_CP {
                        cold.glyph_index = orig_cp;
                    }
                    cold.lig_props = 0;
                    done = done.wrapping_add(1);
                }
            }
        }
    }
    if done == len {
        if prop_or & gprops::MARK != 0 {
            buffer.scratch_flags |= scratch::HAS_MARKS;
        }
        buffer.digest = digest;
    } else {
        finish_substitute_pre_short_fallback(
            plan,
            font,
            buffer,
            gdef,
            done,
            SAVE_ORIG_CP,
            stack_save.then_some(saved_cps.as_slice()),
        );
    }
}

#[cold]
#[inline(never)]
fn finish_substitute_pre_short_fallback(
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    gdef: &crate::layout::Gdef<'_>,
    done: usize,
    restore_masks_and_cps: bool,
    saved_cps: Option<&[u32]>,
) {
    if restore_masks_and_cps {
        if let Some(saved) = saved_cps {
            if let (Some(cps), Some(src)) =
                (buffer.soa.codepoints.get_mut(..done), saved.get(..done))
            {
                cps.copy_from_slice(src);
            }
        } else if let (Some(cps), Some(colds)) = (
            buffer.soa.codepoints.get_mut(..done),
            buffer.soa.cold.get_mut(..done),
        ) {
            for (cp, cold) in cps.iter_mut().zip(colds.iter_mut()) {
                core::mem::swap(cp, &mut cold.glyph_index);
            }
        }
        let len = buffer.len;
        if let Some(masks) = buffer.soa.masks.get_mut(..len) {
            let keep_rtlm = plan.rtlm_mask;
            if keep_rtlm == 0 {
                masks.fill(plan.map.global_mask);
            } else {
                for mask in masks.iter_mut() {
                    *mask = plan.map.global_mask | (*mask & keep_rtlm);
                }
            }
        }
        buffer.scratch_flags &= !(scratch::SHAPER0 | scratch::HAS_BROKEN_SYLLABLE);
    } else if let (Some(cps), Some(colds)) = (
        buffer.soa.codepoints.get(..done),
        buffer.soa.cold.get_mut(..done),
    ) {
        for (&cp, cold) in cps.iter().zip(colds.iter_mut()) {
            cold.glyph_index = cp;
        }
    }
    if buffer.scratch_flags & scratch::HAS_CONTINUATIONS != 0 {
        crate::normalize::normalize(plan, buffer, font);
    } else {
        crate::normalize::normalize_from_done(plan, buffer, font, done);
    }
    setup_masks(plan, font, buffer);
    if plan.fallback_mark_positioning && buffer.scratch_flags & scratch::HAS_CONTINUATIONS != 0 {
        fallback::recategorize_marks(buffer);
    }
    finish_substitute_pre_glyphs(plan, buffer, gdef);
}

/// `hb_ot_substitute_pre`.
fn substitute_pre<const HAS_SUBFONT: bool, const TRACK_UNSAFE: bool>(
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    target: Direction,
    has_non_ascii: bool,
) {
    // hb_ot_substitute_default
    if target.is_backward() || (target.is_vertical() && !plan.has_vert) {
        rotate_chars(plan, font, buffer, target);
    }
    let gdef = &plan.layout.gdef;
    if plan.shaper == Shaper::Default && !has_non_ascii && !HAS_SUBFONT {
        setup_masks(plan, font, buffer);
        if plan.fallback_mark_positioning && buffer.scratch_flags & scratch::HAS_CONTINUATIONS != 0
        {
            fallback::recategorize_marks(buffer);
        }
        substitute_pre_ascii_default::<false>(plan, font, buffer);
    } else if !HAS_SUBFONT
        && !matches!(plan.shaper, Shaper::Hangul | Shaper::Thai)
        && buffer.len > 0
        && (buffer.lazy_cache.is_some() || buffer.shape_count > 0 || buffer.len >= 256)
        && (buffer.scratch_flags & scratch::HAS_CGJ == 0)
        && crate::normalize::can_short_cached_plan(plan)
        && (buffer.scratch_flags & scratch::HAS_FRACTION_SLASH == 0 || !plan.has_frac)
        && (buffer.scratch_flags & scratch::HAS_CONTINUATIONS == 0
            || (!plan.fallback_glyph_classes
                && !plan.fallback_mark_positioning
                && (buffer.scratch_flags
                    & (scratch::HAS_COMPOSABLE | scratch::HAS_DEFAULT_IGNORABLES)
                    == 0)
                && !(plan.shaper == Shaper::Hebrew
                    && !plan.has_gpos_mark
                    && (buffer.scratch_flags & scratch::HAS_HEBREW_COMPOSABLE != 0))))
    {
        substitute_pre_short_cached(plan, font, buffer, gdef);
    } else {
        normalize(plan, buffer, font);
        setup_masks(plan, font, buffer);
        if plan.fallback_mark_positioning && buffer.scratch_flags & scratch::HAS_CONTINUATIONS != 0
        {
            fallback::recategorize_marks(buffer);
        }
        finish_substitute_pre_glyphs(plan, buffer, gdef);
    }
    substitute_pre_tables::<TRACK_UNSAFE>(plan, font, buffer);
}

#[inline(always)]
fn substitute_pre_tables<const TRACK_UNSAFE: bool>(
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
) {
    let gdef = &plan.layout.gdef;
    if let Some(chains) = &plan.morx {
        let mut digest = buffer.digest;
        let mut morx_marks = false;
        buffer.unsafe_to_concat_all();
        let horizontal = plan.props.direction.is_horizontal();
        for chain in chains {
            for table in &chain.substitutions {
                if !chain.ranges.any(table.flags)
                    || (table.coverage & 0x2000_0000 == 0
                        && (table.coverage & 0x8000_0000 == 0) != horizontal)
                {
                    continue;
                }
                buffer.charge(buffer.len);
                if buffer.max_ops < 0 {
                    buffer.successful = false;
                    break;
                }
                let mut replace = |soa: &mut SoaColumns, pos: usize, glyph: u16| {
                    let g = u32::from(glyph);
                    soa.set_codepoint_at(pos, g);
                    if !plan.fallback_glyph_classes {
                        let gp = gdef.glyph_props(g);
                        if gp & gprops::MARK != 0 {
                            morx_marks = true;
                        }
                        soa.set_glyph_props_at(pos, gp);
                    }
                    digest.add(g);
                };
                match &table.action {
                    crate::aat::Action::Machine(machine) => {
                        let backwards = table.coverage & 0x4000_0000 != 0;
                        let logical = table.coverage & 0x1000_0000 != 0;
                        let reverse = backwards != (!logical && buffer.direction.is_backward());
                        if reverse {
                            buffer.reverse();
                        }
                        machine.drive(buffer, &mut replace, |cluster| {
                            chain.ranges.contains(cluster, table.flags)
                        });
                        if reverse {
                            buffer.reverse();
                        }
                    }
                    crate::aat::Action::Replace(lookup) => {
                        let n = buffer.len;
                        for pos in 0..n {
                            if chain
                                .ranges
                                .contains(buffer.soa.cluster_at(pos), table.flags)
                                && let Some(glyph) = lookup.get(buffer.soa.codepoint_at(pos))
                            {
                                replace(&mut buffer.soa, pos, glyph);
                            }
                        }
                    }
                }
            }
        }
        buffer.digest = digest;
        if morx_marks {
            buffer.scratch_flags |= scratch::HAS_MARKS;
        }
    } else if !plan.map.lookups[GSUB].is_empty()
        || plan.map.stages[GSUB].iter().any(|s| s.pause.is_some())
    {
        apply_map::<TRACK_UNSAFE>(GSUB, plan, font, buffer);
    }
}

/// `hb_ot_deal_with_variation_selectors`.
fn deal_with_variation_selectors(buffer: &mut Buffer) {
    if buffer.scratch_flags & scratch::HAS_VARIATION_SELECTOR_FALLBACK == 0 {
        return;
    }
    let Some(nf) = buffer.not_found_variation_selector else {
        return;
    };
    let len = buffer.len;
    for i in 0..len {
        if buffer.soa.is_variation_selector_at(i) {
            buffer.soa.set_codepoint_at(i, nf);
            buffer.pos[i].x_advance = 0;
            buffer.pos[i].y_advance = 0;
            buffer.pos[i].x_offset = 0;
            buffer.pos[i].y_offset = 0;
            buffer.soa.set_variation_selector_at(i, false);
        }
    }
}

/// `hb_ot_hide_default_ignorables`.
fn hide_default_ignorables(buffer: &mut Buffer, font: &ShapeFont<'_, '_, '_, '_, '_>) {
    if buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES == 0
        || buffer
            .flags
            .contains(BufferFlags::PRESERVE_DEFAULT_IGNORABLES)
    {
        return;
    }
    if !buffer
        .flags
        .contains(BufferFlags::REMOVE_DEFAULT_IGNORABLES)
    {
        let invisible = if buffer.invisible != 0 {
            Some(buffer.invisible)
        } else {
            font.nominal_glyph(0x20)
        };
        if let Some(invisible) = invisible {
            for i in 0..buffer.len {
                if buffer.soa.is_default_ignorable_at(i) {
                    buffer.soa.set_codepoint_at(i, invisible);
                }
            }
            return;
        }
    }
    buffer.delete_glyphs_inplace_soa(|soa, i| soa.is_default_ignorable_at(i));
}

/// `hb_ot_substitute_post`.
fn substitute_post(
    plan: &ShapePlan<'_>,
    font: &mut ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
) {
    if plan.morx.is_some() {
        buffer.delete_glyphs_inplace_soa(|soa, i| soa.codepoint_at(i) == 0xffff);
    }
    if buffer.scratch_flags & scratch::HAS_VARIATION_SELECTOR_FALLBACK != 0 {
        deal_with_variation_selectors(buffer);
    }
    if buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0 {
        hide_default_ignorables(buffer, font);
    }
    if let Some(f) = plan.funcs().postprocess_glyphs {
        f(plan, buffer, font);
    }
}

/// `zero_mark_widths_by_gdef`.
fn zero_mark_widths_by_gdef(buffer: &mut Buffer, adjust: bool) {
    let len = buffer.len;
    let props = buffer.soa.glyph_props.get(..len).unwrap_or_default();
    let pos = buffer.pos.range_mut(0, len);
    for (&gp, p) in props.iter().zip(pos.iter_mut()) {
        if gp & gprops::MARK != 0 {
            if adjust {
                p.x_offset = p.x_offset.saturating_sub(p.x_advance);
                p.y_offset = p.y_offset.saturating_sub(p.y_advance);
            }
            p.x_advance = 0;
            p.y_advance = 0;
        }
    }
}

/// `hb_ot_zero_width_default_ignorables`.
fn zero_width_default_ignorables(buffer: &mut Buffer) {
    if buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES == 0
        || buffer
            .flags
            .contains(BufferFlags::PRESERVE_DEFAULT_IGNORABLES)
        || buffer
            .flags
            .contains(BufferFlags::REMOVE_DEFAULT_IGNORABLES)
    {
        return;
    }
    let horizontal = buffer.direction.is_horizontal();
    let len = buffer.len;
    for i in 0..len {
        if buffer.soa.is_default_ignorable_at(i) {
            let p = &mut buffer.pos[i];
            p.x_advance = 0;
            p.y_advance = 0;
            if horizontal {
                p.x_offset = 0;
            } else {
                p.y_offset = 0;
            }
        }
    }
}

fn adjust_origins(
    font: &mut ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
    horizontal: bool,
    adjust: fn(i32, i32) -> i32,
) {
    let len = buffer.len;
    let mut origins = [(0, 0); 32];
    for start in (0..len).step_by(32) {
        let end = start.saturating_add(32).min(len);
        font.origins(
            buffer
                .soa
                .codepoints
                .get(start..end)
                .unwrap_or_default()
                .iter()
                .copied(),
            horizontal,
            &mut origins,
        );
        for (pos, &(x, y)) in buffer
            .pos
            .range_mut(start, end)
            .iter_mut()
            .zip(origins.iter())
        {
            pos.x_offset = adjust(pos.x_offset, x);
            pos.y_offset = adjust(pos.y_offset, y);
        }
    }
}

/// `hb_ot_position`.
fn position<const HAS_SUBFONT: bool, const TRACK_UNSAFE: bool>(
    plan: &ShapePlan<'_>,
    font: &mut ShapeFont<'_, '_, '_, '_, '_>,
    buffer: &mut Buffer,
) {
    // hb_ot_position_default
    let horizontal = buffer.direction.is_horizontal();
    let len = buffer.len;
    font.ensure_advance_cache(len, buffer.shape_count, horizontal);
    let has_h_origin = HAS_SUBFONT && font.has_h_origin();
    let adjust = plan.adjust_mark_positioning_when_zeroing && buffer.direction.is_forward();
    let zwm = plan.funcs().zero_width_marks;
    let skip_mark_advances = horizontal
        && !has_h_origin
        && plan.zero_marks
        && zwm == ZeroWidthMarks::ByGdefEarly
        && !adjust
        && (buffer.scratch_flags & scratch::HAS_MARKS != 0)
        && (buffer.scratch_flags & scratch::HAS_SPACE_FALLBACK == 0);
    if horizontal && !has_h_origin {
        buffer.prepare_positions();
        if skip_mark_advances {
            font.h_advances_zeroed_skip_marks(
                buffer.soa.codepoints.get(..len).unwrap_or_default(),
                buffer.soa.glyph_props.get(..len).unwrap_or_default(),
                buffer.pos.range_mut(0, len),
            );
        } else {
            font.h_advances_zeroed(
                buffer.soa.codepoints.get(..len).unwrap_or_default(),
                buffer.pos.range_mut(0, len),
            );
        }
    } else {
        buffer.clear_positions();
        if horizontal {
            font.h_advances(
                buffer.soa.codepoints.get(..len).unwrap_or_default(),
                buffer.pos.range_mut(0, len),
            );
            adjust_origins(font, buffer, true, i32::wrapping_sub);
        } else {
            let fused = !HAS_SUBFONT
                && font.v_advances_and_origins(
                    buffer.soa.codepoints.get(..len).unwrap_or_default(),
                    buffer.pos.range_mut(0, len),
                );
            if !fused {
                font.v_advances(
                    buffer.soa.codepoints.get(..len).unwrap_or_default(),
                    buffer.pos.range_mut(0, len),
                );
                if HAS_SUBFONT
                    || !font.v_origins(
                        buffer.soa.codepoints.get(..len).unwrap_or_default(),
                        buffer.pos.range_mut(0, len),
                    )
                {
                    adjust_origins(font, buffer, false, i32::wrapping_sub);
                }
            }
        }
    }
    if buffer.scratch_flags & scratch::HAS_SPACE_FALLBACK != 0 {
        fallback::fallback_spaces(font, buffer);
    }
    // hb_ot_position_plan
    if has_h_origin {
        adjust_origins(font, buffer, true, i32::wrapping_add);
    }
    if !skip_mark_advances
        && plan.zero_marks
        && zwm == ZeroWidthMarks::ByGdefEarly
        && buffer.scratch_flags & scratch::HAS_MARKS != 0
    {
        zero_mark_widths_by_gdef(buffer, adjust);
    }
    if plan.apply_gpos {
        apply_map::<TRACK_UNSAFE>(GPOS, plan, font, buffer);
    } else if let Some(tables) = &plan.kerx {
        crate::aat::kerning::apply(tables, buffer, &font.scale.scale, plan.kern_mask);
    }
    if let Some(tables) = &plan.legacy_kern {
        crate::aat::kerning::apply(tables, buffer, &font.scale.scale, plan.kern_mask);
    }
    if let Some(tracking) = plan.tracking {
        let scale = font.scale.scale;
        let horizontal = buffer.direction.is_horizontal();
        let ptem = if scale.ptem() > 0. { scale.ptem() } else { 12. };
        let delta = tracking.tracking(horizontal, ptem);
        let advance = if horizontal {
            scale.em_scalef_x(delta)
        } else {
            scale.em_scalef_y(delta)
        };
        if advance != 0 {
            apply_tracking(buffer, advance, horizontal);
        }
    }
    if horizontal
        && plan.apply_fallback_kern
        && plan.kern_mask != 0
        && let Some(sub) = font.kern_subfont()
    {
        let reverse = buffer.direction.is_backward();
        if reverse {
            buffer.reverse();
        }
        buffer.unsafe_to_concat_all();
        crate::aat::kerning::apply_pairs(buffer, plan.kern_mask, false, |l, r| sub.pair_kern(l, r));
        if reverse {
            buffer.reverse();
        }
    }
    if plan.zero_marks
        && zwm == ZeroWidthMarks::ByGdefLate
        && buffer.scratch_flags & scratch::HAS_MARKS != 0
    {
        zero_mark_widths_by_gdef(buffer, adjust);
    }
    if buffer.scratch_flags & scratch::HAS_DEFAULT_IGNORABLES != 0 {
        zero_width_default_ignorables(buffer);
    }
    if buffer.scratch_flags & scratch::HAS_GPOS_ATTACHMENT != 0 {
        gpos::position_finish_offsets(buffer);
    }
    if has_h_origin {
        adjust_origins(font, buffer, true, i32::wrapping_sub);
    }
    if plan.fallback_mark_positioning
        && buffer.scratch_flags & (scratch::HAS_CONTINUATIONS | scratch::HAS_DEFAULT_IGNORABLES)
            != 0
    {
        fallback::position_marks(plan, font, buffer, adjust);
    }
    if buffer.direction.is_backward() {
        let need_full = (buffer.scratch_flags
            & (scratch::HAS_VARIATION_SELECTOR_FALLBACK | scratch::HAS_DEFAULT_IGNORABLES))
            != 0
            || (plan.funcs().postprocess_glyphs.is_some()
                && (buffer.scratch_flags & scratch::SHAPER0) != 0);
        if need_full {
            buffer.reverse();
        } else {
            buffer.reverse_output();
        }
    }
}

fn apply_tracking(buffer: &mut Buffer, advance: i32, horizontal: bool) {
    buffer.for_each_group(grapheme_group, |buffer, start, _| {
        if let Some(p) = buffer.positions_mut().get_mut(start) {
            let value = if horizontal {
                &mut p.x_advance
            } else {
                &mut p.y_advance
            };
            *value = value.saturating_add(advance);
        }
    });
}

/// `hb_propagate_flags`.
fn propagate_flags<const TRACK_UNSAFE: bool>(buffer: &mut Buffer) {
    let defined = GlyphFlags::DEFINED.0;
    let mut and_mask = if TRACK_UNSAFE {
        defined
    } else {
        GlyphFlags::UNSAFE_TO_BREAK.0
    };
    if TRACK_UNSAFE && !buffer.flags.contains(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT) {
        and_mask &= !GlyphFlags::UNSAFE_TO_CONCAT.0;
    }
    let len = buffer.len;
    let (Some(clusters), Some(masks)) = (
        buffer.soa.clusters.get(..len),
        buffer.soa.masks.get_mut(..len),
    ) else {
        return;
    };
    if !TRACK_UNSAFE {
        let next = clusters.get(1..).unwrap_or_default();
        let shared = clusters
            .iter()
            .zip(next)
            .fold(false, |s, (a, b)| s | (a == b));
        if !shared {
            // Every glyph is a cluster; when !TRACK_UNSAFE, UNSAFE_TO_CONCAT and
            // SAFE_TO_INSERT_TATWEEL are never written into masks.
            return;
        }
    }
    let tatweel = TRACK_UNSAFE
        && buffer
            .flags
            .contains(BufferFlags::PRODUCE_SAFE_TO_INSERT_TATWEEL);
    let mut start = 0usize;
    while start < len {
        let Some(&c0) = clusters.get(start) else {
            break;
        };
        let mut end = start.wrapping_add(1);
        while end < len && clusters.get(end).copied() == Some(c0) {
            end = end.wrapping_add(1);
        }
        if let Some(group_masks) = masks.get_mut(start..end) {
            let mut mask = group_masks.iter().fold(0, |m, &i| m | i) & defined;
            if tatweel {
                if mask & GlyphFlags::UNSAFE_TO_BREAK.0 != 0 {
                    mask &= !GlyphFlags::SAFE_TO_INSERT_TATWEEL.0;
                }
                if mask & GlyphFlags::SAFE_TO_INSERT_TATWEEL.0 != 0 {
                    mask |= GlyphFlags::UNSAFE_TO_BREAK.0 | GlyphFlags::UNSAFE_TO_CONCAT.0;
                }
            }
            mask &= and_mask;
            for m in group_masks {
                *m = (*m & !defined) | mask;
            }
        }
        start = end;
    }
}

/// Shapes with HarfBuzz's `fallback` shaper (`_hb_fallback_shape`): the
/// cmap glyph of every character (the space glyph, zero-advanced, for
/// default-ignorables), its advance and vertical origin, the clusters
/// reversed for backward text, and no layout tables.
pub fn shape_fallback(
    instance: Instance<'_, '_, '_, '_>,
    scale: &Scale,
    props: &ResolvedProperties,
    buffer: UnicodeBuffer,
) -> GlyphBuffer {
    if buffer.is_empty() {
        let mut buf = buffer.buf;
        buf.direction = props.direction;
        buf.script = props.script;
        return into_glyph_buffer(ShapedBuffer::from_buffer(
            buf,
            props.direction,
            GlyphFlags::UNSAFE_TO_BREAK.0,
        ));
    }
    let mut extents = |g: GlyphId| instance.glyf_extents(g);
    let mut buf = buffer.buf;
    let adv_cache = buf.recycled_advance_cache.take();
    let mut sf = ShapeFont::new(instance, *scale, Some(&mut extents), None, adv_cache);
    fallback_with_font(&mut sf, props, buf)
}

/// Shape without layout tables using a child font's functions and synthetic settings.
pub fn shape_fallback_with_subfont<'f>(
    instance: Instance<'f, '_, '_, '_>,
    subfont: &'f SubFont<'f>,
    props: &ResolvedProperties,
    buffer: UnicodeBuffer,
) -> GlyphBuffer {
    if buffer.is_empty() {
        let mut buf = buffer.buf;
        buf.direction = props.direction;
        buf.script = props.script;
        return into_glyph_buffer(ShapedBuffer::from_buffer(
            buf,
            props.direction,
            GlyphFlags::UNSAFE_TO_BREAK.0,
        ));
    }
    let mut extents = |g: GlyphId| instance.glyf_extents(g);
    let mut buf = buffer.buf;
    let adv_cache = buf.recycled_advance_cache.take();
    let mut sf = ShapeFont::new(
        instance,
        subfont.scale(),
        Some(&mut extents),
        Some(subfont),
        adv_cache,
    );
    fallback_with_font(&mut sf, props, buf)
}

fn fallback_with_font(
    sf: &mut ShapeFont<'_, '_, '_, '_, '_>,
    props: &ResolvedProperties,
    mut buf: Box<Buffer>,
) -> GlyphBuffer {
    buf.direction = props.direction;
    buf.script = props.script;
    let space = sf.nominal_glyph(0x20);
    buf.clear_positions();
    let direction = buf.direction;
    let len = buf.len;
    sf.ensure_advance_cache(len, buf.shape_count, direction.is_horizontal());
    for i in 0..len {
        let cp = buf.soa.codepoint_at(i);
        let p = &mut buf.pos[i];
        if let Some(space) = space
            && unicode::is_default_ignorable(cp)
        {
            buf.soa.set_codepoint_at(i, space);
            p.x_advance = 0;
            p.y_advance = 0;
            continue;
        }
        let gid = sf.nominal_glyph(cp).unwrap_or(0);
        buf.soa.set_codepoint_at(i, gid);
        if direction.is_horizontal() {
            p.x_advance = sf.h_advance(gid);
        } else {
            p.y_advance = sf.v_advance(gid);
        }
        let mut origin = [(0, 0)];
        sf.origins(
            core::iter::once(gid),
            direction.is_horizontal(),
            &mut origin,
        );
        p.x_offset = origin[0].0.wrapping_neg();
        p.y_offset = origin[0].1.wrapping_neg();
    }
    if direction.is_backward() {
        buf.reverse_output();
    }
    buf.clear_glyph_flags();
    buf.recycled_advance_cache = sf.take_advance_cache();
    buf.shape_count = buf.shape_count.saturating_add(1);
    into_glyph_buffer(ShapedBuffer::from_buffer(
        buf,
        direction,
        GlyphFlags::UNSAFE_TO_BREAK.0,
    ))
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;
    use crate::buffer::uprops;

    fn vec_groups(
        buffer: &Buffer,
        group: impl Fn(&SoaColumns, usize, usize) -> bool,
    ) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut start = 0usize;
        while start < buffer.len {
            let end = buffer.group_end(start, &group);
            out.push((start, end));
            start = end;
        }
        out
    }

    fn make_buffer(
        items: &[(u32, u32, u32, bool)],
        cluster_level: ClusterLevel,
        flags: BufferFlags,
    ) -> Buffer {
        let mut b = Buffer::new();
        b.cluster_level = cluster_level;
        b.flags = flags;
        b.scratch_flags = scratch::HAS_CONTINUATIONS;
        for &(cp, cluster, mask, cont) in items {
            let mut info = Info {
                codepoint: cp,
                cluster,
                mask,
                ..Info::default()
            };
            if cont {
                info.unicode_props |= uprops::CONTINUATION;
            }
            b.add_info(info);
        }
        b
    }

    #[test]
    fn adr0256_i1_ascii_gc_matches_sofel_unicode() {
        for (cp, &gc) in ASCII_GC.iter().enumerate() {
            assert_eq!(
                gc,
                sofel_unicode::general_category(u32::try_from(cp).unwrap_or(0))
            );
        }
    }

    #[test]
    fn adr0247_i1_cursor_groups_matches_vec_groups() {
        // Cases: empty, single cluster, consecutive continuations, non-monotone clusters.
        let patterns: &[&[(u32, u32, u32, bool)]] = &[
            &[],
            &[(0x61, 0, GlyphFlags::UNSAFE_TO_BREAK.0, false)],
            &[
                (0x61, 0, 0x100, false),
                (0x301, 1, GlyphFlags::UNSAFE_TO_BREAK.0, true),
                (0x302, 2, GlyphFlags::SAFE_TO_INSERT_TATWEEL.0, true),
                (0x62, 3, GlyphFlags::UNSAFE_TO_CONCAT.0, false),
            ],
            &[
                (
                    0x61,
                    5,
                    GlyphFlags::SAFE_TO_INSERT_TATWEEL.0 | 0x8000_0000,
                    false,
                ),
                (0x301, 2, 0, true),
                (0x302, 2, GlyphFlags::UNSAFE_TO_CONCAT.0, true),
                (0x62, 4, GlyphFlags::UNSAFE_TO_BREAK.0, false),
                (0x300, 1, 0, true),
                (0x63, 1, GlyphFlags::SAFE_TO_INSERT_TATWEEL.0, false),
            ],
            &[
                (0x61, 7, GlyphFlags::UNSAFE_TO_BREAK.0, false),
                (0x62, 7, GlyphFlags::SAFE_TO_INSERT_TATWEEL.0, false),
                (0x63, 7, 0, false),
            ],
        ];

        for &items in patterns {
            for level in [
                ClusterLevel::MonotoneGraphemes,
                ClusterLevel::MonotoneCharacters,
                ClusterLevel::Characters,
                ClusterLevel::Graphemes,
            ] {
                for flags in [
                    BufferFlags::DEFAULT,
                    BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
                    BufferFlags::PRODUCE_SAFE_TO_INSERT_TATWEEL,
                    BufferFlags::PRODUCE_UNSAFE_TO_CONCAT
                        .union(BufferFlags::PRODUCE_SAFE_TO_INSERT_TATWEEL),
                ] {
                    // 1. Direct group boundary equivalence.
                    let probe = make_buffer(items, level, flags);
                    let expected_graphemes = vec_groups(&probe, grapheme_group);
                    let mut actual_graphemes = Vec::new();
                    let mut probe_mut = probe.clone();
                    probe_mut.for_each_group(grapheme_group, |_, s, e| {
                        actual_graphemes.push((s, e));
                    });
                    assert_eq!(actual_graphemes, expected_graphemes);

                    // 2. `form_clusters` equivalence.
                    let mut actual_fc = make_buffer(items, level, flags);
                    let mut expected_fc = actual_fc.clone();
                    for (start, end) in vec_groups(&expected_fc, grapheme_group) {
                        expected_fc.merge_grapheme_clusters(start, end);
                    }
                    form_clusters(&mut actual_fc);
                    assert_eq!(actual_fc.soa, expected_fc.soa);

                    // 3. `tracking` equivalence (horizontal and vertical).
                    for horizontal in [true, false] {
                        let mut actual_tr = make_buffer(items, level, flags);
                        actual_tr.clear_positions();
                        let mut expected_tr = actual_tr.clone();
                        for (start, _) in vec_groups(&expected_tr, grapheme_group) {
                            if let Some(p) = expected_tr.positions_mut().get_mut(start) {
                                if horizontal {
                                    p.x_advance = p.x_advance.saturating_add(42);
                                } else {
                                    p.y_advance = p.y_advance.saturating_add(42);
                                }
                            }
                        }
                        apply_tracking(&mut actual_tr, 42, horizontal);
                        assert_eq!(actual_tr.positions_mut(), expected_tr.positions_mut());
                    }

                    // 4. `propagate_flags` equivalence.
                    let mut actual_pf = make_buffer(items, level, flags);
                    let mut expected_pf = actual_pf.clone();
                    let defined = GlyphFlags::DEFINED.0;
                    let mut and_mask = defined;
                    if !expected_pf
                        .flags
                        .contains(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT)
                    {
                        and_mask &= !GlyphFlags::UNSAFE_TO_CONCAT.0;
                    }
                    let tatweel = expected_pf
                        .flags
                        .contains(BufferFlags::PRODUCE_SAFE_TO_INSERT_TATWEEL);
                    for (start, end) in vec_groups(&expected_pf, |soa, a, b| {
                        soa.cluster_at(a) == soa.cluster_at(b)
                    }) {
                        let masks = expected_pf
                            .soa
                            .masks
                            .get_mut(start..end)
                            .unwrap_or_default();
                        let mut mask = masks.iter().fold(0, |m, &i| m | i) & defined;
                        if tatweel {
                            if mask & GlyphFlags::UNSAFE_TO_BREAK.0 != 0 {
                                mask &= !GlyphFlags::SAFE_TO_INSERT_TATWEEL.0;
                            }
                            if mask & GlyphFlags::SAFE_TO_INSERT_TATWEEL.0 != 0 {
                                mask |=
                                    GlyphFlags::UNSAFE_TO_BREAK.0 | GlyphFlags::UNSAFE_TO_CONCAT.0;
                            }
                        }
                        mask &= and_mask;
                        for m in masks {
                            *m = (*m & !defined) | mask;
                        }
                    }
                    propagate_flags::<true>(&mut actual_pf);
                    assert_eq!(
                        actual_pf.soa.masks.get(..actual_pf.len),
                        expected_pf.soa.masks.get(..expected_pf.len)
                    );
                }
            }
        }
    }

    #[test]
    fn ae1_rotate_chars_hebrew_arabic_no_mirroring() -> Result<(), &'static str> {
        for cp in 0x0590u32..=0x06FF {
            assert_eq!(
                sofel_unicode::mirroring(cp),
                cp,
                "U+{cp:04X} unexpectedly mirrors"
            );
        }

        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let maxp = [0u8, 0, 0x50, 0, 0, 4];
        // Build a minimal format 4 cmap mapping U+0028, U+0029, U+05D0, U+0627 to glyphs 1..=4.
        let mut cmap = alloc::vec::Vec::new();
        cmap.extend_from_slice(&0u16.to_be_bytes()); // version
        cmap.extend_from_slice(&1u16.to_be_bytes()); // numTables
        cmap.extend_from_slice(&3u16.to_be_bytes()); // platformID
        cmap.extend_from_slice(&1u16.to_be_bytes()); // encodingID
        cmap.extend_from_slice(&12u32.to_be_bytes()); // offset
        let mut sub = alloc::vec::Vec::new();
        let seg_count = 4u16;
        let end_codes = [0x0029u16, 0x05D0, 0x0627, 0xFFFF];
        let start_codes = [0x0028u16, 0x05D0, 0x0627, 0xFFFF];
        let id_deltas = [
            1i16.wrapping_sub(0x0028i16),
            3i16.wrapping_sub(0x05D0i16),
            4i16.wrapping_sub(0x0627i16),
            1i16,
        ];
        let id_range_offsets = [0u16; 4];
        let sub_len = u16::try_from(16usize.wrapping_add(usize::from(seg_count).wrapping_mul(8)))
            .unwrap_or(0);
        sub.extend_from_slice(&4u16.to_be_bytes()); // format
        sub.extend_from_slice(&sub_len.to_be_bytes());
        sub.extend_from_slice(&0u16.to_be_bytes()); // language
        sub.extend_from_slice(&seg_count.wrapping_mul(2).to_be_bytes());
        sub.extend_from_slice(&8u16.to_be_bytes()); // searchRange
        sub.extend_from_slice(&2u16.to_be_bytes()); // entrySelector
        sub.extend_from_slice(&0u16.to_be_bytes()); // rangeShift
        for c in end_codes {
            sub.extend_from_slice(&c.to_be_bytes());
        }
        sub.extend_from_slice(&0u16.to_be_bytes());
        for c in start_codes {
            sub.extend_from_slice(&c.to_be_bytes());
        }
        for d in id_deltas {
            sub.extend_from_slice(&d.to_be_bytes());
        }
        for r in id_range_offsets {
            sub.extend_from_slice(&r.to_be_bytes());
        }
        cmap.extend_from_slice(&sub);

        let mut sfnt = alloc::vec::Vec::new();
        sfnt.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        sfnt.extend_from_slice(&3u16.to_be_bytes());
        sfnt.extend_from_slice(&32u16.to_be_bytes());
        sfnt.extend_from_slice(&1u16.to_be_bytes());
        sfnt.extend_from_slice(&16u16.to_be_bytes());
        let cmap_off = 12u32.wrapping_add(48);
        let cmap_len = u32::try_from(cmap.len()).unwrap_or(0);
        let head_off = cmap_off.wrapping_add((cmap_len.wrapping_add(3)) & !3);
        let maxp_off = head_off.wrapping_add(56);
        for (tag, off, len) in [
            (b"cmap", cmap_off, cmap_len),
            (b"head", head_off, 54u32),
            (b"maxp", maxp_off, 6u32),
        ] {
            sfnt.extend_from_slice(tag);
            sfnt.extend_from_slice(&0u32.to_be_bytes());
            sfnt.extend_from_slice(&off.to_be_bytes());
            sfnt.extend_from_slice(&len.to_be_bytes());
        }
        sfnt.extend_from_slice(&cmap);
        while sfnt.len() < head_off as usize {
            sfnt.push(0);
        }
        sfnt.extend_from_slice(&head);
        sfnt.extend_from_slice(&[0, 0]);
        sfnt.extend_from_slice(&maxp);
        sfnt.extend_from_slice(&[0, 0]);

        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "valid font")?;
        let inst = font.default_instance();
        let props = crate::ResolvedProperties {
            direction: crate::Direction::Rtl,
            script: crate::Script::from_iso15924(b"Hebr"),
            language: None,
        };
        let mut plan = crate::ShapePlan::new(inst, props, &[]);
        let sf = crate::font::ShapeFont::new(
            inst,
            crate::scale::Scale::unscaled(inst.font()),
            None,
            None,
            None,
        );

        let items = [
            (0x05D0u32, 0, 0x10, false),
            (0x0627u32, 1, 0x10, false),
            (0x0028u32, 2, 0x10, false),
        ];

        // 1. rtlm_mask == 0
        plan.rtlm_mask = 0;
        let mut buf = make_buffer(
            &items,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::DEFAULT,
        );
        rotate_chars(&plan, &sf, &mut buf, crate::Direction::Rtl);
        assert_eq!(
            buf.soa.codepoints.get(..buf.len),
            Some([0x05D0, 0x0627, 0x0029].as_slice())
        );
        assert_eq!(
            buf.soa.masks.get(..buf.len),
            Some([0x10, 0x10, 0x10].as_slice())
        );

        // 2. rtlm_mask != 0
        plan.rtlm_mask = 0x20;
        let mut buf2 = make_buffer(
            &items,
            ClusterLevel::MonotoneGraphemes,
            BufferFlags::DEFAULT,
        );
        rotate_chars(&plan, &sf, &mut buf2, crate::Direction::Rtl);
        assert_eq!(
            buf2.soa.codepoints.get(..buf2.len),
            Some([0x05D0, 0x0627, 0x0029].as_slice())
        );
        assert_eq!(
            buf2.soa.masks.get(..buf2.len),
            Some([0x30, 0x30, 0x10].as_slice())
        );
        Ok(())
    }

    #[test]
    fn ae2_substitute_pre_short_stack_save_and_hebrew_parity() -> Result<(), &'static str> {
        for cp in 0u32..0xFE00 {
            assert!(
                !unicode::is_variation_selector(cp),
                "U+{cp:04X} < 0xFE00 is variation selector"
            );
        }

        // Minimal SFNT with cmap format 4 mapping:
        // 0x0065 ('e') -> 1, 0x00E9 ('é') -> 2, 0x0301 -> 3,
        // 0x05B8 -> 4, 0x05BC -> 5, 0x05C1 -> 6, 0x05D0 -> 7, 0x05D1 -> 8, 0xFE00 -> 9.
        let mut head = [0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let maxp = [0u8, 0, 0x50, 0, 0, 10];
        let mut hhea = [0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&10u16.to_be_bytes());
        let mut hmtx = alloc::vec::Vec::new();
        for g in 0u16..10 {
            hmtx.extend_from_slice(&(g.wrapping_mul(10).wrapping_add(500)).to_be_bytes());
            hmtx.extend_from_slice(&0i16.to_be_bytes());
        }
        let mut gdef = alloc::vec::Vec::new();
        gdef.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        gdef.extend_from_slice(&12u16.to_be_bytes());
        gdef.extend_from_slice(&0u16.to_be_bytes());
        gdef.extend_from_slice(&0u16.to_be_bytes());
        gdef.extend_from_slice(&0u16.to_be_bytes());
        gdef.extend_from_slice(&1u16.to_be_bytes());
        gdef.extend_from_slice(&1u16.to_be_bytes());
        gdef.extend_from_slice(&9u16.to_be_bytes());
        for cls in [1u16, 1, 3, 3, 3, 3, 1, 1, 3] {
            gdef.extend_from_slice(&cls.to_be_bytes());
        }

        let mut cmap = alloc::vec::Vec::new();
        cmap.extend_from_slice(&0u16.to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&3u16.to_be_bytes());
        cmap.extend_from_slice(&1u16.to_be_bytes());
        cmap.extend_from_slice(&12u32.to_be_bytes());
        let cps = [
            0x0065u16, 0x00E9, 0x0301, 0x05B8, 0x05BC, 0x05C1, 0x05D0, 0x05D1, 0xFE00, 0xFFFF,
        ];
        let gids = [1i16, 2, 3, 4, 5, 6, 7, 8, 9, 0];
        let seg_count = u16::try_from(cps.len()).unwrap_or(0);
        let sub_len = u16::try_from(16usize.wrapping_add(usize::from(seg_count).wrapping_mul(8)))
            .unwrap_or(0);
        let mut sub = alloc::vec::Vec::new();
        sub.extend_from_slice(&4u16.to_be_bytes());
        sub.extend_from_slice(&sub_len.to_be_bytes());
        sub.extend_from_slice(&0u16.to_be_bytes());
        sub.extend_from_slice(&seg_count.wrapping_mul(2).to_be_bytes());
        sub.extend_from_slice(&16u16.to_be_bytes());
        sub.extend_from_slice(&3u16.to_be_bytes());
        sub.extend_from_slice(&4u16.to_be_bytes());
        for c in cps {
            sub.extend_from_slice(&c.to_be_bytes());
        }
        sub.extend_from_slice(&0u16.to_be_bytes());
        for c in cps {
            sub.extend_from_slice(&c.to_be_bytes());
        }
        for (c, g) in cps.iter().zip(gids.iter()) {
            let d = if *c == 0xFFFF {
                1i16
            } else {
                #[allow(clippy::cast_possible_wrap)]
                {
                    g.wrapping_sub(*c as i16)
                }
            };
            sub.extend_from_slice(&d.to_be_bytes());
        }
        for _ in cps {
            sub.extend_from_slice(&0u16.to_be_bytes());
        }
        cmap.extend_from_slice(&sub);

        let mut sfnt = alloc::vec::Vec::new();
        sfnt.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        sfnt.extend_from_slice(&6u16.to_be_bytes());
        sfnt.extend_from_slice(&64u16.to_be_bytes());
        sfnt.extend_from_slice(&2u16.to_be_bytes());
        sfnt.extend_from_slice(&32u16.to_be_bytes());
        let records_start = 12usize;
        let record_bytes = 6usize.wrapping_mul(16);
        let mut cursor = records_start.wrapping_add(record_bytes);
        let tables: [(&[u8; 4], &[u8]); 6] = [
            (b"GDEF", &gdef),
            (b"cmap", &cmap),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut offsets = [0usize; 6];
        for (idx, (_, data)) in tables.iter().enumerate() {
            if let Some(slot) = offsets.get_mut(idx) {
                *slot = cursor;
            }
            cursor = cursor.wrapping_add((data.len().wrapping_add(3)) & !3);
        }
        for ((tag, data), &off) in tables.iter().zip(offsets.iter()) {
            sfnt.extend_from_slice(*tag);
            sfnt.extend_from_slice(&0u32.to_be_bytes());
            sfnt.extend_from_slice(&u32::try_from(off).unwrap_or(0).to_be_bytes());
            sfnt.extend_from_slice(&u32::try_from(data.len()).unwrap_or(0).to_be_bytes());
        }
        for ((_, data), &off) in tables.iter().zip(offsets.iter()) {
            while sfnt.len() < off {
                sfnt.push(0);
            }
            sfnt.extend_from_slice(data);
        }
        while sfnt.len() < cursor {
            sfnt.push(0);
        }

        let font = sofel_font::Font::new(&sfnt, 0).map_err(|_| "valid font")?;
        let inst = font.default_instance();
        let hebr_props = crate::ResolvedProperties {
            direction: crate::Direction::Rtl,
            script: crate::Script::from_iso15924(b"Hebr"),
            language: None,
        };
        let latn_props = crate::ResolvedProperties {
            direction: crate::Direction::Ltr,
            script: crate::Script::from_iso15924(b"Latn"),
            language: None,
        };
        let plan_hebr = crate::ShapePlan::new(inst, hebr_props, &[]);
        let plan_hebr_eager = plan_hebr.clone().with_eager_lookups();
        let plan_latn = crate::ShapePlan::new(inst, latn_props, &[]);
        let plan_latn_eager = plan_latn.clone().with_eager_lookups();

        // 1. Pre-seeded cold.lig_props != 0 cleared on HEBREW_SWAP fast path.
        let mut buf = Buffer::new();
        for (cl, &cp) in [0x05D0u32, 0x05B8, 0x05C1, 0x05D1].iter().enumerate() {
            let mut info = Info {
                codepoint: cp,
                cluster: u32::try_from(cl).unwrap_or(0),
                ..Info::default()
            };
            let (_, props) = compute_unicode_props(cp, &mut buf.scratch_flags);
            info.unicode_props = props;
            buf.add_info(info);
        }
        for cold in buf.soa.cold.get_mut(..4).unwrap_or_default() {
            cold.lig_props = 0x55;
        }
        buf.lazy_cache = Some(alloc::boxed::Box::new(crate::buffer::LazyLayoutCache::new()));
        let sf = crate::font::ShapeFont::new(
            inst,
            crate::scale::Scale::unscaled(inst.font()),
            None,
            None,
            None,
        );
        substitute_pre_short_cached(&plan_hebr, &sf, &mut buf, &plan_hebr.layout.gdef);
        for cold in buf.soa.cold.get(..4).unwrap_or_default() {
            assert_eq!(cold.lig_props, 0);
        }
        assert_eq!(buf.soa.codepoints.get(..4), Some([7, 6, 4, 8].as_slice()));

        // 2. Parity checks via shape() vs with_eager_lookups()
        let hebr_cases: [&[u32]; 4] = [
            &[0x05D0, 0x05B8, 0x05C1, 0x05D1],
            &[0x05D0, 0x05B8, 0x05C1, 0x05D1, 0x05D2],
            &[0x05D0, 0x05B8, 0x05C1, 0x05D1, 0xFE00],
            &[0x05D0, 0x05B8, 0x05C1, 0x05D1, 0x00E9, 0x05BC],
        ];
        let mut warm_ub = UnicodeBuffer::new();
        for &case in &hebr_cases {
            warm_ub.clear();
            let mut eager_ub = UnicodeBuffer::new();
            for (i, &cp) in case.iter().enumerate() {
                warm_ub.push(cp, u32::try_from(i).unwrap_or(0));
                eager_ub.push(cp, u32::try_from(i).unwrap_or(0));
            }
            let out_fast = shape(inst, &crate::Scale::unscaled(&font), &plan_hebr, warm_ub);
            let out_eager = shape(
                inst,
                &crate::Scale::unscaled(&font),
                &plan_hebr_eager,
                eager_ub,
            );
            assert_eq!(out_fast.glyph_infos(), out_eager.glyph_infos());
            assert_eq!(out_fast.glyph_positions(), out_eager.glyph_positions());
            warm_ub = out_fast.into_unicode();
        }

        // 3. !HEBREW_SWAP HAS_CONT len <= 32 abort and len > 32 abort
        let mut long_latn = alloc::vec::Vec::new();
        for _ in 0..18 {
            long_latn.push(0x0065u32);
            long_latn.push(0x0301u32);
        }
        long_latn.push(0x00E9);
        let short_latn: &[u32] = &[0x0065, 0x0301, 0x00E9, 0x0301];
        for &case in &[short_latn, long_latn.as_slice()] {
            warm_ub.clear();
            let mut eager_ub = UnicodeBuffer::new();
            for (i, &cp) in case.iter().enumerate() {
                warm_ub.push(cp, u32::try_from(i).unwrap_or(0));
                eager_ub.push(cp, u32::try_from(i).unwrap_or(0));
            }
            let out_fast = shape(inst, &crate::Scale::unscaled(&font), &plan_latn, warm_ub);
            let out_eager = shape(
                inst,
                &crate::Scale::unscaled(&font),
                &plan_latn_eager,
                eager_ub,
            );
            assert_eq!(out_fast.glyph_infos(), out_eager.glyph_infos());
            assert_eq!(out_fast.glyph_positions(), out_eager.glyph_positions());
            warm_ub = out_fast.into_unicode();
        }

        Ok(())
    }
}
