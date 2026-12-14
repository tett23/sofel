//! Root ADR 0227: an avar segment map with pairs that lacks the -1, 0 or
//! 1 map, or whose pairs are out of order, gets a `Warning`
//! (`avar_segment_map_invalid`) for each defect.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use sofel_read::sfnt::Sfnt;
use sofel_read::{
    AvarSegmentMapReason, DetailValue, Diagnostic, Kind, Severity, avar, validate,
};

/// The font of `crash-046ca2c4e084ee58ae6baadd61c08c0b6b138906` of the
/// `diff_shape` target, without the three bytes before it and the text
/// after it (see `fuzz-inputs/README.md`).
const AVAR_WITHOUT_ZERO_MAP: &[u8] =
    include_bytes!("fuzz-inputs/adr0227-avar-without-zero-map.bin");

use AvarSegmentMapReason::{FromNotIncreasing, MissingRequiredMap, ToDecreasing};

/// An avar version 1 with one segment map of `pairs` per axis.
fn avar_table(maps: &[&[(f64, f64)]]) -> Vec<u8> {
    let mut d = vec![0, 1, 0, 0, 0, 0];
    d.extend((maps.len() as u16).to_be_bytes());
    for m in maps {
        d.extend((m.len() as u16).to_be_bytes());
        for (from, to) in *m {
            d.extend(((from * 16384.0) as i16).to_be_bytes());
            d.extend(((to * 16384.0) as i16).to_be_bytes());
        }
    }
    d
}

/// The `avar_segment_map_invalid` diagnostics of the table, as offset,
/// axis, pair and reason, after checking that each is a `Warning`.
fn invalid(diagnostics: &[Diagnostic]) -> Vec<(u32, u32, Option<u32>, AvarSegmentMapReason)> {
    diagnostics
        .iter()
        .filter_map(|d| match d.kind {
            Kind::AvarSegmentMapInvalid { axis, pair, reason } => {
                assert_eq!(d.table, avar::TAG);
                assert_eq!(d.severity, Severity::Warning);
                assert_eq!(d.kind.id(), "avar_segment_map_invalid");
                Some((d.offset, axis, pair, reason))
            }
            _ => None,
        })
        .collect()
}

fn table(maps: &[&[(f64, f64)]]) -> Vec<Diagnostic> {
    let data = avar_table(maps);
    let mut out = Vec::new();
    avar::validate(&data, Some(maps.len() as u16), &mut |d| out.push(d));
    out
}

fn font_diagnostics(font: &[u8]) -> Vec<Diagnostic> {
    let sfnt = Sfnt::new(font).unwrap();
    let mut out = Vec::new();
    validate::sfnt(&sfnt, &mut |d| out.push(d));
    out
}

const IDENTITY: &[(f64, f64)] = &[(-1.0, -1.0), (0.0, 0.0), (1.0, 1.0)];

#[test]
fn adr0227_i1_missing_required_map() {
    let d = table(&[&[(-1.0, -1.0), (1.0, 1.0)]]);
    assert_eq!(invalid(&d), [(8, 0, None, MissingRequiredMap)]);
    assert!(d.iter().all(|d| d.severity == Severity::Warning), "{d:?}");

    // The offset is the start of the axis's segment map.
    let d = table(&[IDENTITY, &[(-1.0, -1.0), (0.0, 0.0)]]);
    assert_eq!(invalid(&d), [(8 + 2 + 12, 1, None, MissingRequiredMap)]);

    // A 0 map to elsewhere is not a 0 to 0 map.
    let d = table(&[&[(-1.0, -1.0), (0.0, 0.25), (1.0, 1.0)]]);
    assert_eq!(invalid(&d), [(8, 0, None, MissingRequiredMap)]);

    let kind = Kind::AvarSegmentMapInvalid {
        axis: 0,
        pair: None,
        reason: MissingRequiredMap,
    };
    assert_eq!(
        kind.to_string(),
        "axis 0: the segment map lacks a -1 to -1, 0 to 0 or 1 to 1 map; \
         coordinates are mapped as HarfBuzz does"
    );
    let mut details = Vec::new();
    kind.details(&mut |k, v| details.push((k, v)));
    assert_eq!(
        details,
        [("axis", DetailValue::Uint(0)), ("reason", DetailValue::Uint(0))]
    );
}

#[test]
fn adr0227_i1_i2_i3_fuzz_input() {
    assert_eq!(AVAR_WITHOUT_ZERO_MAP.len(), 2348);
    let d = font_diagnostics(AVAR_WITHOUT_ZERO_MAP);
    let found = invalid(&d);
    assert_eq!(found.len(), 3, "{d:?}");
    let offset = found[0].0;
    assert!(found.iter().all(|f| f.0 == offset && f.1 == 0), "{found:?}");
    let mut reasons: Vec<_> = found.iter().map(|f| (f.2, f.3)).collect();
    reasons.sort_by_key(|(_, r)| r.code());
    assert_eq!(
        reasons,
        [
            (None, MissingRequiredMap),
            (Some(3), FromNotIncreasing),
            (Some(3), ToDecreasing),
        ]
    );
    // The Warnings do not make the font fail validation.
    assert!(d.iter().all(|d| d.severity == Severity::Warning), "{d:?}");
}

#[test]
fn adr0227_i2_from_not_increasing() {
    let d = table(&[&[(-1.0, -1.0), (0.0, 0.0), (0.0, 0.1), (1.0, 1.0)]]);
    assert_eq!(invalid(&d), [(8, 0, Some(2), FromNotIncreasing)]);

    // One for each pair, and a fromCoordinate below the one before.
    let d = table(&[&[
        (-1.0, -1.0),
        (0.0, 0.0),
        (0.5, 0.5),
        (0.25, 0.5),
        (0.25, 0.5),
        (1.0, 1.0),
    ]]);
    assert_eq!(
        invalid(&d),
        [
            (8, 0, Some(3), FromNotIncreasing),
            (8, 0, Some(4), FromNotIncreasing),
        ]
    );

    let kind = Kind::AvarSegmentMapInvalid {
        axis: 1,
        pair: Some(2),
        reason: FromNotIncreasing,
    };
    let mut details = Vec::new();
    kind.details(&mut |k, v| details.push((k, v)));
    assert_eq!(
        details,
        [
            ("axis", DetailValue::Uint(1)),
            ("pair", DetailValue::Uint(2)),
            ("reason", DetailValue::Uint(1)),
        ]
    );
    assert_eq!(
        kind.to_string(),
        "axis 1: pair 2: a fromCoordinate is not above the one before it; \
         coordinates are mapped as HarfBuzz does"
    );
}

#[test]
fn adr0227_i3_to_decreasing() {
    let d = table(&[&[
        (-1.0, -1.0),
        (0.0, 0.0),
        (0.5, 0.6),
        (0.7, 0.5),
        (1.0, 1.0),
    ]]);
    assert_eq!(invalid(&d), [(8, 0, Some(3), ToDecreasing)]);

    let kind = Kind::AvarSegmentMapInvalid {
        axis: 0,
        pair: Some(3),
        reason: ToDecreasing,
    };
    let mut details = Vec::new();
    kind.details(&mut |k, v| details.push((k, v)));
    assert_eq!(details[2], ("reason", DetailValue::Uint(2)));
}

#[test]
fn adr0227_i4_valid_maps_are_quiet() {
    for maps in [
        &[&[][..]][..],
        &[IDENTITY],
        &[&[
            (-1.0, -1.0),
            (0.0, 0.0),
            (0.5, 0.5),
            (0.7, 0.5),
            (1.0, 1.0),
        ]],
        &[
            &[(-1.0, -1.0), (-0.5, -0.25), (0.0, 0.0), (1.0, 1.0)],
            &[],
            IDENTITY,
        ],
    ] {
        let d = table(maps);
        assert!(d.is_empty(), "{maps:?}: {d:?}");
    }
}
