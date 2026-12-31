//! Integration tests for ADR 0467 I1:
//! Deferred `BASE` sanitization and `post` parsing in `Font::open` preserve
//! baseline, font-extents, underline-metric, and glyph-name semantics across
//! valid, corrupt, and absent tables while keeping `Font` `Send + Sync + Copy`.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::{base, post_header, post2, sample_tables, sfnt, simple_axis};
use sofel_font::read::{GlyphId, Tag};
use sofel_font::{Direction, Font, MetricsTag, baseline};

#[test]
fn adr0467_i1_deferred_base_and_post_preserve_semantics() {
    fn assert_plain<T: Send + Sync + Copy>() {}
    assert_plain::<Font<'static>>();

    // 1. Valid BASE and post v2.0.
    let valid_base = base(Some(&simple_axis(b"DFLT", &[(*b"romn", 120)])), None);
    let valid_post = post2(&[36, 258], &["custom"]);
    let mut tables = sample_tables();
    tables.push((b"BASE", valid_base));
    tables.push((b"post", valid_post));
    let bytes = sfnt(&tables);

    let font = Font::new(&bytes, 0).unwrap();
    let shaping = Font::for_shaping(&bytes, 0).unwrap();
    for f in [&font, &shaping] {
        assert_eq!(
            f.default_instance().baseline(
                baseline::ROMAN,
                Direction::Horizontal,
                Tag::new(b"DFLT")
            ),
            Some(120)
        );
        assert_eq!(
            f.default_instance()
                .metrics_position(MetricsTag::UnderlineOffset),
            Some(-75)
        );
        assert_eq!(
            f.default_instance()
                .metrics_position(MetricsTag::UnderlineSize),
            Some(50)
        );
        assert_eq!(f.glyph_name(GlyphId(0)), Some(b"A".as_slice()));
        assert_eq!(f.glyph_name(GlyphId(1)), Some(b"custom".as_slice()));
    }

    // 2. Corrupt BASE (bad major version) and unsupported/truncated post (v4 / short).
    let bad_base = vec![0, 2, 0, 0, 0, 0, 0, 0];
    let bad_post = post_header(0x0004_0000).done();
    let mut bad_tables = sample_tables();
    bad_tables.push((b"BASE", bad_base));
    bad_tables.push((b"post", bad_post));
    let bad_bytes = sfnt(&bad_tables);

    let bad_font = Font::new(&bad_bytes, 0).unwrap();
    assert_eq!(
        bad_font.default_instance().baseline(
            baseline::ROMAN,
            Direction::Horizontal,
            Tag::new(b"DFLT")
        ),
        None
    );
    assert_eq!(
        bad_font
            .default_instance()
            .metrics_position(MetricsTag::UnderlineOffset),
        None
    );
    assert_eq!(
        bad_font
            .default_instance()
            .metrics_position(MetricsTag::UnderlineSize),
        None
    );
    assert_eq!(bad_font.glyph_name(GlyphId(0)), None);

    // 3. Absent BASE and post.
    let min_bytes = sfnt(&sample_tables());
    let min_font = Font::new(&min_bytes, 0).unwrap();
    assert_eq!(
        min_font.default_instance().baseline(
            baseline::ROMAN,
            Direction::Horizontal,
            Tag::new(b"DFLT")
        ),
        None
    );
    assert_eq!(
        min_font
            .default_instance()
            .metrics_position(MetricsTag::UnderlineOffset),
        None
    );
}
