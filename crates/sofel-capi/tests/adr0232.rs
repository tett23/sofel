//! Root ADR 0232 I5: `sofel_validate` calls `report` in the order of the
//! validation result of `sofel_font::validate`.

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::undocumented_unsafe_blocks
)]

#[path = "../../sofel-read/tests/support/build.rs"]
#[allow(dead_code)]
mod build;

use build::*;
use std::ffi::c_void;

use sofel_capi::{
    SofelDiagnostic, sofel_diagnostic_font, sofel_diagnostic_kind, sofel_diagnostic_message,
    sofel_diagnostic_offset, sofel_diagnostic_table, sofel_validate,
};
use sofel_font::validate::validate_unwrapped;

type Row = (Option<u32>, u32, u32, String, String);

fn text(
    d: *const SofelDiagnostic,
    f: unsafe extern "C" fn(
        *const SofelDiagnostic,
        *mut std::ffi::c_char,
        usize,
        *mut usize,
    ) -> i32,
) -> String {
    let mut buffer = [0u8; 1024];
    let mut len = 0usize;
    assert_eq!(
        unsafe { f(d, buffer.as_mut_ptr().cast(), buffer.len(), &mut len) },
        0
    );
    String::from_utf8(buffer[..len].to_vec()).unwrap()
}

extern "C" fn collect(user: *mut c_void, d: *const SofelDiagnostic) {
    let rows = unsafe { &mut *user.cast::<Vec<Row>>() };
    let mut font = 0u32;
    let font = (unsafe { sofel_diagnostic_font(d, &mut font) } == 0).then_some(font);
    let (mut table, mut offset) = (0u32, 0u32);
    assert_eq!(unsafe { sofel_diagnostic_table(d, &mut table) }, 0);
    assert_eq!(unsafe { sofel_diagnostic_offset(d, &mut offset) }, 0);
    rows.push((
        font,
        table,
        offset,
        text(d, sofel_diagnostic_kind),
        text(d, sofel_diagnostic_message),
    ));
}

fn broken_head_tables() -> Vec<(&'static [u8; 4], Vec<u8>)> {
    let mut tables = sample_tables();
    for (t, d) in tables.iter_mut() {
        if *t == b"head" {
            *d = head(HeadSpec {
                magic: 1,
                units_per_em: 0,
                index_to_loc_format: 2,
                ..Default::default()
            });
        }
        if *t == b"cmap" {
            *d = vec![0, 0, 0, 1];
        }
    }
    tables.push((b"GSUB", vec![0, 1, 0, 0, 0, 255, 0, 254, 0, 0]));
    tables.sort_by_key(|(tag, _)| **tag);
    tables
}

#[test]
fn adr0232_i5_capi_report_order() {
    for bytes in [
        sfnt(&broken_head_tables()),
        ttc(false, &[broken_head_tables(), broken_head_tables()]),
    ] {
        let mut rows: Vec<Row> = Vec::new();
        let status = unsafe {
            sofel_validate(
                bytes.as_ptr(),
                bytes.len(),
                Some(collect),
                (&mut rows as *mut Vec<Row>).cast(),
            )
        };
        assert_eq!(status, 0);
        let expected: Vec<Row> = validate_unwrapped(&bytes)
            .diagnostics
            .iter()
            .map(|d| {
                (
                    d.font,
                    d.diagnostic.table.to_u32(),
                    d.diagnostic.offset,
                    d.diagnostic.kind.id().to_string(),
                    d.diagnostic.kind.to_string(),
                )
            })
            .collect();
        assert!(expected.len() > 3, "{expected:?}");
        assert_eq!(rows, expected);
    }
}
