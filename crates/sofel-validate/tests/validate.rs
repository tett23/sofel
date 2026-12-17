//! Root ADR 0157 tests for `sofel-validate` (including `wasm32-wasip1` execution).
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

use sofel_validate::{
    CollectionLayoutDamage, FaceLayoutDamage, FileValidation, FontDiagnostic, LayoutDamageSummary,
    validate, validate_sfnt, validate_unwrapped, validate_with_limit,
};

fn assert_send_sync<T: Send + Sync>() {}

#[test]
fn adr0157_i3_container_error_diagnostic_has_font_none() {
    let broken_gzip = [0x1f, 0x8b, 8, 0, 1, 2, 3];
    let res = validate(&broken_gzip);
    assert!(res.has_errors());
    assert_eq!(res.error_count(), 1);
    assert_eq!(res.warning_count(), 0);
    assert_eq!(res.diagnostics.len(), 1);
    assert_eq!(res.diagnostics[0].font, None);
    assert!(res.layout_damage.is_empty());
    assert_eq!(res.total_layout_damage, None);
}

#[test]
fn adr0157_i4_validate_never_panics_on_truncated_or_corrupt_containers() {
    assert_send_sync::<LayoutDamageSummary>();
    assert_send_sync::<FontDiagnostic>();
    assert_send_sync::<FaceLayoutDamage>();
    assert_send_sync::<FileValidation>();
    assert_send_sync::<CollectionLayoutDamage>();
    let _ = validate_sfnt;
    let _ = validate_unwrapped;

    let samples: [&[u8]; 18] = [
        b"",
        &[0],
        &[1],
        &[0x1f],
        &[0x1f, 0x8b],
        &[0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff],
        &[0x1f, 0x9d, 0x90],
        b"BZh91AY",
        b"wOFF\x00\x01\x00\x00",
        b"wOF2\x00\x01\x00\x00",
        &[0, 1, 0, 0, 0, 1, 0, 16, 0, 0],
        b"ttcf\x00\x01\x00\x00\x00\x00\x00\x01",
        b"OTTO\x00\x01",
        b"PFR0\x00\x04\x0d\x0a",
        b"STARTFONT 2.1\nSIZE broken\n",
        b"%!PS-TrueTypeFont\n/sfnts [<0Z>] def\n",
        b"%!PS-AdobeFont-1.0\n",
        b"%!PS-Adobe-3.0 Resource-CIDFont\n",
    ];
    for sample in samples {
        for end in 0..=sample.len() {
            let prefix = &sample[..end];
            let a = validate(prefix);
            let b = validate_with_limit(prefix, 64);
            let c = validate_unwrapped(prefix);
            assert!(a.has_errors() || a.diagnostics.is_empty());
            assert!(b.has_errors() || b.diagnostics.is_empty());
            assert!(c.has_errors() || c.diagnostics.is_empty());
        }
    }

    // Valid gzip wrapper carrying a valid sfnt header exceeding a small unwrapped byte limit.
    let sfnt_empty = [0u8, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
    let crc = !sfnt_empty.iter().fold(!0u32, |c, &b| {
        (0..8).fold(c ^ u32::from(b), |acc, _| {
            if acc & 1 == 1 {
                (acc >> 1) ^ 0xedb8_8320
            } else {
                acc >> 1
            }
        })
    });
    let mut gzip_header_only = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff, 1, 12, 0, 243, 255];
    gzip_header_only.extend_from_slice(&sfnt_empty);
    gzip_header_only.extend_from_slice(&crc.to_le_bytes());
    gzip_header_only.extend_from_slice(&12u32.to_le_bytes());
    let ok = validate(&gzip_header_only);
    assert!(!ok.has_errors(), "{:?}", ok.diagnostics);
    let limited = validate_with_limit(&gzip_header_only, 4);
    assert!(limited.has_errors());
    assert_eq!(limited.diagnostics.len(), 1);
    assert_eq!(limited.diagnostics[0].font, None);
}

#[test]
fn adr0244_i2_validate_with_limit_matches_unwrapped_on_uncompressed() {
    let inputs: [&[u8]; 6] = [
        b"",
        &[0, 1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0],
        b"ttcf\x00\x01\x00\x00\x00\x00\x00\x00",
        b"OTTO\x00\x00\x00\x00\x00\x00\x00\x00",
        b"STARTFONT 2.1\n",
        b"arbitrary non-compressed bytes",
    ];
    for input in inputs {
        let expected = validate_unwrapped(input);
        for limit in [0, 4, 10, 0x7fff_ffff] {
            assert_eq!(validate_with_limit(input, limit), expected, "limit={limit}");
        }
    }
}
