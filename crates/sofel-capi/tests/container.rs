//! Root ADR 0107 through the C ABI: unwrap with `sofel_container_unwrap`,
//! then open the unwrapped bytes with `sofel_face_create`.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects
)]

#[path = "../../sofel-container/tests/support/inputs.rs"]
mod inputs;

use std::path::{Path, PathBuf};

use sofel_capi::*;

const MAX_FONT_BYTES: usize = 0x7fff_ffff;

/// The layout of `sofel_bytes_t`, to read the result from Rust.
#[repr(C)]
struct Bytes {
    data: *const u8,
    len: usize,
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn c_unwrap(data: &[u8], limit: usize) -> Result<Vec<u8>, i32> {
    let mut out = Bytes {
        data: core::ptr::null(),
        len: 0,
    };
    let out_ptr = (&mut out as *mut Bytes).cast::<SofelBytes>();
    // SAFETY: input and output are live and disjoint.
    let status = unsafe { sofel_container_unwrap(data.as_ptr(), data.len(), limit, out_ptr) };
    if status != 0 {
        assert!(out.data.is_null() && out.len == 0);
        return Err(status);
    }
    // SAFETY: sofel wrote `len` readable bytes at `data` (or NULL for none).
    let bytes = if out.len == 0 {
        Vec::new()
    } else {
        unsafe { core::slice::from_raw_parts(out.data, out.len) }.to_vec()
    };
    // SAFETY: the bytes came from sofel and are destroyed once.
    unsafe { sofel_bytes_destroy(out_ptr) };
    assert!(out.data.is_null());
    Ok(bytes)
}

/// Face count, glyph count, Unicode map and advances of every face.
fn summary(bytes: &[u8]) -> Result<Vec<String>, i32> {
    let mut count = 0;
    // SAFETY: input and count are live.
    let status = unsafe { sofel_face_count(bytes.as_ptr(), bytes.len(), &mut count) };
    if status != 0 {
        return Err(status);
    }
    let mut lines = vec![format!("faces {count}")];
    for index in 0..count {
        let mut error = 0;
        // SAFETY: input and error are live.
        let face = unsafe { sofel_face_create(bytes.as_ptr(), bytes.len(), index, &mut error) };
        assert!(!face.is_null(), "{error}");
        let (mut glyphs, mut strikes) = (0, 0);
        // SAFETY: face and outputs are live.
        unsafe {
            assert_eq!(sofel_face_num_glyphs(face, &mut glyphs), 0);
            assert_eq!(sofel_face_strike_count(face, &mut strikes), 0);
        }
        lines.push(format!("face {index} glyphs {glyphs} strikes {strikes}"));
        let ppem = if strikes > 0 {
            let (mut x, mut y) = (0, 0);
            // SAFETY: face and outputs are live.
            unsafe { sofel_face_strike(face, 0, &mut x, &mut y) };
            u16::try_from((y + 32) / 64).unwrap()
        } else {
            16
        };
        for codepoint in 0..0x300 {
            let mut glyph = 0;
            // SAFETY: face and output are live.
            if unsafe { sofel_face_nominal_glyph(face, codepoint, &mut glyph) } == 0 {
                lines.push(format!("map {codepoint} {glyph}"));
            }
        }
        for glyph in 0..glyphs {
            let mut advance = 0;
            // SAFETY: face and output are live.
            let status = unsafe { sofel_face_h_advance(face, glyph, ppem, u32::MAX, &mut advance) };
            lines.push(format!("advance {glyph} {status} {advance}"));
        }
        // SAFETY: the face is destroyed once.
        unsafe { sofel_face_destroy(face) };
    }
    Ok(lines)
}

#[test]
fn adr0107_i3_unwrapped_faces_match_the_plain_fonts() {
    let mut cases = inputs::wrapped_fonts(&repo());
    let base = std::env::var_os("SOFEL_TESTDATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo().join("target/testdata"));
    for name in [
        "cmr10.pfb",
        "spleen-8x16.bdf",
        "spleen-8x16.pcf",
        "spleen-8x16.dfont",
    ] {
        let path = base.join("extra-fonts/fonts").join(name);
        if !path.exists() {
            assert!(
                std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
                "{name}"
            );
            continue;
        }
        let font = std::fs::read(path).unwrap();
        cases.push((
            format!("{name}.stored.gz"),
            inputs::gzip_stored(&font),
            Some(font),
        ));
    }
    let plain_stat = inputs::reference_fonts(&repo())[1].1.clone();
    let mut opened = 0;
    for (name, wrapped, font) in cases {
        let unwrapped = c_unwrap(&wrapped, MAX_FONT_BYTES).unwrap();
        let expected = summary(font.as_deref().unwrap_or(&plain_stat));
        assert_eq!(summary(&unwrapped), expected, "{name}");
        opened += usize::from(expected.is_ok());
    }
    assert!(opened >= 5, "{opened}");
}

#[test]
fn adr0107_i2_i4_c_matches_the_reference() {
    let expected = std::fs::read_to_string(
        repo().join("crates/sofel-container/tests/data/adr0107-i4-expected.txt"),
    )
    .unwrap();
    for ((name, bytes), line) in inputs::i4_inputs(&repo()).iter().zip(expected.lines()) {
        let ok = line.split('\t').nth(1) == Some("ok");
        let result = c_unwrap(bytes, MAX_FONT_BYTES);
        assert_eq!(result.is_ok(), ok, "{name}");
        if let Ok(bytes) = result {
            assert_eq!(inputs::line(name, Ok(bytes)), line, "{name}");
        }
    }
}

#[test]
fn adr0107_i5_c_limit_is_inclusive() {
    let (_, wrapped, font) = inputs::wrapped_fonts(&repo()).swap_remove(0);
    let font = font.unwrap();
    assert_eq!(c_unwrap(&wrapped, font.len()), Ok(font.clone()));
    assert_eq!(c_unwrap(&wrapped, font.len() - 1), Err(ERROR_INVALID_FONT));
    let mut out = Bytes {
        data: core::ptr::null(),
        len: 0,
    };
    // SAFETY: NULL input with length zero is an empty input; NULL output is
    // refused before anything is written.
    unsafe {
        let out_ptr = (&mut out as *mut Bytes).cast::<SofelBytes>();
        assert_eq!(sofel_container_unwrap(core::ptr::null(), 0, 0, out_ptr), 0);
        sofel_bytes_destroy(out_ptr);
        assert_eq!(
            sofel_container_unwrap(wrapped.as_ptr(), wrapped.len(), 1, core::ptr::null_mut()),
            ERROR_NULL
        );
        assert_eq!(
            sofel_container_unwrap(core::ptr::null(), 1, 1, out_ptr),
            ERROR_NULL
        );
    }
}

#[test]
fn adr0107_i6_face_entries_reject_wrapped_input() {
    for (name, wrapped, _) in inputs::wrapped_fonts(&repo()) {
        let mut count = 0;
        let mut error = 0;
        // SAFETY: input and outputs are live.
        unsafe {
            assert_eq!(
                sofel_face_count(wrapped.as_ptr(), wrapped.len(), &mut count),
                ERROR_INVALID_FONT,
                "{name}"
            );
            let face = sofel_face_create(wrapped.as_ptr(), wrapped.len(), 0, &mut error);
            assert!(face.is_null(), "{name}");
        }
        assert_eq!(error, ERROR_INVALID_FONT, "{name}");
    }
}
