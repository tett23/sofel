//! Full-format font validation with outer container unwrapping (ADR 0157).

#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

extern crate alloc;

use alloc::vec;
use alloc::vec::Vec;
use sofel_font::read::{Diagnostic, Kind, validate as read_validate};

pub use sofel_font::validate::{
    CollectionLayoutDamage, FaceLayoutDamage, FileValidation, FontDiagnostic, LayoutDamageSummary,
    diagnostic_order, sort_diagnostics, validate_sfnt, validate_unwrapped,
};

/// FreeType exposes at most a signed 31-bit stream for gzip input (`ftgzip.c`).
const MAX_FONT_BYTES: usize = 0x7fff_ffff;

/// Unwraps outer compression/WOFF containers up to the FreeType stream limit (`0x7fff_ffff`) and validates all supported formats.
pub fn validate(data: &[u8]) -> FileValidation {
    validate_with_limit(data, MAX_FONT_BYTES)
}

/// Same as [`validate`], with an explicit unwrapped byte limit.
pub fn validate_with_limit(data: &[u8], max_bytes: usize) -> FileValidation {
    match sofel_container::unwrap_cow(data, max_bytes) {
        Ok(bytes) => validate_unwrapped(&bytes),
        Err(error) => {
            let kind = Kind::InvalidFontContainer {
                reason: error.reason,
            };
            FileValidation {
                diagnostics: vec![FontDiagnostic {
                    font: None,
                    diagnostic: Diagnostic {
                        table: read_validate::DIRECTORY,
                        offset: u32::try_from(error.offset).unwrap_or(u32::MAX),
                        severity: kind.severity(),
                        kind,
                    },
                }],
                layout_damage: Vec::new(),
                total_layout_damage: None,
            }
        }
    }
}
