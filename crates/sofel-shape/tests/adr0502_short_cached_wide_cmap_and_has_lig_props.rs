//! Integration tests for root ADR 0502 (I1, I2):
//! - I1: `HEBREW_SWAP` `no_mark_attach` hoist + `wide_cmap` (`cp < 128` vs `>= 128`) parity.
//! - I2: `scratch::HAS_LIG_PROPS` tracking (`apply_short_ligature_soa`, `ligate_input`,
//!   `apply_sequence`), `!have_output` prefix scan parity, and buffer-reuse cleanup.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, Direction, ResolvedProperties, Scale, Script, ShapePlan, UnicodeBuffer, shape,
};

#[derive(Debug, PartialEq, Eq)]
struct GlyphOut {
    gid: u32,
    cluster: u32,
    x_adv: i32,
    y_adv: i32,
    x_off: i32,
    y_off: i32,
}

fn shape_with_buf(
    font: &Font<'_>,
    plan: &ShapePlan<'_>,
    chars: &[(u32, u32)],
    flags: BufferFlags,
    buf: &mut UnicodeBuffer,
) -> Vec<GlyphOut> {
    buf.clear();
    buf.set_flags(flags);
    for &(cp, cl) in chars {
        buf.push(cp, cl);
    }
    let taken = std::mem::take(buf);
    let glyph_buf = shape(font.default_instance(), &Scale::unscaled(font), plan, taken);
    let out = glyph_buf
        .glyph_infos()
        .iter()
        .zip(glyph_buf.glyph_positions().iter())
        .map(|(info, pos)| GlyphOut {
            gid: info.glyph,
            cluster: info.cluster,
            x_adv: pos.x_advance,
            y_adv: pos.y_advance,
            x_off: pos.x_offset,
            y_off: pos.y_offset,
        })
        .collect();
    *buf = glyph_buf.into_unicode();
    out
}

fn shape_once(
    font: &Font<'_>,
    plan: &ShapePlan<'_>,
    chars: &[(u32, u32)],
    flags: BufferFlags,
) -> Vec<GlyphOut> {
    let mut buf = UnicodeBuffer::new();
    shape_with_buf(font, plan, chars, flags, &mut buf)
}

fn gdef_with_mark_attach(classes: &[(u16, u16)], mark_attach: &[(u16, u16)]) -> Vec<u8> {
    let mut gcd = classes.to_vec();
    gcd.sort();
    let mut gcd_bytes = Vec::with_capacity(4 + gcd.len() * 6);
    gcd_bytes.extend_from_slice(&2u16.to_be_bytes());
    gcd_bytes.extend_from_slice(&(gcd.len() as u16).to_be_bytes());
    for (g, c) in &gcd {
        gcd_bytes.extend_from_slice(&g.to_be_bytes());
        gcd_bytes.extend_from_slice(&g.to_be_bytes());
        gcd_bytes.extend_from_slice(&c.to_be_bytes());
    }

    let mut mac = mark_attach.to_vec();
    mac.sort();
    let mut mac_bytes = Vec::with_capacity(4 + mac.len() * 6);
    mac_bytes.extend_from_slice(&2u16.to_be_bytes());
    mac_bytes.extend_from_slice(&(mac.len() as u16).to_be_bytes());
    for (g, c) in &mac {
        mac_bytes.extend_from_slice(&g.to_be_bytes());
        mac_bytes.extend_from_slice(&g.to_be_bytes());
        mac_bytes.extend_from_slice(&c.to_be_bytes());
    }

    let gcd_off = 12u16;
    let mac_off = gcd_off + gcd_bytes.len() as u16;
    let mut out = Vec::with_capacity(mac_off as usize + mac_bytes.len());
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&gcd_off.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&0u16.to_be_bytes());
    out.extend_from_slice(&mac_off.to_be_bytes());
    out.extend_from_slice(&gcd_bytes);
    out.extend_from_slice(&mac_bytes);
    out
}

#[test]
fn adr0502_i1_hebrew_swap_no_mark_attach_and_wide_cmap_boundary_parity() {
    let map = &[
        (0x007E, 5),  // ASCII mapped
        (0x0080, 6),  // First non-ASCII codepoint -> wide_cmap
        (0x05D1, 10), // Bet (base)
        (0x05BC, 11), // Dagesh (ccc=21)
        (0x05B8, 12), // Qamats (ccc=18)
        (0x05C1, 13), // Shin dot (ccc=24)
        (0x05B4, 14), // Hiriq (ccc=14)
    ];
    let gpos_mark = support::simple_layout(
        &[b"mark"],
        vec![support::lookup(
            4,
            0x0200, // mark_attachment_type = 2
            vec![support::mark_base(
                &[(11, 50, 50), (12, 60, 60)],
                &[(10, 100, 100)],
            )],
        )],
    );
    let gsub_single = support::simple_layout(
        &[b"ccmp"],
        vec![support::lookup(
            1,
            0,
            vec![support::single_subst(&[(13, 15)])],
        )],
    );

    let gdef_no_mac = support::gdef(&[(10, 1), (11, 3), (12, 3), (13, 3), (14, 3)]);
    let font_no_mac_bytes = support::font(
        20,
        map,
        &[500; 20],
        vec![
            (b"GDEF", gdef_no_mac),
            (b"GSUB", gsub_single.clone()),
            (b"GPOS", gpos_mark.clone()),
        ],
    );
    let gdef_with_mac = gdef_with_mark_attach(
        &[(10, 1), (11, 3), (12, 3), (13, 3), (14, 3)],
        &[(11, 1), (12, 2)],
    );
    let font_mac_bytes = support::font(
        20,
        map,
        &[500; 20],
        vec![
            (b"GDEF", gdef_with_mac),
            (b"GSUB", gsub_single),
            (b"GPOS", gpos_mark),
        ],
    );

    let props = ResolvedProperties {
        direction: Direction::Rtl,
        script: Script::from_iso15924(b"Hebr"),
        language: None,
    };

    let cases: [&[(u32, u32)]; 4] = [
        // Pure Hebrew short swap trigger (`ccc=21` then `ccc=18`) with ASCII + wide boundary glyphs.
        &[
            (0x007E, 0),
            (0x007F, 1), // ASCII unmapped (`ASCII_CMAP_MISS`)
            (0x0080, 2), // Wide mapped
            (0x0081, 3), // Wide unmapped
            (0x05D1, 4),
            (0x05BC, 5),
            (0x05B8, 6),
        ],
        // Long mark chain exceeding 2 marks.
        &[
            (0x05D1, 0),
            (0x05BC, 1),
            (0x05B8, 2),
            (0x05C1, 3),
            (0x05B4, 4),
        ],
        // Pure non-Hebrew ASCII/wide mix testing wide_cmap reuse across cold->warm runs.
        &[(0x007E, 0), (0x007F, 1), (0x0080, 2), (0x0081, 3)],
        // Pure Hebrew swap without ASCII prefixes.
        &[(0x05D1, 0), (0x05BC, 1), (0x05B8, 2)],
    ];

    for (tag, font_bytes) in [
        ("no_mac", &font_no_mac_bytes),
        ("with_mac", &font_mac_bytes),
    ] {
        let font = Font::new(font_bytes, 0).expect("hebrew font");
        let lazy = ShapePlan::new(font.default_instance(), props.clone(), &[]);
        let eager = lazy.clone().with_eager_lookups();
        let mut reuse_buf = UnicodeBuffer::new();
        for chars in cases {
            let l_once = shape_once(&font, &lazy, chars, BufferFlags::DEFAULT);
            let l_reuse = shape_with_buf(&font, &lazy, chars, BufferFlags::DEFAULT, &mut reuse_buf);
            let e = shape_once(&font, &eager, chars, BufferFlags::DEFAULT);
            assert_eq!(l_once, e, "{tag} once mismatch for {chars:?}");
            assert_eq!(l_reuse, e, "{tag} reuse mismatch for {chars:?}");
        }
    }
}

#[test]
fn adr0502_i2_has_lig_props_short_ligature_prefix_and_reuse_parity() {
    let map = &[
        (b'a' as u32, 10),
        (b'b' as u32, 11),
        (b'c' as u32, 12),
        (b'd' as u32, 13),
        (b'e' as u32, 14),
        (b'm' as u32, 15),
    ];

    // Sub-case A: single `liga` lookup so `apply_short_ligature_soa` executes.
    // Prefix [10, 10] does not match `!have_output`, then [11, 12] -> 20 flips `have_output`,
    // then trailing [13, 14] and second match [11, 12] -> 20 execute after `have_output = true`.
    let gsub_short_lig = support::simple_layout(
        &[b"liga"],
        vec![support::lookup(
            4,
            0,
            vec![support::ligature_subst(11, &[(&[12], 20), (&[13, 14], 21)])],
        )],
    );
    let font_short_bytes = support::font(32, map, &[500; 32], vec![(b"GSUB", gsub_short_lig)]);
    let font_short = Font::new(&font_short_bytes, 0).expect("short lig font");

    // Sub-case B: `ccmp` MultipleSubst (lookup 0) splits 15 -> [11, 12] (`i == 0` writes
    // `comp == 0` before `i == 1` writes `comp == 1` and sets `HAS_LIG_PROPS`) and maps
    // 14 -> [13] (`count == 1` early-return path in `apply_sequence`), followed by `liga`
    // (lookup 1) ligating [11, 12] -> 20 (`apply_short_ligature_soa` MUST bail via
    // `HAS_LIG_PROPS` to full `apply_ligature` so mark/ligature component rules agree).
    let gsub_multi_then_lig = support::simple_layout(
        &[b"ccmp", b"liga"],
        vec![
            support::lookup(
                2,
                0,
                vec![
                    support::multiple_subst(15, &[11, 12]),
                    support::multiple_subst(14, &[13]),
                ],
            ),
            support::lookup(4, 0, vec![support::ligature_subst(11, &[(&[12], 20)])]),
        ],
    );
    let font_multi_bytes = support::font(32, map, &[500; 32], vec![(b"GSUB", gsub_multi_then_lig)]);
    let font_multi = Font::new(&font_multi_bytes, 0).expect("multi+lig font");

    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };

    let short_lazy = ShapePlan::new(font_short.default_instance(), props.clone(), &[]);
    let short_eager = short_lazy.clone().with_eager_lookups();
    let multi_lazy = ShapePlan::new(font_multi.default_instance(), props, &[]);
    let multi_eager = multi_lazy.clone().with_eager_lookups();

    let clean_no_match = &[(b'a' as u32, 0), (b'a' as u32, 1), (b'a' as u32, 2)];
    let prefix_then_lig = &[
        (b'a' as u32, 0),
        (b'a' as u32, 1),
        (b'b' as u32, 2),
        (b'c' as u32, 3),
        (b'a' as u32, 4),
        (b'b' as u32, 5),
        (b'd' as u32, 6),
        (b'e' as u32, 7),
    ];
    let multi_with_lig = &[(b'm' as u32, 0), (b'a' as u32, 1), (b'e' as u32, 2)];

    let mut reuse_buf = UnicodeBuffer::new();

    // Step 1: shape `multi_with_lig` (sets `HAS_LIG_PROPS` via `MultipleSubst` `comp > 0` + `ligate_input`).
    assert_eq!(
        shape_with_buf(
            &font_multi,
            &multi_lazy,
            multi_with_lig,
            BufferFlags::DEFAULT,
            &mut reuse_buf
        ),
        shape_once(
            &font_multi,
            &multi_eager,
            multi_with_lig,
            BufferFlags::DEFAULT
        )
    );

    // Step 2: reuse the SAME buffer on `font_short` with a prefix-miss then ligature match;
    // `Buffer::clear()` must clear `HAS_LIG_PROPS` so `apply_short_ligature_soa` stays accurate.
    assert_eq!(
        shape_with_buf(
            &font_short,
            &short_lazy,
            prefix_then_lig,
            BufferFlags::DEFAULT,
            &mut reuse_buf
        ),
        shape_once(
            &font_short,
            &short_eager,
            prefix_then_lig,
            BufferFlags::DEFAULT
        )
    );

    // Step 3: reuse again on pure no-match `!have_output` prefix scan.
    assert_eq!(
        shape_with_buf(
            &font_short,
            &short_lazy,
            clean_no_match,
            BufferFlags::DEFAULT,
            &mut reuse_buf
        ),
        shape_once(
            &font_short,
            &short_eager,
            clean_no_match,
            BufferFlags::DEFAULT
        )
    );

    // Step 4: verify 1-glyph `MultipleSubst` (`e` -> `[13]`, `count == 1` early return in
    // `apply_sequence`, leaving `HAS_LIG_PROPS == 0`) followed by a clean `liga` lookup.
    let single_comp_zero = &[(b'e' as u32, 0), (b'b' as u32, 1), (b'c' as u32, 2)];
    assert_eq!(
        shape_with_buf(
            &font_multi,
            &multi_lazy,
            single_comp_zero,
            BufferFlags::DEFAULT,
            &mut reuse_buf
        ),
        shape_once(
            &font_multi,
            &multi_eager,
            single_comp_zero,
            BufferFlags::DEFAULT
        )
    );
}
