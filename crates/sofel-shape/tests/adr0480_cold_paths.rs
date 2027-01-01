//! Integration parity tests for root ADR 0480 (I1–I3):
//! - I1: Cold `LazyLayoutCache` threshold = 16 boundary (`len = 16` vs `17` vs reused buffer).
//! - I2: Cold `ChainContext` fmt 3 `bt + in + la` length cutoff, `HAS_MARKS == 0`
//!   `IGNORE_MARKS`, and sanitized `Extension` lookup parity against `with_eager_lookups()`.
//! - I3: Inline stack `ot_tags` (`-x-hbsc-`/`-x-hbot-`) and `MapBuilder` stage/lookup
//!   compilation parity.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]

mod support;

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_shape::{
    BufferFlags, Direction, GlyphInfo, GlyphPosition, Language, ResolvedProperties, Scale, Script,
    ShapePlan, UnicodeBuffer, ot_tags_from_script_and_language, ot_tags_to_script_and_language,
    shape,
};

#[derive(Debug, PartialEq, Eq)]
struct ShapedGlyph {
    glyph: u32,
    cluster: u32,
    flags: u32,
    x_advance: i32,
    y_advance: i32,
    x_offset: i32,
    y_offset: i32,
}

fn to_shaped(infos: &[GlyphInfo], positions: &[GlyphPosition]) -> Vec<ShapedGlyph> {
    infos
        .iter()
        .zip(positions.iter())
        .map(|(i, p)| ShapedGlyph {
            glyph: i.glyph,
            cluster: i.cluster,
            flags: i.flags.0,
            x_advance: p.x_advance,
            y_advance: p.y_advance,
            x_offset: p.x_offset,
            y_offset: p.y_offset,
        })
        .collect()
}

fn push_cps(buf: &mut UnicodeBuffer, cps: &[u32]) {
    for (idx, &cp) in cps.iter().enumerate() {
        buf.push(cp, idx as u32);
    }
}

fn shape_with_plan_out(
    font: &Font<'_>,
    plan: &ShapePlan<'_>,
    cps: &[u32],
    reusable: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let mut buf = reusable.unwrap_or_default();
    buf.clear();
    buf.set_flags(BufferFlags::DEFAULT);
    push_cps(&mut buf, cps);
    let out = shape(font.default_instance(), &Scale::unscaled(font), plan, buf);
    let shaped = to_shaped(out.glyph_infos(), out.glyph_positions());
    (shaped, out.into_unicode())
}

fn assert_cold_and_warm_parity(
    label: &str,
    font: &Font<'_>,
    props: ResolvedProperties,
    runs: &[&[u32]],
) {
    let inst = font.default_instance();
    let lazy_plan = ShapePlan::new(inst, props.clone(), &[]);
    let eager_plan = ShapePlan::new(inst, props, &[]).with_eager_lookups();

    let mut lazy_warm: Option<UnicodeBuffer> = None;
    let mut eager_warm: Option<UnicodeBuffer> = None;
    for (idx, cps) in runs.iter().enumerate() {
        let (lazy_cold, _) = shape_with_plan_out(font, &lazy_plan, cps, None);
        let (eager_cold, _) = shape_with_plan_out(font, &eager_plan, cps, None);
        assert_eq!(
            lazy_cold, eager_cold,
            "{label} run {idx}: cold lazy vs eager mismatch"
        );

        let (lazy_res, next_lazy) = shape_with_plan_out(font, &lazy_plan, cps, lazy_warm);
        let (eager_res, next_eager) = shape_with_plan_out(font, &eager_plan, cps, eager_warm);
        lazy_warm = Some(next_lazy);
        eager_warm = Some(next_eager);
        assert_eq!(
            lazy_res, lazy_cold,
            "{label} run {idx}: warm lazy vs cold lazy mismatch"
        );
        assert_eq!(
            eager_res, eager_cold,
            "{label} run {idx}: warm eager vs cold eager mismatch"
        );
    }
}

fn u16be(v: u16) -> [u8; 2] {
    v.to_be_bytes()
}

fn extension_subtable(inner_ty: u16, inner: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(8 + inner.len());
    out.extend_from_slice(&u16be(1));
    out.extend_from_slice(&u16be(inner_ty));
    out.extend_from_slice(&8u32.to_be_bytes());
    out.extend_from_slice(inner);
    out
}

fn chain_fmt3_subtable(
    bt: &[&[u16]],
    input: &[&[u16]],
    la: &[&[u16]],
    records: &[(u16, u16)],
) -> Vec<u8> {
    let header_len =
        2 + 2 + bt.len() * 2 + 2 + input.len() * 2 + 2 + la.len() * 2 + 2 + records.len() * 4;
    let mut cov_bytes = Vec::new();
    let mut header = Vec::new();
    header.extend_from_slice(&u16be(3));

    header.extend_from_slice(&u16be(bt.len() as u16));
    for g in bt {
        header.extend_from_slice(&u16be((header_len + cov_bytes.len()) as u16));
        cov_bytes.extend_from_slice(&support::coverage(g));
    }
    header.extend_from_slice(&u16be(input.len() as u16));
    for g in input {
        header.extend_from_slice(&u16be((header_len + cov_bytes.len()) as u16));
        cov_bytes.extend_from_slice(&support::coverage(g));
    }
    header.extend_from_slice(&u16be(la.len() as u16));
    for g in la {
        header.extend_from_slice(&u16be((header_len + cov_bytes.len()) as u16));
        cov_bytes.extend_from_slice(&support::coverage(g));
    }
    header.extend_from_slice(&u16be(records.len() as u16));
    for &(seq, lk) in records {
        header.extend_from_slice(&u16be(seq));
        header.extend_from_slice(&u16be(lk));
    }
    header.extend_from_slice(&cov_bytes);
    header
}

#[test]
fn adr0480_i1_cold_digest_threshold_16_and_reused_buffer_parity() {
    let map: Vec<(u32, u16)> = (b'a'..=b'z')
        .enumerate()
        .map(|(i, c)| (u32::from(c), (i + 1) as u16))
        .collect();
    let advances = vec![500u16; 32];
    let gsub = support::simple_layout(
        &[b"liga", b"calt"],
        vec![
            // lookup 0: 'a' -> glyph 20
            support::lookup(1, 0, vec![support::single_subst(&[(1, 20)])]),
            // lookup 1: ChainContext fmt=3 ('a', 'b') -> apply lookup 0 at seq 0
            support::lookup(
                6,
                0,
                vec![chain_fmt3_subtable(&[], &[&[1]], &[&[2]], &[(0, 0)])],
            ),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(20, 2, -40)])],
    );
    let bytes = support::font(32, &map, &advances, vec![(b"GSUB", gsub), (b"GPOS", gpos)]);
    let font = Font::new(&bytes, 0).unwrap();
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };

    let run15: Vec<u32> = std::iter::repeat_n([0x61u32, 0x62, 0x63], 5)
        .flatten()
        .collect(); // len 15
    let mut run16 = run15.clone();
    run16.push(0x61); // len 16 (threshold boundary: deferred when cold)
    let mut run17 = run16.clone();
    run17.push(0x62); // len 17 (above threshold: eager digest even when cold)

    assert_cold_and_warm_parity(
        "len_15_16_17",
        &font,
        props,
        &[&run15, &run16, &run17, &run16],
    );
}

#[test]
fn adr0480_i2_chain_fmt3_cutoff_has_marks_and_extension_parity() {
    // Glyphs: 'a'=1(base), 'b'=2(base), 'c'=3(base), 'x'=4(base), 'd'=5(base),
    // combining mark U+0301=6(mark), plus subst outputs 10, 11.
    let map: &[(u32, u16)] = &[
        (0x0061, 1),
        (0x0062, 2),
        (0x0063, 3),
        (0x0078, 4),
        (0x0064, 5),
        (0x0301, 6),
    ];
    let advances = vec![500u16; 16];
    let gdef = support::gdef(&[
        (1, 1),
        (2, 1),
        (3, 1),
        (4, 1),
        (5, 1),
        (6, 3),
        (10, 1),
        (11, 1),
    ]);

    // Lookup 0: 'a' -> 10
    // Lookup 1 (Chain fmt 3, 2 bt + 1 in + 2 la = 5): cutoff for len < 5, hits at len == 5.
    // Lookup 2 (IGNORE_MARKS=0x0008, Extension Single): 'b' -> 11, 'c' -> 11
    // Lookup 3 (Chain fmt 3 with IGNORE_MARKS=0x0008, 1 bt ['b'] + 1 in ['c'] + 1 la ['d']):
    //   nested lookup 4 (`ext_single_2`) targets glyph 4 ('x'), so this exercises matching
    //   and eager parity both with NO marks (HAS_MARKS==0) and WITH mark (HAS_MARKS!=0).
    // Lookup 4 (Extension Single, duplicated in feature): 'x' -> 10
    let chain_len5 = chain_fmt3_subtable(&[&[1], &[2]], &[&[3]], &[&[4], &[5]], &[(0, 0)]);
    let chain_ignore_marks = chain_fmt3_subtable(&[&[2]], &[&[3]], &[&[5]], &[(0, 4)]);
    let ext_single_1 = extension_subtable(1, &support::single_subst(&[(2, 11), (3, 11)]));
    let ext_single_2 = extension_subtable(1, &support::single_subst(&[(4, 10)]));
    let gsub = support::simple_layout(
        &[b"calt", b"liga"],
        vec![
            support::lookup(1, 0, vec![support::single_subst(&[(1, 10)])]),
            support::lookup(6, 0, vec![chain_len5]),
            support::lookup(7, 0x0008, vec![ext_single_1]),
            support::lookup(6, 0x0008, vec![chain_ignore_marks]),
            support::lookup(7, 0, vec![ext_single_2]),
        ],
    );
    let gpos_chain = chain_fmt3_subtable(&[&[11]], &[&[11]], &[&[5]], &[(0, 1)]);
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![
            support::lookup(8, 0x0008, vec![gpos_chain]),
            support::lookup(
                9,
                0x0008,
                vec![extension_subtable(1, &support::single_pos(&[11], 20, 30))],
            ),
        ],
    );
    let bytes = support::font(
        16,
        map,
        &advances,
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };

    assert_cold_and_warm_parity(
        "chain_cutoff_marks_ext",
        &font,
        props,
        &[
            &[0x61, 0x62, 0x63],                   // len 3 < 5: chain_len5 cutoff active
            &[0x61, 0x62, 0x63, 0x78, 0x64],       // len 5 == 5: chain_len5 active + HAS_MARKS == 0
            &[0x62, 0x0301, 0x63, 0x64],           // HAS_MARKS != 0 + IGNORE_MARKS
            &[0x61, 0x62, 0x63, 0x78, 0x64, 0x62], // reused buffer with mixed marks
        ],
    );
}

#[test]
fn adr0480_i3_inline_ot_tags_and_map_compile_parity() {
    // 1. Public tag conversion functions cover private-use subtags (-x-hbsc-, -x-hbot-)
    //    and multi-tag scripts/languages cleanly.
    let lang = Language::new(b"fa-x-hbsc-arab-hbot-FAR").unwrap();
    let (s_tags, l_tags) =
        ot_tags_from_script_and_language(Script::from_iso15924(b"Arab"), Some(&lang));
    assert_eq!(s_tags, vec![Tag::new(b"arab")]);
    assert_eq!(l_tags, vec![Tag::new(b"FAR ")]);

    let hex_lang = Language::new(b"x-hbsc-61726162-hbot-41524120").unwrap();
    let (s_hex, l_hex) =
        ot_tags_from_script_and_language(Script::from_iso15924(b"Deva"), Some(&hex_lang));
    assert_eq!(s_hex, vec![Tag::new(b"arab")]);
    assert_eq!(l_hex, vec![Tag::new(b"ARA ")]);

    let (rt_script, rt_lang) =
        ot_tags_to_script_and_language(Tag::new(b"deva"), Some(Tag::new(b"HIN ")));
    assert_eq!(rt_script, Script::from_iso15924(b"Deva"));
    assert!(rt_lang.is_some());

    // 2. Arabic shaper + MapBuilder stages/lookups + duplicate lookup merge + kern/mark
    //    match ShapePlan::with_eager_lookups().
    let map: &[(u32, u16)] = &[
        (0x0627, 1), // Alef
        (0x0628, 2), // Beh
        (0x062A, 3), // Teh
        (0x064E, 4), // Fatha
    ];
    let advances = vec![500u16; 12];
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 1), (4, 3), (8, 1)]);
    // Feature list exercising Arabic plan compilation across multiple features.
    // Note: `support::simple_layout` assigns `vec![i as u16]` per feature.
    let gsub = support::simple_layout(
        &[b"init", b"medi", b"fina", b"isol", b"ccmp"],
        vec![
            support::lookup(1, 0, vec![support::single_subst(&[(2, 8)])]),
            support::lookup(1, 0, vec![support::single_subst(&[(1, 7)])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"kern", b"mark"],
        vec![
            support::lookup(2, 0, vec![support::pair_pos(8, 1, -30)]),
            support::lookup(
                4,
                0,
                vec![support::mark_base(&[(4, 100, 200)], &[(8, 150, 250)])],
            ),
        ],
    );
    let bytes = support::font(
        12,
        map,
        &advances,
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&bytes, 0).unwrap();
    let arab_props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Script::from_iso15924(b"Arab"),
        language: Language::new(b"ar"),
    };
    assert_cold_and_warm_parity(
        "arabic_plan_map",
        &font,
        arab_props,
        &[&[0x0628, 0x064E, 0x0627], &[0x0628, 0x062A, 0x0627]],
    );
}
