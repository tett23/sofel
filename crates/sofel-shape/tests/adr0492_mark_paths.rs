//! Parity tests for root ADR 0492 I1 (`apply_known_marks`, `mark_target` immediate-prev
//! fast path, and `place_mark` non-cursive check).

#![allow(
    clippy::all,
    clippy::pedantic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::cast_sign_loss
)]

mod support;

use sofel_font::{Font, read::Tag};
use sofel_shape::{
    BufferFlags, ClusterLevel, Direction, Feature, GlyphFlags, ResolvedProperties, Scale, Script,
    ShapePlan, UnicodeBuffer, shape,
};
use support::build::Buf;

#[derive(Clone, Debug, PartialEq, Eq)]
struct ShapedGlyph {
    glyph: u32,
    cluster: u32,
    unsafe_to_break: bool,
    x_adv: i32,
    y_adv: i32,
    x_off: i32,
    y_off: i32,
}

fn collect_shaped(
    font: &Font<'_>,
    plan: &ShapePlan,
    chars: &[(u32, u32)],
    cl: ClusterLevel,
    flags: BufferFlags,
    reuse: Option<UnicodeBuffer>,
) -> (Vec<ShapedGlyph>, UnicodeBuffer) {
    let inst = font.default_instance();
    let scale = Scale::unscaled(font);
    let mut buf = reuse.unwrap_or_default();
    buf.set_flags(flags);
    buf.set_cluster_level(cl);
    for &(cp, cluster) in chars {
        buf.push(cp, cluster);
    }
    let out = shape(inst, &scale, plan, buf);
    let glyphs = out
        .glyph_infos()
        .iter()
        .zip(out.glyph_positions())
        .map(|(i, p)| ShapedGlyph {
            glyph: i.glyph,
            cluster: i.cluster,
            unsafe_to_break: i.flags.contains(GlyphFlags::UNSAFE_TO_BREAK),
            x_adv: p.x_advance,
            y_adv: p.y_advance,
            x_off: p.x_offset,
            y_off: p.y_offset,
        })
        .collect();
    (glyphs, out.into_unicode())
}

fn assert_warm_parity(
    label: &str,
    font: &Font<'_>,
    lazy: &ShapePlan,
    eager: &ShapePlan,
    chars: &[(u32, u32)],
) {
    for cl in [
        ClusterLevel::MonotoneGraphemes,
        ClusterLevel::MonotoneCharacters,
        ClusterLevel::Characters,
        ClusterLevel::Graphemes,
    ] {
        let mut warm_buf = UnicodeBuffer::new();
        for pass in 0..3 {
            let (got, next) =
                collect_shaped(font, lazy, chars, cl, BufferFlags::DEFAULT, Some(warm_buf));
            warm_buf = next;
            let (exp_eager, _) = collect_shaped(font, eager, chars, cl, BufferFlags::DEFAULT, None);
            let (exp_unsafe, _) = collect_shaped(
                font,
                lazy,
                chars,
                cl,
                BufferFlags::PRODUCE_UNSAFE_TO_CONCAT,
                None,
            );
            assert_eq!(got, exp_eager, "{label} pass={pass} cl={cl:?} vs eager");
            assert_eq!(got, exp_unsafe, "{label} pass={pass} cl={cl:?} vs unsafe");
        }
    }
}

fn anchor(x: i16, y: i16) -> Vec<u8> {
    Buf::new().u16(1).i16(x).i16(y).done()
}

/// Mark-to-ligature attachment format 1 (copied from ADR 0491 fixture).
fn mark_lig(marks: &[(u16, i16, i16)], ligs: &[(u16, &[(i16, i16)])]) -> Vec<u8> {
    let mut marks = marks.to_vec();
    marks.sort();
    let mut ligs = ligs.to_vec();
    ligs.sort_by_key(|l| l.0);
    let mcov = support::coverage(&marks.iter().map(|m| m.0).collect::<Vec<_>>());
    let lcov = support::coverage(&ligs.iter().map(|l| l.0).collect::<Vec<_>>());

    let mh = 2 + 4 * marks.len();
    let mut ma = Buf::new().u16(marks.len() as u16);
    let mut mbody = Vec::new();
    for &(_, x, y) in &marks {
        let off = mh + mbody.len();
        mbody.extend_from_slice(&anchor(x, y));
        ma = ma.u16(0).u16(off as u16);
    }
    let mut ma = ma.done();
    ma.extend_from_slice(&mbody);

    let lah = 2 + 2 * ligs.len();
    let mut la = Buf::new().u16(ligs.len() as u16);
    let mut lbody = Vec::new();
    for &(_, comps) in &ligs {
        let attach_off = lah + lbody.len();
        la = la.u16(attach_off as u16);
        let ah = 2 + 2 * comps.len();
        let mut attach = Buf::new().u16(comps.len() as u16);
        let mut abody = Vec::new();
        for &(x, y) in comps {
            let off = ah + abody.len();
            abody.extend_from_slice(&anchor(x, y));
            attach = attach.u16(off as u16);
        }
        let mut attach_bytes = attach.done();
        attach_bytes.extend_from_slice(&abody);
        lbody.extend_from_slice(&attach_bytes);
    }
    let mut la = la.done();
    la.extend_from_slice(&lbody);

    let h = 12usize;
    let mc = h;
    let lc = mc + mcov.len();
    let mo = lc + lcov.len();
    let lo = mo + ma.len();
    Buf::new()
        .u16(1)
        .u16(mc as u16)
        .u16(lc as u16)
        .u16(1)
        .u16(mo as u16)
        .u16(lo as u16)
        .bytes(&mcov)
        .bytes(&lcov)
        .bytes(&ma)
        .bytes(&la)
        .done()
}

/// Mark-to-mark attachment format 1 (one mark class).
fn mark_mark(mark1: &[(u16, i16, i16)], mark2: &[(u16, i16, i16)]) -> Vec<u8> {
    support::mark_base(mark1, mark2)
}

/// Cursive attachment format 1 (`exit` / `entry` anchors).
fn cursive_pos(entries: &[(u16, Option<(i16, i16)>, Option<(i16, i16)>)]) -> Vec<u8> {
    let mut entries = entries.to_vec();
    entries.sort_by_key(|e| e.0);
    let cov = support::coverage(&entries.iter().map(|e| e.0).collect::<Vec<_>>());
    let hdr = 6 + 4 * entries.len();
    let cov_off = hdr;
    let mut body = Vec::new();
    let mut b = Buf::new()
        .u16(1)
        .u16(cov_off as u16)
        .u16(entries.len() as u16);
    let body_base = hdr + cov.len();
    for &(_, entry, exit) in &entries {
        let entry_off = match entry {
            Some((x, y)) => {
                let off = body_base + body.len();
                body.extend_from_slice(&anchor(x, y));
                off as u16
            }
            None => 0,
        };
        let exit_off = match exit {
            Some((x, y)) => {
                let off = body_base + body.len();
                body.extend_from_slice(&anchor(x, y));
                off as u16
            }
            None => 0,
        };
        b = b.u16(entry_off).u16(exit_off);
    }
    b.bytes(&cov).bytes(&body).done()
}

/// GDEF v1.2 with GlyphClassDef and one MarkGlyphSet (set 0).
fn gdef_with_mark_set(classes: &[(u16, u16)], mark_set_glyphs: &[u16]) -> Vec<u8> {
    let mut classes = classes.to_vec();
    classes.sort();
    let mut cd = Buf::new().u16(2).u16(classes.len() as u16);
    for (g, c) in &classes {
        cd = cd.u16(*g).u16(*g).u16(*c);
    }
    let cd = cd.done();
    let mcov = support::coverage(mark_set_glyphs);
    let msets = Buf::new().u16(1).u16(1).u32(8).bytes(&mcov).done();
    let cd_off = 14u16;
    let msets_off = cd_off + cd.len() as u16;
    Buf::new()
        .u32(0x0001_0002)
        .u16(cd_off)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(msets_off)
        .bytes(&cd)
        .bytes(&msets)
        .done()
}

#[test]
fn adr0492_i1_mark_base_mark_mark_cursive_and_mark_set_parity() {
    // Glyphs:
    // 10, 11: bases (non-cursive 10, cursive-attached 11 -> 12)
    // 12: base with cursive exit/entry
    // 13: expanded base via MultipleSubst (14 -> [13, 15])
    // 20: mark1 (in MarkGlyphSet 0)
    // 21: mark2 (NOT in MarkGlyphSet 0)
    // 22: mark3 (in MarkGlyphSet 0)
    let map = [
        (0x61, 10),
        (0x62, 11),
        (0x63, 12),
        (0x64, 14),
        (0x0300, 20),
        (0x0301, 21),
        (0x0302, 22),
    ];
    let gdef = gdef_with_mark_set(
        &[
            (10, 1),
            (11, 1),
            (12, 1),
            (13, 1),
            (15, 1),
            (20, 3),
            (21, 3),
            (22, 3),
        ],
        &[20, 22],
    );
    let gsub = support::simple_layout(
        &[b"ccmp"],
        vec![support::lookup(
            2,
            0,
            vec![support::multiple_subst(14, &[13, 15])],
        )],
    );
    let gpos = support::layout(
        &[(b"DFLT", vec![support::lang(None, &[0, 1, 2])])],
        &[
            (b"curs", vec![0]),
            (b"mark", vec![1]),
            (b"mkmk", vec![2, 3]),
        ],
        &[
            // 0: CursivePos on bases 11 (exit) -> 12 (entry)
            support::lookup(
                3,
                0x0008, // IgnoreMarks
                vec![cursive_pos(&[
                    (11, Some((0, 10)), Some((400, 30))),
                    (12, Some((100, 50)), None),
                ])],
            ),
            // 1: MarkBase (no filtering set) on bases 10, 11, 12, 13, 15
            support::lookup(
                4,
                0,
                vec![support::mark_base(
                    &[(20, 10, 20), (21, 5, 15), (22, 15, 25)],
                    &[
                        (10, 200, 600),
                        (11, 250, 650),
                        (12, 300, 700),
                        (13, 180, 550),
                        (15, 220, 580),
                    ],
                )],
            ),
            // 2: MarkMark with props = 0 (immediate prev fast path)
            support::lookup(6, 0, vec![mark_mark(&[(21, 0, -40)], &[(20, 0, 120)])]),
            // 3: MarkMark with MarkFilteringSet 0 (21 is skipped!)
            support::LookupSpec {
                ty: 6,
                flag: 0,
                mark_set: Some(0),
                subtables: vec![mark_mark(&[(22, 5, -30)], &[(20, 10, 140)])],
            },
        ],
    );
    let sfnt = support::font(
        32,
        &map,
        &[500; 32],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&sfnt, 0).expect("valid font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props.clone(), &[]).with_eager_lookups();

    // Non-cursive base+mark+mark, cursive pair+mark, MarkFilteringSet skipping 21, and MultipleSubst base.
    let seq = [
        (0x61, 0),   // non-cursive base 10
        (0x0300, 1), // mark 20 (immediate prev = 10)
        (0x0301, 2), // mark 21 (mkmk on 20; skipped by MarkFilteringSet)
        (0x0302, 3), // mark 22 (mkmk w/ filtering set skips 21 -> attaches to 20!)
        (0x62, 4),   // cursive base 11
        (0x0300, 5), // mark 20 on cursive base 11 (cursive parent!)
        (0x63, 6),   // cursive base 12
        (0x0300, 7), // mark 20 on cursive base 12
        (0x64, 8),   // MultipleSubst 14 -> [13, 15] (`multiplied_at` + `have_output`)
        (0x0300, 9), // mark 20 on multiplied 15
    ];
    assert_warm_parity("mark_base_mark_mark_cursive", &font, &lazy, &eager, &seq);

    let (concrete, _) = collect_shaped(
        &font,
        &lazy,
        &seq,
        ClusterLevel::MonotoneGraphemes,
        BufferFlags::DEFAULT,
        None,
    );
    // MarkFilteringSet skips mark 21 and attaches mark 22 onto mark 20.
    assert_eq!(concrete[1].glyph, 20);
    assert_eq!((concrete[1].x_off, concrete[1].y_off), (-310, 580));
    assert_eq!(concrete[2].glyph, 21);
    assert_eq!((concrete[2].x_off, concrete[2].y_off), (-310, 740));
    assert_eq!(concrete[3].glyph, 22);
    assert_eq!((concrete[3].x_off, concrete[3].y_off), (-305, 750));
    // Cursive base 11 (exit 400,30) links to child base 12 (entry 100,50);
    // mark 20 at [5] sits on parent 11, and mark 20 at [7] inherits cursive child 12's offset.
    assert_eq!(concrete[4].glyph, 11);
    assert_eq!(concrete[4].x_adv, 400);
    assert_eq!((concrete[4].x_off, concrete[4].y_off), (0, 0));
    assert_eq!(concrete[5].glyph, 20);
    assert_eq!((concrete[5].x_off, concrete[5].y_off), (-160, 630));
    assert_eq!(concrete[6].glyph, 12);
    assert_eq!(concrete[6].x_adv, 400);
    assert_eq!((concrete[6].x_off, concrete[6].y_off), (-100, -20));
    assert_eq!(concrete[7].glyph, 20);
    assert_eq!((concrete[7].x_off, concrete[7].y_off), (-210, 660));

    // Partial feature mask (`mark=0` on glyph 0..2 so base 10 is masked off for `mark`!).
    let partial = ShapePlan::new(
        font.default_instance(),
        props,
        &[Feature {
            tag: Tag::new(b"mark"),
            value: 0,
            start: 0,
            end: 2,
        }],
    );
    let partial_eager = partial.clone().with_eager_lookups();
    assert_warm_parity("mark_partial_mask", &font, &partial, &partial_eager, &seq);
}

#[test]
fn adr0492_i1_mark_lig_after_gsub_parity() {
    // GSUB resets `have_output` before GPOS `apply_marks` runs; `MultipleSubst` + `Ligature`
    // exercise `multiplied_at`, `lig_id`/`lig_comp`, and non-zero `component > 0` lookup.
    // a(10) + b(11) -> lig(20), c(12) -> multi(13, 14), marks 30, 31
    let map = [
        (0x61, 10),
        (0x62, 11),
        (0x63, 12),
        (0x0300, 30),
        (0x0301, 31),
    ];
    let gdef = support::gdef(&[
        (10, 1),
        (11, 1),
        (12, 1),
        (13, 1),
        (14, 1),
        (20, 2),
        (30, 3),
        (31, 3),
    ]);
    let gsub = support::simple_layout(
        &[b"liga", b"ccmp"],
        vec![
            support::lookup(4, 0x0008, vec![support::ligature_subst(10, &[(&[11], 20)])]),
            support::lookup(2, 0, vec![support::multiple_subst(12, &[13, 14])]),
        ],
    );
    let gpos = support::simple_layout(
        &[b"mark"],
        vec![support::lookup(
            5,
            0,
            vec![mark_lig(
                &[(30, 10, 20), (31, 15, 25)],
                &[
                    (20, &[(100, 600), (350, 620)]),
                    (13, &[(80, 500)]),
                    (14, &[(120, 520)]),
                ],
            )],
        )],
    );
    let sfnt = support::font(
        40,
        &map,
        &[500; 40],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    );
    let font = Font::new(&sfnt, 0).expect("valid font");
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(*b"Latn")),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
    let eager = ShapePlan::new(font.default_instance(), props, &[]).with_eager_lookups();

    let seq = [
        (0x61, 0),
        (0x0300, 1),
        (0x62, 2),
        (0x0301, 3),
        (0x63, 4),
        (0x0300, 5),
    ];
    assert_warm_parity("mark_lig_and_multi", &font, &lazy, &eager, &seq);

    let (concrete, _) = collect_shaped(
        &font,
        &lazy,
        &seq,
        ClusterLevel::MonotoneGraphemes,
        BufferFlags::DEFAULT,
        None,
    );
    assert_eq!(concrete[0].glyph, 20);
    // Mark 30 between ligature components uses component 0 anchor (100, 600).
    assert_eq!(concrete[1].glyph, 30);
    assert_eq!((concrete[1].x_off, concrete[1].y_off), (-410, 580));
    // Mark 31 after second component selects component 1 (> 0) anchor (350, 620), not (100, 600).
    assert_eq!(concrete[2].glyph, 31);
    assert_eq!((concrete[2].x_off, concrete[2].y_off), (-165, 595));
    // Mark 30 after MultipleSubst 12 -> [13, 14] attaches to expanded glyph 14.
    assert_eq!(concrete[5].glyph, 30);
    assert_eq!((concrete[5].x_off, concrete[5].y_off), (-390, 500));
}
