//! Shaping (ADR 0020, シェーピングの手順): the steps of HarfBuzz's
//! `hb_ot_shape_internal` in order, and the `fallback` shaper.
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-ot-shape.cc` and
//! `src/hb-fallback-shape.cc`, and HarfRust 0.15.0 `src/shape.rs`, MIT;
//! see THIRD_PARTY_NOTICES.md.

use sofel_font::read::GlyphId;
use sofel_font::{GlyphExtents, var::Instance};
use sofel_unicode::GeneralCategory;

use crate::buffer::{
    Buffer, BufferFlags, ClusterLevel, GlyphBuffer, Info, Mask, UnicodeBuffer, gprops, scratch,
};
use crate::direction::Direction;
use crate::fallback;
use crate::font::{ShapeFont, SubFont};
use crate::glyph::{GlyphFlags, GlyphInfo, GlyphPosition};
use crate::layout::apply::{ClassCache, apply_map};
use crate::layout::gpos;
use crate::layout::{GPOS, GSUB};
use crate::normalize::{normalize, set_unicode_props};
use crate::plan::{ShapePlan, ZeroWidthMarks};
use crate::props::{ResolvedProperties, script_horizontal_direction};
use crate::scale::Scale;
use crate::unicode;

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
    shape_with_extents(instance, scale, plan, buffer, &|g| instance.glyf_extents(g))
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
    let mut buf = buffer.buf;
    buf.direction = plan.props.direction;
    buf.script = plan.props.script;
    if buf.info.is_empty() || buf.len == 0 {
        return into_glyph_buffer(buf);
    }
    let mut sf = ShapeFont::new(instance, *scale, extents, None);
    buf.enter();
    shape_internal(plan, &mut sf, &mut buf);
    buf.leave();
    into_glyph_buffer(buf)
}

/// Shape with a child font's per-query functions and synthetic settings.
/// Unset functions use its parent, then the built-in OpenType functions.
pub fn shape_with_subfont<'f, 'a, 'l, 's>(
    instance: Instance<'f, 'a, 'l, 's>,
    subfont: &'f SubFont<'f>,
    plan: &ShapePlan<'_>,
    buffer: UnicodeBuffer,
) -> GlyphBuffer {
    let mut buf = buffer.buf;
    buf.direction = plan.props.direction;
    buf.script = plan.props.script;
    if buf.info.is_empty() || buf.len == 0 {
        return into_glyph_buffer(buf);
    }
    let extents = |g| instance.glyf_extents(g);
    let mut sf = ShapeFont::new(instance, subfont.scale(), &extents, Some(subfont));
    buf.enter();
    shape_internal(plan, &mut sf, &mut buf);
    buf.leave();
    into_glyph_buffer(buf)
}

/// Moves the working buffer's glyphs out into a [`GlyphBuffer`],
/// reusing recycled output vectors when available.
fn into_glyph_buffer(mut buf: Buffer) -> GlyphBuffer {
    let len = buf.len;
    let mut infos = core::mem::take(&mut buf.recycled_infos);
    infos.clear();
    infos.reserve(len);
    infos.extend(buf.infos().iter().map(|i| GlyphInfo {
        glyph: i.codepoint,
        cluster: i.cluster,
        flags: GlyphFlags(i.mask & GlyphFlags::DEFINED.0),
    }));
    let mut positions = core::mem::take(&mut buf.recycled_positions);
    positions.clear();
    if buf.have_positions {
        positions.reserve(len);
        positions.extend(buf.pos.range(0, len).iter().map(|p| GlyphPosition {
            x_advance: p.x_advance,
            y_advance: p.y_advance,
            x_offset: p.x_offset,
            y_offset: p.y_offset,
        }));
    } else {
        positions.resize(len, GlyphPosition::default());
    }
    let direction = buf.direction;
    buf.clear();
    GlyphBuffer {
        infos,
        positions,
        direction,
        spare: buf,
    }
}

/// `hb_ot_shape_internal`.
fn shape_internal(plan: &ShapePlan<'_>, font: &mut ShapeFont<'_, '_, '_, '_>, buffer: &mut Buffer) {
    let target_direction = buffer.direction;
    set_unicode_props_all(buffer, plan.map.global_mask);
    insert_dotted_circle(buffer, font);
    form_clusters(buffer);
    ensure_native_direction(buffer);
    let funcs = plan.funcs();
    if let Some(f) = funcs.preprocess_text {
        f(plan, buffer, font);
    }
    let class_cache = ClassCache::new();
    substitute_pre(plan, font, buffer, target_direction, &class_cache);
    position(plan, font, buffer, &class_cache);
    substitute_post(plan, font, buffer);
    propagate_flags(buffer);
    buffer.direction = target_direction;
}

/// `_hb_glyph_info_set_continuation`.
fn set_continuation(info: &mut Info, flags: &mut u32) {
    *flags |= scratch::HAS_CONTINUATIONS;
    info.unicode_props |= crate::buffer::uprops::CONTINUATION;
}

/// `hb_set_unicode_props`.
fn set_unicode_props_all(buffer: &mut Buffer, global_mask: Mask) {
    let count = buffer.len;
    let mut flags = buffer.scratch_flags;
    let mut i = 0usize;
    while i < count {
        let info = &mut buffer.info[i];
        info.mask = global_mask;
        set_unicode_props(info, &mut flags);
        let cp = info.codepoint;
        if cp < 0x80 {
            i = i.wrapping_add(1);
            continue;
        }
        let gc = info.general_category();
        if matches!(
            gc,
            GeneralCategory::LowercaseLetter
                | GeneralCategory::UppercaseLetter
                | GeneralCategory::TitlecaseLetter
                | GeneralCategory::OtherLetter
                | GeneralCategory::SpaceSeparator
        ) {
            i = i.wrapping_add(1);
            continue;
        }
        if gc == GeneralCategory::ModifierSymbol && (0x1F3FB..=0x1F3FF).contains(&cp) {
            set_continuation(&mut buffer.info[i], &mut flags);
        } else if i > 0 && unicode::is_regional_indicator(cp) {
            let prev = buffer.info[i.wrapping_sub(1)];
            if unicode::is_regional_indicator(prev.codepoint) && !prev.is_continuation() {
                set_continuation(&mut buffer.info[i], &mut flags);
            }
        } else if info.is_zwj() {
            set_continuation(&mut buffer.info[i], &mut flags);
            let next = i.wrapping_add(1);
            if next < count && sofel_unicode::is_extended_pictographic(buffer.info[next].codepoint)
            {
                i = next;
                let info = &mut buffer.info[i];
                info.mask = global_mask;
                set_unicode_props(info, &mut flags);
                set_continuation(info, &mut flags);
            }
        } else if matches!(cp, 0xFF9E..=0xFF9F | 0xE0020..=0xE007F) {
            set_continuation(&mut buffer.info[i], &mut flags);
        } else if cp == 0x2044 {
            flags |= scratch::HAS_FRACTION_SLASH;
        }
        i = i.wrapping_add(1);
    }
    buffer.scratch_flags = flags;
}

/// `hb_insert_dotted_circle`.
fn insert_dotted_circle(buffer: &mut Buffer, font: &ShapeFont<'_, '_, '_, '_>) {
    if buffer
        .flags
        .contains(BufferFlags::DO_NOT_INSERT_DOTTED_CIRCLE)
        || !buffer.flags.contains(BufferFlags::BOT)
        || buffer.context_len[0] != 0
        || !buffer.info[0].is_unicode_mark()
    {
        return;
    }
    if !font.has_glyph(0x25CC) {
        return;
    }
    let first = buffer.info[0];
    let mut dottedcircle = Info {
        codepoint: 0x25CC,
        ..Info::default()
    };
    let mut flags = buffer.scratch_flags;
    set_unicode_props(&mut dottedcircle, &mut flags);
    buffer.scratch_flags = flags;
    buffer.clear_output();
    buffer.idx = 0;
    dottedcircle.cluster = first.cluster;
    dottedcircle.mask = first.mask;
    let _ = buffer.output_info(dottedcircle);
    buffer.sync();
}

/// `_hb_grapheme_group_func`.
fn grapheme_group(_: &Info, b: &Info) -> bool {
    b.is_continuation()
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
        for info in buffer.infos() {
            let gc = info.general_category();
            if gc == GeneralCategory::DecimalNumber {
                found_number = true;
            } else if unicode::is_letter_category(gc) {
                found_letter = true;
                break;
            } else if unicode::is_regional_indicator(info.codepoint) {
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
    font: &ShapeFont<'_, '_, '_, '_>,
    buffer: &mut Buffer,
    target: Direction,
) {
    if target.is_backward() {
        let rtlm_mask = plan.rtlm_mask;
        for info in buffer.infos_mut() {
            let m = sofel_unicode::mirroring(info.codepoint);
            if m != info.codepoint && font.has_glyph(m) {
                info.codepoint = m;
            } else {
                info.mask |= rtlm_mask;
            }
        }
    }
    if target.is_vertical() && !plan.has_vert {
        for info in buffer.infos_mut() {
            let v = unicode::vertical_char_for(info.codepoint);
            if v != info.codepoint && font.has_glyph(v) {
                info.codepoint = v;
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
        if buffer.info[i].codepoint != 0x2044 {
            i = i.wrapping_add(1);
            continue;
        }
        let is_digit =
            |b: &Buffer, k: usize| b.info[k].general_category() == GeneralCategory::DecimalNumber;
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
        for k in start..i {
            buffer.info[k].mask |= pre_mask;
        }
        buffer.info[i].mask |= plan.frac_mask;
        for k in i.wrapping_add(1)..end {
            buffer.info[k].mask |= post_mask;
        }
        i = end;
    }
}

/// `hb_ot_shape_setup_masks`.
fn setup_masks(plan: &ShapePlan<'_>, font: &ShapeFont<'_, '_, '_, '_>, buffer: &mut Buffer) {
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
    for info in buffer.infos_mut() {
        info.glyph_props = if info.general_category() != GeneralCategory::NonspacingMark
            || info.is_default_ignorable()
        {
            gprops::BASE_GLYPH
        } else {
            gprops::MARK
        };
    }
}

/// `hb_ot_substitute_pre`.
fn substitute_pre(
    plan: &ShapePlan<'_>,
    font: &ShapeFont<'_, '_, '_, '_>,
    buffer: &mut Buffer,
    target: Direction,
    class_cache: &ClassCache,
) {
    // hb_ot_substitute_default
    rotate_chars(plan, font, buffer, target);
    normalize(plan, buffer, font);
    setup_masks(plan, font, buffer);
    if plan.fallback_mark_positioning {
        fallback::recategorize_marks(buffer);
    }
    for info in buffer.infos_mut() {
        info.codepoint = info.glyph_index;
    }
    // hb_ot_substitute_plan
    let gdef = &plan.layout.gdef;
    let mut digest = crate::digest::Digest::default();
    for info in buffer.infos_mut() {
        digest.add(info.codepoint);
        info.glyph_props = gdef.glyph_props(info.codepoint);
        info.lig_props = 0;
    }
    buffer.digest = digest;
    if plan.fallback_glyph_classes {
        synthesize_glyph_classes(buffer);
    }
    if let Some(chains) = &plan.morx {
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
                let mut replace = |info: &mut crate::buffer::Info, glyph: u16| {
                    info.codepoint = u32::from(glyph);
                    if !plan.fallback_glyph_classes {
                        info.glyph_props = gdef.glyph_props(info.codepoint);
                    }
                    digest.add(info.codepoint);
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
                        for info in buffer.infos_mut() {
                            if chain.ranges.contains(info.cluster, table.flags)
                                && let Some(glyph) = lookup.get(info.codepoint)
                            {
                                replace(info, glyph);
                            }
                        }
                    }
                }
            }
        }
        buffer.digest = digest;
    } else {
        apply_map(GSUB, plan, font, buffer, class_cache);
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
    let (infos, pos) = buffer.infos_and_pos_mut();
    for (info, p) in infos.iter_mut().zip(pos) {
        if info.is_variation_selector() {
            info.codepoint = nf;
            p.x_advance = 0;
            p.y_advance = 0;
            p.x_offset = 0;
            p.y_offset = 0;
            info.set_variation_selector(false);
        }
    }
}

/// `hb_ot_hide_default_ignorables`.
fn hide_default_ignorables(buffer: &mut Buffer, font: &ShapeFont<'_, '_, '_, '_>) {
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
            for info in buffer.infos_mut() {
                if info.is_default_ignorable() {
                    info.codepoint = invisible;
                }
            }
            return;
        }
    }
    buffer.delete_glyphs_inplace(Info::is_default_ignorable);
}

/// `hb_ot_substitute_post`.
fn substitute_post(
    plan: &ShapePlan<'_>,
    font: &mut ShapeFont<'_, '_, '_, '_>,
    buffer: &mut Buffer,
) {
    if plan.morx.is_some() {
        buffer.delete_glyphs_inplace(|info| info.codepoint == 0xffff);
    }
    deal_with_variation_selectors(buffer);
    hide_default_ignorables(buffer, font);
    if let Some(f) = plan.funcs().postprocess_glyphs {
        f(plan, buffer, font);
    }
}

/// `zero_mark_widths_by_gdef`.
fn zero_mark_widths_by_gdef(buffer: &mut Buffer, adjust: bool) {
    let (infos, pos) = buffer.infos_and_pos_mut();
    for (info, p) in infos.iter().zip(pos) {
        if info.is_mark() {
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
    let (infos, pos) = buffer.infos_and_pos_mut();
    for (info, p) in infos.iter().zip(pos) {
        if info.is_default_ignorable() {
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
    font: &mut ShapeFont<'_, '_, '_, '_>,
    buffer: &mut Buffer,
    horizontal: bool,
    adjust: fn(i32, i32) -> i32,
) {
    let (infos, positions) = buffer.infos_and_pos_mut();
    let mut origins = [(0, 0); 32];
    for (chunk, positions) in infos.chunks(32).zip(positions.chunks_mut(32)) {
        font.origins(
            chunk.iter().map(|info| info.codepoint),
            horizontal,
            &mut origins,
        );
        for (pos, &(x, y)) in positions.iter_mut().zip(origins.iter()) {
            pos.x_offset = adjust(pos.x_offset, x);
            pos.y_offset = adjust(pos.y_offset, y);
        }
    }
}

/// `hb_ot_position`.
fn position(
    plan: &ShapePlan<'_>,
    font: &mut ShapeFont<'_, '_, '_, '_>,
    buffer: &mut Buffer,
    class_cache: &ClassCache,
) {
    buffer.clear_positions();
    // hb_ot_position_default
    let horizontal = buffer.direction.is_horizontal();
    {
        let (infos, pos) = buffer.infos_and_pos_mut();
        if horizontal {
            font.hint_horizontal_glyphs(infos.len());
        }
        for (info, p) in infos.iter().zip(pos) {
            if horizontal {
                p.x_advance = font.h_advance(info.codepoint);
            } else {
                p.y_advance = font.v_advance(info.codepoint);
            }
        }
    }
    let has_h_origin = font.has_h_origin();
    if !horizontal || has_h_origin {
        adjust_origins(font, buffer, horizontal, i32::wrapping_sub);
    }
    if buffer.scratch_flags & scratch::HAS_SPACE_FALLBACK != 0 {
        fallback::fallback_spaces(font, buffer);
    }
    // hb_ot_position_plan
    let adjust = plan.adjust_mark_positioning_when_zeroing && buffer.direction.is_forward();
    if has_h_origin {
        adjust_origins(font, buffer, true, i32::wrapping_add);
    }
    gpos::position_start(buffer);
    let zwm = plan.funcs().zero_width_marks;
    if plan.zero_marks && zwm == ZeroWidthMarks::ByGdefEarly {
        zero_mark_widths_by_gdef(buffer, adjust);
    }
    if plan.apply_gpos {
        apply_map(GPOS, plan, font, buffer, class_cache);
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
    if plan.zero_marks && zwm == ZeroWidthMarks::ByGdefLate {
        zero_mark_widths_by_gdef(buffer, adjust);
    }
    zero_width_default_ignorables(buffer);
    gpos::position_finish_offsets(buffer);
    if has_h_origin {
        adjust_origins(font, buffer, true, i32::wrapping_sub);
    }
    if plan.fallback_mark_positioning {
        fallback::position_marks(plan, font, buffer, adjust);
    }
    if buffer.direction.is_backward() {
        buffer.reverse();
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
fn propagate_flags(buffer: &mut Buffer) {
    let defined = GlyphFlags::DEFINED.0;
    let mut and_mask = defined;
    if !buffer.flags.contains(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT) {
        and_mask &= !GlyphFlags::UNSAFE_TO_CONCAT.0;
    }
    let tatweel = buffer
        .flags
        .contains(BufferFlags::PRODUCE_SAFE_TO_INSERT_TATWEEL);
    buffer.for_each_group(
        |a, b| a.cluster == b.cluster,
        |buffer, start, end| {
            let infos = buffer.info.range_mut(start, end);
            let mut mask = infos.iter().fold(0, |m, i| m | i.mask) & defined;
            if tatweel {
                if mask & GlyphFlags::UNSAFE_TO_BREAK.0 != 0 {
                    mask &= !GlyphFlags::SAFE_TO_INSERT_TATWEEL.0;
                }
                if mask & GlyphFlags::SAFE_TO_INSERT_TATWEEL.0 != 0 {
                    mask |= GlyphFlags::UNSAFE_TO_BREAK.0 | GlyphFlags::UNSAFE_TO_CONCAT.0;
                }
            }
            mask &= and_mask;
            for i in infos {
                i.mask = (i.mask & !defined) | mask;
            }
        },
    );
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
        return into_glyph_buffer(buf);
    }
    let extents = |g: GlyphId| instance.glyf_extents(g);
    let mut sf = ShapeFont::new(instance, *scale, &extents, None);
    fallback_with_font(&mut sf, props, buffer)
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
        return into_glyph_buffer(buf);
    }
    let extents = |g: GlyphId| instance.glyf_extents(g);
    let mut sf = ShapeFont::new(instance, subfont.scale(), &extents, Some(subfont));
    fallback_with_font(&mut sf, props, buffer)
}

fn fallback_with_font(
    sf: &mut ShapeFont<'_, '_, '_, '_>,
    props: &ResolvedProperties,
    buffer: UnicodeBuffer,
) -> GlyphBuffer {
    let mut buf = buffer.buf;
    buf.direction = props.direction;
    buf.script = props.script;
    let space = sf.nominal_glyph(0x20);
    buf.clear_positions();
    let direction = buf.direction;
    let (infos, pos) = buf.infos_and_pos_mut();
    if direction.is_horizontal() {
        sf.hint_horizontal_glyphs(infos.len());
    }
    for (info, p) in infos.iter_mut().zip(pos) {
        if let Some(space) = space
            && unicode::is_default_ignorable(info.codepoint)
        {
            info.codepoint = space;
            p.x_advance = 0;
            p.y_advance = 0;
            continue;
        }
        info.codepoint = sf.nominal_glyph(info.codepoint).unwrap_or(0);
        if direction.is_horizontal() {
            p.x_advance = sf.h_advance(info.codepoint);
        } else {
            p.y_advance = sf.v_advance(info.codepoint);
        }
        let mut origin = [(0, 0)];
        sf.origins(
            core::iter::once(info.codepoint),
            direction.is_horizontal(),
            &mut origin,
        );
        p.x_offset = origin[0].0.wrapping_neg();
        p.y_offset = origin[0].1.wrapping_neg();
    }
    if direction.is_backward() {
        buf.reverse();
    }
    buf.clear_glyph_flags();
    into_glyph_buffer(buf)
}

#[cfg(test)]
mod tests {
    use alloc::vec::Vec;

    use super::*;
    use crate::buffer::uprops;

    fn vec_groups(buffer: &Buffer, group: impl Fn(&Info, &Info) -> bool) -> Vec<(usize, usize)> {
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
                    assert_eq!(actual_fc.infos(), expected_fc.infos());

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
                    for (start, end) in vec_groups(&expected_pf, |a, b| a.cluster == b.cluster) {
                        let infos = expected_pf.info.range_mut(start, end);
                        let mut mask = infos.iter().fold(0, |m, i| m | i.mask) & defined;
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
                        for i in infos {
                            i.mask = (i.mask & !defined) | mask;
                        }
                    }
                    propagate_flags(&mut actual_pf);
                    assert_eq!(actual_pf.infos(), expected_pf.infos());
                }
            }
        }
    }
}
