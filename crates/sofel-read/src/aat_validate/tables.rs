//! `feat`, `trak`, `bsln`, `opbd`, `prop` and `lcar`.

use super::lookup::{self, Fmt4};
use super::{AatFace, Range, Sink, overlaps};
use crate::{Diagnostic, Kind, Tag, be};

const VERSION_1: u32 = 0x0001_0000;

fn version(sink: &mut Sink<'_>, data: &[u8], allowed: &[u32]) -> bool {
    let found = be::u32_at(data, 0).unwrap_or(0);
    let ok = allowed.contains(&found);
    if !ok {
        sink.emit(0, Kind::UnknownVersion { found });
    }
    ok
}

fn invalid(sink: &mut Sink<'_>, at: usize, found: impl Into<u32>) {
    sink.emit(
        at,
        Kind::AatInvalidValue {
            found: found.into(),
        },
    );
}

/// Apple's feature registry as gxvalid knows it: `(feature, reserved,
/// exclusive, settings)`.
pub(crate) const REGISTRY: [(u16, bool, bool, u16); 31] = [
    (0, false, false, 1),
    (1, false, false, 8),
    (2, false, true, 3),
    (3, false, true, 6),
    (4, false, false, 1),
    (5, false, false, 1),
    (6, false, true, 2),
    (7, true, false, 0),
    (8, false, false, 5),
    (9, false, true, 3),
    (10, false, true, 4),
    (11, false, true, 3),
    (12, true, false, 0),
    (13, false, false, 1),
    (14, false, false, 6),
    (15, false, false, 5),
    (16, false, true, 7),
    (17, false, true, 1),
    (18, false, true, 5),
    (19, false, true, 6),
    (20, false, true, 11),
    (21, false, true, 2),
    (22, false, true, 4),
    (23, false, true, 10),
    (24, false, true, 9),
    (25, false, true, 2),
    (26, false, true, 2),
    (103, false, true, 4),
    (104, false, true, 2),
    (105, false, true, 2),
    (106, false, true, 4),
];

/// The `feat` table: version, feature names and settings, and the `name`
/// IDs they use. Registry mismatches and order are `Warning`s.
pub fn feat(data: &[u8], face: &AatFace<'_>, report: &mut dyn FnMut(Diagnostic)) {
    let mut sink = Sink::new(Tag::new(b"feat"), data.len(), report);
    if !sink.fits(0, 12, data.len()) || !version(&mut sink, data, &[VERSION_1]) {
        return;
    }
    let count = be::u16_at(data, 4).unwrap_or(0);
    let reserved = 12u32.saturating_add(u32::from(count).saturating_mul(12));
    if be::u16_at(data, 6) != Some(0) || be::u32_at(data, 8) != Some(0) {
        sink.emit(6, Kind::AatStrictValue { found: 0 });
    }
    let mut last: i32 = -1;
    for i in 0..usize::from(count) {
        let at = 12usize.saturating_add(i.saturating_mul(12));
        if !sink.spend(1, at) {
            return;
        }
        let Some(feature) = feature_name(data, at, reserved, face, &mut sink) else {
            return;
        };
        if i32::from(feature) <= last {
            sink.emit(
                at,
                Kind::AatStrictValue {
                    found: u32::from(feature),
                },
            );
        }
        last = i32::from(feature);
    }
}

/// One feature name record; `None` when gxvalid stops.
fn feature_name(
    data: &[u8],
    at: usize,
    reserved: u32,
    face: &AatFace<'_>,
    sink: &mut Sink<'_>,
) -> Option<u16> {
    if !sink.fits(at, 10, data.len()) {
        return None;
    }
    let field = |k: usize| be::u16_at(data, at.saturating_add(k));
    let (feature, settings, flags) = (field(0)?, field(2)?, field(8)?);
    let table = be::u32_at(data, at.saturating_add(4))?;
    if table < reserved {
        sink.emit(
            at.saturating_add(4),
            Kind::SubtablesOverlap { offset: table },
        );
        return None;
    }
    let exclusive = flags & 0x8000 != 0;
    if exclusive {
        let default = if flags & 0x4000 != 0 { flags & 0xFF } else { 0 };
        if default >= settings {
            invalid(sink, at.saturating_add(8), flags);
            return None;
        }
    }
    registry(feature, settings, exclusive, at, sink);
    if !sink.fits(at.saturating_add(10), 2, data.len()) {
        return None;
    }
    sink.name(at.saturating_add(10), field(10)?, 255, 32768, face);
    let mut last: i32 = -1;
    for s in 0..usize::from(settings) {
        let p = be::to_usize(table).saturating_add(s.saturating_mul(4));
        if !sink.spend(1, p) || !sink.fits(p, 4, data.len()) {
            return None;
        }
        // gxvalid also rejects an even setting of an exclusive feature,
        // but the settings of exclusive features count from 0.
        let setting = be::u16_at(data, p)?;
        sink.name(
            p.saturating_add(2),
            be::u16_at(data, p.saturating_add(2))?,
            255,
            32768,
            face,
        );
        if i32::from(setting) <= last {
            sink.emit(
                p,
                Kind::AatStrictValue {
                    found: u32::from(setting),
                },
            );
        }
        last = i32::from(setting);
    }
    Some(feature)
}

fn registry(feature: u16, settings: u16, exclusive: bool, at: usize, sink: &mut Sink<'_>) {
    let found = u32::from(feature);
    match REGISTRY.iter().find(|r| r.0 == feature) {
        None => sink.emit(at, Kind::AatStrictValue { found }),
        Some(&(_, reserved, known_exclusive, known_settings)) => {
            if reserved || settings != known_settings || exclusive != known_exclusive {
                sink.emit(at, Kind::AatStrictValue { found });
            }
        }
    }
}

/// The `trak` table: version, format, the track and size tables, the
/// `name` IDs of the tracks, and overlaps between their parts.
pub fn trak(data: &[u8], face: &AatFace<'_>, report: &mut dyn FnMut(Diagnostic)) {
    let mut sink = Sink::new(Tag::new(b"trak"), data.len(), report);
    if !sink.fits(0, 12, data.len()) || !version(&mut sink, data, &[VERSION_1]) {
        return;
    }
    let field = |k: usize| be::u16_at(data, k).unwrap_or(0);
    let (format, horizontal, vertical, reserved) = (field(4), field(6), field(8), field(10));
    if format != 0 {
        sink.emit(
            4,
            Kind::UnknownFormat {
                found: u32::from(format),
            },
        );
        return;
    }
    for (at, offset) in [(6, horizontal), (8, vertical)] {
        if offset & 3 != 0 {
            invalid(&mut sink, at, offset);
            return;
        }
    }
    if reserved != 0 {
        invalid(&mut sink, 10, reserved);
        return;
    }
    let mut ranges = [Range { start: 0, len: 0 }; 2];
    let mut n = 0;
    for offset in [horizontal, vertical] {
        if offset == 0 {
            continue;
        }
        let Some(len) = track_data(data, usize::from(offset), face, &mut sink) else {
            return;
        };
        if let Some(r) = ranges.get_mut(n) {
            *r = Range {
                start: i64::from(offset),
                len,
            };
        }
        n = n.saturating_add(1);
    }
    overlaps(&mut sink, ranges.get(..n).unwrap_or(&[]));
}

/// One track data table; returns the length gxvalid gives it, that of
/// its track table up to the last track value.
fn track_data(data: &[u8], at: usize, face: &AatFace<'_>, sink: &mut Sink<'_>) -> Option<i64> {
    if !sink.fits(at, 8, data.len()) {
        return None;
    }
    let tracks = be::u16_at(data, at)?;
    let sizes = be::u16_at(data, at.saturating_add(2))?;
    let size_table = be::u32_at(data, at.saturating_add(4))?;
    let table = at.saturating_add(8);
    if !sink.fits(table, usize::from(tracks).saturating_mul(8), data.len()) {
        return None;
    }
    let (mut min, mut max) = (u16::MAX, 0u16);
    for i in 0..usize::from(tracks) {
        let row = table.saturating_add(i.saturating_mul(8));
        if !sink.spend(1, row) {
            return None;
        }
        let name = be::u16_at(data, row.saturating_add(4))?;
        let offset = be::u16_at(data, row.saturating_add(6))?;
        min = min.min(offset);
        max = max.max(offset);
        sink.name(row.saturating_add(4), name, 256, 32767, face);
    }
    let track_len = if tracks == 0 {
        0
    } else {
        i64::from(tracks)
            .saturating_sub(1)
            .saturating_mul(8)
            .saturating_add(4)
    };
    let sizes_len = usize::from(sizes).saturating_mul(4);
    if !sink.fits(be::to_usize(size_table), sizes_len, data.len()) {
        return None;
    }
    if !sink.fits(
        usize::from(max),
        usize::from(sizes).saturating_mul(2),
        data.len(),
    ) {
        return None;
    }
    let values_len = i64::from(max)
        .saturating_sub(i64::from(min))
        .saturating_add(i64::from(sizes).saturating_mul(2));
    let ranges = [
        Range {
            start: i64::try_from(at).ok()?,
            len: 8,
        },
        Range {
            start: i64::try_from(table).ok()?,
            len: track_len,
        },
        Range {
            start: i64::from(size_table),
            len: i64::try_from(sizes_len).ok()?,
        },
        Range {
            start: i64::from(min),
            len: values_len,
        },
    ];
    overlaps(sink, &ranges);
    Some(track_len)
}

const BASELINES: usize = 32;

/// The `bsln` table: version, format, default baseline, the control
/// points of format 2 and 3, and the lookup of format 1 and 3.
pub fn bsln(data: &[u8], face: &AatFace<'_>, report: &mut dyn FnMut(Diagnostic)) {
    let mut sink = Sink::new(Tag::new(b"bsln"), data.len(), report);
    if !sink.fits(0, 8, data.len()) || !version(&mut sink, data, &[VERSION_1]) {
        return;
    }
    let format = be::u16_at(data, 4).unwrap_or(0);
    let default = be::u16_at(data, 6).unwrap_or(0);
    if format > 3 {
        sink.emit(
            4,
            Kind::UnknownFormat {
                found: u32::from(format),
            },
        );
        return;
    }
    if usize::from(default) >= BASELINES {
        invalid(&mut sink, 6, default);
        return;
    }
    let (points_at, lookup_at) = if format < 2 {
        if !sink.fits(8, 2 * BASELINES, data.len()) {
            return;
        }
        (None, 8 + 2 * BASELINES)
    } else {
        if !sink.fits(8, 2 + 2 * BASELINES, data.len()) {
            return;
        }
        let glyph = be::u16_at(data, 8).unwrap_or(0);
        sink.glyph(8, glyph, face);
        for i in 0..BASELINES {
            let at = 10usize.saturating_add(i.saturating_mul(2));
            let point = be::u16_at(data, at).unwrap_or(0);
            if point != 0xFFFF {
                sink.control_point(at, glyph, point, face);
            } else if i == usize::from(default) {
                invalid(&mut sink, at, point);
                return;
            }
        }
        (Some(10usize), 10 + 2 * BASELINES)
    };
    if format.is_multiple_of(2) {
        return;
    }
    let mut value = |sink: &mut Sink<'_>, _glyph: u16, v: u16, at: usize| {
        let empty = points_at
            .and_then(|p| be::u16_at(data, p.saturating_add(usize::from(v).saturating_mul(2))))
            == Some(0xFFFF);
        if usize::from(v) >= BASELINES || empty {
            invalid(sink, at, v);
        }
    };
    lookup::validate(
        data,
        lookup_at,
        data.len(),
        face,
        Fmt4::FromLookup,
        &mut sink,
        &mut value,
    );
}

/// The `opbd` table: version, format, the lookup, the four values of
/// each glyph (control points in format 1), and that the values follow
/// the lookup.
pub fn opbd(data: &[u8], face: &AatFace<'_>, report: &mut dyn FnMut(Diagnostic)) {
    let mut sink = Sink::new(Tag::new(b"opbd"), data.len(), report);
    if !sink.fits(0, 6, data.len()) || !version(&mut sink, data, &[VERSION_1]) {
        return;
    }
    let format = be::u16_at(data, 4).unwrap_or(0);
    if format > 1 {
        sink.emit(
            4,
            Kind::UnknownFormat {
                found: u32::from(format),
            },
        );
        return;
    }
    let mut first_value = u16::MAX;
    let mut value = |sink: &mut Sink<'_>, glyph: u16, v: u16, _at: usize| {
        first_value = first_value.min(v);
        for i in 0..4usize {
            let p = usize::from(v).saturating_add(i.saturating_mul(2));
            if !sink.fits(p, 2, data.len()) {
                return;
            }
            let delta = be::i16_at(data, p).unwrap_or(0);
            if format == 1 && delta != -1 {
                sink.control_point(p, glyph, delta.cast_unsigned(), face);
            }
        }
    };
    let Some(len) = lookup::validate(
        data,
        6,
        data.len(),
        face,
        Fmt4::Stride8,
        &mut sink,
        &mut value,
    ) else {
        return;
    };
    if len.saturating_add(6) > usize::from(first_value) {
        sink.emit(
            usize::from(first_value),
            Kind::SubtablesOverlap {
                offset: u32::from(first_value),
            },
        );
    }
}

/// The `prop` table: version, format, and the properties of the default
/// and of each glyph in the lookup.
pub fn prop(data: &[u8], face: &AatFace<'_>, report: &mut dyn FnMut(Diagnostic)) {
    let mut sink = Sink::new(Tag::new(b"prop"), data.len(), report);
    if !sink.fits(0, 8, data.len())
        || !version(&mut sink, data, &[VERSION_1, 0x0002_0000, 0x0003_0000])
    {
        return;
    }
    let version = be::u32_at(data, 0).unwrap_or(0);
    let format = be::u16_at(data, 4).unwrap_or(0);
    if format > 1 {
        sink.emit(
            4,
            Kind::UnknownFormat {
                found: u32::from(format),
            },
        );
        return;
    }
    property(
        &mut sink,
        6,
        be::u16_at(data, 6).unwrap_or(0),
        0,
        version,
        face,
    );
    if format == 0 {
        return;
    }
    let mut value = |sink: &mut Sink<'_>, glyph: u16, v: u16, at: usize| {
        property(sink, at, v, glyph, version, face);
    };
    lookup::validate(
        data,
        8,
        data.len(),
        face,
        Fmt4::FromLookup,
        &mut sink,
        &mut value,
    );
}

fn property(
    sink: &mut Sink<'_>,
    at: usize,
    property: u16,
    glyph: u16,
    version: u32,
    face: &AatFace<'_>,
) {
    if glyph != 0 && property & 0x8000 != 0 {
        // A floating glyph must have no advance.
        if u32::from(glyph) >= face.num_glyphs
            || (face.advance)(u32::from(glyph)).is_some_and(|a| a != 0)
        {
            invalid(sink, at, glyph);
            return;
        }
    }
    if property & 0x1000 != 0 {
        let offset = (property & 0x0F00) >> 8;
        if offset == 0 {
            invalid(sink, at, property);
            return;
        }
        if offset & 0x08 != 0 {
            if glyph <= (offset & 0x07).saturating_add(1) {
                invalid(sink, at, property);
                return;
            }
        } else {
            sink.glyph(at, glyph.wrapping_add(offset), face);
        }
    }
    let attaches_right = property & 0x0080 != 0 && version == VERSION_1;
    let direction = property & 0x001F > 11 && version <= 0x0002_0000;
    if attaches_right || property & 0x0060 != 0 || direction {
        invalid(sink, at, property);
    }
}

/// The `lcar` table: version, format, the lookup, and the caret values of
/// each glyph (control points in format 1).
pub fn lcar(data: &[u8], face: &AatFace<'_>, report: &mut dyn FnMut(Diagnostic)) {
    let mut sink = Sink::new(Tag::new(b"lcar"), data.len(), report);
    if !sink.fits(0, 6, data.len()) || !version(&mut sink, data, &[VERSION_1]) {
        return;
    }
    let format = be::u16_at(data, 4).unwrap_or(0);
    if format > 1 {
        sink.emit(
            4,
            Kind::UnknownFormat {
                found: u32::from(format),
            },
        );
        return;
    }
    let mut value = |sink: &mut Sink<'_>, glyph: u16, v: u16, _at: usize| {
        let p = usize::from(v);
        if !sink.fits(p, 2, data.len()) {
            return;
        }
        let count = usize::from(be::u16_at(data, p).unwrap_or(0));
        let carets = p.saturating_add(2);
        if !sink.fits(carets, count.saturating_mul(2), data.len()) || format != 1 {
            return;
        }
        for i in 0..count {
            let q = carets.saturating_add(i.saturating_mul(2));
            if !sink.spend(1, q) {
                return;
            }
            let point = be::u16_at(data, q).unwrap_or(0);
            sink.control_point(q, glyph, point, face);
        }
    };
    lookup::validate(
        data,
        6,
        data.len(),
        face,
        Fmt4::FromTable,
        &mut sink,
        &mut value,
    );
}
