//! The JSTF table (ADR 0114): the view and the validator, on the
//! synthetic tables of `jstf_fixture`.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "../../sofel-font/tests/support/jstf_fixture.rs"]
mod jstf_fixture;
mod support;

use sofel_read::jstf::{self, Jstf, JstfModKind, JstfSide};
use sofel_read::sfnt::FontFile;
use sofel_read::{Diagnostic, GlyphId, ReadError, Severity, Tag, validate};
#[allow(unused_imports)]
use support::build;

/// The JSTF diagnostics of a font of [`jstf_fixture::font`].
fn diagnostics(table: Vec<u8>) -> Vec<(&'static str, Severity, u32)> {
    let bytes = jstf_fixture::font(Some(table));
    let Ok(FontFile::Sfnt(sfnt)) = FontFile::new(&bytes) else {
        panic!("not an sfnt");
    };
    let mut out: Vec<Diagnostic> = Vec::new();
    validate::sfnt(&sfnt, &mut |d| out.push(d));
    out.iter()
        .filter(|d| d.table == jstf::TAG)
        .map(|d| (d.kind.id(), d.severity, d.offset))
        .collect()
}

fn lists(jstf: &Jstf<'_>, script: usize, lang: Option<usize>, p: usize) -> Vec<Option<Vec<u16>>> {
    let script = jstf.script(script).unwrap().unwrap();
    let lang_sys = match lang {
        None => script.default_lang_sys(),
        Some(i) => script.lang_sys(i),
    }
    .unwrap()
    .unwrap();
    let priority = lang_sys.priority(p).unwrap().unwrap();
    let mut out = Vec::new();
    for side in [JstfSide::Shrinkage, JstfSide::Extension] {
        for kind in JstfModKind::ALL {
            out.push(
                priority
                    .mod_list(side, kind)
                    .unwrap()
                    .map(|l| (0..l.len()).map(|i| l.get(i).unwrap()).collect()),
            );
        }
        out.push(
            priority
                .jstf_max(side)
                .unwrap()
                .map(|m| vec![m.len() as u16]),
        );
    }
    out
}

#[test]
fn adr0114_i4_view_reads_the_sample() {
    let table = jstf_fixture::sample();
    let jstf = Jstf::new(&table).unwrap();
    assert_eq!(jstf.len(), 2);
    assert_eq!(
        (jstf.tag(0), jstf.tag(1), jstf.tag(2)),
        (Some(Tag::new(b"arab")), Some(Tag::new(b"latn")), None)
    );
    assert_eq!(jstf.find(Tag::new(b"latn")), Some(1));
    assert_eq!(jstf.find(Tag::new(b"cyrl")), None);
    let arab = jstf.script(0).unwrap().unwrap();
    let extender = arab.extender_glyphs().unwrap().unwrap();
    assert_eq!(
        (0..extender.len())
            .map(|i| extender.get(i).unwrap())
            .collect::<Vec<_>>(),
        vec![GlyphId(5), GlyphId(7), GlyphId(9)]
    );
    assert_eq!(arab.default_lang_sys().unwrap().unwrap().len(), 3);
    assert_eq!(arab.len(), 2);
    assert_eq!(arab.lang_sys_tag(1), Some(Tag::new(b"URD ")));
    assert_eq!(arab.find_lang_sys(Tag::new(b"URD ")), Some(1));
    assert_eq!(arab.lang_sys(1).unwrap().unwrap().len(), 2);
    let latn = jstf.script(1).unwrap().unwrap();
    assert!(latn.extender_glyphs().unwrap().is_none());
    assert!(latn.default_lang_sys().unwrap().is_none());
    assert_eq!(latn.lang_sys(1).unwrap().unwrap().len(), 3);
    let s = |v: &[u16]| Some(v.to_vec());
    assert_eq!(
        lists(&jstf, 0, None, 0),
        vec![
            s(&[0, 1]),
            s(&[2]),
            s(&[0]),
            s(&[1, 2]),
            s(&[1]),
            None,
            None,
            None,
            None,
            None
        ]
    );
    assert_eq!(
        lists(&jstf, 0, None, 1),
        vec![
            None,
            s(&[]),
            s(&[2]),
            None,
            None,
            s(&[3]),
            s(&[]),
            s(&[]),
            s(&[0]),
            s(&[2])
        ]
    );
    assert_eq!(
        lists(&jstf, 1, Some(1), 2),
        vec![
            None,
            None,
            None,
            s(&[0, 1, 2]),
            s(&[1]),
            None,
            None,
            None,
            None,
            None
        ]
    );
}

#[test]
fn adr0114_i5_other_versions_are_not_read() {
    let table = jstf_fixture::version_1_1();
    assert!(matches!(
        Jstf::new(&table),
        Err(ReadError::UnknownVersion(0x0001_0001))
    ));
    assert!(matches!(
        Jstf::new(&[0, 1, 0, 0, 0]),
        Err(ReadError::Truncated { .. })
    ));
}

#[test]
fn adr0114_i3_validator_accepts_the_sample() {
    assert_eq!(diagnostics(jstf_fixture::sample()), vec![]);
    assert_eq!(diagnostics(jstf_fixture::minimal()), vec![]);
}

#[test]
fn adr0114_i3_validator_reports_errors() {
    let errors = |t| {
        diagnostics(t)
            .into_iter()
            .filter(|d| d.1 == Severity::Error)
            .map(|d| d.0)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        errors(jstf_fixture::lookup_out_of_range()),
        vec!["lookup_index_out_of_range"]
    );
    assert_eq!(errors(jstf_fixture::version_1_1()), vec!["unknown_version"]);
    assert_eq!(
        errors(jstf_fixture::script_out_of_bounds()),
        vec!["offset_out_of_bounds"]
    );
    assert_eq!(
        diagnostics(jstf_fixture::extender_out_of_range()),
        vec![("extender_glyph_out_of_range", Severity::Error, 36)]
    );
}

#[test]
fn adr0114_i3_lookup_indices_are_checked_against_both_tables() {
    let mut out = Vec::new();
    let table = jstf_fixture::sample();
    jstf::validate(&table, 0, 0, None, &mut |d| out.push(d));
    let indices: Vec<u32> = out
        .iter()
        .map(|d| match d.kind {
            sofel_read::Kind::LookupIndexOutOfRange { index, count: 0 } => index,
            _ => panic!("{d:?}"),
        })
        .collect();
    assert!(indices.contains(&3), "{indices:?}");
    let mut out = Vec::new();
    jstf::validate(
        &table,
        usize::from(jstf_fixture::GSUB_LOOKUPS),
        usize::from(jstf_fixture::GPOS_LOOKUPS),
        Some(28),
        &mut |d| out.push(d),
    );
    assert!(out.is_empty(), "{out:?}");
}
