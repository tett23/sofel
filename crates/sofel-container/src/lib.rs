//! Unwrapping the outer container of a font file (sofel ADR 0107).
//!
//! A font file may come wrapped in one outer compression (gzip, UNIX
//! compress LZW or bzip2) and, inside it or on its own, in a WOFF or WOFF2
//! container. [`unwrap`] removes both layers in that order and returns the
//! bytes `sofel-font` reads; `sofel-font` itself never decompresses
//! (sofel ADR 0003). Every stage bounds its output by the caller's limit.
#![no_std]
#![forbid(unsafe_code)]
#![warn(missing_docs)]

extern crate alloc;

use alloc::borrow::Cow;
use alloc::vec::Vec;

/// Failure to unwrap: where in the input, and why.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Error {
    /// The byte offset in the input. Errors of gzip, and WOFF errors
    /// inside a compressed file, are reported at offset 0.
    pub offset: usize,
    /// What was wrong there.
    pub reason: &'static str,
}

impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} at byte {}", self.reason, self.offset)
    }
}

impl core::error::Error for Error {}

const GZIP: [u8; 2] = [31, 139];
const LZW: [u8; 2] = [31, 157];
const BZIP2: &[u8] = b"BZh";

/// Unwraps `data`, whose unwrapped bytes may hold at most `limit` bytes,
/// borrowing `data` without copying when no container wrapper is present
/// (root ADR 0244).
///
/// The first bytes choose the outer compression: bzip2 (`BZh`), LZW
/// (`1F 9D`) or gzip (`1F 8B`). Its output, or the input when there is
/// none, is then decoded once more if it starts with `wOFF` or `wOF2`.
/// Input without either layer is returned as `Cow::Borrowed(data)`
/// regardless of `limit`, matching [`unwrap`]. Both decoding stages
/// bound their output by `limit`.
pub fn unwrap_cow<'a>(data: &'a [u8], limit: usize) -> Result<Cow<'a, [u8]>, Error> {
    let compressed = [GZIP.as_slice(), LZW.as_slice(), BZIP2]
        .iter()
        .any(|magic| data.starts_with(magic));
    let inner = if data.starts_with(BZIP2) {
        Cow::Owned(sofel_bzip2::decode(data, limit).map_err(|e| error(e.offset, e.reason))?)
    } else if data.starts_with(&LZW) {
        Cow::Owned(sofel_lzw::decode(data, limit).map_err(|e| error(e.offset, e.reason))?)
    } else if data.starts_with(&GZIP) {
        Cow::Owned(sofel_inflate::gzip(data, limit).map_err(|e| {
            error(
                0,
                match e {
                    sofel_inflate::Error::Invalid => "malformed gzip member",
                    sofel_inflate::Error::Checksum => "gzip checksum or size mismatch",
                    sofel_inflate::Error::Limit => "gzip output exceeds the font size limit",
                },
            )
        })?)
    } else {
        Cow::Borrowed(data)
    };
    let decoded = match inner.get(..4) {
        Some(b"wOFF") => sofel_woff::decode_woff(&inner, limit),
        Some(b"wOF2") => sofel_woff::decode_woff2(&inner, limit),
        _ => return Ok(inner),
    };
    decoded.map(Cow::Owned).map_err(|e| {
        if compressed {
            error(0, "invalid WOFF in decompressed font data")
        } else {
            error(e.offset, e.reason)
        }
    })
}

/// Unwraps `data`, whose unwrapped bytes may hold at most `limit` bytes.
///
/// Behaves identically to [`unwrap_cow`], returning an owned `Vec<u8>`
/// for callers (including the C ABI) that require ownership.
pub fn unwrap(data: &[u8], limit: usize) -> Result<Vec<u8>, Error> {
    unwrap_cow(data, limit).map(Cow::into_owned)
}

fn error(offset: usize, reason: &'static str) -> Error {
    Error { offset, reason }
}
