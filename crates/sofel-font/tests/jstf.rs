//! ADR 0114 I4, I5: the JSTF queries on the synthetic tables of
//! `jstf_fixture` (the comparison with HarfBuzz is in sofel-conformance).

#![allow(clippy::all, clippy::indexing_slicing, clippy::unwrap_used)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[path = "support/jstf_fixture.rs"]
mod jstf_fixture;

use sofel_font::Font;
use sofel_font::read::jstf::{JstfModKind, JstfSide};
use sofel_font::read::{GlyphId, Tag};

const ARAB: Tag = Tag::new(b"arab");
const LATN: Tag = Tag::new(b"latn");

#[test]
fn adr0114_i4_queries_read_the_sample() {
    let bytes = jstf_fixture::font(Some(jstf_fixture::sample()));
    let font = Font::new(&bytes, 0).unwrap();
    let jstf = font.jstf().unwrap();
    assert_eq!(jstf.scripts().collect::<Vec<_>>(), vec![ARAB, LATN]);
    assert_eq!(
        jstf.extender_glyphs(ARAB),
        vec![GlyphId(5), GlyphId(7), GlyphId(9)]
    );
    assert!(jstf.extender_glyphs(LATN).is_empty());
    assert_eq!(
        jstf.languages(ARAB).collect::<Vec<_>>(),
        vec![Tag::new(b"ARA "), Tag::new(b"URD ")]
    );
    assert_eq!(jstf.priority_count(ARAB, None), 3);
    assert_eq!(jstf.priority_count(ARAB, Some(Tag::new(b"URD "))), 2);
    assert_eq!(jstf.priority_count(LATN, None), 0);
    assert_eq!(jstf.priority_count(LATN, Some(Tag::new(b"ENG "))), 3);
    let p = jstf.priority(ARAB, None, 1).unwrap();
    assert_eq!(
        p.lookups(JstfSide::Shrinkage, JstfModKind::EnableGsub),
        vec![]
    );
    assert_eq!(
        p.lookups(JstfSide::Shrinkage, JstfModKind::EnableGpos),
        vec![2]
    );
    assert_eq!(
        p.lookups(JstfSide::Extension, JstfModKind::EnableGsub),
        vec![3]
    );
    assert_eq!(
        p.lookups(JstfSide::Extension, JstfModKind::DisableGpos),
        vec![0]
    );
    assert_eq!(p.max_lookup_count(JstfSide::Shrinkage), 0);
    assert_eq!(p.max_lookup_count(JstfSide::Extension), 2);
    let p = jstf.priority(LATN, Some(Tag::new(b"ENG ")), 2).unwrap();
    assert_eq!(
        p.lookups(JstfSide::Shrinkage, JstfModKind::DisableGpos),
        vec![0, 1, 2]
    );
    assert_eq!(p.max_lookup_count(JstfSide::Shrinkage), 1);
}

#[test]
fn adr0114_i4_unknown_scripts_languages_and_priorities_are_empty() {
    let bytes = jstf_fixture::font(Some(jstf_fixture::sample()));
    let font = Font::new(&bytes, 0).unwrap();
    let jstf = font.jstf().unwrap();
    let cyrl = Tag::new(b"cyrl");
    assert!(jstf.extender_glyphs(cyrl).is_empty());
    assert_eq!(jstf.languages(cyrl).count(), 0);
    assert_eq!(jstf.priority_count(cyrl, None), 0);
    assert_eq!(jstf.priority_count(ARAB, Some(Tag::new(b"ENG "))), 0);
    assert!(jstf.priority(ARAB, None, 3).is_none());
    assert!(jstf.priority(ARAB, Some(Tag::new(b"ENG ")), 0).is_none());
}

#[test]
fn adr0114_i5_no_table_and_other_versions_are_none() {
    for table in [None, Some(jstf_fixture::version_1_1())] {
        let bytes = jstf_fixture::font(table);
        let font = Font::new(&bytes, 0).unwrap();
        assert!(font.jstf().is_none());
    }
}
