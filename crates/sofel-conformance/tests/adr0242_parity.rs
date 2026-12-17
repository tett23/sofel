//! Parity check of Gulzar and NotoSansDuployan across unprepared plans,
//! nested-prepared plans (`ShapePlan::with_prepared_chain_rules`), and
//! HarfBuzz `hb-dump` (ADR 0242 A1).

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use std::process::Command;

use sofel_conformance::paths;
use sofel_font::{Font, read::GlyphId};
use sofel_outline::HbExtents;
use sofel_shape::{
    BufferFlags, Direction, EmptyFont, Scale, SegmentProperties, SerializeFlags, SerializeFormat,
    ShapePlan, UnicodeBuffer, serialize_glyphs, shape_with_extents,
};

const PAIRS: &[(&str, &str)] = &[
    (
        "perf/fonts/Gulzar-Regular.ttf",
        "perf/texts/fa-thelittleprince.txt",
    ),
    ("perf/fonts/Gulzar-Regular.ttf", "perf/texts/fa-words.txt"),
    (
        "perf/fonts/NotoSansDuployan-Regular.otf",
        "perf/texts/duployan.txt",
    ),
];

fn serialize_line(glyphs: &sofel_shape::GlyphBuffer) -> String {
    let mut out = Vec::new();
    serialize_glyphs(
        glyphs.glyph_infos(),
        Some(glyphs.glyph_positions()),
        &EmptyFont,
        SerializeFormat::Text,
        SerializeFlags::NO_GLYPH_NAMES.union(SerializeFlags::GLYPH_FLAGS),
        &mut out,
    );
    String::from_utf8(out).unwrap()
}

#[test]
fn adr0242_a1_corpus_gulzar_and_duployan_parity() {
    let hb_exe = paths::hb_dump();
    paths::require(&hb_exe, "hb-dump").unwrap_or_else(|e| panic!("{e}"));
    let hb_dir = paths::testdata().join("harfbuzz");

    for &(font_rel, text_rel) in PAIRS {
        let font_path = hb_dir.join(font_rel);
        let text_path = hb_dir.join(text_rel);
        let bytes = std::fs::read(&font_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", font_path.display()));
        let text = std::fs::read_to_string(&text_path)
            .unwrap_or_else(|e| panic!("failed to read {}: {e}", text_path.display()));

        let hb_out = Command::new(&hb_exe)
            .args([
                "--shape".as_ref(),
                font_path.as_os_str(),
                text_path.as_os_str(),
                "auto".as_ref(),
                "".as_ref(),
            ])
            .env("LC_ALL", "C")
            .output()
            .unwrap();
        assert!(
            hb_out.status.success(),
            "hb-dump failed for {font_rel} + {text_rel}"
        );
        let hb_lines = String::from_utf8(hb_out.stdout).unwrap();

        let font = Font::new(&bytes, 0).unwrap();
        let instance = font.default_instance();
        let scale = Scale::unscaled(&font);
        let extents = HbExtents::new(instance);
        let mut plans: Vec<(ShapePlan<'_>, ShapePlan<'_>)> = Vec::new();
        let mut hb_iter = hb_lines.lines();

        for (line_no, line) in text.split_terminator('\n').enumerate() {
            let mut buf = UnicodeBuffer::new();
            buf.push_utf8(line.as_bytes(), 0, None);
            let props = SegmentProperties {
                direction: None::<Direction>,
                ..SegmentProperties::default()
            }
            .guess(&buf, None);
            let i = match plans.iter().position(|(p, _)| p.key().0 == props) {
                Some(i) => i,
                None => {
                    let plan = ShapePlan::new(instance, props, &[]);
                    let prepared = plan.clone().with_prepared_chain_rules();
                    plans.push((plan, prepared));
                    plans.len() - 1
                }
            };
            let (unprepared, prepared) = &plans[i];
            let want_unprepared =
                shape_with_extents(instance, &scale, unprepared, buf.clone(), &|g: GlyphId| {
                    extents.glyph_extents(g)
                });
            let got_prepared =
                shape_with_extents(instance, &scale, prepared, buf.clone(), &|g: GlyphId| {
                    extents.glyph_extents(g)
                });
            assert_eq!(
                got_prepared.glyph_infos(),
                want_unprepared.glyph_infos(),
                "{font_rel}+{text_rel}:{}: prepared vs unprepared glyph_infos mismatch",
                line_no + 1
            );
            assert_eq!(
                got_prepared.glyph_positions(),
                want_unprepared.glyph_positions(),
                "{font_rel}+{text_rel}:{}: prepared vs unprepared glyph_positions mismatch",
                line_no + 1
            );
            let got_text = serialize_line(&got_prepared);
            let hb_line = hb_iter.next().unwrap_or_else(|| {
                panic!(
                    "hb-dump ended early at line {} for {font_rel}+{text_rel}",
                    line_no + 1
                )
            });
            assert_eq!(
                got_text,
                hb_line,
                "{font_rel}+{text_rel}:{}: prepared vs HarfBuzz mismatch",
                line_no + 1
            );

            // Also verify PRODUCE_UNSAFE_TO_CONCAT flag parity between unprepared and prepared.
            buf.set_flags(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
            let want_flags =
                shape_with_extents(instance, &scale, unprepared, buf.clone(), &|g: GlyphId| {
                    extents.glyph_extents(g)
                });
            let got_flags = shape_with_extents(instance, &scale, prepared, buf, &|g: GlyphId| {
                extents.glyph_extents(g)
            });
            assert_eq!(
                got_flags.glyph_infos(),
                want_flags.glyph_infos(),
                "{font_rel}+{text_rel}:{}: flag parity glyph_infos mismatch",
                line_no + 1
            );
            assert_eq!(
                got_flags.glyph_positions(),
                want_flags.glyph_positions(),
                "{font_rel}+{text_rel}:{}: flag parity glyph_positions mismatch",
                line_no + 1
            );
        }
        assert!(
            hb_iter.next().is_none(),
            "hb-dump emitted extra lines for {font_rel}+{text_rel}"
        );
    }
}
