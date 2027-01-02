//! Tests for root ADR 0501 (`AB1` 2D flat LUTs and forward-only `Chain2` decision tries).

#![allow(
    unsafe_code,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::expect_used,
    clippy::unwrap_used
)]

mod support;

#[path = "support/chain.rs"]
mod chain;

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

static TEST_SERIAL: Mutex<()> = Mutex::new(());

use sofel_font::{Font, HbScale};
use sofel_shape::{
    Direction, Feature, GlyphBuffer, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};
use support::build::{Buf, HeadSpec, cmap, cmap12_13, head, hhea, hmtx, maxp05, sfnt};
use support::{LookupSpec, gdef, lang, layout, ligature_subst, lookup, single_pos, single_subst};

struct CountingAlloc;

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

#[global_allocator]
static ALLOCATOR: CountingAlloc = CountingAlloc;

// SAFETY: Forwards all allocations unchanged to `std::alloc::System`.
unsafe impl GlobalAlloc for CountingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: Same invariants as `GlobalAlloc::alloc`, forwarded to `System`.
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: Same invariants as `GlobalAlloc::alloc_zeroed`, forwarded to `System`.
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` and `layout` come from `System` via `CountingAlloc`.
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::Relaxed);
        // SAFETY: `ptr` and `layout` come from `System` via `CountingAlloc`.
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

fn count_allocs(f: impl FnOnce()) -> usize {
    let before = ALLOC_COUNT.load(Ordering::Relaxed);
    f();
    ALLOC_COUNT.load(Ordering::Relaxed).saturating_sub(before)
}

#[derive(Debug, PartialEq, Eq)]
struct ShapedSnapshot {
    glyphs: Vec<(u32, i32, i32, i32, i32, GlyphFlags)>,
}

fn snapshot_shaped(buf: &GlyphBuffer) -> ShapedSnapshot {
    let glyphs = buf
        .glyph_infos()
        .iter()
        .zip(buf.glyph_positions())
        .map(|(info, pos)| {
            (
                info.glyph,
                pos.x_offset,
                pos.y_offset,
                pos.x_advance,
                pos.y_advance,
                info.flags,
            )
        })
        .collect();
    ShapedSnapshot { glyphs }
}

fn gdef_with_mark_set(classes: &[(u16, u16)], mark_set_glyphs: &[u16]) -> Vec<u8> {
    let mut classes = classes.to_vec();
    classes.sort();
    let mut cd = Buf::new().u16(2).u16(classes.len() as u16);
    for (g, c) in &classes {
        cd = cd.u16(*g).u16(*g).u16(*c);
    }
    let cd = cd.done();
    let cov = support::coverage(mark_set_glyphs);
    let cd_off = 14u16;
    let mgs_off = cd_off + cd.len() as u16;
    let mut mgs = Buf::new().u16(1).u16(1).u32(8).bytes(&cov).done();
    let mut out = Buf::new()
        .u32(0x0001_0002)
        .u16(cd_off)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(mgs_off)
        .bytes(&cd)
        .done();
    out.append(&mut mgs);
    out
}

fn gdef_with_attach_classes(classes: &[(u16, u16)], mark_attach_classes: &[(u16, u16)]) -> Vec<u8> {
    let mut classes = classes.to_vec();
    classes.sort();
    let mut cd = Buf::new().u16(2).u16(classes.len() as u16);
    for (g, c) in &classes {
        cd = cd.u16(*g).u16(*g).u16(*c);
    }
    let cd = cd.done();

    let mut mac = mark_attach_classes.to_vec();
    mac.sort();
    let mut mcd = Buf::new().u16(2).u16(mac.len() as u16);
    for (g, c) in &mac {
        mcd = mcd.u16(*g).u16(*g).u16(*c);
    }
    let mcd = mcd.done();

    let cd_off = 12u16;
    let mac_off = cd_off + cd.len() as u16;
    Buf::new()
        .u32(0x0001_0000)
        .u16(cd_off)
        .u16(0)
        .u16(0)
        .u16(mac_off)
        .bytes(&cd)
        .bytes(&mcd)
        .done()
}

fn build_chain2_test_font(
    sub_flag: u16,
    mark_set: Option<u16>,
    gdef_bytes: Vec<u8>,
    subtables: Vec<Vec<u8>>,
    map: &[(u32, u16)],
    script_tag: &[u8; 4],
) -> Vec<u8> {
    let lkp0 = lookup(
        1,
        0,
        vec![single_subst(&[
            (10, 30),
            (11, 31),
            (12, 32),
            (13, 33),
            (24, 34),
        ])],
    );
    let lkp1 = lookup(
        1,
        0,
        vec![single_subst(&[
            (10, 40),
            (11, 41),
            (12, 42),
            (13, 43),
            (24, 44),
        ])],
    );
    let lkp2 = lookup(
        1,
        0,
        vec![single_subst(&[
            (10, 50),
            (11, 51),
            (12, 52),
            (13, 53),
            (24, 54),
        ])],
    );
    let ctx_lkp = LookupSpec {
        ty: 6,
        flag: sub_flag,
        subtables,
        mark_set,
    };
    let gsub = layout(
        &[(script_tag, vec![lang(None, &[0])])],
        &[(b"calt", vec![3])],
        &[lkp0, lkp1, lkp2, ctx_lkp],
    );
    let groups: Vec<(u32, u32, u32)> = map.iter().map(|&(c, g)| (c, c, u32::from(g))).collect();
    let long = vec![(500u16, 0i16); 64];
    let mut tables = vec![
        (b"GDEF", gdef_bytes),
        (b"GSUB", gsub),
        (b"cmap", cmap(&[(3, 10, cmap12_13(12, &groups))])),
        (
            b"head",
            head(HeadSpec {
                units_per_em: 1000,
                ..HeadSpec::default()
            }),
        ),
        (b"hhea", hhea(64)),
        (b"hmtx", hmtx(&long, &[])),
        (b"maxp", maxp05(64)),
    ];
    tables.sort_by_key(|t| *t.0);
    sfnt(&tables)
}

fn shape_warm_and_compare_eager(
    font_bytes: &[u8],
    script: Option<Script>,
    text: &str,
    features: &[Feature],
) -> ShapedSnapshot {
    let f = Font::for_shaping(font_bytes, 0).expect("valid font");
    let inst = f.default_instance();
    let scale = Scale::new(HbScale::new(1000, 1000, f.hb_units_per_em()), 16, 16);
    let props = ResolvedProperties {
        script,
        direction: Direction::Ltr,
        language: None,
    };
    let lazy_plan = ShapePlan::new(inst, props.clone(), features);
    let eager_plan = ShapePlan::new(inst, props, features).with_eager_lookups();

    let mut lazy_buf = UnicodeBuffer::new();
    for _ in 0..3 {
        lazy_buf.push_utf8(text.as_bytes(), 0, None);
        let shaped = shape(inst, &scale, &lazy_plan, lazy_buf);
        lazy_buf = shaped.into_unicode();
    }
    lazy_buf.push_utf8(text.as_bytes(), 0, None);
    let lazy_out = shape(inst, &scale, &lazy_plan, lazy_buf);
    let lazy_snap = snapshot_shaped(&lazy_out);

    let mut eager_buf = UnicodeBuffer::new();
    eager_buf.push_utf8(text.as_bytes(), 0, None);
    let eager_out = shape(inst, &scale, &eager_plan, eager_buf);
    let eager_snap = snapshot_shaped(&eager_out);

    assert_eq!(
        lazy_snap, eager_snap,
        "lazy AB1 must match eager plan for text={text:?}"
    );
    lazy_snap
}

#[test]
fn adr0501_i1_chain_lut2d_and_fore_trie_rule_order_parity() {
    let _serial = TEST_SERIAL.lock().unwrap();
    let map: Vec<(u32, u16)> = (0u16..10).map(|i| (0x61 + u32::from(i), 10 + i)).collect();
    let cls = chain::class_def(
        &(0u16..10)
            .map(|i| (10 + i, 10 + i, i + 1))
            .collect::<Vec<_>>(),
    );
    let gdef_t = gdef(&(10u16..20).map(|g| (g, 1)).collect::<Vec<_>>());

    // Subtable 0: Bt1La1 (1,0,1), duplicate `(1, 3)` at rule 0 (-> lookup 0) and rule 7 (-> lookup 1).
    let mut bt1_la1 = vec![Some(chain::chain_rule(&[1], &[], &[3], &[(0, 0)]))];
    for k in 2u16..8 {
        bt1_la1.push(Some(chain::chain_rule(&[k], &[], &[k + 1], &[(0, 1)])));
    }
    bt1_la1.push(Some(chain::chain_rule(&[1], &[], &[3], &[(0, 1)])));
    let sub_bt1la1 = chain::chain_classes(&[10], &cls, &[None, Some(chain::rule_set(&bt1_la1))]);

    // Subtable 1: La2 (0,0,2), duplicate `(2, 4)` at rule 0 (-> lookup 0) and rule 7 (-> lookup 1).
    let mut la2 = vec![Some(chain::chain_rule(&[], &[], &[2, 4], &[(0, 0)]))];
    for k in 3u16..9 {
        la2.push(Some(chain::chain_rule(&[], &[], &[k, k], &[(0, 1)])));
    }
    la2.push(Some(chain::chain_rule(&[], &[], &[2, 4], &[(0, 1)])));
    let sub_la2 = chain::chain_classes(&[11], &cls, &[None, None, Some(chain::rule_set(&la2))]);

    // Subtable 2: Bt2 (2,0,0), duplicate `(1, 3)` (bt[0]='a'(1), bt[1]='c'(3)) at rule 0 (-> lookup 0) and rule 7 (-> lookup 1).
    let mut bt2 = vec![Some(chain::chain_rule(&[1, 3], &[], &[], &[(0, 0)]))];
    for k in 4u16..10 {
        bt2.push(Some(chain::chain_rule(&[k, k], &[], &[], &[(0, 1)])));
    }
    bt2.push(Some(chain::chain_rule(&[1, 3], &[], &[], &[(0, 1)])));
    let sub_bt2 = chain::chain_classes(
        &[12],
        &cls,
        &[None, None, None, Some(chain::rule_set(&bt2))],
    );

    // Subtable 3: 67 rules with bt==0, fore>=2 (`AB1b` threshold >= 65) triggered on 'd' (g13, class 4):
    // rule 0: shorter `(in=[2], la=[])` -> lookup 2 on seq 1 (`b`->51)
    // rule 1: longer `(in=[2], la=[3])` -> lookup 0 on seq 1 (`b`->31)
    // rule 2: multi-step `AXIS_IN` + `AXIS_LA` `(in=[3, 4], la=[5])` (`"ddee"`? `d`(4) + `c`(3) `d`(4) `e`(5)!) -> lookup 1 on seq 0 (`d`->43)
    // rule 3: mixed `(in=[3], la=[5])` (`d` + `c` + `e` -> lookup 0 on seq 0 `d`->33)
    // rule 4: `(in=[], la=[5, 6])` -> lookup 1 on seq 0 (`d`->43)
    // Also includes null rule `None` and empty set coverage below.
    let mut fore66 = vec![
        Some(chain::chain_rule(&[], &[2], &[], &[(1, 2)])),
        Some(chain::chain_rule(&[], &[2], &[3], &[(1, 0)])),
        Some(chain::chain_rule(&[], &[3, 4], &[5], &[(0, 1)])),
        Some(chain::chain_rule(&[], &[3], &[5], &[(0, 0)])),
        Some(chain::chain_rule(&[], &[], &[5, 6], &[(0, 1)])),
        None,
    ];
    for k in 0u16..62 {
        let a = 1 + (k % 8);
        let b = 1 + ((k / 8) % 8);
        fore66.push(Some(chain::chain_rule(&[], &[], &[a, b], &[(0, 1)])));
    }
    let sub_fore = chain::chain_classes(
        &[13],
        &cls,
        &[
            Some(chain::rule_set(&[])),
            None,
            None,
            None,
            Some(chain::rule_set(&fore66)),
        ],
    );

    let font_bytes = build_chain2_test_font(
        0,
        None,
        gdef_t,
        vec![sub_bt1la1, sub_la2, sub_bt2, sub_fore],
        &map,
        b"DFLT",
    );

    let latn = Script::from_iso15924(b"Latn");
    for text in [
        "aac", "bbd", "cac", "baj", "badb", "dbc", "dcde", "dce", "defg", "d", "dj",
    ] {
        shape_warm_and_compare_eager(&font_bytes, latn, text, &[]);
    }

    let snap_bt1la1 = shape_warm_and_compare_eager(&font_bytes, latn, "aac", &[]);
    assert_eq!(snap_bt1la1.glyphs[1].0, 30);
    let snap_la2 = shape_warm_and_compare_eager(&font_bytes, latn, "bbd", &[]);
    assert_eq!(snap_la2.glyphs[0].0, 31);
    let snap_bt2 = shape_warm_and_compare_eager(&font_bytes, latn, "cac", &[]);
    assert_eq!(snap_bt2.glyphs[2].0, 32);
    let snap_fore = shape_warm_and_compare_eager(&font_bytes, latn, "dbc", &[]);
    assert_eq!(snap_fore.glyphs[1].0, 51);
    let snap_multi_in = shape_warm_and_compare_eager(&font_bytes, latn, "dcde", &[]);
    assert_eq!(snap_multi_in.glyphs[0].0, 43);
    let snap_in_la = shape_warm_and_compare_eager(&font_bytes, latn, "dce", &[]);
    assert_eq!(snap_in_la.glyphs[0].0, 33);
}

#[test]
fn adr0501_i2_di_ignore_marks_mark_set_mask_syllable_and_oor_parity() {
    let _serial = TEST_SERIAL.lock().unwrap();
    let mut map: Vec<(u32, u16)> = (0u16..10).map(|i| (0x61 + u32::from(i), 10 + i)).collect();
    map.push((0x200C, 20));
    map.push((0x200D, 21));
    map.push((0x0300, 22));
    map.push((0x0301, 23));
    map.push((0x0915, 24));
    map.push((0x094D, 25));
    map.push((0x0930, 26));
    map.push((0x0940, 27));

    let mut cls_ranges: Vec<(u16, u16, u16)> =
        (0u16..10).map(|i| (10 + i, 10 + i, i + 1)).collect();
    cls_ranges.push((22, 22, 2));
    cls_ranges.push((23, 23, 3));
    cls_ranges.push((24, 24, 1));
    cls_ranges.push((25, 25, 2));
    cls_ranges.push((26, 26, 3));
    cls_ranges.push((27, 27, 4));
    let cls = chain::class_def(&cls_ranges);

    let mut gdef_classes: Vec<(u16, u16)> = (10u16..20).map(|g| (g, 1)).collect();
    gdef_classes.push((22, 3));
    gdef_classes.push((23, 3));
    gdef_classes.push((24, 1));
    gdef_classes.push((25, 3));
    gdef_classes.push((26, 1));
    gdef_classes.push((27, 3));

    let mut bt1_la1 = vec![Some(chain::chain_rule(&[2], &[], &[3], &[(0, 0)]))];
    for k in 3u16..10 {
        bt1_la1.push(Some(chain::chain_rule(&[k], &[], &[k], &[(0, 1)])));
    }
    let sub_bt1 = chain::chain_classes(&[10], &cls, &[None, Some(chain::rule_set(&bt1_la1))]);

    let mut fore65 = vec![Some(chain::chain_rule(&[], &[2], &[3], &[(0, 0)]))];
    for k in 0u16..64 {
        let a = 1 + (k % 8);
        let b = 1 + ((k / 8) % 8);
        fore65.push(Some(chain::chain_rule(&[], &[], &[a, b], &[(0, 1)])));
    }
    let sub_fore = chain::chain_classes(
        &[13],
        &cls,
        &[None, None, None, None, Some(chain::rule_set(&fore65))],
    );

    let latn = Script::from_iso15924(b"Latn");
    let font_ignore_marks = build_chain2_test_font(
        0x0008,
        None,
        gdef(&gdef_classes),
        vec![sub_bt1.clone(), sub_fore.clone()],
        &map,
        b"DFLT",
    );
    for text in [
        "b\u{0300}a\u{0301}c",
        "b\u{200C}a\u{200D}c",
        "d\u{0300}b\u{0301}c",
        "d\u{200D}bc",
        "jaj",
        "dbj",
    ] {
        shape_warm_and_compare_eager(&font_ignore_marks, latn, text, &[]);
    }

    let font_mark_set = build_chain2_test_font(
        0,
        Some(0),
        gdef_with_mark_set(&gdef_classes, &[22]),
        vec![sub_bt1, sub_fore],
        &map,
        b"DFLT",
    );
    for text in [
        "b\u{0301}a\u{0301}c",
        "b\u{0300}ac",
        "d\u{0301}b\u{0301}c",
        "d\u{0300}bc",
    ] {
        shape_warm_and_compare_eager(&font_mark_set, latn, text, &[]);
    }

    let partial_calt = [Feature::parse(b"calt[0:1]").expect("feature")];
    shape_warm_and_compare_eager(&font_ignore_marks, latn, "dbc", &partial_calt);

    let deva = Script::from_iso15924(b"Deva");
    let deva_rules = chain::chain_classes(&[24], &cls, &[None, Some(chain::rule_set(&bt1_la1))]);
    let font_deva = build_chain2_test_font(
        0,
        None,
        gdef(&gdef_classes),
        vec![deva_rules],
        &map,
        b"deva",
    );
    for text in [
        "\u{0930}\u{0915}\u{094D}\u{0930}\u{0940}",
        "\u{0915}\u{0940}\u{0915}\u{0940}",
        // `per_syllable && has_di` (ZWJ and ZWNJ inside and across Devanagari syllables).
        "\u{0930}\u{0915}\u{200D}\u{094D}\u{0930}\u{0940}",
        "\u{0915}\u{200C}\u{0940}\u{0915}\u{0940}",
    ] {
        shape_warm_and_compare_eager(&font_deva, deva, text, &[]);
    }

    // 5. MarkAttachmentType (`0x0200` -> keeps mark attach class 2 (`\u{0300}`), skips class 1 (`\u{0301}`)).
    let sub_bt1_b = chain::chain_classes(&[10], &cls, &[None, Some(chain::rule_set(&bt1_la1))]);
    let mut fore65_b = vec![Some(chain::chain_rule(&[], &[2], &[3], &[(0, 0)]))];
    for k in 0u16..64 {
        let a = 1 + (k % 8);
        let b = 1 + ((k / 8) % 8);
        fore65_b.push(Some(chain::chain_rule(&[], &[], &[a, b], &[(0, 1)])));
    }
    let sub_fore_b = chain::chain_classes(
        &[13],
        &cls,
        &[None, None, None, None, Some(chain::rule_set(&fore65_b))],
    );
    let font_mat = build_chain2_test_font(
        0x0200,
        None,
        gdef_with_attach_classes(&gdef_classes, &[(22, 2), (23, 1)]),
        vec![sub_bt1_b.clone(), sub_fore_b.clone()],
        &map,
        b"DFLT",
    );
    for text in [
        "b\u{0301}a\u{0301}c",
        "b\u{0300}ac",
        "d\u{0301}b\u{0301}c",
        "d\u{0300}bc",
    ] {
        shape_warm_and_compare_eager(&font_mat, latn, text, &[]);
    }

    // 6. IGNORE_BASE_GLYPHS (`0x0002`) and IGNORE_LIGATURES (`0x0004`) + `lig_id != 0` delegation (`LigatureSubst`).
    // Add a ligature `'e' + 'f' -> g28` (GDEF class 2 Ligature) and `g28 + \u{0300}` (`lig_id != 0`) covered by `fore65` (`has_in`).
    let mut cls_lig_ranges = cls_ranges.clone();
    cls_lig_ranges.push((28, 28, 4));
    let cls_lig = chain::class_def(&cls_lig_ranges);
    let mut gdef_lig = gdef_classes.clone();
    gdef_lig.push((28, 2)); // Class 2 = Ligature

    let sub_bt1_base =
        chain::chain_classes(&[10], &cls_lig, &[None, Some(chain::rule_set(&bt1_la1))]);

    let font_ignore_base = build_chain2_test_font(
        0x0002,
        None,
        gdef(&gdef_lig),
        vec![sub_bt1_base],
        &map,
        b"DFLT",
    );
    shape_warm_and_compare_eager(&font_ignore_base, latn, "b\u{0300}ac", &[]);

    // Font with `LigatureSubst` (`'e' + 'f' -> g28`, `'e' + 'g' -> g29`, assigning `lig_id != 0`), then `Chain2` with `IGNORE_LIGATURES` (`0x0004`) + `Fore65` (`has_in`).
    let ss0 = lookup(1, 0, vec![single_subst(&[(10, 30), (13, 33), (28, 38)])]);
    let ss1 = lookup(1, 0, vec![single_subst(&[(10, 40), (13, 43), (28, 48)])]);
    let lig2 = lookup(4, 0, vec![ligature_subst(14, &[(&[15], 28), (&[16], 29)])]);
    let mut cls_lig2_ranges = cls_lig_ranges;
    cls_lig2_ranges.push((29, 29, 4));
    let cls_lig2 = chain::class_def(&cls_lig2_ranges);
    let sub_fore_lig2 = chain::chain_classes(
        &[13, 28, 29],
        &cls_lig2,
        &[None, None, None, None, Some(chain::rule_set(&fore65_b))],
    );
    let ctx3 = LookupSpec {
        ty: 6,
        flag: 0x0004, // IGNORE_LIGATURES
        subtables: vec![sub_fore_lig2],
        mark_set: None,
    };
    let gsub_lig2 = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"liga", vec![2]), (b"calt", vec![3])],
        &[ss0, ss1, lig2, ctx3],
    );
    let mut gdef_lig2 = gdef_lig;
    gdef_lig2.push((29, 2));
    let gdef_lig_bytes = gdef(&gdef_lig2);
    let groups: Vec<(u32, u32, u32)> = map.iter().map(|&(c, g)| (c, c, u32::from(g))).collect();
    let long = vec![(500u16, 0i16); 64];
    let mut tables = vec![
        (b"GDEF", gdef_lig_bytes),
        (b"GSUB", gsub_lig2),
        (b"cmap", cmap(&[(3, 10, cmap12_13(12, &groups))])),
        (
            b"head",
            head(HeadSpec {
                units_per_em: 1000,
                ..HeadSpec::default()
            }),
        ),
        (b"hhea", hhea(64)),
        (b"hmtx", hmtx(&long, &[])),
        (b"maxp", maxp05(64)),
    ];
    tables.sort_by_key(|t| *t.0);
    let font_lig_bytes = sfnt(&tables);
    // `ef` forms ligature g28 (`lig_id != 0`), followed by `bc` -> triggers `lig_id != 0` delegation inside `has_in` Fore65,
    // plus `d ef bc` -> g28 is skipped by `IGNORE_LIGATURES` (`0x0004`)!
    shape_warm_and_compare_eager(&font_lig_bytes, latn, "efbc", &[]);
    shape_warm_and_compare_eager(&font_lig_bytes, latn, "defbc", &[]);

    // 7. GPOS `ChainedContextPosFormat2` (lookup type 8) with `Bt1La1` (>=8 rules) and `Fore65` (>=65 rules).
    let pos0 = lookup(1, 0, vec![single_pos(&[10, 13], 15, 120)]);
    let pos1 = lookup(1, 0, vec![single_pos(&[10, 13], 5, 40)]);
    let ctx_pos = LookupSpec {
        ty: 8,
        flag: 0,
        subtables: vec![sub_bt1_b, sub_fore_b],
        mark_set: None,
    };
    let gpos = layout(
        &[(b"DFLT", vec![lang(None, &[0])])],
        &[(b"kern", vec![2])],
        &[pos0, pos1, ctx_pos],
    );
    let mut gpos_tables = vec![
        (b"GDEF", gdef(&gdef_classes)),
        (b"GPOS", gpos),
        (b"cmap", cmap(&[(3, 10, cmap12_13(12, &groups))])),
        (
            b"head",
            head(HeadSpec {
                units_per_em: 1000,
                ..HeadSpec::default()
            }),
        ),
        (b"hhea", hhea(64)),
        (b"hmtx", hmtx(&long, &[])),
        (b"maxp", maxp05(64)),
    ];
    gpos_tables.sort_by_key(|t| *t.0);
    let font_gpos_bytes = sfnt(&gpos_tables);
    let snap_gpos_lut = shape_warm_and_compare_eager(&font_gpos_bytes, latn, "bac", &[]);
    assert_eq!(snap_gpos_lut.glyphs[1].3, 620);
    let snap_gpos_trie = shape_warm_and_compare_eager(&font_gpos_bytes, latn, "dbc", &[]);
    assert_eq!(snap_gpos_trie.glyphs[0].3, 620);
}

#[test]
fn adr0501_i3_warm_reused_buffer_zero_alloc_and_reset_parity() {
    let _serial = TEST_SERIAL.lock().unwrap();
    let map: Vec<(u32, u16)> = (0u16..10).map(|i| (0x61 + u32::from(i), 10 + i)).collect();
    let cls = chain::class_def(
        &(0u16..10)
            .map(|i| (10 + i, 10 + i, i + 1))
            .collect::<Vec<_>>(),
    );
    let gdef_t = gdef(&(10u16..20).map(|g| (g, 1)).collect::<Vec<_>>());

    let mut bt1_la1 = vec![Some(chain::chain_rule(&[2], &[], &[3], &[(0, 0)]))];
    for k in 3u16..10 {
        bt1_la1.push(Some(chain::chain_rule(&[k], &[], &[k], &[(0, 1)])));
    }
    let sub_bt1 = chain::chain_classes(&[10], &cls, &[None, Some(chain::rule_set(&bt1_la1))]);

    let mut fore65 = vec![Some(chain::chain_rule(&[], &[2], &[3], &[(0, 0)]))];
    for k in 0u16..64 {
        let a = 1 + (k % 8);
        let b = 1 + ((k / 8) % 8);
        fore65.push(Some(chain::chain_rule(&[], &[], &[a, b], &[(0, 1)])));
    }
    let sub_fore = chain::chain_classes(
        &[13],
        &cls,
        &[None, None, None, None, Some(chain::rule_set(&fore65))],
    );

    let font_a_bytes = build_chain2_test_font(
        0,
        None,
        gdef_t.clone(),
        vec![sub_bt1, sub_fore],
        &map,
        b"DFLT",
    );
    let font_a = Font::for_shaping(&font_a_bytes, 0).expect("font a");
    let inst_a = font_a.default_instance();
    let scale = Scale::new(HbScale::new(1000, 1000, font_a.hb_units_per_em()), 16, 16);
    let props = ResolvedProperties {
        script: Script::from_iso15924(b"Latn"),
        direction: Direction::Ltr,
        language: None,
    };
    let plan_a = ShapePlan::new(inst_a, props.clone(), &[]);

    let sub_bt1_b = chain::chain_classes(
        &[10],
        &cls,
        &[
            None,
            Some(chain::rule_set(&{
                let mut v = vec![Some(chain::chain_rule(&[2], &[], &[3], &[(0, 1)]))];
                for k in 3u16..10 {
                    v.push(Some(chain::chain_rule(&[k], &[], &[k], &[(0, 0)])));
                }
                v
            })),
        ],
    );
    let font_b_bytes = build_chain2_test_font(0, None, gdef_t, vec![sub_bt1_b], &map, b"DFLT");
    let font_b = Font::for_shaping(&font_b_bytes, 0).expect("font b");
    let inst_b = font_b.default_instance();
    let plan_b = ShapePlan::new(inst_b, props.clone(), &[]);

    let mut buf = UnicodeBuffer::new();
    for _ in 0..4 {
        buf.push_utf8(b"bacdbc", 0, None);
        let shaped = shape(inst_a, &scale, &plan_a, buf);
        buf = shaped.into_unicode();
    }

    let mut warm_buf = Some(buf);
    let allocs = count_allocs(|| {
        for _ in 0..5 {
            let mut b = warm_buf.take().unwrap();
            b.push_utf8(b"bacdbc", 0, None);
            let shaped = shape(inst_a, &scale, &plan_a, b);
            assert_eq!(shaped.glyph_infos()[1].glyph, 30);
            assert_eq!(shaped.glyph_infos()[3].glyph, 33);
            b = shaped.into_unicode();
            warm_buf = Some(b);
        }
    });
    assert_eq!(allocs, 0, "warm reused AB1 shaping must allocate 0 bytes");

    let mut b = warm_buf.unwrap();
    // Multi-ShapePlan reuse on the same buffer before changing fonts: `calt` disabled vs enabled.
    let plan_no_calt = ShapePlan::new(
        inst_a,
        props.clone(),
        &[Feature::parse(b"-calt").expect("feat")],
    );
    let eager_no_calt = ShapePlan::new(inst_a, props, &[Feature::parse(b"-calt").expect("feat")])
        .with_eager_lookups();
    b.push_utf8(b"bacdbc", 0, None);
    let out_no_calt = shape(inst_a, &scale, &plan_no_calt, b);
    let mut eb = UnicodeBuffer::new();
    eb.push_utf8(b"bacdbc", 0, None);
    let eager_out_no_calt = shape(inst_a, &scale, &eager_no_calt, eb);
    assert_eq!(
        snapshot_shaped(&out_no_calt),
        snapshot_shaped(&eager_out_no_calt)
    );
    b = out_no_calt.into_unicode();

    // Alternate back to `plan_a` on the same buffer.
    b.push_utf8(b"bacdbc", 0, None);
    let out_a_again = shape(inst_a, &scale, &plan_a, b);
    assert_eq!(out_a_again.glyph_infos()[1].glyph, 30);
    b = out_a_again.into_unicode();

    b.push_utf8(b"bac", 0, None);
    let shaped_b = shape(inst_b, &scale, &plan_b, b);
    assert_eq!(
        shaped_b.glyph_infos()[1].glyph,
        40,
        "reset_tables must invalidate AB1 cache across fonts"
    );
}
