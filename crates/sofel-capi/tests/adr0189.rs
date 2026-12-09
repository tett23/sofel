//! ADR 0189 A3: the C functions of the table queries, declared here as
//! sofel.h declares them, give the values of the Rust functions on the
//! synthetic fonts of `table_query_fixture`, page by page, and fail on
//! NULL pointers and invalid arguments without writing.

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::undocumented_unsafe_blocks,
    clippy::cast_possible_truncation,
    clippy::arithmetic_side_effects,
    clippy::too_many_arguments
)]

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;
#[path = "../../sofel-font/tests/support/table_query_fixture.rs"]
mod fixture;

use sofel_capi::{
    SofelFont, sofel_font_create, sofel_font_destroy, sofel_scale_create_with_ppem,
    sofel_scale_destroy,
};
use sofel_font::layout_query::TextDirection;
use sofel_font::read::{GlyphId, Tag};
use sofel_font::{AatSelector, Font, GlyphClass, HbScale, LayoutTable};

const OK: i32 = 0;
const NULL: i32 = -1;
const NOT_FOUND: i32 = -5;
const INVALID_ARGUMENT: i32 = -12;

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct SizeParams {
    design_size: u16,
    subfamily_id: u16,
    subfamily_name_id: u16,
    range_start: u16,
    range_end: u16,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct GlyphRange {
    first: u32,
    last: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct FeatureNameIds {
    label: u32,
    tooltip: u32,
    sample: u32,
    first_param_label: u32,
    num_named_parameters: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default, Debug, PartialEq)]
struct Selector {
    name_id: u16,
    enable: u16,
    disable: u16,
}

// The handles as C sees them: opaque pointers.
type F = *const core::ffi::c_void;
type L = *const core::ffi::c_void;
type S = *const core::ffi::c_void;

unsafe extern "C" {
    fn sofel_font_meta_tags(f: F, start: u32, o: *mut u32, c: u32, w: *mut u32, t: *mut u32)
    -> i32;
    fn sofel_font_meta_entry(f: F, tag: u32, data: *mut *const u8, len: *mut usize) -> i32;
    fn sofel_font_size_params(f: F, params: *mut SizeParams) -> i32;
    fn sofel_font_glyph_class(f: F, glyph: u32, class: *mut u16) -> i32;
    fn sofel_font_glyphs_in_class(
        f: F,
        class: u16,
        start: u32,
        o: *mut GlyphRange,
        c: u32,
        w: *mut u32,
        t: *mut u32,
    ) -> i32;
    fn sofel_font_feature_name_ids(f: F, table: u32, index: u32, ids: *mut FeatureNameIds) -> i32;
    fn sofel_font_feature_characters(
        f: F,
        table: u32,
        index: u32,
        start: u32,
        o: *mut u32,
        c: u32,
        w: *mut u32,
        t: *mut u32,
    ) -> i32;
    fn sofel_font_attach_points(
        f: F,
        glyph: u32,
        start: u32,
        o: *mut u16,
        c: u32,
        w: *mut u32,
        t: *mut u32,
    ) -> i32;
    fn sofel_font_glyph_alternates(
        f: F,
        lookup: u32,
        glyph: u32,
        start: u32,
        o: *mut u32,
        c: u32,
        w: *mut u32,
        t: *mut u32,
    ) -> i32;
    fn sofel_font_aat_feature_types(
        f: F,
        start: u32,
        o: *mut u16,
        c: u32,
        w: *mut u32,
        t: *mut u32,
    ) -> i32;
    fn sofel_font_aat_feature_name_id(f: F, kind: u16, name: *mut u16) -> i32;
    fn sofel_font_aat_feature_selectors(
        f: F,
        kind: u16,
        start: u32,
        o: *mut Selector,
        c: u32,
        w: *mut u32,
        t: *mut u32,
        default: *mut u32,
    ) -> i32;
    fn sofel_layout_optical_bound(
        f: F,
        l: L,
        s: S,
        lookup: u32,
        direction: i32,
        glyph: u32,
        value: *mut i32,
    ) -> i32;
}

fn f(font: *mut SofelFont) -> F {
    font.cast_const().cast()
}

/// Every page of a C list at the starts 0, 1, the total and u32::MAX
/// and the capacities 0, 1 and the total, as `(written, total, values)`.
fn c_pages<T: Copy + Default>(
    mut query: impl FnMut(u32, *mut T, u32, *mut u32, *mut u32) -> i32,
) -> Vec<(u32, u32, Vec<T>)> {
    let (mut w, mut t) = (0u32, 0u32);
    assert_eq!(query(0, core::ptr::null_mut(), 0, &mut w, &mut t), OK);
    let total = t;
    [0, 1, total, u32::MAX]
        .into_iter()
        .flat_map(|start| [0, 1, total].map(|c| (start, c)))
        .map(|(start, capacity)| {
            let mut out = vec![T::default(); capacity as usize];
            let ptr = if capacity == 0 {
                core::ptr::null_mut()
            } else {
                out.as_mut_ptr()
            };
            assert_eq!(query(start, ptr, capacity, &mut w, &mut t), OK);
            out.truncate(w as usize);
            (w, t, out)
        })
        .collect()
}

/// The same pages from a Rust list.
fn rust_pages<T: Copy, U>(
    total: u32,
    fill: T,
    query: impl Fn(u32, &mut [T]) -> (usize, usize),
    map: impl Fn(T) -> U,
) -> Vec<(u32, u32, Vec<U>)> {
    [0, 1, total, u32::MAX]
        .into_iter()
        .flat_map(|start| [0, 1, total].map(|c| (start, c)))
        .map(|(start, capacity)| {
            let mut out = vec![fill; capacity as usize];
            let (w, t) = query(start, &mut out);
            (
                w as u32,
                t as u32,
                out.into_iter().take(w).map(&map).collect(),
            )
        })
        .collect()
}

fn gsub() -> u32 {
    Tag::new(b"GSUB").to_u32()
}

fn check_font(name: &str, bytes: &[u8]) {
    let rust = Font::new(bytes, 0).unwrap();
    let mut error = 0;
    let font = unsafe { sofel_font_create(bytes.as_ptr(), bytes.len(), 0, &mut error) };
    assert_eq!(error, OK);
    let font = f(font);

    // meta
    let total = rust.meta_tags(0, &mut []).1 as u32;
    assert_eq!(
        c_pages(|s, o, c, w, t| unsafe { sofel_font_meta_tags(font, s, o, c, w, t) }),
        rust_pages(
            total,
            Tag::new(&[0; 4]),
            |s, o| rust.meta_tags(s, o),
            Tag::to_u32
        ),
        "{name}"
    );
    for tag in [b"dlng", b"slng", b"xxxx"].map(Tag::new) {
        let (mut data, mut len) = (core::ptr::null(), 0usize);
        let status = unsafe { sofel_font_meta_entry(font, tag.to_u32(), &mut data, &mut len) };
        match rust.meta_entry(tag) {
            Some(entry) => {
                assert_eq!(status, OK);
                assert_eq!(unsafe { core::slice::from_raw_parts(data, len) }, entry);
            }
            None => assert_eq!((status, len), (NOT_FOUND, 0), "{name}"),
        }
    }

    // size
    let mut params = SizeParams::default();
    let status = unsafe { sofel_font_size_params(font, &mut params) };
    match rust.size_params() {
        Some(p) => {
            assert_eq!(status, OK);
            assert_eq!(
                params,
                SizeParams {
                    design_size: p.design_size,
                    subfamily_id: p.subfamily_id,
                    subfamily_name_id: p.subfamily_name_id,
                    range_start: p.range_start,
                    range_end: p.range_end,
                }
            );
        }
        None => assert_eq!((status, params), (NOT_FOUND, SizeParams::default())),
    }

    // GDEF
    for g in (0..=u32::from(fixture::NUM_GLYPHS)).chain([0xFFFF]) {
        let mut class = 99u16;
        assert_eq!(unsafe { sofel_font_glyph_class(font, g, &mut class) }, OK);
        assert_eq!(class, rust.glyph_class(GlyphId(g)).0);
        let total = rust.attach_points(GlyphId(g), 0, &mut []).1 as u32;
        assert_eq!(
            c_pages(|s, o, c, w, t| unsafe { sofel_font_attach_points(font, g, s, o, c, w, t) }),
            rust_pages(
                total,
                0u16,
                |s, o| rust.attach_points(GlyphId(g), s, o),
                |p| p
            ),
            "{name} glyph {g}"
        );
    }
    for class in (0..=8u16).chain([0xFFFF]) {
        let ranges: Vec<GlyphRange> = rust
            .glyphs_in_class(GlyphClass(class))
            .map(|r| GlyphRange {
                first: r.start().0,
                last: r.end().0,
            })
            .collect();
        let pages = c_pages(|s, o, c, w, t| unsafe {
            sofel_font_glyphs_in_class(font, class, s, o, c, w, t)
        });
        let expected = rust_pages(
            ranges.len() as u32,
            GlyphRange::default(),
            |s, out: &mut [GlyphRange]| {
                let from = (s as usize).min(ranges.len());
                let n = (ranges.len() - from).min(out.len());
                out[..n].copy_from_slice(&ranges[from..from + n]);
                (n, ranges.len())
            },
            |r| r,
        );
        assert_eq!(pages, expected, "{name} class {class}");
    }

    // FeatureParams
    for table in [LayoutTable::Gsub, LayoutTable::Gpos] {
        let tag = match table {
            LayoutTable::Gsub => gsub(),
            LayoutTable::Gpos => Tag::new(b"GPOS").to_u32(),
        };
        let count = rust.feature_tags(table, 0, &mut []).1 as u32;
        for index in (0..=count).chain([u32::MAX]) {
            let mut ids = FeatureNameIds::default();
            let status = unsafe { sofel_font_feature_name_ids(font, tag, index, &mut ids) };
            match rust.feature_name_ids(table, index) {
                Some(n) => {
                    let id = |v: Option<u16>| v.map_or(u32::MAX, u32::from);
                    assert_eq!(status, OK);
                    assert_eq!(
                        ids,
                        FeatureNameIds {
                            label: id(n.label),
                            tooltip: id(n.tooltip),
                            sample: id(n.sample),
                            first_param_label: id(n.first_param_label),
                            num_named_parameters: u32::from(n.num_named_parameters),
                        }
                    );
                }
                None => assert_eq!(status, NOT_FOUND),
            }
            let total = rust.feature_characters(table, index, 0, &mut []).1 as u32;
            assert_eq!(
                c_pages(|s, o, c, w, t| unsafe {
                    sofel_font_feature_characters(font, tag, index, s, o, c, w, t)
                }),
                rust_pages(
                    total,
                    0u32,
                    |s, o| rust.feature_characters(table, index, s, o),
                    |c| c
                ),
            );
        }
    }

    // GSUB alternates: the C pages of a Single subtable write whatever
    // the start, as the Rust ones do.
    for lookup in 0..8u32 {
        for g in 0..u32::from(fixture::NUM_GLYPHS) {
            let total = rust.glyph_alternates(lookup, GlyphId(g), 0, &mut []).1 as u32;
            assert_eq!(
                c_pages(|s, o, c, w, t| unsafe {
                    sofel_font_glyph_alternates(font, lookup, g, s, o, c, w, t)
                }),
                rust_pages(
                    total,
                    GlyphId(0),
                    |s, o| rust.glyph_alternates(lookup, GlyphId(g), s, o),
                    |g| g.0
                ),
                "{name} lookup {lookup} glyph {g}"
            );
        }
    }

    // feat
    let total = rust.aat_feature_types(0, &mut []).1 as u32;
    assert_eq!(
        c_pages(|s, o, c, w, t| unsafe { sofel_font_aat_feature_types(font, s, o, c, w, t) }),
        rust_pages(total, 0u16, |s, o| rust.aat_feature_types(s, o), |t| t),
    );
    for kind in [0u16, 1, 2, 3, 5, 10, 0xFFFF] {
        let mut name_id = 7u16;
        assert_eq!(
            unsafe { sofel_font_aat_feature_name_id(font, kind, &mut name_id) },
            OK
        );
        assert_eq!(name_id, rust.aat_feature_name_id(kind));
        let total = rust.aat_feature_selectors(kind, 0, &mut []).total as u32;
        let mut default = 0u32;
        let pages = c_pages(|s, o, c, w, t| unsafe {
            sofel_font_aat_feature_selectors(font, kind, s, o, c, w, t, &mut default)
        });
        let expected = rust_pages(
            total,
            AatSelector::default(),
            |s, o| {
                let page = rust.aat_feature_selectors(kind, s, o);
                (page.written, page.total)
            },
            |s| Selector {
                name_id: s.name_id,
                enable: s.enable,
                disable: s.disable,
            },
        );
        assert_eq!(pages, expected, "{name} type {kind}");
        let rust_default = rust
            .aat_feature_selectors(kind, 0, &mut [])
            .default_index
            .map_or(0xFFFF, u32::from);
        assert_eq!(default, rust_default);
    }

    // GPOS optical bounds at the font's units (NULL scale) and at twice
    // them with ppem 12.
    let upem = i32::from(rust.hb_units_per_em());
    let scale = unsafe {
        sofel_scale_create_with_ppem(font.cast(), 2 * upem, 2 * upem, 12, 12, &mut error)
    };
    assert_eq!(error, OK);
    for (c_scale, rust_scale, ppem) in [
        (core::ptr::null(), HbScale::unscaled(&rust), 0),
        (
            scale.cast_const().cast(),
            HbScale::for_font(&rust, 2 * upem, 2 * upem),
            12,
        ),
    ] {
        let query = rust
            .default_instance()
            .layout_queries(rust_scale, ppem, ppem);
        for lookup in 0..6u32 {
            for g in 0..u32::from(fixture::NUM_GLYPHS) {
                for (d, direction) in [
                    (4, TextDirection::Ltr),
                    (5, TextDirection::Rtl),
                    (6, TextDirection::Ttb),
                    (7, TextDirection::Btt),
                ] {
                    let mut v = 99;
                    assert_eq!(
                        unsafe {
                            sofel_layout_optical_bound(
                                font,
                                core::ptr::null(),
                                c_scale,
                                lookup,
                                d,
                                g,
                                &mut v,
                            )
                        },
                        OK
                    );
                    assert_eq!(v, query.optical_bound(lookup, direction, GlyphId(g)));
                }
            }
        }
    }
    unsafe { sofel_scale_destroy(scale) };

    // Errors write nothing.
    let mut out = [7u32; 2];
    let (mut w, mut t) = (91u32, 92u32);
    assert_eq!(
        unsafe { sofel_font_meta_tags(core::ptr::null(), 0, out.as_mut_ptr(), 2, &mut w, &mut t) },
        NULL
    );
    assert_eq!(
        unsafe { sofel_font_meta_tags(font, 0, core::ptr::null_mut(), 1, &mut w, &mut t) },
        NULL
    );
    assert_eq!(
        unsafe {
            sofel_font_feature_characters(
                font,
                Tag::new(b"head").to_u32(),
                0,
                0,
                out.as_mut_ptr(),
                2,
                &mut w,
                &mut t,
            )
        },
        INVALID_ARGUMENT
    );
    let mut ids = FeatureNameIds::default();
    assert_eq!(
        unsafe { sofel_font_feature_name_ids(font, 0, 0, &mut ids) },
        INVALID_ARGUMENT
    );
    let mut v = 99;
    for d in [0, 1, 3, 8, -1] {
        assert_eq!(
            unsafe {
                sofel_layout_optical_bound(
                    font,
                    core::ptr::null(),
                    core::ptr::null(),
                    0,
                    d,
                    1,
                    &mut v,
                )
            },
            INVALID_ARGUMENT
        );
    }
    assert_eq!((w, t, out, v), (91, 92, [7; 2], 99));
    unsafe { sofel_font_destroy(font.cast_mut().cast()) };
}

#[test]
fn adr0189_a3_c_functions_agree_with_rust() {
    for (name, bytes) in fixture::cases() {
        check_font(name, &bytes);
    }
}
