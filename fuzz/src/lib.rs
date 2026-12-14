//! Checks shared by the fuzz targets: no panics, and the validator
//! invariants of ADR 0007 (without an `Error`, views can be built and
//! in-range reads are `Some`).

use sofel_read::cmap::Cmap;
use sofel_read::head::Head;
use sofel_read::hhea::Hhea;
use sofel_read::hmtx::Hmtx;
use sofel_read::item_variation::ItemVariationStore;
use sofel_read::maxp::Maxp;
use sofel_read::sfnt::{FontFile, Sfnt};
use sofel_read::feature_variations::FeatureVariations;
use sofel_read::gvar::Gvar;
use sofel_read::name::Name;
use sofel_read::os2::Os2;
use sofel_read::post::Post;
use sofel_read::vorg::Vorg;
use sofel_read::{
    CountWidth, Diagnostic, GlyphId, Severity, Tag, base, cmap, feature_variations, gvar,
    head, hhea, hmtx, maxp, name, os2, post, validate, vorg,
};

fn has_error(f: impl FnOnce(&mut dyn FnMut(Diagnostic))) -> bool {
    let mut error = false;
    f(&mut |d| error |= d.severity == Severity::Error);
    error
}

/// The first two bytes give numGlyphs (0 means none); the rest is a cmap table.
pub fn check_cmap(input: &[u8]) {
    let Some((n, data)) = input.split_first_chunk::<2>() else { return };
    let n = u32::from(u16::from_be_bytes(*n));
    let num_glyphs = (n != 0).then_some(n);
    let error = has_error(|r| cmap::validate(data, num_glyphs, r));
    let Ok(c) = Cmap::new(data) else {
        assert!(error, "Cmap::new failed without an Error");
        return;
    };
    for rec in c.records() {
        match rec.subtable() {
            Err(_) => assert!(error, "a subtable failed without an Error"),
            Ok(s) => {
                for (cp, g) in s.mappings().take(2000) {
                    assert_eq!(s.glyph(cp), Some(g));
                }
                for cp in [0u32, 0x20, 0x41, 0xFF, 0x100, 0xFFFF, 0x1_0000, 0x10_FFFF, u32::MAX] {
                    let _ = s.glyph(cp);
                    let _ = s.variant(cp, 0xFE00);
                    let _ = s.variant(cp, 0xE0100);
                }
                let _ = s.language();
            }
        }
    }
}

/// The first byte picks the table; the next 4 give numberOfHMetrics
/// and numGlyphs (16 bits each) for hmtx; the rest is the table.
pub fn check_metrics(input: &[u8]) {
    let Some((&which, rest)) = input.split_first() else { return };
    let Some((counts, data)) = rest.split_first_chunk::<4>() else { return };
    let width = if which & 0x80 != 0 { CountWidth::U24 } else { CountWidth::U16 };
    match which & 3 {
        0 => {
            if !has_error(|r| head::validate(data, r)) {
                assert!(Head::new(data).is_ok());
            }
        }
        1 => {
            if !has_error(|r| maxp::validate(data, width, r)) {
                assert!(Maxp::new(data, width).is_ok());
            }
        }
        2 => {
            if !has_error(|r| hhea::validate(data, width, r)) {
                assert!(Hhea::new(data, width).is_ok());
            }
        }
        _ => {
            let metrics = u32::from(u16::from_be_bytes([counts[0], counts[1]]));
            let glyphs = u32::from(u16::from_be_bytes([counts[2], counts[3]]));
            let error = has_error(|r| hmtx::validate(data, metrics, glyphs, r));
            match Hmtx::new(data, metrics, glyphs) {
                Err(_) => assert!(error, "Hmtx::new failed without an Error"),
                Ok(h) => {
                    for g in 0..glyphs.saturating_add(2) {
                        let a = h.advance(GlyphId(g));
                        let l = h.left_side_bearing(GlyphId(g));
                        if !error && g < glyphs {
                            assert!(a.is_some() && l.is_some(), "in-range read is None");
                        }
                    }
                }
            }
        }
    }
}

/// A whole font file: directory, collection and every table.
pub fn check_font(data: &[u8]) {
    match FontFile::new(data) {
        Ok(FontFile::Sfnt(s)) => check_sfnt(&s),
        Ok(FontFile::Collection(c)) => {
            validate::collection(&c, &mut |_| {});
            for i in 0..c.num_fonts().min(64) {
                if let Ok(s) = c.font(i) {
                    check_sfnt(&s);
                }
            }
        }
        Ok(FontFile::Dfont(d)) => {
            for i in 0..d.num_fonts().min(64) {
                if let Ok(s) = d.font(i) { check_sfnt(&s); }
            }
        }
        Err(_) => {}
    }
}

fn check_sfnt(s: &Sfnt<'_>) {
    validate::sfnt(s, &mut |_| {});
    for r in s.records() {
        let _ = r.data(s.file());
    }
}

/// A standalone packed gvar decoder. The prefix selects the table format
/// and a bounded point count; remaining bytes are an arbitrary table.
pub fn check_gvar(input: &[u8]) {
    let Some((prefix, rest)) = input.split_first_chunk::<3>() else { return };
    let tag = if prefix[0] & 1 == 0 { gvar::TAG } else { gvar::GVAR_TAG };
    let points = usize::from(u16::from_be_bytes([prefix[1], prefix[2]])).min(4096);
    let data = if prefix[0] & 0x80 != 0 {
        let payload_len = 16 + points.clamp(4, 64) * 5;
        let Some(data) = rest.get(payload_len..) else { return };
        data
    } else {
        rest
    };
    gvar::validate_with_points(data, tag, None, None, |_| Some(points), &mut |_| {});
    if let Ok(table) = Gvar::new(data, tag) {
        let glyph = u32::from(prefix[0] >> 3);
        let coordinate = if prefix[0] & 4 == 0 { 0x4000 } else { -0x4000 };
        check_gvar_budget(
            &table, glyph, points.clamp(4, 64), coordinate, prefix[0] & 2 != 0,
        );
        for glyph in 0..table.glyph_count().min(32) {
            if let Some(glyph_data) = table.glyph_data(glyph) {
                let shared = glyph_data.shared_points();
                for tuple in glyph_data.tuples().take(32) {
                    if let Some(tuple_data) = tuple {
                        if let Some((x, y)) = tuple_data.deltas(points, shared) {
                            for delta in x.iter() { let _ = delta; }
                            for delta in y.iter() { let _ = delta; }
                        }
                    }
                }
            }
        }
    }
    if prefix[0] & 0x80 != 0 {
        let _ = run_gvar_ft(input);
    }
}

type FtGvarApplyResult = (
    Result<bool, sofel_font::var::gvar::GvarError>,
    Vec<sofel_font::var::gvar::Point<i32>>,
);

/// Extended gvar corpus format: eight 16-bit axis coordinates, up to 64
/// arbitrary five-byte points, then the gvar table. Exercise both
/// arithmetic paths with the same points and a bounded budget.
fn run_gvar_ft(input: &[u8]) -> Option<FtGvarApplyResult> {
    use sofel_font::var::gvar::{FtScratch, HbScratch, Point, apply_ft, apply_hb};

    let (prefix, rest) = input.split_first_chunk::<3>()?;
    if prefix[0] & 0x80 == 0 {
        return None;
    }
    let count = usize::from(u16::from_be_bytes([prefix[1], prefix[2]])).clamp(4, 64);
    let (axis_bytes, rest) = rest.split_first_chunk::<16>()?;
    let (point_bytes, data) = rest.split_at_checked(count * 5)?;
    let tag = if prefix[0] & 1 == 0 {
        gvar::TAG
    } else {
        gvar::GVAR_TAG
    };
    let table = Gvar::new(data, tag).ok()?;
    let glyph = u32::from((prefix[0] >> 3) & 0x0f);
    let glyph_data = table.glyph_data(glyph)?;
    if table.axis_count() > 8 || glyph_data.tuple_count() > 16 {
        return None;
    }
    let axis_values: Vec<i16> = axis_bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|bytes| i16::from_be_bytes([bytes[0], bytes[1]]))
        .collect();
    let ft_coords: Vec<i32> = axis_values
        .iter()
        .take(usize::from(table.axis_count()))
        .map(|&coord| i32::from(coord) << 2)
        .collect();
    let hb_coords: Vec<i32> = axis_values
        .iter()
        .take(usize::from(table.axis_count()))
        .map(|&coord| i32::from(coord))
        .collect();
    let mut points: Vec<Point<i32>> = point_bytes
        .as_chunks::<5>()
        .0
        .iter()
        .map(|bytes| Point {
            x: i32::from(i16::from_be_bytes([bytes[0], bytes[1]])) << 16,
            y: i32::from(i16::from_be_bytes([bytes[2], bytes[3]])) << 16,
            end: bytes[4] & 1 != 0,
        })
        .collect();
    let initial = points.clone();
    let result = apply_ft(
        &table,
        glyph,
        &ft_coords,
        &[],
        &mut points,
        &mut FtScratch::default(),
    );
    if result.is_err() {
        assert_eq!(points, initial, "failed FT gvar application changed points");
    }
    let mut hb_points: Vec<Point<f32>> = initial
        .iter()
        .map(|p| Point {
            x: p.x as f32 / 65536.0,
            y: p.y as f32 / 65536.0,
            end: p.end,
        })
        .collect();
    let mut budget = i64::from(glyph_data.tuple_count()) * count as i64;
    let _ = apply_hb(
        &table,
        glyph,
        &hb_coords,
        &[],
        &mut hb_points,
        &mut HbScratch::default(),
        false,
        &mut budget,
    );
    Some((result, points))
}

/// Replay a successful application at its exact cost and one unit below it.
/// Bound the work per input, including the axis and tuple scans.
fn check_gvar_budget(
    table: &Gvar<'_>,
    glyph: u32,
    count: usize,
    coordinate: i32,
    phantom_only: bool,
) -> Option<i64> {
    use sofel_font::var::gvar::{GvarError, HbScratch, Point, apply_hb};

    let glyph_data = table.glyph_data(glyph)?;
    if table.axis_count() > 8 || glyph_data.tuple_count() > 16 {
        return None;
    }
    let coords = vec![coordinate; usize::from(table.axis_count())];
    let initial = vec![
        Point {
            x: 1.0,
            y: -2.0,
            end: false
        };
        count
    ];
    let mut scratch = HbScratch::default();
    let mut run = |limit| {
        let mut points = initial.clone();
        let mut remaining = limit;
        let result = apply_hb(
            table,
            glyph,
            &coords,
            &[],
            &mut points,
            &mut scratch,
            phantom_only,
            &mut remaining,
        );
        if result.is_err() {
            assert_eq!(points, initial);
        }
        (result, points, remaining)
    };
    let upper_bound = i64::from(glyph_data.tuple_count()) * count as i64;
    let (result, expected, remaining) = run(upper_bound);
    assert_ne!(result, Err(GvarError::BudgetExceeded));
    result.ok()?;
    let cost = upper_bound - remaining;
    assert_eq!(run(cost), (result, expected, 0));
    if cost > 0 {
        assert_eq!(run(cost - 1).0, Err(GvarError::BudgetExceeded));
    }
    Some(cost)
}

/// Arbitrary ItemVariationStore bytes in HVAR. Compare a location's cached
/// scalars with the same coordinates evaluated against a copied font.
/// The two-byte prefix is a signed 2.14 coordinate; the store is bounded so
/// one fuzz case cannot allocate unbounded region or delta arrays.
pub fn check_variation_store(input: &[u8]) {
    let Some((coordinate, rest)) = input.split_first_chunk::<2>() else {
        return;
    };
    let store = &rest[..rest.len().min(4096)];
    let mut hvar = vec![0, 1, 0, 0, 0, 0, 0, 20];
    hvar.extend_from_slice(&[0; 12]);
    hvar.extend_from_slice(store);
    let mut tables = vec![
        (*b"HVAR", hvar),
        (*b"fvar", fvar_one_axis()),
        (*b"head", head_table()),
        (*b"maxp", vec![0, 1, 0, 0, 0, 0, 0, 1]),
    ];
    tables.sort();
    let file = sfnt_otto(&tables);
    let Ok(font) = sofel_font::Font::new(&file, 0) else {
        return;
    };
    let coord = i32::from(i16::from_be_bytes(*coordinate)).clamp(-0x4000, 0x4000);
    let location = sofel_font::var::Location::from_normalized_2_14(&font, &[coord]);
    let copy = file.clone();
    let Ok(other) = sofel_font::Font::new(&copy, 0) else {
        return;
    };
    let cached = font.instance(&location);
    let live = other.instance(&location);
    for (outer, inner) in variation_rows(store, u16::from_be_bytes(*coordinate)) {
        let h = cached.item_delta::<sofel_font::var::HbF32>(
            sofel_font::var::StoreKind::Hvar,
            outer,
            inner,
        );
        let h_live = live.item_delta::<sofel_font::var::HbF32>(
            sofel_font::var::StoreKind::Hvar,
            outer,
            inner,
        );
        assert_eq!(h.map(f32::to_bits), h_live.map(f32::to_bits));
        let f = cached.item_delta::<sofel_font::var::Ft>(
            sofel_font::var::StoreKind::Hvar,
            outer,
            inner,
        );
        let f_live = live.item_delta::<sofel_font::var::Ft>(
            sofel_font::var::StoreKind::Hvar,
            outer,
            inner,
        );
        assert_eq!(f, f_live);
    }
}

fn variation_rows(store: &[u8], seed: u16) -> Vec<(u16, u16)> {
    // Compare every declared row in small stores. Larger stores use at most
    // 256 disjoint strata, leaving room for out-of-range boundary probes.
    const MAX_VALID_ROWS: usize = 256;
    let Ok(store) = ItemVariationStore::new(store) else {
        return vec![(0, 0), (u16::MAX, u16::MAX)];
    };
    let data: Vec<_> = (0..store.data_count())
        .filter_map(|outer| {
            store
                .item_data(outer)
                .filter(|item| item.item_count != 0)
                .map(|item| (outer, item.item_count))
        })
        .collect();
    let total: u64 = data.iter().map(|(_, count)| u64::from(*count)).sum();
    let first_is_outer_zero = data.first().is_some_and(|&(outer, _)| outer == 0);
    let mut rows = Vec::new();
    if total <= MAX_VALID_ROWS as u64 {
        for &(outer, count) in &data {
            rows.extend((0..count).map(|inner| (outer, inner)));
        }
    } else {
        let strata = if first_is_outer_zero {
            MAX_VALID_ROWS
        } else {
            MAX_VALID_ROWS - 1
        };
        let mut state = u64::from(seed) | 1;
        for slot in 0..strata {
            state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
            let start = slot as u64 * total / strata as u64;
            let end = (slot as u64 + 1) * total / strata as u64;
            let index = if slot == 0 {
                0
            } else if slot + 1 == strata {
                total - 1
            } else {
                start + state % (end - start)
            };
            let mut remaining = index;
            for &(outer, count) in &data {
                if remaining < u64::from(count) {
                    rows.push((outer, remaining as u16));
                    break;
                }
                remaining -= u64::from(count);
            }
        }
    }
    rows.push((0, 0));
    if let Some(&(outer, count)) = data.first() {
        rows.push((outer, count));
    }
    rows.push((store.data_count(), 0));
    rows.push((u16::MAX, u16::MAX));
    rows.sort_unstable();
    rows.dedup();
    if rows.len() > MAX_VALID_ROWS + 3 {
        // At exactly 256 valid rows, keep them all and omit this optional
        // probe when outer zero has no valid rows.
        rows.retain(|&row| row != (0, 0));
    }
    rows
}

#[cfg(test)]
mod variation_row_tests {
    use super::{check_variation_store, variation_rows};

    fn store(outer_count: u16, item_count: u16) -> Vec<u8> {
        let regions_at = 8 + usize::from(outer_count) * 4;
        let data_at = regions_at + 10;
        let mut data = Vec::new();
        data.extend_from_slice(&1u16.to_be_bytes());
        data.extend_from_slice(&u32::try_from(regions_at).unwrap().to_be_bytes());
        data.extend_from_slice(&outer_count.to_be_bytes());
        for _ in 0..outer_count {
            data.extend_from_slice(&u32::try_from(data_at).unwrap().to_be_bytes());
        }
        data.extend_from_slice(&[0, 1, 0, 1, 0, 0, 0x40, 0, 0x40, 0]);
        data.extend_from_slice(&item_count.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend_from_slice(&1u16.to_be_bytes());
        data.extend_from_slice(&0u16.to_be_bytes());
        data.extend(std::iter::repeat_n(1u8, usize::from(item_count).min(300)));
        data
    }

    #[test]
    fn adr0029_fuzz_checks_all_moderate_rows_beyond_old_prefix() {
        let store = store(5, 9);
        let rows = variation_rows(&store, 0x5eed);
        for outer in 0..5 {
            for inner in 0..9 {
                assert!(rows.contains(&(outer, inner)), "missing ({outer}, {inner})");
            }
        }
        assert_eq!(rows.len(), 48);
        let mut input = 0x5eedu16.to_be_bytes().to_vec();
        input.extend_from_slice(&store);
        check_variation_store(&input);
    }

    #[test]
    fn adr0030_fuzz_large_declared_rows_are_bounded_and_reach_edges() {
        let store = store(1, u16::MAX);
        let rows = variation_rows(&store, 0x5eed);
        assert_eq!(rows.len(), 259);
        assert_eq!(rows, variation_rows(&store, 0x5eed));
        assert_ne!(rows, variation_rows(&store, 0x5eee));
        assert!(rows.contains(&(0, 0)));
        assert!(rows.contains(&(0, u16::MAX - 1)));
        assert!(rows.contains(&(0, u16::MAX)));
        assert!(rows.contains(&(u16::MAX, u16::MAX)));
        assert!(rows.iter().any(|&(outer, inner)| outer == 0 && inner > 8));
        let mut input = 0x5eedu16.to_be_bytes().to_vec();
        input.extend_from_slice(&store);
        check_variation_store(&input);
    }

    #[test]
    fn adr0030_fuzz_row_limit_exact_and_one_over() {
        let exact = variation_rows(&store(4, 64), 0x5eed);
        assert_eq!(exact.len(), 259);
        assert!(exact.contains(&(3, 63)));
        let over = variation_rows(&store(1, 257), 0x5eed);
        assert_eq!(over.len(), 259);
        assert!(over.contains(&(0, 256)));
    }

    #[test]
    fn adr0030_fuzz_empty_first_outer_keeps_limit() {
        for count in [256, u16::MAX] {
            let mut store = store(2, count);
            let first_at = 8 + 2 * 4 + 10;
            store.splice(first_at..first_at, [0, 0, 0, 0, 0, 0]);
            store[12..16].copy_from_slice(&u32::try_from(first_at + 6).unwrap().to_be_bytes());
            let rows = variation_rows(&store, 0x5eed);
            assert_eq!(rows.len(), 259, "itemCount={count}");
            assert!(rows.contains(&(1, 0)));
            assert!(rows.contains(&(1, count - 1)));
            if count == 256 {
                assert!((0..count).all(|inner| rows.contains(&(1, inner))));
                assert!(!rows.contains(&(0, 0)));
            } else {
                assert!(rows.contains(&(0, 0)));
            }
        }
    }
}

/// A standalone FeatureVariations condition-tree reader and validator.
pub fn check_feature_variations(data: &[u8]) {
    feature_variations::validate(data, Tag::new(b"GSUB"), 0, None, Some(32), Some(32), None, &mut |_| {});
    if let Ok(table) = FeatureVariations::new(data) {
        for i in 0..table.len().min(32) {
            if let Some(record) = table.record(i) {
                if let Ok(Some(set)) = record.conditions() {
                    for j in 0..set.len().min(32) {
                        if let Ok(Some(condition)) = set.condition(j) {
                            let _ = condition.axis_range();
                            let _ = condition.value();
                            for k in 0..condition.children_len().unwrap_or(0).min(32) {
                                let _ = condition.child(k);
                            }
                        }
                    }
                }
            }
        }
        for i in 0..table.lookup_record_count().min(32) {
            if let Some(record) = table.lookup_record(i) {
                let _ = record.feature_index();
                if let Ok(Some(lookups)) = record.feature_lookups() {
                    let _ = lookups.flags();
                    for j in 0..lookups.len().min(32) {
                        if let Some(condition) = lookups.record(j) {
                            let _ = condition.condition();
                            if let Ok(Some(indices)) = condition.lookup_indices() {
                                for k in 0..indices.len().min(32) {
                                    let _ = indices.get(k);
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

/// A whole font file: every glyph's outline (up to 256 glyphs), unscaled
/// and at 16 pixels (ADR 0011), and its rendering at 16 pixels with and
/// without 4x4 supersampling (ADR 0012), its stroke and its rendering
/// through `sofel_glyph_render::render` (root ADR 0177). Must not panic.
pub fn check_outline(data: &[u8]) {
    let Ok(font) = sofel_font::Font::new(data, 0) else { return };
    check_font_queries(&font);
    draw_all(&font);
}

/// Every glyph's outline through `Outlines` (glyf, CFF and CFF2), and
/// its rendering.
fn draw_all(font: &sofel_font::Font<'_>) {
    let outlines = sofel_outline::Outlines::new(font.default_instance());
    let mut scratch = sofel_outline::Scratch::default();
    let mut raster = sofel_raster::Rasterizer::with_band_cells(512);
    let scales = [sofel_outline::Scale::Unscaled, sofel_outline::Scale::pixels(font, 16, 16)];
    for g in 0..font.num_glyphs().max(outlines.cff().map_or(0, |c| c.num_glyphs())).min(256) {
        for scale in scales {
            let mut n = 0usize;
            let _ = outlines.draw(
                GlyphId(g),
                scale,
                &mut scratch,
                &mut sofel_geom::FnPen(|_| n = n.wrapping_add(1)),
            );
        }
        for overlap in [false, true] {
            raster.clear();
            if outlines.draw(GlyphId(g), scales[1], &mut scratch, &mut raster).is_ok() {
                let options = sofel_raster::RenderOptions {
                    fill: sofel_raster::FillRule::NonZero,
                    overlap,
                    ppem: Some((16, 16)),
                };
                let _ = raster.render(options);
            }
        }
        // Root ADR 0177: the stroker on the loaded outline, and the
        // gray rendering of sofel-glyph-render.
        if outlines.load(GlyphId(g), scales[1], &mut scratch).is_ok() {
            for (join, border) in [
                (sofel_outline::StrokeJoin::Round, sofel_outline::StrokeBorder::Full),
                (sofel_outline::StrokeJoin::MiterVariable, sofel_outline::StrokeBorder::Outer),
                (sofel_outline::StrokeJoin::Bevel, sofel_outline::StrokeBorder::Inner),
            ] {
                let style = sofel_outline::StrokeStyle {
                    radius: 64,
                    join,
                    miter_limit: sofel_geom::Fixed(4 << 16),
                };
                let mut n = 0usize;
                let _ = scratch.stroke(
                    style,
                    border,
                    &mut sofel_geom::FnPen(|_| n = n.wrapping_add(1)),
                );
            }
        }
        let _ = sofel_glyph_render::render(&outlines, GlyphId(g), 16, &mut scratch, &mut raster);
    }
}

/// An OS/2 table: every field reader (ADR 0016).
pub fn check_os2(data: &[u8]) {
    let error = has_error(|r| os2::validate(data, r));
    match Os2::new(data) {
        Err(_) => assert!(error, "Os2::new failed without an Error"),
        Ok(o) => {
            let _ = (o.version(), o.fs_type(), o.fs_selection(), o.panose(), o.ul_unicode_range());
            let _ = (o.ach_vend_id(), o.s_typo_ascender(), o.us_win_descent(), o.ul_code_page_range());
            let _ = (o.sx_height(), o.s_cap_height(), o.us_max_context(), o.us_upper_optical_point_size());
        }
    }
}

/// A name table: every record and language tag string (ADR 0016).
pub fn check_name(data: &[u8]) {
    let error = has_error(|r| name::validate(data, r));
    match Name::new(data) {
        Err(_) => assert!(error, "Name::new failed without an Error"),
        Ok(n) => {
            for r in n.records() {
                let s = n.string(&r);
                assert!(error || s.is_some(), "a string is out of range without an Error");
            }
            for i in 0..usize::from(n.lang_tag_count()) {
                if let Some(t) = n.lang_tag(i) {
                    let s = n.lang_tag_string(&t);
                    assert!(error || s.is_some(), "a language tag is out of range without an Error");
                }
            }
        }
    }
}

/// A post table: every glyph's name index and the stored names (ADR 0016).
pub fn check_post(data: &[u8]) {
    let error = has_error(|r| post::validate(data, r));
    match Post::new(data) {
        Err(_) => assert!(error, "Post::new failed without an Error"),
        Ok(p) => {
            let stored = p.names().take(70_000).count();
            for g in 0..u32::from(p.num_glyphs().unwrap_or(0)) {
                if let Some(i) = p.glyph_name_index(GlyphId(g)) {
                    assert!(error || i < 258 || usize::from(i - 258) < stored, "a name index is out of range without an Error");
                }
                let _ = (p.v25_offset(GlyphId(g)), p.v4_code(GlyphId(g)));
            }
        }
    }
}

/// The first two bytes give numGlyphs; the rest is a VORG table (ADR 0016).
pub fn check_vorg(input: &[u8]) {
    let Some((n, data)) = input.split_first_chunk::<2>() else { return };
    let num_glyphs = u32::from(u16::from_be_bytes(*n));
    let error = has_error(|r| vorg::validate(data, Some(num_glyphs), r));
    match Vorg::new(data) {
        Err(_) => assert!(error, "Vorg::new failed without an Error"),
        Ok(v) => {
            for i in 0..v.num_records().min(100_000) {
                if let Some((g, y)) = v.record(i) {
                    assert!(error || v.lookup(g) == Some(y), "a record is not found without an Error");
                }
            }
            for g in 0..num_glyphs.min(1000) {
                let _ = v.y_origin(GlyphId(g));
            }
        }
    }
}

/// A BASE table (ADR 0017): without an `Error`, every offset can be
/// followed.
pub fn check_base(data: &[u8]) {
    use sofel_read::base::{Base, BaseCoord, MinMax};
    use sofel_read::ReadError;
    fn coord(c: Result<Option<BaseCoord<'_>>, ReadError>) -> bool {
        match c {
            Err(_) => false,
            Ok(None) => true,
            Ok(Some(c)) => {
                let _ = (c.coordinate(), c.reference_glyph(), c.coord_point());
                c.device().map(|d| d.map(|d| d.variation_index())).is_ok()
            }
        }
    }
    fn min_max(m: Result<Option<MinMax<'_>>, ReadError>) -> bool {
        match m {
            Err(_) => false,
            Ok(None) => true,
            Ok(Some(m)) => {
                coord(m.min_coord())
                    && coord(m.max_coord())
                    && (0..m.num_features().min(1000))
                        .all(|i| coord(m.feature_min_coord(i)) && coord(m.feature_max_coord(i)))
            }
        }
    }
    let error = has_error(|r| base::validate(data, r));
    let Ok(b) = Base::new(data) else {
        assert!(error, "Base::new failed without an Error");
        return;
    };
    let walks = [b.horiz_axis(), b.vert_axis()].into_iter().all(|a| {
        let Ok(a) = a else { return false };
        let Some(a) = a else { return true };
        let Ok(tags) = a.base_tag_list() else { return false };
        if let Some(t) = tags {
            let _ = t.find(sofel_read::Tag::new(b"romn"));
        }
        let Ok(list) = a.base_script_list() else { return false };
        let Some(list) = list else { return true };
        let _ = list.find(sofel_read::Tag::new(b"latn"));
        (0..list.len().min(1000)).all(|i| match list.script(i) {
            Err(_) => false,
            Ok(None) => true,
            Ok(Some(s)) => {
                let values = match s.base_values() {
                    Err(_) => false,
                    Ok(None) => true,
                    Ok(Some(v)) => (0..v.len().min(1000)).all(|i| coord(v.coord(i))),
                };
                let _ = s.find_lang_sys(sofel_read::Tag::new(b"ENG "));
                values
                    && min_max(s.default_min_max())
                    && (0..s.num_lang_sys().min(1000)).all(|i| min_max(s.lang_sys_min_max(i)))
            }
        })
    });
    assert!(error || walks, "an offset cannot be followed without an Error");
}

/// The first two bytes give numGlyphs (0 means none); the rest is a MATH table.
pub fn check_math(input: &[u8]) {
    use sofel_read::math::{self, Corner, Math, MathValue};
    use sofel_read::ReadError;
    fn ok<T>(r: Result<Option<T>, ReadError>, f: impl FnOnce(T) -> bool) -> bool {
        match r {
            Err(_) => false,
            Ok(None) => true,
            Ok(Some(t)) => f(t),
        }
    }
    fn device(v: Option<MathValue<'_>>) -> bool {
        v.is_some_and(|v| v.device().is_ok())
    }
    let Some((n, data)) = input.split_first_chunk::<2>() else { return };
    let n = u32::from(u16::from_be_bytes(*n));
    let error = has_error(|r| math::validate(data, (n != 0).then_some(n), r));
    let Ok(m) = Math::new(data) else {
        assert!(error, "Math::new failed without an Error");
        return;
    };
    let constants = ok(m.constants(), |c| {
        let _ = (c.script_percent_scale_down(), c.radical_degree_bottom_raise_percent());
        (0..math::NUM_CONSTANT_VALUES).all(|i| device(c.value(i)))
    });
    let info = ok(m.glyph_info(), |gi| {
        let table = |t| {
            ok(t, |t: math::MathValueTable<'_>| {
                let _ = t.get(GlyphId(3));
                t.coverage().is_ok() && (0..t.len().min(1000)).all(|i| device(t.value(i)))
            })
        };
        table(gi.italics_correction())
            && table(gi.top_accent_attachment())
            && gi.extended_shape_coverage().is_ok()
            && ok(gi.kern_info(), |k| {
                k.coverage().is_ok()
                    && (0..k.len().min(1000)).all(|i| {
                        [Corner::TopRight, Corner::TopLeft, Corner::BottomRight, Corner::BottomLeft]
                            .into_iter()
                            .all(|c| {
                                ok(k.kern(i, c), |k| {
                                    (0..k.height_count().min(1000)).all(|j| device(k.correction_height(j)))
                                        && (0..=k.height_count().min(1000)).all(|j| device(k.kern_value(j)))
                                })
                            })
                    })
            })
    });
    let variants = ok(m.variants(), |v| {
        let construction = |c| {
            ok(c, |c: math::MathGlyphConstruction<'_>| {
                (0..c.num_variants().min(1000)).all(|i| c.variant(i).is_some())
                    && ok(c.glyph_assembly(), |a| {
                        a.italics_correction().device().is_ok()
                            && (0..a.num_parts().min(1000)).all(|i| a.part(i).is_some())
                    })
            })
        };
        let _ = v.min_connector_overlap();
        v.vert_coverage().is_ok()
            && v.horiz_coverage().is_ok()
            && (0..v.vert_glyph_count().min(1000)).all(|i| construction(v.vert_construction(i)))
            && (0..v.horiz_glyph_count().min(1000)).all(|i| construction(v.horiz_construction(i)))
    });
    assert!(error || (constants && info && variants), "a read failed without an Error");
}

/// The queries of ADR 0016 on a whole font: must not panic.
fn check_font_queries(font: &sofel_font::Font<'_>) {
    let scales = [sofel_font::HbScale::unscaled(font), sofel_font::HbScale::for_font(font, 768, -1536)];
    let boxes = |g| font.default_instance().glyf_extents(g);
    for s in scales {
        let _ = (s.h_extents(font), s.v_extents(font));
        for t in sofel_font::MetricsTag::ALL {
            let _ = s.metrics_position(font, t);
            let _ = s.metrics_position_with_fallback(font, t, boxes);
        }
        for g in 0..font.num_glyphs().min(64).saturating_add(2) {
            let g = GlyphId(g);
            let _ = (s.v_advance(font, g), s.v_origin(font, g, boxes), s.glyf_extents(font, g));
        }
        // ADR 0017.
        for d in [sofel_font::Direction::Horizontal, sofel_font::Direction::Vertical] {
            for script in [b"latn", b"DFLT", b"deva", b"dev2", b"hani"] {
                let script = sofel_read::Tag::new(script);
                for t in sofel_font::baseline::ALL {
                    let _ = s.baseline(font, t, d, script);
                    let _ = s.baseline_with_fallback(font, t, d, script, boxes);
                }
                let _ = s.layout_font_extents(font, d, script, sofel_read::Tag::new(b"dflt"));
            }
        }
    }
    let _ = (font.fs_type(), font.default_instance().ft_face_metrics());
    let mut out = [0u8; 64];
    let _ = font.postscript_name(&mut out);
    for e in font.names().take(64) {
        let mut lang = [0u8; 64];
        let n = e.language.write(&mut lang);
        let _ = font.name_utf8(e.name_id, lang.get(..n), &mut out);
        let _ = font.name_utf16(e.name_id, None, &mut [0u16; 8]);
        let _ = font.name_utf32(e.name_id, Some(b"en-US"), &mut [0u32; 2]);
    }
    for i in 0..font.sfnt_name_count().min(64) {
        let _ = font.sfnt_name(i);
    }
    let mut buf = vec![0u32; font.glyph_names_len().min(1 << 20)];
    let names = font.glyph_names(&mut buf);
    for g in 0..font.num_glyphs().min(64) {
        let g = GlyphId(g);
        let _ = (
            font.glyph_name(g),
            font.ft_glyph_name(g),
            font.default_instance().ft_v_advance(g),
        );
        if let (Some(n), Some(idx)) = (font.glyph_name(g), names.as_ref()) {
            let _ = idx.glyph_from_name(n);
            let _ = idx.ft_glyph_from_name(n);
        }
    }
}

/// A CFF or CFF2 table (ADR 0021): the first byte chooses `CFF ` or
/// `CFF2` (bit 0) and whether the font has a one-axis `fvar` (bit 1);
/// the rest is the table. `Cff::new`, every glyph through `Outlines`, the
/// CID queries, the names and the font information must not panic, and a
/// table without an `Error` (and without an FDSelect of format 4) opens.
/// The interval check of glyphs that run `random` (ADR 0082): it ends
/// for every input (its work is bounded by 100,000 numbers and operators
/// and 16 waiting branches), reports at most one diagnostic per glyph,
/// only for CFF, and reports the same on every run.
fn check_cff_random(table: &[u8], flags: u8, num_glyphs: Option<u32>, seen: &[Diagnostic]) {
    let glyph = |d: &Diagnostic| {
        let mut g = None;
        d.kind.details(&mut |k, v| {
            if k == "glyph" {
                g = Some(v);
            }
        });
        g
    };
    let random: Vec<&Diagnostic> = seen
        .iter()
        .filter(|d| d.kind.id().starts_with("cff_random_"))
        .collect();
    if flags & 1 != 0 {
        assert!(random.is_empty(), "CFF2 has no random: {random:?}");
        return;
    }
    for (i, a) in random.iter().enumerate() {
        for b in &random[i + 1..] {
            assert_ne!(glyph(a), glyph(b), "two interval findings for one glyph");
        }
    }
    let mut again = Vec::new();
    sofel_read::cff::validate(table, num_glyphs, &mut |d| again.push(d));
    assert_eq!(again, seen, "the diagnostics differ between two runs");
}

pub fn check_cff(input: &[u8]) {
    let Some((&flags, table)) = input.split_first() else { return };
    let tag: &[u8; 4] = if flags & 1 == 0 { b"CFF " } else { b"CFF2" };
    let mut tables: Vec<([u8; 4], Vec<u8>)> = vec![
        (*b"head", head_table()),
        (*b"maxp", vec![0, 0, 0x50, 0, 0, 16]),
        (*tag, table.to_vec()),
    ];
    if flags & 2 != 0 {
        tables.push((*b"fvar", fvar_one_axis()));
    }
    tables.sort();
    let file = sfnt_otto(&tables);
    let Ok(font) = sofel_font::Font::new(&file, 0) else { return };
    let num_glyphs = Some(16);
    let mut error = false;
    let mut format4 = false;
    let mut report = |d: Diagnostic| {
        error |= d.severity == Severity::Error;
        format4 |= d.kind.id() == "fd_select_format4";
    };
    let mut seen = Vec::new();
    let mut collect = |d: Diagnostic| {
        report(d);
        seen.push(d);
    };
    if flags & 1 == 0 {
        sofel_read::cff::validate(table, num_glyphs, &mut collect);
    } else {
        sofel_read::cff::validate2(table, num_glyphs, (flags & 2 != 0).then_some(1), &mut collect);
    }
    check_cff_random(table, flags, num_glyphs, &seen);
    let cff = sofel_font::Cff::new(&font);
    if !error && !format4 {
        assert!(cff.is_ok(), "no Error, but Cff::new fails: {cff:?}");
    }
    if let Ok(c) = cff {
        let _ = c.is_cid_keyed();
        let _ = c.ros();
        let _ = c.ps_font_info();
        let _ = c.ps_fs_type();
        let _ = c.ft_glyph_from_name(b"A");
        let mut index = vec![0u32; c.num_glyphs().min(4096) as usize];
        let built = c.build_name_index(&mut index).map(<[u32]>::to_vec);
        for g in 0..c.num_glyphs().min(256) {
            let _ = c.cid(GlyphId(g));
            let _ = c.charset_name(GlyphId(g));
            let _ = c.ft_glyph_name(GlyphId(g));
        }
        if let Some(idx) = built {
            let _ = c.glyph_from_name(&idx, b".notdef");
        }
        // The charset index (ADR 0025) gives the charset's own answers.
        if let Some(charset) = c.charset() {
            let mut starts = vec![0u32; charset.num_ranges()];
            let index = charset
                .index_into(&mut starts)
                .expect("num_ranges words suffice");
            // Charset::sid(g) is the g-th of Charset::sids; walking those
            // keeps the check linear.
            let n = charset.num_glyphs();
            let mut walked = 0u32;
            for (g, sid) in (0u32..).zip(charset.sids()) {
                assert_eq!(index.sid(g), Some(sid));
                walked = g + 1;
            }
            assert_eq!(walked, n);
            assert_eq!(index.sid(n), None);
            for g in [1, n / 2, n.saturating_sub(1)] {
                assert_eq!(index.sid(g), charset.sid(g));
            }
            for g in 0..c.num_glyphs().min(256) {
                let g = GlyphId(g);
                assert_eq!(c.cid_with(&index, g), c.cid(g));
                assert_eq!(c.ft_glyph_name_with(&index, g), c.ft_glyph_name(g));
            }
        }
    }
    draw_all(&font);
    if flags & 3 == 3 {
        for design in [0.0, 0.5, 1.0] {
            let location = sofel_font::var::Location::from_design(&font, &[design]);
            let instance = font.instance(&location);
            if let Ok(cff) = sofel_font::Cff::new(&font) {
                for vsindex in 0..4 {
                    let _ = instance.blend_scalars::<sofel_font::var::HbF64>(vsindex);
                    let _ = instance.blend_scalars::<sofel_font::var::Ft>(vsindex);
                }
                let weights = instance.ft_blend_weights(&cff);
                for fd in 0..cff.num_font_dicts().max(1).min(4) {
                    let _ = cff.private_dict_with_blend(fd, &weights);
                }
            }
            let outlines = sofel_outline::Outlines::new(instance);
            let mut scratch = sofel_outline::Scratch::default();
            for glyph in 0..font.num_glyphs().min(16) {
                let _ = outlines.draw(
                    GlyphId(glyph),
                    sofel_outline::Scale::Unscaled,
                    &mut scratch,
                    &mut sofel_geom::FnPen(|_| {}),
                );
            }
        }
    }
}

fn head_table() -> Vec<u8> {
    let mut h = vec![0u8; 54];
    h[0..4].copy_from_slice(&[0, 1, 0, 0]);
    h[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    h[18..20].copy_from_slice(&1000u16.to_be_bytes());
    h
}

fn fvar_one_axis() -> Vec<u8> {
    let mut fvar = vec![0, 1, 0, 0, 0, 16, 0, 2, 0, 1, 0, 20, 0, 0, 0, 8];
    fvar.extend_from_slice(b"wght");
    for value in [0i32, 0, 0x10000] {
        fvar.extend_from_slice(&value.to_be_bytes());
    }
    fvar.extend_from_slice(&[0, 0, 1, 0]);
    fvar
}

/// An `OTTO` sfnt of `tables` (sorted by tag).
fn sfnt_otto(tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let n = tables.len();
    let mut out = b"OTTO".to_vec();
    out.extend((n as u16).to_be_bytes());
    out.extend([0u8; 6]);
    let mut at = 12 + 16 * n;
    let mut data = Vec::new();
    for (tag, t) in tables {
        out.extend(tag);
        out.extend([0u8; 4]);
        out.extend((at as u32).to_be_bytes());
        out.extend((t.len() as u32).to_be_bytes());
        data.extend(t);
        while data.len() % 4 != 0 {
            data.push(0);
        }
        at = 12 + 16 * n + data.len();
    }
    out.extend(data);
    out
}

// ---- GDEF, GSUB and GPOS (ADR 0020) ----

mod layout {
    use sofel_read::layout::{
        ChainedSequenceContext, ClassDef, Coverage, CoverageArray, LayoutTable, Lookup,
        SequenceContext,
    };
    use sofel_read::{GlyphId, ReadError, Tag, gdef, gpos, gsub};

    const N: usize = 256;

    fn ok<T>(r: Result<Option<T>, ReadError>, f: impl FnOnce(T) -> bool) -> bool {
        match r {
            Err(_) => false,
            Ok(None) => true,
            Ok(Some(t)) => f(t),
        }
    }

    fn query_coverage(c: &Coverage<'_>) {
        for g in [0, 1, 2, 0xFFFF, 0x1_0000, u32::MAX] {
            let _ = c.get(GlyphId(g));
        }
        let _ = c.ranges().take(N).count();
    }

    fn query_class_def(c: &ClassDef<'_>) {
        for g in [0, 1, 2, 0xFFFF, 0x1_0000, u32::MAX] {
            let _ = c.get(GlyphId(g));
        }
    }

    fn coverages(a: &CoverageArray<'_>) -> bool {
        (0..a.len().min(N)).all(|i| {
            ok(a.get(i), |c| {
                query_coverage(&c);
                true
            })
        })
    }

    fn context(c: &SequenceContext<'_>) -> bool {
        match c {
            SequenceContext::Glyphs {
                coverage,
                rule_sets,
            } => {
                query_coverage(coverage);
                (0..rule_sets.len().min(N)).all(|i| {
                    ok(rule_sets.get(i), |s| {
                        (0..s.len().min(N)).all(|j| {
                            ok(s.get(j), |r| {
                                let _ = (r.input.iter().count(), r.lookups.iter().count());
                                true
                            })
                        })
                    })
                })
            }
            SequenceContext::Classes {
                coverage,
                class_def,
                rule_sets,
            } => {
                query_coverage(coverage);
                query_class_def(class_def);
                (0..rule_sets.len().min(N)).all(|i| {
                    ok(rule_sets.get(i), |s| {
                        (0..s.len().min(N)).all(|j| s.get(j).is_ok())
                    })
                })
            }
            SequenceContext::Coverages {
                coverages: a,
                lookups,
            } => {
                let _ = lookups.iter().count();
                coverages(a)
            }
        }
    }

    fn chain(c: &ChainedSequenceContext<'_>) -> bool {
        match c {
            ChainedSequenceContext::Glyphs { rule_sets, .. }
            | ChainedSequenceContext::Classes { rule_sets, .. } => {
                (0..rule_sets.len().min(N)).all(|i| {
                    ok(rule_sets.get(i), |s| {
                        (0..s.len().min(N)).all(|j| {
                            ok(s.get(j), |r| {
                                let _ = (r.backtrack.iter().count(), r.lookahead.iter().count());
                                true
                            })
                        })
                    })
                })
            }
            ChainedSequenceContext::Coverages {
                backtrack,
                input,
                lookahead,
                ..
            } => coverages(backtrack) && coverages(input) && coverages(lookahead),
        }
    }

    fn layout(data: &[u8], extension: u16, sub: impl Fn(&Lookup<'_>, usize) -> bool) -> bool {
        let Ok(t) = LayoutTable::new(data) else {
            return false;
        };
        let _ = t.feature_variations_offset();
        let scripts = ok(t.script_list(), |l| {
            let _ = l.find(Tag::new(b"latn"));
            (0..l.len().min(N)).all(|i| {
                ok(l.script(i), |s| {
                    let _ = s.find_lang_sys(Tag::new(b"JAN "));
                    s.default_lang_sys().is_ok()
                        && (0..s.num_lang_sys().min(N)).all(|j| s.lang_sys(j).is_ok())
                })
            })
        });
        let features = ok(t.feature_list(), |l| {
            (0..l.len().min(N)).all(|i| l.feature(i).is_ok())
        });
        let lookups = ok(t.lookup_list(), |l| {
            (0..l.len().min(N)).all(|i| {
                ok(l.lookup(i), |lk| {
                    let _ = (lk.mark_filtering_set(), lk.effective_type(extension));
                    lk.extension_types_agree(extension)
                        && (0..lk.num_subtables().min(N)).all(|j| {
                            // A null extension target has no subtable to walk,
                            // just like a null entry in the lookup offset array.
                            let null_target = lk.lookup_type() == extension
                                && matches!(lk.subtable_data(j), Some([0, 1, 0, ty, 0, 0, 0, 0, ..])
                                    if (1..=8).contains(ty) && u16::from(*ty) != extension);
                            lk.subtable_offset(j) == Some(0) || null_target || sub(&lk, j)
                        })
                })
            })
        });
        scripts && features && lookups
    }

    pub fn gsub_walks(data: &[u8]) -> bool {
        use gsub::SubstSubtable as S;
        layout(data, gsub::EXTENSION, |lk, j| match gsub::subtable(lk, j) {
            Err(_) => false,
            Ok(S::SingleDelta { coverage, .. }) => {
                query_coverage(&coverage);
                true
            }
            Ok(S::SingleList { substitutes, .. }) => substitutes.iter().take(N).count() <= N,
            Ok(
                S::Multiple { sequences: a, .. }
                | S::Alternate {
                    alternate_sets: a, ..
                },
            ) => (0..a.len().min(N)).all(|i| a.get(i).is_ok()),
            Ok(S::Ligature { ligature_sets, .. }) => (0..ligature_sets.len().min(N)).all(|i| {
                ok(ligature_sets.get(i), |s| {
                    (0..s.len().min(N)).all(|k| s.get(k).is_ok())
                })
            }),
            Ok(S::Context(c)) => context(&c),
            Ok(S::ChainContext(c)) => chain(&c),
            Ok(S::ReverseChainSingle {
                backtrack,
                lookahead,
                ..
            }) => coverages(&backtrack) && coverages(&lookahead),
        })
    }

    fn anchor(a: Result<Option<gpos::Anchor<'_>>, ReadError>) -> bool {
        if let Ok(Some(gpos::Anchor::Format3 {
            x_device: Some(d), ..
        })) = a
        {
            let _ = d.delta_pixels(12);
        }
        a.is_ok()
    }

    fn matrix(m: &gpos::AnchorMatrix<'_>) -> bool {
        (0..m.rows().min(N)).all(|r| (0..m.cols().min(64)).all(|c| anchor(m.get(r, c))))
    }

    fn marks(m: &gpos::MarkArray<'_>) -> bool {
        (0..m.len().min(N)).all(|i| m.get(i).is_some_and(|(_, a)| anchor(a)))
    }

    pub fn gpos_walks(data: &[u8]) -> bool {
        use gpos::PosSubtable as P;
        layout(data, gpos::EXTENSION, |lk, j| match gpos::subtable(lk, j) {
            Err(_) => false,
            Ok(P::Single { value, .. }) => {
                if let Some(d) = value.x_advance_device {
                    let _ = d.delta_pixels(9);
                }
                true
            }
            Ok(P::SingleArray { values, .. }) => {
                (0..values.len().min(N)).all(|i| values.get(i).is_some())
            }
            Ok(P::PairGlyphs { pair_sets, .. }) => (0..pair_sets.len().min(N)).all(|i| {
                ok(pair_sets.get(i), |s| {
                    let _ = s.find(GlyphId(1));
                    true
                })
            }),
            Ok(P::PairClasses {
                values, class_def1, ..
            }) => {
                query_class_def(&class_def1);
                let _ = values.get(1, 1);
                true
            }
            Ok(P::Cursive { entry_exits, .. }) => (0..entry_exits.len().min(N)).all(|i| {
                entry_exits
                    .get(i)
                    .is_some_and(|(a, b)| anchor(a) && anchor(b))
            }),
            Ok(
                P::MarkBase {
                    marks: m, bases: b, ..
                }
                | P::MarkMark {
                    marks: m,
                    mark2s: b,
                    ..
                },
            ) => marks(&m) && matrix(&b),
            Ok(P::MarkLig {
                marks: m,
                ligatures,
                ..
            }) => {
                marks(&m)
                    && (0..ligatures.len().min(N)).all(|i| ok(ligatures.get(i), |x| matrix(&x)))
            }
            Ok(P::Context(c)) => context(&c),
            Ok(P::ChainContext(c)) => chain(&c),
        })
    }

    pub fn gdef_walks(data: &[u8]) -> bool {
        let Ok(t) = gdef::Gdef::new(data) else {
            return false;
        };
        let _ = (
            t.item_var_store_offset(),
            gdef::is_blocklisted(data.len(), 0, 0),
        );
        ok(t.glyph_class_def(), |c| {
            query_class_def(&c);
            true
        }) && t.mark_attach_class_def().is_ok()
            && ok(t.attach_list(), |a| {
                let _ = a.points_of(GlyphId(1));
                a.coverage().is_ok() && (0..a.len().min(N)).all(|i| a.points(i).is_ok())
            })
            && ok(t.lig_caret_list(), |l| {
                l.coverage().is_ok()
                    && (0..l.len().min(N)).all(|i| {
                        ok(l.lig_glyph(i), |g| {
                            (0..g.len().min(N)).all(|k| g.caret(k).is_ok())
                        })
                    })
            })
            && ok(t.mark_glyph_sets(), |s| {
                let _ = s.covers(0, GlyphId(1));
                (0..s.len().min(N)).all(|i| s.coverage(i).is_ok())
            })
    }
}

/// A GDEF table: validator invariants and queries.
pub fn check_gdef(data: &[u8]) {
    let error = has_error(|r| sofel_read::gdef::validate(data, r));
    assert!(
        error || layout::gdef_walks(data),
        "a GDEF offset cannot be followed without an Error"
    );
}

/// The first two bytes give the number of GDEF mark glyph sets; the rest
/// is a GSUB table.
pub fn check_gsub(input: &[u8]) {
    let Some((n, data)) = input.split_first_chunk::<2>() else {
        return;
    };
    let sets = Some(u16::from_be_bytes(*n));
    let error = has_error(|r| sofel_read::gsub::validate(data, sets, r));
    assert!(
        error || layout::gsub_walks(data),
        "a GSUB offset cannot be followed without an Error"
    );
}

/// As [`check_gsub`], for GPOS.
pub fn check_gpos(input: &[u8]) {
    let Some((n, data)) = input.split_first_chunk::<2>() else {
        return;
    };
    let sets = Some(u16::from_be_bytes(*n));
    let error = has_error(|r| sofel_read::gpos::validate(data, sets, r));
    assert!(
        error || layout::gpos_walks(data),
        "a GPOS offset cannot be followed without an Error"
    );
}

/// Shaping (ADR 0020). The first two bytes give the length of the font
/// (big-endian); the third byte the direction (bits 0-1), the cluster
/// level (bits 2-3) and the buffer flags BOT, EOT and the two ways of
/// handling default-ignorables (bits 4-7); then the font; then UTF-8
/// text up to a 0 byte, and comma-separated feature strings after it.
/// Builds a plan and shapes: no panics, at most the buffer's length
/// limit of glyphs (`HB_BUFFER_MAX_LEN_FACTOR`, `HB_BUFFER_MAX_LEN_MIN`),
/// and monotone clusters at the monotone cluster levels. The operation
/// limit (`HB_BUFFER_MAX_OPS_*`) keeps every input within the fuzzer's
/// time limit.
pub fn check_shape(input: &[u8]) {
    use sofel_shape::{
        BufferFlags, ClusterLevel, Direction, Feature, MAX_LEN_FACTOR, MAX_LEN_MIN, Scale,
        SegmentProperties, ShapePlan, UnicodeBuffer,
    };
    let Some((&[a, b, settings], rest)) = input.split_first_chunk::<3>() else {
        return;
    };
    let n = usize::from(u16::from_be_bytes([a, b])).min(rest.len());
    let (font_data, rest) = rest.split_at(n);
    let Ok(font) = sofel_font::Font::for_shaping(font_data, 0) else { return };
    let (text, features) = match rest.iter().position(|&c| c == 0) {
        Some(i) => (&rest[..i], &rest[i + 1..]),
        None => (rest, &rest[rest.len()..]),
    };
    let direction = [Direction::Ltr, Direction::Rtl, Direction::Ttb, Direction::Btt]
        [usize::from(settings & 3)];
    let level = [
        ClusterLevel::MonotoneGraphemes,
        ClusterLevel::MonotoneCharacters,
        ClusterLevel::Characters,
        ClusterLevel::Graphemes,
    ][usize::from((settings >> 2) & 3)];
    let features: Vec<Feature> = features
        .split(|&c| c == b',')
        .filter_map(Feature::parse)
        .collect();
    let mut buffer = UnicodeBuffer::new();
    buffer.set_cluster_level(level);
    buffer.set_flags(BufferFlags(u32::from(settings >> 4)));
    buffer.push_utf8(text, 0, None);
    let len = buffer.len();
    let props = SegmentProperties {
        direction: Some(direction),
        ..SegmentProperties::default()
    }
    .guess(&buffer, None);
    // Exercise the selected FeatureVariations record and variable metrics.
    let fvar = font.table(Tag::new(b"fvar")).and_then(|data| sofel_read::fvar::Fvar::new(data).ok());
    let variations = fvar.and_then(|fvar| fvar.axes().next()).map(|axis| {
        let value = if settings & 0x80 == 0 { axis.min } else { axis.max };
        sofel_font::var::Variation { tag: axis.tag, value: value.0 as f32 / 65536.0 }
    });
    let vars: Vec<_> = variations.into_iter().collect();
    let location = sofel_font::var::Location::new(&font, None, &vars);
    let instance = font.instance(&location);
    let plan = ShapePlan::new(instance, props, &features);
    let boxes = sofel_outline::HbExtents::new(instance);
    let glyphs = sofel_shape::shape_with_extents(
        instance,
        &Scale::unscaled(&font),
        &plan,
        buffer,
        &|g| boxes.glyph_extents(g),
    );
    assert!(
        glyphs.len() <= len.saturating_mul(MAX_LEN_FACTOR).max(MAX_LEN_MIN),
        "{} glyphs from {len} characters",
        glyphs.len()
    );
    if matches!(
        level,
        ClusterLevel::MonotoneGraphemes | ClusterLevel::MonotoneCharacters
    ) {
        let clusters: Vec<u32> = glyphs.glyph_infos().iter().map(|g| g.cluster).collect();
        let monotone = if direction.is_backward() {
            clusters.windows(2).all(|w| w[0] >= w[1])
        } else {
            clusters.windows(2).all(|w| w[0] <= w[1])
        };
        assert!(monotone, "clusters not monotone: {clusters:?}");
    }
}

/// Reading serialized buffers (ADR 0020). The first byte picks the
/// format (bit 0: text or JSON) and the content (bit 1: glyphs or
/// characters); the rest is read. No panics, and what was read is
/// written and read back to the same glyphs (with their defined flags)
/// or characters.
pub fn check_deserialize(input: &[u8]) {
    use sofel_shape::{
        EmptyFont, GlyphFlags, SerializeFlags, SerializeFormat, deserialize_glyphs,
        deserialize_unicode, serialize_glyphs, serialize_unicode,
    };
    let Some((&mode, text)) = input.split_first() else {
        return;
    };
    let format = if mode & 1 == 0 {
        SerializeFormat::Text
    } else {
        SerializeFormat::Json
    };
    if mode & 2 == 0 {
        let (mut infos, mut positions) = (Vec::new(), Vec::new());
        let _ = deserialize_glyphs(text, format, &EmptyFont, &mut infos, &mut positions);
        for i in &mut infos {
            i.flags = GlyphFlags(i.flags.0 & GlyphFlags::DEFINED.0);
        }
        let mut out = Vec::new();
        serialize_glyphs(
            &infos,
            Some(&positions),
            &EmptyFont,
            format,
            SerializeFlags::GLYPH_FLAGS,
            &mut out,
        );
        let (mut again, mut again_positions) = (Vec::new(), Vec::new());
        if !infos.is_empty() {
            assert!(
                deserialize_glyphs(&out, format, &EmptyFont, &mut again, &mut again_positions)
                    .is_ok(),
                "cannot read back {:?}",
                String::from_utf8_lossy(&out)
            );
        }
        assert_eq!((infos, positions), (again, again_positions));
    } else {
        let (mut codepoints, mut clusters) = (Vec::new(), Vec::new());
        let _ = deserialize_unicode(text, format, &mut codepoints, &mut clusters);
        let mut out = Vec::new();
        serialize_unicode(&codepoints, &clusters, format, SerializeFlags::default(), &mut out);
        let (mut again, mut again_clusters) = (Vec::new(), Vec::new());
        if !codepoints.is_empty() {
            assert!(
                deserialize_unicode(&out, format, &mut again, &mut again_clusters).is_ok(),
                "cannot read back {:?}",
                String::from_utf8_lossy(&out)
            );
        }
        assert_eq!((codepoints, clusters), (again, again_clusters));
    }
}

/// Subsets a font with flags, a glyph set and whether to pin every axis
/// to its default taken from the first bytes (ADR 0022): no panic, and a successful output opens and has no
/// validator `Error` in the tables that differ from the source's.
///
/// The first six bytes are HarfBuzz's flags (bits 0-14 of the first two),
/// whether to pin every axis (bit 15), the first glyph (two bytes),
/// `PDF_REQUIRED_TABLES` (ADR 0173, the top bit of the fifth byte) with
/// the glyph count (its other seven bits), and the character count.
pub fn check_subset(data: &[u8]) {
    use sofel_subset::{Flags, Input, SetKind};
    let (Some(head), Some(font_data)) = (data.get(..6), data.get(6..)) else {
        return;
    };
    let Ok(font) = sofel_font::Font::new(font_data, 0) else {
        return;
    };
    let flags = u32::from(u16::from_be_bytes([head[0], head[1]]));
    let first = u32::from(u16::from_be_bytes([head[2], head[3]]));
    let pdf = if head[4] & 0x80 != 0 {
        Flags::PDF_REQUIRED_TABLES
    } else {
        Flags::DEFAULT
    };
    let count = u32::from(head[4] & 0x7F);
    let chars = u32::from(head[5]);
    let input = Input::new()
        .with_flags(Flags(flags & 0x7FFF) | pdf)
        .map_set(SetKind::Glyphs, |s| s.add_range(first, first.saturating_add(count)))
        .map_set(SetKind::Unicodes, |s| s.add_range(0x20, 0x20 + chars));
    // Bit 15 of the flags pins every axis to its default.
    let input = if flags & 0x8000 != 0 {
        input.with_all_axes_pinned_to_default(&font).unwrap_or(input)
    } else {
        input
    };
    // Root ADR 0206: the outlines and advances of the subset.
    let (out, compared) = subset_and_compare(&font, &input);
    if let Err(mismatch) = compared {
        panic!("{mismatch:?}");
    }
    let Ok(out) = out else {
        return;
    };
    let s = Sfnt::new(&out).expect("the subset is an sfnt");
    let src = font.sfnt();
    let mut errors = Vec::new();
    validate::sfnt(&s, &mut |d: Diagnostic| {
        if d.severity == Severity::Error && s.table(d.table) != src.table(d.table) {
            errors.push(d);
        }
    });
    assert!(errors.is_empty(), "{errors:?}");
}

/// Whether a round-trip check compared (root ADR 0206).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compared {
    /// The input is outside what the check compares.
    Skipped,
    /// The check compared and found no difference.
    Same,
}

/// A difference found by a round-trip check (root ADR 0206).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch(pub String);

/// The unscaled outline of a glyph (or its error) and its advance, at
/// the default instance.
pub type GlyphData = (Result<Vec<sofel_geom::Command>, String>, u32);

/// The outline and advance of `glyph` in `font` at the default instance.
pub fn glyph_data(font: &sofel_font::Font<'_>, glyph: u32) -> GlyphData {
    let instance = font.default_instance();
    let outlines = sofel_outline::Outlines::new(instance);
    let mut scratch = sofel_outline::Scratch::default();
    let mut commands = Vec::new();
    let outline = outlines
        .draw(
            GlyphId(glyph),
            sofel_outline::Scale::Unscaled,
            &mut scratch,
            &mut sofel_geom::FnPen(|c| commands.push(c)),
        )
        .map(|_| commands)
        .map_err(|e| format!("{e:?}"));
    (outline, font.default_instance().advance(GlyphId(glyph)))
}

/// Root ADR 0206 I1: glyph `new` of the subset against glyph `old` of
/// the source, outline and advance.
pub fn compare_glyph(new: u32, old: u32, ours: &GlyphData, source: &GlyphData) -> Result<(), Mismatch> {
    if ours == source {
        Ok(())
    } else {
        Err(Mismatch(format!(
            "glyph {old} -> {new}: subset {ours:?}, source {source:?}"
        )))
    }
}

/// Root ADR 0206 I2 and I3: glyph `new` of the subset has an empty
/// outline.
pub fn compare_empty(new: u32, ours: &GlyphData) -> Result<(), Mismatch> {
    match &ours.0 {
        Ok(commands) if commands.is_empty() => Ok(()),
        outline => Err(Mismatch(format!("glyph {new} of the subset is not empty: {outline:?}"))),
    }
}

/// Root ADR 0214 I4: glyph `new` of the subset against glyph `old` of
/// the source, advance only; the outlines do not matter.
pub fn compare_advance(
    new: u32,
    old: u32,
    ours: &GlyphData,
    source: &GlyphData,
) -> Result<(), Mismatch> {
    if ours.1 == source.1 {
        Ok(())
    } else {
        Err(Mismatch(format!(
            "glyph {old} -> {new}: subset advance {}, source advance {}",
            ours.1, source.1
        )))
    }
}

/// Root ADR 0214 P: `source` is not `OTTO`, and of the outline table
/// pair `sofel-outline` picks by ADR 0011 (`GLYF` and `LOCA` when
/// `GLYF` is there, `glyf` and `loca` otherwise), at least one table is
/// missing or has length 0.
pub fn outline_tables_incomplete(source: &Sfnt<'_>) -> bool {
    if source.version() == u32::from_be_bytes(*b"OTTO") {
        return false;
    }
    let (glyf, loca) = if source.table(Tag::new(b"GLYF")).is_some() {
        (Tag::new(b"GLYF"), Tag::new(b"LOCA"))
    } else {
        (Tag::new(b"glyf"), Tag::new(b"loca"))
    };
    [glyf, loca]
        .into_iter()
        .any(|tag| source.table(tag).is_none_or(<[u8]>::is_empty))
}

/// The glyphs that the round-trip check of a subset compares.
const COMPARED_GLYPHS: usize = 256;

/// Root ADR 0206: subsets `font` once (`Plan::new` and `execute`) and,
/// when the source has no validator `Error` nor `CFF2` and the subset
/// succeeds, compares the outlines and advances of the first 256 pairs
/// of `new_to_old_glyphs` at the default instance. Glyph 0 of a glyf
/// font without `NOTDEF_OUTLINE`, and with `RETAIN_GIDS` the glyphs below
/// 256 that no source glyph maps to, must be empty. A subset without
/// `head` is skipped where root ADR 0213 expects it. A source without
/// the outline table pair has only its advances compared (root ADR
/// 0214).
pub fn compare_subset(
    font: &sofel_font::Font<'_>,
    input: &sofel_subset::Input,
) -> Result<Compared, Mismatch> {
    subset_and_compare(font, input).1
}

/// [`compare_subset`] with the subset itself.
pub fn subset_and_compare(
    font: &sofel_font::Font<'_>,
    input: &sofel_subset::Input,
) -> (
    Result<Vec<u8>, sofel_subset::SubsetError>,
    Result<Compared, Mismatch>,
) {
    let result = sofel_subset::Plan::new(font, input)
        .and_then(|plan| plan.execute(font).map(|out| (plan, out)));
    let (plan, out) = match result {
        Ok(r) => r,
        Err(e) => return (Err(e), Ok(Compared::Skipped)),
    };
    let src = font.sfnt();
    let has = |tag: &[u8; 4]| src.record(Tag::new(tag)).is_some();
    let error = has_error(|r| validate::sfnt(&src, r));
    if error || has(b"CFF2") {
        return (Ok(out), Ok(Compared::Skipped));
    }
    let compared = compare_outputs(font, &plan, input.flags(), has(b"glyf"), &out);
    (Ok(out), compared)
}

fn compare_outputs(
    font: &sofel_font::Font<'_>,
    plan: &sofel_subset::Plan,
    flags: sofel_subset::Flags,
    glyf: bool,
    out: &[u8],
) -> Result<Compared, Mismatch> {
    use sofel_subset::Flags;
    let subset = match sofel_font::Font::new(out, 0) {
        Ok(subset) => subset,
        // Root ADR 0213: HarfBuzz writes no head for these inputs either.
        Err(sofel_font::FontError::NoHead)
            if Sfnt::new(out).is_ok_and(|s| head_less_subset_is_expected(&font.sfnt(), &s)) =>
        {
            return Ok(Compared::Skipped);
        }
        Err(e) => return Err(Mismatch(format!("the subset does not open: {e:?}"))),
    };
    let pairs = plan.new_to_old_glyphs();
    // Root ADR 0214: without the outline table pair, compare only the
    // advances.
    if outline_tables_incomplete(&font.sfnt()) {
        for &(new, old) in pairs.iter().take(COMPARED_GLYPHS) {
            compare_advance(new, old, &glyph_data(&subset, new), &glyph_data(font, old))?;
        }
        return Ok(Compared::Same);
    }
    let drop_notdef = glyf && !flags.has(Flags::NOTDEF_OUTLINE);
    for &(new, old) in pairs.iter().take(COMPARED_GLYPHS) {
        let ours = glyph_data(&subset, new);
        if new == 0 && drop_notdef {
            compare_empty(new, &ours)?;
        } else {
            compare_glyph(new, old, &ours, &glyph_data(font, old))?;
        }
    }
    if flags.has(Flags::RETAIN_GIDS) {
        let limit = u32::try_from(COMPARED_GLYPHS).unwrap_or(u32::MAX).min(subset.num_glyphs());
        for new in 0..limit {
            if pairs.binary_search_by_key(&new, |&(n, _)| n).is_err() {
                compare_empty(new, &glyph_data(&subset, new))?;
            }
        }
    }
    Ok(Compared::Same)
}

/// Root ADR 0213: whether a subset without a readable `head` is what
/// HarfBuzz writes too. S1: the source has `glyf` or `GLYF` and the
/// subset has neither (`glyf::subset` dropped the outline table, which
/// writes `head`). S2: the source has no `head` that `Head::new` reads
/// (a `bhed` font, whose `bhed` the subset drops as unrecognized).
pub fn head_less_subset_is_expected(source: &Sfnt<'_>, subset: &Sfnt<'_>) -> bool {
    let outline = |s: &Sfnt<'_>| {
        s.record(Tag::new(b"glyf")).is_some() || s.record(Tag::new(b"GLYF")).is_some()
    };
    let s1 = outline(source) && !outline(subset);
    let s2 = source
        .table(Tag::new(b"head"))
        .is_none_or(|d| Head::new(d).is_err());
    s1 || s2
}

/// Root ADR 0206: the subset of `data` as the `rebuild` target reads it.
/// Must not panic, and [`compare_rebuild`] must not find a difference.
pub fn check_rebuild(data: &[u8]) {
    if let Err(mismatch) = compare_rebuild(data) {
        panic!("{mismatch:?}");
    }
}

/// `head`'s `checkSumAdjustment`, which `build_sfnt` writes.
const CHECKSUM_ADJUSTMENT: core::ops::Range<usize> = 8..12;

/// Root ADR 0206 I4-I6: each font of `data` (a single sfnt, or the first
/// four of a collection) rebuilt by `build_sfnt` from the tables of its
/// directory (those inside the file) reads back with the same tags and
/// bytes, but for `head`'s `checkSumAdjustment`. With a `head` of 54
/// bytes or more, the whole file sums to `0xB1B0AFBA`; without a shorter
/// `head`, the table directory has no validator `Error`.
pub fn compare_rebuild(data: &[u8]) -> Result<Compared, Mismatch> {
    let fonts: Vec<Sfnt<'_>> = match FontFile::new(data) {
        Ok(FontFile::Sfnt(s)) => vec![s],
        Ok(FontFile::Collection(c)) => (0..c.num_fonts().min(4)).filter_map(|i| c.font(i).ok()).collect(),
        _ => return Ok(Compared::Skipped),
    };
    let mut compared = Compared::Skipped;
    for sfnt in fonts {
        let tables: Vec<(Tag, &[u8])> = sfnt
            .records()
            .filter_map(|r| r.data(data).map(|d| (r.tag, d)))
            .collect();
        if rebuild_matches(&tables)? == Compared::Same {
            compared = Compared::Same;
        }
    }
    Ok(compared)
}

/// Root ADR 0206 I4-I6 for one set of tables.
pub fn rebuild_matches(tables: &[(Tag, &[u8])]) -> Result<Compared, Mismatch> {
    let Ok(out) = sofel_write::build_sfnt(tables) else {
        return Ok(Compared::Skipped);
    };
    let s = Sfnt::new(&out).map_err(|e| Mismatch(format!("the rebuilt font does not read: {e:?}")))?;
    let mut ours: Vec<Tag> = s.records().map(|r| r.tag).collect();
    let mut theirs: Vec<Tag> = tables.iter().map(|t| t.0).collect();
    ours.sort();
    theirs.sort();
    if ours != theirs {
        return Err(Mismatch(format!("tags {ours:?}, given {theirs:?}")));
    }
    let head_tag = Tag::new(b"head");
    for &(tag, given) in tables {
        let got = s.table(tag).ok_or_else(|| Mismatch(format!("{tag:?} does not read back")))?;
        let same = if tag == head_tag {
            got.len() == given.len()
                && got.iter().zip(given).enumerate().all(|(i, (a, b))| {
                    CHECKSUM_ADJUSTMENT.contains(&i) || a == b
                })
        } else {
            got == given
        };
        if !same {
            return Err(Mismatch(format!("{tag:?} changed")));
        }
    }
    let head = tables.iter().find(|t| t.0 == head_tag).map(|t| t.1);
    if head.is_some_and(|h| h.len() >= 54) {
        let mut zeroed = out.clone();
        let at = s
            .record(head_tag)
            .map(|r| r.offset as usize)
            .ok_or_else(|| Mismatch("no head record".into()))?;
        let adjustment = s
            .table(head_tag)
            .and_then(|t| t.get(CHECKSUM_ADJUSTMENT))
            .map(|b| u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or_else(|| Mismatch("no checkSumAdjustment".into()))?;
        for i in CHECKSUM_ADJUSTMENT {
            if let Some(b) = zeroed.get_mut(at + i) {
                *b = 0;
            }
        }
        let sum = file_checksum(&zeroed).wrapping_add(adjustment);
        if sum != 0xB1B0_AFBA {
            return Err(Mismatch(format!("checksum {sum:08x}")));
        }
    }
    if head.is_none_or(|h| h.len() >= 54) {
        let mut errors = Vec::new();
        validate::directory(&s, &mut |d: Diagnostic| {
            if d.severity == Severity::Error {
                errors.push(d);
            }
        });
        if !errors.is_empty() {
            return Err(Mismatch(format!("table directory: {errors:?}")));
        }
    }
    Ok(Compared::Same)
}

/// The sum of `data` as big-endian 32-bit words, zero-padded.
fn file_checksum(data: &[u8]) -> u32 {
    data.chunks(4).fold(0u32, |sum, chunk| {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum.wrapping_add(u32::from_be_bytes(word))
    })
}

/// An object graph for the repacker (ADR 0022, 再配置): a tag (4 bytes),
/// an object count (1 byte), each object's length (2 bytes) and fill
/// byte, then links: parent and child (object indices, 1 byte each, the
/// child must come first), position (2 bytes), width (1 byte) and flags
/// (1 byte: bit 0 signed, bits 1-2 whence, bit 3 virtual). The last
/// object is the root.
///
/// Repacking must not panic. The repacker returns only bytes whose
/// offsets all fit (it fails otherwise), and keeps every object (adding
/// duplicates), so outside GSUB and GPOS (whose subtables it may shrink)
/// the result is at least as long as the objects. When the objects lay
/// out without an overflow in their order, `Packed::repack` gives the
/// bytes of `Packed::resolve`.
pub fn check_repack(data: &[u8]) {
    use sofel_write::{Link, Object, Packed, Whence, serialize_objects};
    let (Some(tag), Some(&n)) = (data.get(..4), data.get(4)) else {
        return;
    };
    let tag = sofel_read::Tag([tag[0], tag[1], tag[2], tag[3]]);
    let n = usize::from(n);
    let mut at = 5;
    let mut objs = Vec::with_capacity(n);
    for _ in 0..n {
        let Some(o) = data.get(at..at + 3) else {
            return;
        };
        let len = usize::from(u16::from_be_bytes([o[0], o[1]]));
        objs.push(Object {
            bytes: vec![o[2]; len],
            ..Object::default()
        });
        at += 3;
    }
    while let Some(l) = data.get(at..at + 6) {
        at += 6;
        let (parent, child) = (usize::from(l[0]), u32::from(l[1]));
        let Some(o) = objs.get_mut(parent) else {
            continue;
        };
        let link = Link {
            width: l[4],
            signed: l[5] & 1 != 0,
            whence: match (l[5] >> 1) & 3 {
                1 => Whence::Tail,
                2 => Whence::Absolute,
                _ => Whence::Head,
            },
            bias: 0,
            position: u32::from(u16::from_be_bytes([l[2], l[3]])),
            objidx: child + 1,
        };
        if l[5] & 8 != 0 {
            o.virtual_links.push(Link {
                objidx: child + 1,
                ..Link::default()
            });
        } else {
            o.real_links.push(link);
        }
    }
    let total: usize = objs.iter().map(|o| o.bytes.len()).sum();
    if let Ok(out) = serialize_objects(tag, &objs)
        && &tag.0 != b"GSUB"
        && &tag.0 != b"GPOS"
    {
        assert!(out.len() >= total, "{} < {total}", out.len());
    }
    // The serializer's packed objects: index 0 is the null object, and a
    // link may only name an object packed before its parent.
    let ordered = objs.iter().enumerate().all(|(i, o)| {
        o.real_links
            .iter()
            .chain(&o.virtual_links)
            .all(|l| (l.objidx as usize) <= i)
            && o.real_links.iter().all(|l| {
                matches!(l.width, 2 | 3 | 4)
                    && (l.position as usize) + usize::from(l.width) <= o.bytes.len()
            })
    });
    if !ordered || objs.iter().any(|o| o.bytes.is_empty()) || objs.is_empty() {
        return;
    }
    let mut packed_objs = vec![Object::default()];
    packed_objs.extend(objs);
    let packed = Packed::Graph(packed_objs);
    let repacked = packed.repack(tag);
    if let Ok(plain) = packed.resolve() {
        assert_eq!(repacked, Ok(plain));
    }
}

mod location;
pub use location::check_location;

#[cfg(test)]
mod gvar_budget_tests {
    use super::*;

    #[test]
    fn adr0030_i10_two_active_tuples_charge_outline_or_phantom_points() {
        let seed = include_bytes!("../corpus/gvar/two-active-budget");
        let table = Gvar::new(&seed[3..], gvar::TAG).unwrap();
        for (phantom_only, cost) in [(false, 12), (true, 8)] {
            assert_eq!(
                check_gvar_budget(&table, 0, 6, 0x4000, phantom_only),
                Some(cost)
            );
        }
        check_gvar(seed);
    }
}

#[cfg(test)]
mod gvar_ft_apply_tests {
    use super::*;

    fn valid_input() -> Vec<u8> {
        include_bytes!("../corpus/gvar/ft-apply-two-active").to_vec()
    }

    #[test]
    fn adr0029_ft_gvar_fixed_seed_reaches_apply() {
        let input = valid_input();
        let (result, points) = run_gvar_ft(&input).expect("valid gvar and point payload");
        assert_eq!(result, Ok(true));
        assert_ne!(points[0].x, 0);
    }

    #[test]
    fn adr0029_ft_gvar_truncation_and_fixed_mutations_do_not_panic() {
        let input = valid_input();
        for len in 0..input.len() {
            check_gvar(&input[..len]);
        }
        let mut state = 0x29u32;
        for _ in 0..512 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let mut changed = input.clone();
            let at = state as usize % changed.len();
            changed[at] ^= (state >> 16) as u8;
            check_gvar(&changed);
        }
    }

    #[test]
    fn adr0029_ft_gvar_point_and_coordinate_boundaries_reach_apply() {
        let seed = valid_input();
        let table = &seed[49..];
        for count in [0u16, 1, 4, 6, 64, 65, u16::MAX] {
            let bounded = usize::from(count).clamp(4, 64);
            let mut input = seed[..19].to_vec();
            input[1..3].copy_from_slice(&count.to_be_bytes());
            for i in 0..bounded {
                input.extend_from_slice(&seed[19 + (i % 6) * 5..24 + (i % 6) * 5]);
            }
            input.extend_from_slice(table);
            assert!(run_gvar_ft(&input).is_some(), "point count {count}");
            check_gvar(&input);
            input[3..5].copy_from_slice(&(-0x4000i16).to_be_bytes());
            assert!(
                run_gvar_ft(&input).is_some(),
                "negative coordinate, count {count}"
            );
            check_gvar(&input);
        }
    }
}

/// The Type 1 family validators of ADR 0096 do not panic, and an input
/// they find no problem in is accepted by the matching parser (I3).
pub fn check_type1_validators(data: &[u8]) {
    use sofel_type1::face::Type1Face;
    use sofel_type1::source::Type1Source;
    const LIMIT: usize = 1 << 20;
    let clean = |validate: &dyn Fn(&mut dyn FnMut(sofel_type1::noalloc::Problem))| {
        let mut clean = true;
        validate(&mut |_| clean = false);
        clean
    };
    if clean(&|r| sofel_type1::source::validate_pfa(data, LIMIT, r)) {
        let source = Type1Source::parse_pfa(data, LIMIT).expect("PFA validator accepted");
        Type1Face::new(&source).expect("PFA face validator accepted");
    }
    if clean(&|r| sofel_type1::source::validate_pfb(data, LIMIT, r)) {
        let source = Type1Source::parse_pfb(data, LIMIT).expect("PFB validator accepted");
        Type1Face::new(&source).expect("PFB face validator accepted");
    }
    if clean(&|r| sofel_type1::cid::validate(data, LIMIT, r)) {
        sofel_type1::cid::CidFace::parse(data, LIMIT).expect("CID validator accepted");
    }
    if clean(&|r| sofel_type1::type42::validate(data, LIMIT, r)) {
        sofel_type1::type42::Type42Source::parse(data, LIMIT).expect("Type 42 validator accepted");
    }
    if clean(&|r| sofel_type1::afm::validate(data, r)) {
        sofel_type1::afm::Afm::parse(data).expect("AFM validator accepted");
    }
    if clean(&|r| sofel_type1::pfm::validate(data, r)) {
        sofel_type1::pfm::Pfm::parse(data).expect("PFM validator accepted");
    }
    let _ = sofel_type1::metrics::parse_metrics(data);
}

/// The bitmap validators of ADR 0096 do not panic, and an input they find
/// no problem in is accepted by the matching parser (I3).
pub fn check_bitmap_validators(data: &[u8]) {
    use sofel_bitmapfont::BdfFont;
    use sofel_bitmapfont::pcf::PcfFont;
    use sofel_bitmapfont::winfnt::WinFont;
    let mut clean = true;
    BdfFont::validate(data, &mut |_| clean = false);
    if clean {
        BdfFont::parse(data).expect("BDF validator accepted");
    }
    clean = true;
    PcfFont::validate(data, &mut |_| clean = false);
    if clean {
        PcfFont::parse(data).expect("PCF validator accepted");
    }
    clean = true;
    WinFont::validate(data, &mut |_| clean = false);
    if clean {
        let count = WinFont::face_count(data).expect("FON validator accepted");
        for face in 0..count {
            WinFont::parse(data, face).expect("FNT validator accepted");
        }
    }
}

/// Root ADR 0107: unwrapping never panics and never exceeds its limit.
/// The first byte chooses a small limit so that the limit paths run; a
/// result without a container is the input itself.
pub fn check_container(input: &[u8]) {
    let Some((&first, data)) = input.split_first() else {
        return;
    };
    let limit = usize::from(first) * 256;
    let wrapped = data.starts_with(&[31, 139])
        || data.starts_with(&[31, 157])
        || data.starts_with(b"BZh")
        || data.starts_with(b"wOFF")
        || data.starts_with(b"wOF2");
    match sofel_container::unwrap(data, limit) {
        Ok(out) if wrapped => assert!(out.len() <= limit),
        Ok(out) => assert_eq!(out, data),
        Err(e) => assert!(e.offset <= data.len()),
    }
}

/// Pixel sizes of the `hint` target (root ADR 0177).
const HINT_PPEMS: [u16; 2] = [12, 16];

/// Root ADR 0177: an sfnt font's first 256 glyphs through the TrueType
/// v40, v35 and mono interpreters, the automatic hinter and the CFF
/// hinter at 12 and 16 pixels, and a bare CFF face's first 256 glyphs
/// through the CFF hinter. Must not panic.
pub fn check_hint(data: &[u8]) {
    use sofel_outline::{AutoHintCache, HintMode, HintProperties, HintTarget, Outlines, Scratch};
    let mut scratch = Scratch::default();
    if let Ok(font) = sofel_font::Font::new(data, 0) {
        let outlines = Outlines::new(font.default_instance());
        let mut cache = AutoHintCache::new(&outlines);
        let count = font.num_glyphs().max(outlines.cff().map_or(0, |c| c.num_glyphs())).min(256);
        for g in 0..count {
            let glyph = GlyphId(g);
            for ppem in HINT_PPEMS {
                let _ = outlines.load_truetype_v40(glyph, ppem, HintTarget::Normal, &mut scratch);
                let _ = outlines.load_truetype_v35(glyph, ppem, HintTarget::Normal, &mut scratch);
                let _ = outlines.load_truetype_mono(glyph, ppem, &mut scratch);
                let _ = outlines.load_auto_hinted(
                    glyph,
                    ppem,
                    HintTarget::Normal,
                    &mut cache,
                    &mut scratch,
                );
                // The CFF hinter for CFF and CFF2 fonts.
                let _ = outlines.load_with_hint(
                    glyph,
                    ppem,
                    HintMode::NativeV40,
                    HintTarget::Normal,
                    &mut scratch,
                );
            }
        }
    }
    if let Ok(face) = sofel_font::BareCffFace::new(data, 0) {
        let properties = HintProperties::default();
        for g in 0..face.num_glyphs().min(256) {
            for ppem in HINT_PPEMS {
                let _ = sofel_outline::load_bare_cff_hinted(
                    &face,
                    GlyphId(g),
                    ppem,
                    &properties,
                    &mut scratch,
                );
            }
        }
    }
}

/// A square scale of `ppem` pixels for `units_per_em`; `None` for 0.
fn ps_scale(units_per_em: u16, ppem: u16) -> Option<sofel_outline::Scale> {
    (units_per_em != 0).then(|| {
        let s = sofel_geom::Fixed(sofel_geom::div_fix(
            i32::from(ppem) * 64,
            i32::from(units_per_em),
        ));
        sofel_outline::Scale::Scaled { x: s, y: s }
    })
}

/// Root ADR 0177: PFA, PFB, CID-keyed and Type 42 faces, and their first
/// 256 glyphs without hinting and with the native hinter. Must not panic.
pub fn check_type1(data: &[u8]) {
    use sofel_outline::{HintTarget, Outlines, Scale, Scratch};
    use sofel_type1::source::Type1Source;
    const LIMIT: usize = 1 << 20;
    let mut pen = sofel_geom::FnPen(|_| {});
    for source in [Type1Source::parse_pfa(data, LIMIT), Type1Source::parse_pfb(data, LIMIT)]
        .into_iter()
        .flatten()
    {
        let Ok(face) = sofel_type1::face::Type1Face::new(&source) else { continue };
        let scaled = ps_scale(face.units_per_em(), 16);
        for g in 0..face.num_glyphs().min(256) {
            let _ = sofel_outline::draw_type1(&face, g, Scale::Unscaled, &mut pen);
            if let Some(scale) = scaled {
                let _ = sofel_outline::draw_type1(&face, g, scale, &mut pen);
                let _ = sofel_outline::draw_type1_native(
                    &face,
                    g,
                    scale,
                    HintTarget::Normal,
                    &mut pen,
                );
            }
        }
    }
    if let Ok(face) = sofel_type1::cid::CidFace::parse(data, LIMIT) {
        let scaled = ps_scale(face.units_per_em(), 16);
        for cid in 0..face.num_glyphs().min(256) {
            let _ = sofel_outline::draw_cid(&face, cid, Scale::Unscaled, &mut pen);
            if let Some(scale) = scaled {
                let _ = sofel_outline::draw_cid(&face, cid, scale, &mut pen);
                let _ = sofel_outline::draw_cid_native(
                    &face,
                    cid,
                    scale,
                    HintTarget::Normal,
                    &mut pen,
                );
            }
        }
    }
    if let Ok(source) = sofel_type1::type42::Type42Source::parse(data, LIMIT)
        && let Ok(face) = sofel_font::type42::Type42Face::new(&source, 0)
    {
        let inner = face.inner_font();
        let outlines = Outlines::new(inner.default_instance());
        let mut scratch = Scratch::default();
        let scales = [Scale::Unscaled, Scale::pixels(&inner, 16, 16)];
        for g in 0..face.num_glyphs().min(256) {
            let Some(glyph) = face.embedded_glyph(GlyphId(g)) else { continue };
            for scale in scales {
                let _ = outlines.draw(glyph, scale, &mut scratch, &mut pen);
            }
            let _ = outlines.load_truetype_v40(glyph, 16, HintTarget::Normal, &mut scratch);
        }
    }
}

/// Root ADR 0177: the first 256 glyphs of the first four PFR faces.
/// Must not panic.
pub fn check_pfr(data: &[u8]) {
    let Ok(first) = sofel_font::Font::from_pfr(data, 0) else { return };
    for index in 0..u32::from(first.face_count()).min(4) {
        let Ok(face) = sofel_font::Font::from_pfr(data, index) else { continue };
        for g in 0..face.glyph_count().min(256) {
            let _ = sofel_outline::draw_pfr(&face, GlyphId(g), &mut sofel_geom::FnPen(|_| {}));
        }
    }
}

/// Root ADR 0177: BDF, PCF and FNT/FON faces (the first four of a FON)
/// and the bitmaps of their first 256 glyphs. Must not panic.
pub fn check_bitmap_face(data: &[u8]) {
    use sofel_font::BitmapFormat;
    for format in [BitmapFormat::Bdf, BitmapFormat::Pcf, BitmapFormat::Windows] {
        let Ok(first) = format.open(data, 0) else { continue };
        for index in 0..first.face_count().min(4) {
            let Ok(face) = format.open(data, index) else { continue };
            core::hint::black_box((face.ppem_26_6(), face.bits_per_pixel()));
            for g in 0..u32::try_from(face.glyph_count()).unwrap_or(u32::MAX).min(256) {
                core::hint::black_box(face.glyph(GlyphId(g)));
            }
        }
    }
}

/// Root ADR 0177: the COLR layers of an sfnt font's first 256 glyphs, and
/// their paint recorded into a `Recording`. Must not panic.
pub fn check_color(data: &[u8]) {
    let Ok(font) = sofel_font::Font::new(data, 0) else { return };
    let options = sofel_color::PaintOptions::default();
    let mut scratch = sofel_color::Scratch::default();
    for g in 0..font.num_glyphs().min(256) {
        for layer in sofel_color::layers(&font, g) {
            core::hint::black_box(layer);
        }
        let mut recording = sofel_color::Recording::new();
        let _ = sofel_color::paint_recording(
            font.default_instance(),
            g,
            &options,
            &mut scratch,
            &mut recording,
        );
    }
}

/// Root ADR 0177: an sfnt font's sbix, CBDT and EBDT strikes, and the
/// bitmaps of its first 256 glyphs in each. Must not panic.
pub fn check_bitmap(data: &[u8]) {
    let Ok(font) = sofel_font::Font::new(data, 0) else { return };
    let count = font.num_glyphs().min(256);
    for strike in sofel_bitmap::strikes(&font) {
        for g in 0..count {
            if let Some(bitmap) = sofel_bitmap::glyph_bitmap(&font, &strike, g) {
                core::hint::black_box(bitmap.data.len());
            }
        }
    }
}

/// Root ADR 0177: arbitrary bytes decoded as a PNG of at most `1 << 24`
/// pixels. Must not panic.
pub fn check_png(data: &[u8]) {
    let _ = sofel_png::decode(data, 1 << 24);
    // Root ADR 0203: the RGBA and paint decoders, with the same limit.
    let _ = sofel_png::decode_rgba(data, 1 << 24);
    let _ = sofel_png::decode_for_paint(data, 1 << 24);
}

/// Root ADR 0203: arbitrary bytes as a font file through
/// `sofel_validate::validate_with_limit`, which unwraps the containers
/// and validates every format. Must not panic.
pub fn check_validate(data: &[u8]) {
    let _ = sofel_validate::validate_with_limit(data, 1 << 24);
}

/// Root ADR 0203: `apply_cvar_hb`. The first byte modulo 5 is the axis
/// count n, the next 2n bytes are n F2Dot14 coordinates (big-endian
/// i16), the next two bytes are the length L of `cvt `, the next L bytes
/// are `cvt ` and the rest is `cvar`. Short input does nothing. Must not
/// panic.
pub fn check_cvar(input: &[u8]) {
    let Some((&first, rest)) = input.split_first() else { return };
    let n = usize::from(first % 5);
    let Some((coords, rest)) = rest.split_at_checked(2 * n) else { return };
    let coords: Vec<i32> = coords
        .chunks_exact(2)
        .map(|c| i32::from(i16::from_be_bytes([c[0], c[1]])))
        .collect();
    let Some((len, rest)) = rest.split_at_checked(2) else { return };
    let len = usize::from(u16::from_be_bytes([len[0], len[1]]));
    let Some((cvt, cvar)) = rest.split_at_checked(len) else { return };
    let mut cvt = cvt.to_vec();
    let _ = sofel_font::var::gvar::apply_cvar_hb(&mut cvt, cvar, &coords);
}

/// Root ADR 0203: AFM and PFM metrics attached to a Type 1 face. The
/// first two bytes are the length N of the font, the next N bytes are
/// the font and the rest is the metrics data. Short input does nothing.
/// Must not panic.
pub fn check_attach(input: &[u8]) {
    let Some((len, rest)) = input.split_at_checked(2) else { return };
    let len = usize::from(u16::from_be_bytes([len[0], len[1]]));
    let Some((font, metrics)) = rest.split_at_checked(len) else { return };
    let Ok(file) = sofel_font::FaceData::new(font) else { return };
    if let Ok(mut face) = file.open(0) {
        let _ = face.attach_afm(metrics);
    }
    if let Ok(mut face) = file.open(0) {
        let _ = face.attach_pfm(metrics);
    }
}

/// Root ADR 0203: the parsers of strings and command-line arguments. As
/// UTF-8: `Variation::parse`, `axis_range_from_string`,
/// `parse_variations`, `parse_named_instance` and, with the input split
/// at NUL as the arguments and a file reader that always fails,
/// `sofel_cli::subset::parse_with`. As bytes, whether UTF-8 or not:
/// `parse_feature_list` and `Script::from_iso15924`. Must not panic.
pub fn check_text(data: &[u8]) {
    let _ = sofel_cli::shape::parse_feature_list(data);
    let _ = sofel_shape::Script::from_iso15924(data);
    let Ok(text) = core::str::from_utf8(data) else { return };
    let _ = sofel_font::var::Variation::parse(text);
    let _ = sofel_subset::axis_range_from_string(text);
    let _ = sofel_cli::variation_options::parse_variations(text);
    let _ = sofel_cli::variation_options::parse_named_instance(text);
    let args: Vec<String> = text.split('\0').map(String::from).collect();
    let _ = sofel_cli::subset::parse_with(&args, &|_| Err(String::new()));
}

/// Root ADR 0177: arbitrary bytes read as an SVG document of at most
/// `1 << 24` bytes after decompression, and its shapes for glyphs 0 and
/// 1. Root ADR 0200 I10: the same document read as a static SVG file by
/// `sofel_svg::file::parse`. Must not panic.
pub fn check_svg(data: &[u8]) {
    let Ok(document) = sofel_svg::document(data, 1 << 24) else { return };
    for glyph in [0, 1] {
        let _ = sofel_svg::parse_shapes(&document, glyph);
    }
    let _ = sofel_svg::file::parse(&document);
}

/// Root ADR 0184: arbitrary bytes read through the common face entry
/// (`FaceData::new`), the first four faces opened, and the first 256
/// glyphs of each rendered with `render_face` and drawn with
/// `draw_face_outline` at 16 ppem. Errors are ignored; must not panic.
pub fn check_face(data: &[u8]) {
    let Ok(file) = sofel_font::FaceData::new(data) else { return };
    let Ok(count) = file.face_count() else { return };
    let mut scratch = sofel_outline::Scratch::default();
    let mut raster = sofel_raster::Rasterizer::with_band_cells(512);
    for index in 0..count.min(4) {
        let Ok(opened) = file.open(index) else { continue };
        let face = opened.as_face();
        for g in 0..face.glyph_count().min(256) {
            let glyph = GlyphId(g);
            let _ = sofel_glyph_render::render_face(face, glyph, 16, None, &mut scratch, &mut raster);
            let mut n = 0usize;
            let _ = sofel_glyph_render::draw_face_outline(
                face,
                glyph,
                16,
                &mut scratch,
                &mut sofel_geom::FnPen(|_| n = n.wrapping_add(1)),
            );
        }
    }
}
