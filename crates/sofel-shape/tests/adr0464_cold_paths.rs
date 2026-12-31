//! Integration tests for ADR 0464 I1:
//! Cold run deferral of GDEF `ClassValues` expansion and warm-table `.reserve()`
//! preserves parity with `with_eager_lookups()` and cold->warm reuse.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, Direction, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};

fn build_gdef_layout_font() -> Vec<u8> {
    let gdef = support::gdef(&[(1, 1), (2, 1), (3, 3)]);
    let gsub = support::simple_layout(
        &[b"liga"],
        vec![support::lookup(
            4,
            0,
            vec![support::ligature_subst(1, &[(&[2], 4)])],
        )],
    );
    let gpos = support::simple_layout(
        &[b"kern"],
        vec![support::lookup(2, 0, vec![support::pair_pos(4, 3, -35)])],
    );
    support::font(
        8,
        &[(0x61, 1), (0x62, 2), (0x0301, 3)],
        &[500; 8],
        vec![(b"GDEF", gdef), (b"GSUB", gsub), (b"GPOS", gpos)],
    )
}

fn collect_output(
    font: &Font<'_>,
    plan: &ShapePlan<'_>,
    text: &str,
    mut buf: UnicodeBuffer,
) -> (
    Vec<(u32, u32, i32, i32, i32, i32, GlyphFlags)>,
    UnicodeBuffer,
) {
    buf.set_flags(BufferFlags::DEFAULT);
    buf.push_utf8(text.as_bytes(), 0, None);
    let g = shape(font.default_instance(), &Scale::unscaled(font), plan, buf);
    let out = g
        .glyph_infos()
        .iter()
        .zip(g.glyph_positions())
        .map(|(i, p)| {
            (
                i.glyph,
                i.cluster,
                p.x_advance,
                p.y_advance,
                p.x_offset,
                p.y_offset,
                i.flags,
            )
        })
        .collect();
    (out, g.into_unicode())
}

#[test]
fn adr0464_i1_cold_run_gdef_and_reserve_deferral_matches_eager() {
    let bytes = build_gdef_layout_font();
    let font = Font::new(&bytes, 0).unwrap();
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    };
    let lazy = ShapePlan::new(font.default_instance(), props, &[]);
    let eager = lazy.clone().with_eager_lookups();

    let mut cases = Vec::new();
    for count in [0usize, 1, 8, 9, 13, 16, 30, 63, 64, 127, 128, 129] {
        let s = "ab\u{0301}".repeat(count / 3 + 1);
        let prefix: String = s.chars().take(count).collect();
        cases.push(prefix);
    }

    for text in &cases {
        let fresh_lazy = collect_output(&font, &lazy, text, UnicodeBuffer::new()).0;
        let fresh_eager = collect_output(&font, &eager, text, UnicodeBuffer::new()).0;
        assert_eq!(fresh_lazy, fresh_eager, "cold len={}", text.chars().count());
    }

    // Cold run at len=13 and len=30 followed by warm reuse (short and >=128).
    for cold_len in [13usize, 30] {
        let cold: String = "ab\u{0301}".repeat(12).chars().take(cold_len).collect();
        let (out1, buf) = collect_output(&font, &lazy, &cold, UnicodeBuffer::new());
        assert_eq!(
            out1,
            collect_output(&font, &eager, &cold, UnicodeBuffer::new()).0
        );

        let (out2, buf) = collect_output(&font, &lazy, "ab\u{0301}", buf);
        assert_eq!(
            out2,
            collect_output(&font, &eager, "ab\u{0301}", UnicodeBuffer::new()).0
        );

        let long = "ab\u{0301}".repeat(45);
        let (out3, _buf) = collect_output(&font, &lazy, &long, buf);
        assert_eq!(
            out3,
            collect_output(&font, &eager, &long, UnicodeBuffer::new()).0
        );
    }
}
