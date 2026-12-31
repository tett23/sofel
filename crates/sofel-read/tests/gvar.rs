//! Borrowed `gvar`/`GVAR` views and validators (ADR 0027).

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

use sofel_read::gvar::{self, Gvar, PackedDeltas, PackedPoints};
use sofel_read::{Kind, Tag};

fn header(tag: Tag, glyphs: u32, long: bool) -> Vec<u8> {
    let large = tag == gvar::GVAR_TAG;
    let mut data = vec![0, 1, 0, 0, 0, 1, 0, 1];
    let entries = usize::try_from(glyphs).unwrap() + 1;
    let offsets_at = if large { 21 } else { 20 };
    let tuples_at = offsets_at + entries * if long { 4 } else { 2 };
    data.extend_from_slice(&u32::try_from(tuples_at).unwrap().to_be_bytes());
    if large {
        data.extend_from_slice(&[
            u8::try_from(glyphs >> 16).unwrap(),
            u8::try_from((glyphs >> 8) & 0xff).unwrap(),
            u8::try_from(glyphs & 0xff).unwrap(),
        ]);
    } else {
        data.extend_from_slice(&u16::try_from(glyphs).unwrap().to_be_bytes());
    }
    data.extend_from_slice(&(if long { 1u16 } else { 0 }).to_be_bytes());
    data.extend_from_slice(&u32::try_from(tuples_at + 2).unwrap().to_be_bytes());
    data.resize(tuples_at, 0);
    data.extend_from_slice(&0x4000i16.to_be_bytes());
    data
}

#[test]
fn i01_gvar_offsets_and_shared_tuple() {
    let mut data = header(gvar::TAG, 2, false);
    data[24..26].copy_from_slice(&9u16.to_be_bytes());
    data.extend_from_slice(&[
        0, 1, 0, 9, // one tuple; serialized data starts after its header
        0, 8, 0x20, 0, // private points, shared peak tuple 0
        0, // byte between the headers and serialized data
        2, 1, 1, 2, // points 1 and 3
        1, 10, 251,  // x: +10, -5
        0x81, // y: two zeros
        0,    // short-offset padding
    ]);
    let table = Gvar::new(&data, gvar::TAG).unwrap();
    assert_eq!(table.axis_count(), 1);
    assert_eq!(table.glyph_count(), 2);
    assert_eq!(table.shared_tuple(0).unwrap().axis(0), Some(0x4000));
    assert!(table.glyph_data(0).is_none());
    let glyph = table.glyph_data(1).unwrap();
    assert_eq!(glyph.tuple_count(), 1);
    let tuple = glyph.tuple(0).unwrap();
    assert_eq!(tuple.shared_peak_index(), Some(0));
    assert!(tuple.private_points());
    let (points, used) = PackedPoints::parse(tuple.data()).unwrap();
    assert_eq!(points.iter().collect::<Vec<_>>(), vec![1, 3]);
    let (x, x_used) = PackedDeltas::parse(&tuple.data()[used..], 2).unwrap();
    assert_eq!(x.iter().collect::<Vec<_>>(), vec![10, -5]);
    let (y, _) = PackedDeltas::parse(&tuple.data()[used + x_used..], 2).unwrap();
    assert_eq!(y.iter().collect::<Vec<_>>(), vec![0, 0]);
    let (x, y) = tuple.deltas(4, glyph.shared_points()).unwrap();
    assert_eq!(x.iter().collect::<Vec<_>>(), vec![10, -5]);
    assert_eq!(y.iter().collect::<Vec<_>>(), vec![0, 0]);
    assert!(tuple.deltas(3, glyph.shared_points()).is_none());
    let mut diagnostics = Vec::new();
    gvar::validate_with_points(
        &data,
        gvar::TAG,
        Some(1),
        Some(2),
        |glyph| (glyph == 1).then_some(4),
        &mut |d| diagnostics.push(d),
    );
    assert!(diagnostics.is_empty());
    gvar::validate_with_points(
        &data,
        gvar::TAG,
        Some(1),
        Some(2),
        |glyph| (glyph == 1).then_some(3),
        &mut |d| diagnostics.push(d),
    );
    assert!(
        diagnostics
            .iter()
            .any(|d| matches!(d.kind, Kind::PointDeltaCountMismatch { glyph: 1, tuple: 0 }))
    );
}

#[test]
fn i02_gvar_packed_point_and_delta_boundaries() {
    let (all, used) = PackedPoints::parse(&[0]).unwrap();
    assert!(all.is_all());
    assert_eq!(used, 1);
    let (points, used) = PackedPoints::parse(&[0x80, 0x02, 0x80, 0x01, 0x00, 0x00, 0x03]).unwrap();
    assert_eq!(used, 7);
    assert_eq!(points.iter().collect::<Vec<_>>(), vec![256, 259]);
    assert!(PackedPoints::parse(&[2, 1, 1]).is_none());
    assert!(PackedPoints::parse(&[1, 1, 1, 2]).is_none());
    let (deltas, used) = PackedDeltas::parse(&[0, 0xfe, 0x40, 0x01, 0x2c, 0x80], 3).unwrap();
    assert_eq!(used, 6);
    assert_eq!(deltas.iter().collect::<Vec<_>>(), vec![-2, 300, 0]);
    assert!(PackedDeltas::parse(&[0x40, 0x01], 1).is_none());
}

#[test]
fn i03_gvar_gvar24_and_validation() {
    let data = header(gvar::GVAR_TAG, 0x10000, true);
    let table = Gvar::new(&data, gvar::GVAR_TAG).unwrap();
    assert_eq!(table.glyph_count(), 0x10000);
    assert!(table.glyph_data(0x10000).is_none());
    let mut diagnostics = Vec::new();
    gvar::validate(&data, gvar::GVAR_TAG, Some(2), Some(0x10000), &mut |d| {
        diagnostics.push(d)
    });
    assert!(
        diagnostics
            .iter()
            .any(|d| matches!(d.kind, Kind::AxisCountMismatch { .. }))
    );
    diagnostics.clear();
    gvar::validate(&data, gvar::GVAR_TAG, Some(1), Some(3), &mut |d| {
        diagnostics.push(d)
    });
    assert!(
        diagnostics
            .iter()
            .any(|d| matches!(d.kind, Kind::GlyphCountMismatch { .. }))
    );
}

#[test]
fn i04_gvar_embedded_intermediate_and_shared_points() {
    let mut data = header(gvar::TAG, 1, false);
    data[22..24].copy_from_slice(&11u16.to_be_bytes());
    data.extend_from_slice(&[
        0x80, 1, 0, 14, // one tuple with shared points, data starts at byte 14
        0, 4, 0xc0, 0, // four data bytes, embedded peak and intermediate region
        0x40, 0, 0, 0, 0x40, 0, // peak, start, end
        1, 0, 0, // one shared point: number zero
        0, 5, 0, 7, // x and y deltas
        0, // short-offset padding
    ]);
    let table = Gvar::new(&data, gvar::TAG).unwrap();
    let glyph = table.glyph_data(0).unwrap();
    let tuple = glyph.tuple(0).unwrap();
    assert_eq!(tuple.embedded_peak().unwrap().axis(0), Some(0x4000));
    let (start, end) = tuple.intermediate().unwrap();
    assert_eq!(start.axis(0), Some(0));
    assert_eq!(end.axis(0), Some(0x4000));
    let shared = glyph.shared_points().unwrap();
    assert_eq!(shared.iter().collect::<Vec<_>>(), vec![0]);
    let (x, y) = tuple.deltas(4, Some(shared)).unwrap();
    assert_eq!(x.iter().collect::<Vec<_>>(), vec![5]);
    assert_eq!(y.iter().collect::<Vec<_>>(), vec![7]);
}

#[test]
fn adr0047_i1_i2_tuples_keep_order_and_data_boundaries() {
    let glyph_bytes = [
        0, 2, 0, 12, // two tuples, serialized data starts after the headers
        0, 2, 0, 0, // first tuple uses shared peak zero
        0, 2, 0, 0, // second tuple uses shared peak zero
        0xaa, 0xbb, 0xcc, 0xdd,
    ];
    let mut data = header(gvar::TAG, 1, false);
    data[22..24].copy_from_slice(&8u16.to_be_bytes());
    data.extend_from_slice(&glyph_bytes);
    let glyph = Gvar::new(&data, gvar::TAG).unwrap().glyph_data(0).unwrap();
    let tuples = glyph.tuples().collect::<Option<Vec<_>>>().unwrap();
    assert_eq!(tuples.len(), 2);
    for (index, tuple) in tuples.iter().enumerate() {
        let indexed = glyph.tuple(u16::try_from(index).unwrap()).unwrap();
        assert_eq!(tuple.shared_peak_index(), indexed.shared_peak_index());
        assert_eq!(tuple.data(), indexed.data());
    }
    assert_eq!(tuples[0].data(), &[0xaa, 0xbb]);
    assert_eq!(tuples[1].data(), &[0xcc, 0xdd]);

    let mut one = header(gvar::TAG, 1, false);
    one[22..24].copy_from_slice(&5u16.to_be_bytes());
    one.extend_from_slice(&[0, 1, 0, 8, 0, 2, 0, 0, 0xaa, 0xbb]);
    let glyph = Gvar::new(&one, gvar::TAG).unwrap().glyph_data(0).unwrap();
    assert_eq!(
        glyph.tuples().next().unwrap().unwrap().data(),
        &[0xaa, 0xbb]
    );
    assert_eq!(glyph.tuples().count(), 1);

    let mut empty = header(gvar::TAG, 1, false);
    empty[22..24].copy_from_slice(&2u16.to_be_bytes());
    empty.extend_from_slice(&[0, 0, 0, 4]);
    let glyph = Gvar::new(&empty, gvar::TAG).unwrap().glyph_data(0).unwrap();
    assert_eq!(glyph.tuples().count(), 0);
}

#[test]
fn adr0047_i4_broken_tuple_bounds_still_reject_glyph_data() {
    let mut data = header(gvar::TAG, 1, false);
    data[22..24].copy_from_slice(&8u16.to_be_bytes());
    data.extend_from_slice(&[0, 2, 0, 12, 0, 2, 0, 0, 0, 3, 0, 0, 0xaa, 0xbb, 0xcc, 0xdd]);
    assert!(Gvar::new(&data, gvar::TAG).unwrap().glyph_data(0).is_none());
    data[34..36].copy_from_slice(&2u16.to_be_bytes());
    data[26..28].copy_from_slice(&3u16.to_be_bytes());
    assert!(Gvar::new(&data, gvar::TAG).unwrap().glyph_data(0).is_none());

    let mut short_header = header(gvar::TAG, 1, false);
    short_header[22..24].copy_from_slice(&4u16.to_be_bytes());
    short_header.extend_from_slice(&[0, 2, 0, 8, 0, 0, 0, 0]);
    assert!(
        Gvar::new(&short_header, gvar::TAG)
            .unwrap()
            .glyph_data(0)
            .is_none()
    );
}

#[test]
fn adr0405_i1_packed_deltas_runs_and_skip_match_reference() {
    // 8 vs 9 delta runs across zero, byte, and word encodings, including <16-byte tail and overrun.
    for run_len in [1usize, 7, 8, 9, 10] {
        let mut raw = Vec::new();
        // Run 1: bytes
        raw.push(u8::try_from(run_len - 1).unwrap());
        for i in 0..run_len {
            raw.push((i8::try_from(i).unwrap() - 3).cast_unsigned());
        }
        // Run 2: zeros
        raw.push(0x80 | u8::try_from(run_len - 1).unwrap());
        // Run 3: words
        raw.push(0x40 | u8::try_from(run_len - 1).unwrap());
        for i in 0..run_len {
            raw.extend_from_slice(&(i16::try_from(i).unwrap() * 300 - 400).to_be_bytes());
        }
        let total = run_len * 3;
        let (expected_iter, expected_used) = PackedDeltas::parse(&raw, total).unwrap();
        let expected: Vec<i32> = expected_iter.iter().map(i32::from).collect();
        let mut out = vec![99i32; total];
        let used = gvar::read_packed_deltas(&raw, &mut out).unwrap();
        assert_eq!((used, &out), (expected_used, &expected));

        let mut padded = vec![99i32; total + 8];
        let used_padded = gvar::read_packed_deltas_padded(&raw, &mut padded, total).unwrap();
        assert_eq!(
            (used_padded, &padded[..total]),
            (expected_used, &expected[..])
        );

        // Run overrun (more deltas in a run than remaining slots) and data overrun fail.
        if run_len >= 2 {
            assert!(gvar::read_packed_deltas(&raw, &mut vec![0i32; total - 1]).is_none());
        }
        assert!(gvar::read_packed_deltas(&raw, &mut vec![0i32; total + 1]).is_none());
        // Truncated data fails.
        assert!(gvar::read_packed_deltas(&raw[..raw.len() - 1], &mut vec![0i32; total]).is_none());
    }
    // Single 2-delta run into 1-slot buffer overruns.
    assert!(gvar::read_packed_deltas(&[0x01, 10, 20], &mut [0i32; 1]).is_none());

    // Short data (< 16 bytes) where window() uses at_end.
    let short_raw = [0x02, 10, 0xfb, 1, 0x81]; // 3 bytes + 2 zeros = 5 deltas
    let mut short_out = vec![0i32; 5];
    assert_eq!(
        gvar::read_packed_deltas(&short_raw, &mut short_out),
        Some(5)
    );
    assert_eq!(short_out, vec![10, -5, 1, 0, 0]);
    let mut short_padded = vec![0i32; 13];
    assert_eq!(
        gvar::read_packed_deltas_padded(&short_raw, &mut short_padded, 5),
        Some(5)
    );
    assert_eq!(&short_padded[..5], &[10, -5, 1, 0, 0]);

    // Single-pass glyph_data_with skipping zero-scalar shared-region tuples across >4 tuples.
    let mut data = header(gvar::TAG, 1, false);
    // Shared tuple 0 = 0x4000, add shared tuple 1 = 0x2000.
    data[18..20].copy_from_slice(&2u16.to_be_bytes());
    let shared_tuples_at = data.len() - 2;
    data.extend_from_slice(&0x2000i16.to_be_bytes());
    let offset_pos = 20 + 2;
    let glyph_start = data.len() - shared_tuples_at + 2; // wait: use helper offset directly
    let _ = (offset_pos, glyph_start);

    // Build a clean 6-tuple glyph with 5 shared-region tuples (4 skipped, 1 active) + 1 embedded.
    let mut gvar_bytes = vec![
        0, 1, 0, 0, 0, 1, 0, 2, // v1.0, 1 axis, 2 shared tuples
        0, 0, 0, 24, 0, 1, 0, 0, // shared tuples at 24, 1 glyph, short offsets
        0, 0, 0, 28, // data at 28
        0, 0, 0, 24, // glyph 0: offsets 0..48 (len 48)
        0x40, 0x00, 0x20, 0x00, // shared tuples 0 and 1
    ];
    let glyph_data_start = gvar_bytes.len();
    // 6 tuples, no shared points; headers: 5 * 4 + (4 + 2) = 26 -> data_at = 4 + 26 = 30
    gvar_bytes.extend_from_slice(&[
        0, 6, 0, 30, // count=6, data_at=30
        0, 2, 0, 0, // tuple 0: shared 0 (skip)
        0, 2, 0, 0, // tuple 1: shared 0 (skip)
        0, 2, 0, 0, // tuple 2: shared 0 (skip)
        0, 2, 0, 0, // tuple 3: shared 0 (skip)
        0, 2, 0, 1, // tuple 4: shared 1 (keep!)
        0, 2, 0x80, 0, 0x40, 0, // tuple 5: embedded peak 0x4000 (keep!)
        0, 1, 0, 2, 0, 3, 0, 4, 0, 5, 0, 6, // 6 x 2 bytes = 12 bytes
    ]);
    let glyph_len = gvar_bytes.len() - glyph_data_start;
    gvar_bytes[22..24].copy_from_slice(&u16::try_from(glyph_len / 2).unwrap().to_be_bytes());
    let table = Gvar::new(&gvar_bytes, gvar::TAG).unwrap();
    let mut visited = Vec::new();
    let gd = table
        .glyph_data_with(0, |idx| idx == 0, |at| visited.push(at))
        .unwrap();
    assert_eq!(visited.len(), 2);
    assert_eq!(visited[0].shared_region(), Some(1));
    assert_eq!(visited[1].shared_region(), None);
    assert_eq!(gd.visited_data(visited[0]), Some((&[0, 5][..], false)));
    assert_eq!(gd.visited_data(visited[1]), Some((&[0, 6][..], false)));
    assert_eq!(
        gd.tuple_visited(visited[1])
            .unwrap()
            .embedded_peak()
            .unwrap()
            .axis(0),
        Some(0x4000)
    );
}

#[test]
fn adr0421_i5_shared_points_and_continuous_tuple_scan_boundaries() {
    // Multi-run shared points: 1-byte run (2 pts) + 2-byte run (2 pts) = 4 points [1, 3, 259, 515].
    let multi_shared = [
        4, // count = 4
        1, 1, 2, // 2 byte deltas: 1, +2 => 1, 3
        0x81, 0x01, 0x00, 0x01, 0x00, // 2 word deltas: +256 => 259, +256 => 515
    ];
    let (pts, used) = PackedPoints::parse(&multi_shared).unwrap();
    assert_eq!(used, multi_shared.len());
    assert_eq!(pts.len(), 4);
    assert_eq!(pts.iter().collect::<Vec<_>>(), vec![1, 3, 259, 515]);
    let mut decoded = [0u32; 4];
    assert_eq!(
        gvar::read_packed_points(&multi_shared, &mut decoded),
        Some(multi_shared.len())
    );
    assert_eq!(decoded, [1, 3, 259, 515]);
    assert!(PackedPoints::parse(&multi_shared[..multi_shared.len() - 1]).is_none());
    assert!(
        gvar::read_packed_points(&multi_shared[..multi_shared.len() - 1], &mut decoded).is_none()
    );
    // All-points sentinel with 2-byte count [0x80, 0x00] and truncated 1-byte [0x80].
    let (all2, used_all2) = PackedPoints::parse(&[0x80, 0x00]).unwrap();
    assert!(all2.is_all());
    assert_eq!(used_all2, 2);
    assert!(PackedPoints::parse(&[0x80]).is_none());
    assert!(gvar::read_packed_points(&[0x80], &mut []).is_none());

    // Continuous scan with alternating skipped shared tuples, intermediate tuple, and trailing shared skips.
    // 7 tuples:
    //   0: shared 0 (skip)
    //   1: shared 1 (keep)
    //   2: shared 0 (skip)
    //   3: embedded+intermediate (keep)
    //   4..6: shared 0 (skip)
    let mut gvar_bytes = vec![
        0, 1, 0, 0, 0, 1, 0, 2, // v1.0, 1 axis, 2 shared tuples
        0, 0, 0, 24, 0, 1, 0, 0, // shared tuples at 24, 1 glyph, short offsets
        0, 0, 0, 28, // data at 28
        0, 0, 0, 0, // glyph 0 len placeholder
        0x40, 0x00, 0x20, 0x00, // shared tuples 0 and 1
    ];
    let glyph_data_start = gvar_bytes.len();
    // headers: 6 * 4 + (4 + 6) = 34; data_at = 4 + 34 = 38
    gvar_bytes.extend_from_slice(&[
        0x80,
        7,
        0,
        38 + 3, // shared points + 7 tuples; tuple data starts after 3-byte shared points
        0,
        2,
        0,
        0, // tuple 0: shared 0 (skip)
        0,
        2,
        0,
        1, // tuple 1: shared 1 (keep)
        0,
        2,
        0,
        0, // tuple 2: shared 0 (skip)
        0,
        2,
        0xc0,
        0,
        0x40,
        0,
        0x00,
        0,
        0x40,
        0, // tuple 3: embedded + intermediate (keep)
        0,
        2,
        0,
        0, // tuple 4: shared 0 (skip)
        0,
        2,
        0,
        0, // tuple 5: shared 0 (skip)
        0,
        2,
        0,
        0, // tuple 6: shared 0 (skip)
        1,
        0,
        2, // shared points: count=1, 1 byte delta, point 2
        0,
        1,
        0,
        2,
        0,
        3,
        0,
        4,
        0,
        5,
        0,
        6,
        0,
        7, // 7 x 2 bytes
        0, // pad to even
    ]);
    // Fix data_at to point to shared_points (offset 38 from glyph_data_start).
    gvar_bytes[glyph_data_start + 2..glyph_data_start + 4].copy_from_slice(&38u16.to_be_bytes());
    let glyph_len = gvar_bytes.len() - glyph_data_start;
    gvar_bytes[22..24].copy_from_slice(&u16::try_from(glyph_len / 2).unwrap().to_be_bytes());

    let table = Gvar::new(&gvar_bytes, gvar::TAG).unwrap();
    let mut visited = Vec::new();
    let gd = table
        .glyph_data_with(0, |idx| idx == 0, |at| visited.push(at))
        .unwrap();
    assert_eq!(visited.len(), 2);
    assert_eq!(visited[0].shared_region(), Some(1));
    assert_eq!(visited[1].shared_region(), None);
    assert_eq!(gd.visited_data(visited[0]), Some((&[0, 2][..], false)));
    assert_eq!(gd.visited_data(visited[1]), Some((&[0, 4][..], false)));
    assert_eq!(
        gd.shared_points().unwrap().iter().collect::<Vec<_>>(),
        vec![2]
    );
}

#[test]
fn adr0433_i4_single_pass_gvar_tuple_scan_boundaries() {
    // 4 tuples on 1 axis, 2 shared tuples:
    //   0: shared 0 (zero scalar -> skipped)
    //   1: shared 1 (non-zero via shared slice -> visited)
    //   2: shared 0 + intermediate (0x4000) -> evaluated via eval & visited
    //   3: embedded + intermediate (0xC000) -> zero scalar via eval -> skipped
    let mut gvar_bytes = vec![
        0, 1, 0, 0, 0, 1, 0, 2, // v1.0, 1 axis, 2 shared tuples
        0, 0, 0, 26, 0, 2, 0, 0, // shared tuples at 26, 2 glyphs, short offsets
        0, 0, 0, 30, // data at 30
        0, 0, 0, 0, 0, 0, // glyph 0: non-empty; glyph 1: empty
        0x40, 0x00, 0x20, 0x00, // shared tuple 0 = 1.0, shared tuple 1 = 0.5
    ];
    let glyph_data_start = gvar_bytes.len();
    // Headers: 4 (count+data_at) + 4 (tuple 0) + 4 (tuple 1) + 8 (tuple 2: 4 + 2*2) + 10 (tuple 3: 4 + 3*2) = 30
    gvar_bytes.extend_from_slice(&[
        0x80, 4, 0, 30, // shared points + 4 tuples, data starts at 30
        0, 2, 0, 0, // tuple 0: shared 0, 2 bytes
        0, 2, 0x20, 1, // tuple 1: shared 1, private points flag (0x2000), 2 bytes
        0, 2, 0x40, 0, 0x10, 0x00, 0x40, 0x00, // tuple 2: shared 0 + intermediate [0.25, 1.0]
        0, 2, 0xc0, 0, 0x40, 0x00, 0x20, 0x00, 0x40, 0x00, // tuple 3: embedded + intermediate
        1, 0, 2, // shared points: [2]
        0xaa, 0xbb, // tuple 0 data
        0xcc, 0xdd, // tuple 1 data
        0xee, 0xff, // tuple 2 data
        0x11, 0x22, // tuple 3 data
        0,    // pad to even
    ]);
    let glyph_len = gvar_bytes.len() - glyph_data_start;
    gvar_bytes[22..24].copy_from_slice(&u16::try_from(glyph_len / 2).unwrap().to_be_bytes());
    gvar_bytes[24..26].copy_from_slice(&u16::try_from(glyph_len / 2).unwrap().to_be_bytes());

    let table = Gvar::new(&gvar_bytes, gvar::TAG).unwrap();
    let mut visited = Vec::new();
    let ok = table
        .try_for_each_tuple(
            0,
            &[0i32, 0x8000],
            |s| s == 0,
            |peak, inter| match inter {
                Some((s, _)) if s.axis(0) == Some(0x1000) => {
                    assert_eq!(peak.axis(0), Some(0x4000));
                    0x4000
                }
                _ => 0,
            },
            |shared_pts, bytes, private, scalar| {
                let pts: Vec<u32> = shared_pts.unwrap().iter().collect();
                visited.push((pts, bytes.to_vec(), private, scalar));
                Ok::<(), ()>(())
            },
            || (),
        )
        .unwrap();
    assert!(ok);
    assert_eq!(
        visited,
        vec![
            (vec![2], vec![0xcc, 0xdd], true, 0x8000),
            (vec![2], vec![0xee, 0xff], false, 0x4000),
        ]
    );

    // Empty glyph (glyph 1) and out-of-range glyph (glyph 2) return Ok(false).
    assert_eq!(
        table.try_for_each_tuple(1, &[], |s| s == 0, |_, _| 1, |_, _, _, _| Ok(()), || ()),
        Ok(false)
    );
    assert_eq!(
        table.try_for_each_tuple(2, &[], |s| s == 0, |_, _| 1, |_, _, _, _| Ok(()), || ()),
        Ok(false)
    );

    // Truncated tuple data at the tail fails with Err.
    let mut truncated = gvar_bytes.clone();
    let short_len = glyph_len - 2;
    truncated[22..24].copy_from_slice(&u16::try_from(short_len / 2).unwrap().to_be_bytes());
    truncated.truncate(glyph_data_start + short_len);
    let trunc_table = Gvar::new(&truncated, gvar::TAG).unwrap();
    assert_eq!(
        trunc_table.try_for_each_tuple(
            0,
            &[0i32, 0x8000],
            |s| s == 0,
            |_, _| 0x4000,
            |_, _, _, _| Ok(()),
            || "bad",
        ),
        Err("bad")
    );
}

#[test]
fn adr0440_i1_four_tuple_skip_and_private_scan_boundaries() {
    // Build a 1-axis gvar with 2 shared tuples (index 0: zero, index 1: active)
    // and 8 tuples across glyphs to test 3/4/5/8 counts, intermediate fallback,
    // remaining_has_private_points, Tuple::coords, and 4th-tuple overrun error.
    let make_gvar = |tuple_specs: &[(u16, &[u8])], data_per_tuple: &[&[u8]]| -> Vec<u8> {
        let mut gvar_bytes = vec![
            0, 1, 0, 0, 0, 1, 0, 2, // v1.0, 1 axis, 2 shared tuples
            0, 0, 0, 24, 0, 1, 0, 0, // shared at 24, 1 glyph, short offsets
            0, 0, 0, 28, // data at 28
            0, 0, 0, 0, // glyph 0 offset
            0x40, 0x00, 0x20, 0x00, // shared 0 = 1.0, shared 1 = 0.5
        ];
        let gstart = gvar_bytes.len();
        let headers_len = 4 + tuple_specs
            .iter()
            .map(|(idx, extra)| 4 + extra.len() + usize::from(idx & 0) * 0)
            .sum::<usize>();
        let count_flags = u16::try_from(tuple_specs.len()).unwrap();
        gvar_bytes.extend_from_slice(&count_flags.to_be_bytes());
        gvar_bytes.extend_from_slice(&u16::try_from(headers_len).unwrap().to_be_bytes());
        for ((idx, extra), payload) in tuple_specs.iter().zip(data_per_tuple.iter()) {
            gvar_bytes.extend_from_slice(&u16::try_from(payload.len()).unwrap().to_be_bytes());
            gvar_bytes.extend_from_slice(&idx.to_be_bytes());
            gvar_bytes.extend_from_slice(extra);
        }
        for payload in data_per_tuple {
            gvar_bytes.extend_from_slice(payload);
        }
        if (gvar_bytes.len() - gstart) % 2 != 0 {
            gvar_bytes.push(0);
        }
        let glen = gvar_bytes.len() - gstart;
        gvar_bytes[22..24].copy_from_slice(&u16::try_from(glen / 2).unwrap().to_be_bytes());
        gvar_bytes
    };

    // 5 shared-0 zero tuples followed by 1 active shared-1 tuple, then 2 shared-0 zero tuples (8 total).
    let specs = [
        (0u16, &[][..]),
        (0, &[]),
        (0, &[]),
        (0, &[]),
        (0, &[]),
        (1, &[]),
        (0, &[]),
        (0x2000, &[]), // inactive trailing tuple with private-points flag
    ];
    let payloads: [&[u8]; 8] = [
        &[0xaa],
        &[0xbb],
        &[0xcc],
        &[0xdd],
        &[0xee],
        &[0x12, 0x34],
        &[0x55],
        &[0x66],
    ];
    let bytes = make_gvar(&specs, &payloads);
    let table = Gvar::new(&bytes, gvar::TAG).unwrap();
    assert_eq!(table.shared_tuple(0).unwrap().coords(), &[[0x40, 0x00]]);

    let mut scanner = table.scan_tuples(0).unwrap().unwrap();
    assert!(scanner.remaining_has_private_points());
    let first = scanner
        .next_active(&table, &[0i32, 0x8000], |s| s == 0, |_, _| 0)
        .unwrap()
        .unwrap();
    assert_eq!(first, (&[0x12, 0x34][..], false, 0x8000));
    // Trailing tuple at index 7 has 0x2000 bit set.
    assert!(scanner.remaining_has_private_points());
    assert_eq!(
        scanner
            .next_active(&table, &[0i32, 0x8000], |s| s == 0, |_, _| 0)
            .unwrap(),
        None
    );
    assert!(!scanner.remaining_has_private_points());

    // 3 zero tuples followed by 1 active embedded tuple (tests <4 and non-shared exit from 4-batch).
    let specs_mixed = [
        (0u16, &[][..]),
        (0, &[]),
        (0, &[]),
        (0x8000, &[0x40, 0x00][..]),
    ];
    let payloads_mixed: [&[u8]; 4] = [&[1], &[2], &[3], &[4, 5]];
    let mixed_bytes = make_gvar(&specs_mixed, &payloads_mixed);
    let mixed_table = Gvar::new(&mixed_bytes, gvar::TAG).unwrap();
    let mut mixed_scanner = mixed_table.scan_tuples(0).unwrap().unwrap();
    assert!(!mixed_scanner.remaining_has_private_points());
    let got = mixed_scanner
        .next_active(
            &mixed_table,
            &[0i32, 0],
            |s| s == 0,
            |peak, _| {
                assert_eq!(peak.coords(), &[[0x40, 0x00]]);
                0x4000
            },
        )
        .unwrap()
        .unwrap();
    assert_eq!(got, (&[4, 5][..], false, 0x4000));

    // 4th tuple in a 4-tuple shared-zero batch whose size overruns the glyph slice must return Err.
    let mut overrun = make_gvar(
        &[(0, &[]), (0, &[]), (0, &[]), (0, &[])],
        &[&[1], &[2], &[3], &[4, 5, 6]],
    );
    // Shrink declared glyph 0 offset length by 2 bytes so tuple 3's payload overruns.
    let cur_half = u16::from_be_bytes([overrun[22], overrun[23]]);
    overrun[22..24].copy_from_slice(&(cur_half - 1).to_be_bytes());
    let overrun_table = Gvar::new(&overrun, gvar::TAG).unwrap();
    let mut overrun_scanner = overrun_table.scan_tuples(0).unwrap().unwrap();
    assert!(
        overrun_scanner
            .next_active(&overrun_table, &[0i32, 0], |s| s == 0, |_, _| 0)
            .is_err()
    );
}

#[test]
fn adr0440_i3_packed_deltas_long_runs_and_short_tail() {
    // Mixed run lengths: 9 bytes, 16 words, 17 zeros, 64 bytes -> total 106 deltas.
    let mut encoded = Vec::new();
    // Run 1: 9 byte deltas (control = 8)
    encoded.push(8);
    let r1: Vec<i8> = (-4..=4).collect();
    encoded.extend(r1.iter().map(|&v| v.cast_unsigned()));
    // Run 2: 16 word deltas (control = 0x40 | 15)
    encoded.push(0x40 | 15);
    let r2: Vec<i16> = (0..16).map(|i| (i - 8) * 300).collect();
    for &w in &r2 {
        encoded.extend_from_slice(&w.to_be_bytes());
    }
    // Run 3: 17 zero deltas (control = 0x80 | 16)
    encoded.push(0x80 | 16);
    // Run 4: 64 byte deltas (control = 63)
    encoded.push(63);
    let r4: Vec<i8> = (0..64i8).map(|i| i.wrapping_sub(32)).collect();
    encoded.extend(r4.iter().map(|&v| v.cast_unsigned()));

    let total = 9 + 16 + 17 + 64;
    let mut expected = Vec::new();
    expected.extend(r1.iter().map(|&v| i32::from(v)));
    expected.extend(r2.iter().map(|&v| i32::from(v)));
    expected.extend(core::iter::repeat_n(0, 17));
    expected.extend(r4.iter().map(|&v| i32::from(v)));

    let mut out = vec![0i32; total + 8];
    let used = gvar::read_packed_deltas_padded(&encoded, &mut out, total).unwrap();
    assert_eq!(used, encoded.len());
    assert_eq!(&out[..total], expected.as_slice());

    // Exact match against PackedDeltas scalar iterator.
    let (pd, pd_used) = PackedDeltas::parse(&encoded, total).unwrap();
    assert_eq!(pd_used, encoded.len());
    assert_eq!(pd.iter().map(i32::from).collect::<Vec<_>>(), expected);

    // Input shorter than 16 bytes with n > 8 and n <= 8.
    let short = [9u8, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10]; // 10 byte deltas (11 bytes total < 16)
    let mut short_out = vec![0i32; 18];
    assert_eq!(
        gvar::read_packed_deltas_padded(&short, &mut short_out, 10),
        Some(11)
    );
    assert_eq!(&short_out[..10], &[1, 2, 3, 4, 5, 6, 7, 8, 9, 10]);

    // Truncated >8 run returns None.
    assert_eq!(
        gvar::read_packed_deltas_padded(&short[..10], &mut short_out, 10),
        None
    );
}

#[test]
fn adr0446_i1_tuple_scanner_reenters_skip_and_reads_mixed_deltas() {
    // 1-axis gvar: shared[0] = 1.0 (zero at location), shared[1] = 0.5 (active).
    // Include inactive embedded (0x8000) and intermediate (0x4000) tuples in the middle of
    // shared-zero runs so TupleScanner must re-enter the 4-tuple skip loop cleanly, plus 0x2000.
    let mut gvar_bytes = vec![
        0, 1, 0, 0, 0, 1, 0, 2, // v1.0, 1 axis, 2 shared tuples
        0, 0, 0, 26, 0, 2, 0, 0, // shared at 26, 2 glyphs, short offsets
        0, 0, 0, 30, // data at 30
        0, 0, 0, 0, 0, 0, // 3 glyph offsets
        0x40, 0x00, 0x20, 0x00, // shared 0 = 1.0, shared 1 = 0.5
    ];
    let make_glyph = |specs: &[(u16, &[u8])], payloads: &[&[u8]]| -> Vec<u8> {
        let headers_len = 4 + specs
            .iter()
            .map(|(_, extra)| 4 + extra.len())
            .sum::<usize>();
        let mut out = Vec::new();
        out.extend_from_slice(&u16::try_from(specs.len()).unwrap().to_be_bytes());
        out.extend_from_slice(&u16::try_from(headers_len).unwrap().to_be_bytes());
        for ((idx, extra), payload) in specs.iter().zip(payloads.iter()) {
            out.extend_from_slice(&u16::try_from(payload.len()).unwrap().to_be_bytes());
            out.extend_from_slice(&idx.to_be_bytes());
            out.extend_from_slice(extra);
        }
        for payload in payloads {
            out.extend_from_slice(payload);
        }
        if out.len() % 2 != 0 {
            out.push(0);
        }
        out
    };
    // Glyph 0: 14 tuples:
    //  0..4: shared 0 (zero)
    //  4: embedded peak -1.0 (0x8000, inactive)
    //  5..9: shared 0 (zero)
    //  9: intermediate (0x4000, shared 0 peak, start=0.25, end=1.0 -> inactive at 0)
    //  10..12: shared 0 (zero)
    //  12: active shared 1
    //  13: shared 0 with 0x2000 (inactive private flag)
    let specs0: [(u16, &[u8]); 14] = [
        (0, &[]),
        (0, &[]),
        (0, &[]),
        (0, &[]),
        (0x8000, &[0xc0, 0x00]),
        (0, &[]),
        (0, &[]),
        (0, &[]),
        (0, &[]),
        (0x4000, &[0x10, 0x00, 0x40, 0x00]),
        (0, &[]),
        (0, &[]),
        (1, &[]),
        (0x2000, &[]),
    ];
    let payloads0: [&[u8]; 14] = [
        &[1],
        &[2],
        &[3],
        &[4],
        &[5],
        &[6],
        &[7],
        &[8],
        &[9],
        &[10],
        &[11],
        &[12],
        &[0xaa, 0xbb],
        &[14],
    ];
    let g0 = make_glyph(&specs0, &payloads0);

    // Glyph 1: 6 tuples without 0x2000 (embedded inactive at index 0, then 5 shared-0 zeros).
    let specs1: [(u16, &[u8]); 6] = [
        (0x8000, &[0xc0, 0x00]),
        (0, &[]),
        (0, &[]),
        (0, &[]),
        (0, &[]),
        (0, &[]),
    ];
    let payloads1: [&[u8]; 6] = [&[1], &[2], &[3], &[4], &[5], &[6]];
    let g1 = make_glyph(&specs1, &payloads1);

    let data_base = gvar_bytes.len();
    gvar_bytes.extend_from_slice(&g0);
    let off1 = (gvar_bytes.len() - data_base) / 2;
    gvar_bytes[22..24].copy_from_slice(&u16::try_from(off1).unwrap().to_be_bytes());
    gvar_bytes.extend_from_slice(&g1);
    let off2 = (gvar_bytes.len() - data_base) / 2;
    gvar_bytes[24..26].copy_from_slice(&u16::try_from(off2).unwrap().to_be_bytes());

    let table = Gvar::new(&gvar_bytes, gvar::TAG).unwrap();
    let shared = [0i32, 0x4000];
    let mut s0 = table.scan_tuples(0).unwrap().unwrap();
    assert!(s0.remaining_has_private_points());
    let active = s0
        .next_active(&table, &shared, |s| s == 0, |_, _| 0)
        .unwrap()
        .unwrap();
    assert_eq!(active, (&[0xaa, 0xbb][..], false, 0x4000));
    assert!(s0.remaining_has_private_points());
    assert_eq!(
        s0.next_active(&table, &shared, |s| s == 0, |_, _| 0)
            .unwrap(),
        None
    );
    assert!(!s0.remaining_has_private_points());

    let mut s1 = table.scan_tuples(1).unwrap().unwrap();
    assert!(!s1.remaining_has_private_points());
    assert_eq!(
        s1.next_active(&table, &shared, |s| s == 0, |_, _| 0)
            .unwrap(),
        None
    );

    // Mixed delta runs: lengths 1, 8, 9, 16, 32, 64 across zero, i8, and i16, plus <16B and truncation.
    let mut encoded = Vec::new();
    let mut expected = Vec::new();
    encoded.push(0x80 | 0); // zero x 1
    expected.push(0);
    encoded.push(0x80 | 7); // zero x 8
    expected.extend(core::iter::repeat_n(0, 8));
    encoded.push(0x80 | 8); // zero x 9
    expected.extend(core::iter::repeat_n(0, 9));
    encoded.push(15); // i8 x 16
    for i in 0..16i8 {
        let v = i - 8;
        encoded.push(v.cast_unsigned());
        expected.push(i32::from(v));
    }
    encoded.push(0x40 | 31); // i16 x 32
    for i in 0..32i16 {
        let v = i * 100 - 1500;
        encoded.extend_from_slice(&v.to_be_bytes());
        expected.push(i32::from(v));
    }
    encoded.push(63); // i8 x 64
    for i in 0..64i8 {
        let v = i.wrapping_sub(32);
        encoded.push(v.cast_unsigned());
        expected.push(i32::from(v));
    }
    let total = expected.len();
    let mut out = vec![-1i32; total + 8];
    assert_eq!(
        gvar::read_packed_deltas_padded(&encoded, &mut out, total),
        Some(encoded.len())
    );
    assert_eq!(&out[..total], expected.as_slice());
    let (pd, used) = PackedDeltas::parse(&encoded, total).unwrap();
    assert_eq!(used, encoded.len());
    assert_eq!(pd.iter().map(i32::from).collect::<Vec<_>>(), expected);

    // < 16B zero + i8 tail, and truncated zero/i8/i16.
    let small = [0x80 | 7, 1, 5, (-3i8).cast_unsigned()];
    let mut small_out = vec![-1i32; 18];
    assert_eq!(
        gvar::read_packed_deltas_padded(&small, &mut small_out, 10),
        Some(4)
    );
    assert_eq!(&small_out[..10], &[0, 0, 0, 0, 0, 0, 0, 0, 5, -3]);
    assert_eq!(
        gvar::read_packed_deltas_padded(&small[..3], &mut small_out, 10),
        None
    );
    assert_eq!(
        gvar::read_packed_deltas_padded(&[0x40 | 0, 0x12], &mut small_out, 1),
        None
    );
}

#[test]
fn adr0448_i1_visit_packed_deltas_parity_and_truncation() {
    let mut encoded = Vec::new();
    let mut expected = Vec::new();
    encoded.push(0x80 | 0); // zero x 1
    expected.push(0i32);
    encoded.push(0x80 | 7); // zero x 8
    expected.extend(core::iter::repeat_n(0, 8));
    encoded.push(0x80 | 8); // zero x 9
    expected.extend(core::iter::repeat_n(0, 9));
    encoded.push(15); // i8 x 16
    for i in 0..16i8 {
        let v = i - 8;
        encoded.push(v.cast_unsigned());
        expected.push(i32::from(v));
    }
    encoded.push(0x40 | 31); // i16 x 32
    for i in 0..32i16 {
        let v = i * 100 - 1500;
        encoded.extend_from_slice(&v.to_be_bytes());
        expected.push(i32::from(v));
    }
    encoded.push(63); // i8 x 64
    for i in 0..64i8 {
        let v = i.wrapping_sub(32);
        encoded.push(v.cast_unsigned());
        expected.push(i32::from(v));
    }
    let total = expected.len();
    let mut got = vec![-1i32; total];
    let apply_run =
        |buf: &mut [i32], from: usize, to: usize, run: gvar::PackedDeltaRun<'_>| match run {
            gvar::PackedDeltaRun::Zero => buf[from..to].fill(0),
            gvar::PackedDeltaRun::Bytes(bytes) => {
                for (dst, &b) in buf[from..to].iter_mut().zip(bytes) {
                    *dst = i32::from(b.cast_signed());
                }
            }
            gvar::PackedDeltaRun::Words(words) => {
                for (dst, &w) in buf[from..to].iter_mut().zip(words) {
                    *dst = i32::from(i16::from_be_bytes(w));
                }
            }
        };
    let used = gvar::visit_packed_deltas(&encoded, total, |from, to, run| {
        apply_run(&mut got, from, to, run);
    });
    assert_eq!(used, Some(encoded.len()));
    assert_eq!(got, expected);

    // Every prefix truncation and point-count overrun matches read_packed_deltas_padded.
    let mut ref_buf = vec![0i32; total + 8];
    for cut in 0..encoded.len() {
        let mut dummy = vec![0i32; total];
        let v = gvar::visit_packed_deltas(&encoded[..cut], total, |from, to, run| {
            apply_run(&mut dummy, from, to, run);
        });
        assert_eq!(
            v,
            gvar::read_packed_deltas_padded(&encoded[..cut], &mut ref_buf, total),
            "cut={cut}"
        );
    }
    // Overrun count (total - 1) must fail.
    let mut short = vec![0i32; total];
    assert_eq!(
        gvar::visit_packed_deltas(&encoded, total - 1, |from, to, run| {
            apply_run(&mut short, from, to, run);
        }),
        None
    );
}

#[test]
fn adr0448_i2_u64_tuple_scanner_and_sentinel_parity() {
    let mut gvar_bytes = vec![
        0, 1, 0, 0, 0, 1, 0, 2, // v1.0, 1 axis, 2 shared tuples
        0, 0, 0, 26, // shared tuples at 26
        0, 2, 0, 0, // 2 glyphs, short offsets
        0, 0, 0, 30, // glyph data at 30
        0, 0, 0, 0, 0, 0, // 3 glyph offsets
        0x00, 0x00, // shared 0 = 0
        0x40, 0x00, // shared 1 = +1.0
    ];
    let make_glyph =
        |has_shared_sentinel: bool, specs: &[(u16, &[u8])], payloads: &[&[u8]]| -> Vec<u8> {
            let mut hdrs = Vec::new();
            for (i, (idx, extra)) in specs.iter().enumerate() {
                let size = u16::try_from(payloads[i].len()).unwrap();
                hdrs.extend_from_slice(&size.to_be_bytes());
                hdrs.extend_from_slice(&idx.to_be_bytes());
                hdrs.extend_from_slice(extra);
            }
            let sdo = 4 + hdrs.len();
            let tvc =
                u16::try_from(specs.len()).unwrap() | if has_shared_sentinel { 0x8000 } else { 0 };
            let mut out = Vec::new();
            out.extend_from_slice(&tvc.to_be_bytes());
            out.extend_from_slice(&u16::try_from(sdo).unwrap().to_be_bytes());
            out.extend_from_slice(&hdrs);
            if has_shared_sentinel {
                out.push(0x00); // all-points sentinel
            }
            for payload in payloads {
                out.extend_from_slice(payload);
            }
            if out.len() % 2 != 0 {
                out.push(0);
            }
            out
        };
    // Glyph 0: shared 0x00 sentinel, 10 tuples (<16B tail of 2 tuples after two 4-tuple groups)
    // with embedded inactive, intermediate inactive, active shared 1, and trailing 0x2000 private flag.
    let specs0: [(u16, &[u8]); 10] = [
        (0, &[]),
        (0, &[]),
        (0, &[]),
        (0, &[]),
        (0x8000, &[0xc0, 0x00]),
        (0, &[]),
        (0x4000, &[0x10, 0x00, 0x40, 0x00]),
        (1, &[]),
        (0, &[]),
        (0x2000, &[]),
    ];
    let payloads0: [&[u8]; 10] = [
        &[1],
        &[2],
        &[3],
        &[4],
        &[5],
        &[6],
        &[7],
        &[0xca, 0xfe],
        &[9],
        &[10],
    ];
    let g0 = make_glyph(true, &specs0, &payloads0);
    // Glyph 1: 3 tuples (< 4 tuples -> < 16B header), no 0x2000.
    let specs1: [(u16, &[u8]); 3] = [(0, &[]), (1, &[]), (0, &[])];
    let payloads1: [&[u8]; 3] = [&[1], &[0xbe, 0xef], &[3]];
    let g1 = make_glyph(true, &specs1, &payloads1);

    let data_base = gvar_bytes.len();
    gvar_bytes.extend_from_slice(&g0);
    let off1 = (gvar_bytes.len() - data_base) / 2;
    gvar_bytes[22..24].copy_from_slice(&u16::try_from(off1).unwrap().to_be_bytes());
    gvar_bytes.extend_from_slice(&g1);
    let off2 = (gvar_bytes.len() - data_base) / 2;
    gvar_bytes[24..26].copy_from_slice(&u16::try_from(off2).unwrap().to_be_bytes());

    let table = Gvar::new(&gvar_bytes, gvar::TAG).unwrap();
    let shared = [0i32, 0x4000];

    let mut s0 = table.scan_tuples(0).unwrap().unwrap();
    assert!(s0.shared_points().is_some_and(|p| p.is_all()));
    assert!(s0.remaining_has_private_points());
    assert_eq!(
        s0.next_active(&table, &shared, |s| s == 0, |_, _| 0)
            .unwrap(),
        Some((&[0xca, 0xfe][..], false, 0x4000))
    );
    assert!(s0.remaining_has_private_points());
    assert_eq!(
        s0.next_active(&table, &shared, |s| s == 0, |_, _| 0)
            .unwrap(),
        None
    );
    assert!(!s0.remaining_has_private_points());

    let mut s1 = table.scan_tuples(1).unwrap().unwrap();
    assert!(s1.shared_points().is_some_and(|p| p.is_all()));
    assert!(!s1.remaining_has_private_points());
    assert_eq!(
        s1.next_active(&table, &shared, |s| s == 0, |_, _| 0)
            .unwrap(),
        Some((&[0xbe, 0xef][..], false, 0x4000))
    );
    assert_eq!(
        s1.next_active(&table, &shared, |s| s == 0, |_, _| 0)
            .unwrap(),
        None
    );
}
