//! Bounded DEFLATE, zlib and gzip decoding (RFC 1951, 1950 and 1952).
#![no_std]
#![forbid(unsafe_code)]
extern crate alloc;
use alloc::vec::Vec;

mod blocks;
mod wrappers;
pub use wrappers::{crc32, gzip, gzip_into, zlib, zlib_into, zlib_into_with_hint};

/// Failure to decode the entire input.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Error {
    /// Malformed, truncated, or unsupported input.
    Invalid,
    /// A wrapper checksum or length disagrees with the decoded data.
    Checksum,
    /// Decoding would exceed the caller's output bound.
    Limit,
}
impl core::fmt::Display for Error {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::Invalid => "invalid compressed data",
            Self::Checksum => "compression checksum mismatch",
            Self::Limit => "decompressed size limit exceeded",
        })
    }
}
impl core::error::Error for Error {}
type Result<T> = core::result::Result<T, Error>;

/// Decodes a complete raw DEFLATE stream with an explicit byte limit.
///
/// # Errors
/// Returns an error for invalid or trailing data or if the result exceeds `limit`.
pub fn deflate(input: &[u8], limit: usize) -> Result<Vec<u8>> {
    let mut out = Vec::with_capacity(input.len().min(limit));
    deflate_into(input, limit, &mut out)?;
    Ok(out)
}

/// [`deflate`] into `out`, reusing its allocation. `out` is cleared first,
/// so the result does not depend on its previous contents; after an
/// error its contents are unspecified.
///
/// # Errors
/// As [`deflate`].
pub fn deflate_into(input: &[u8], limit: usize, out: &mut Vec<u8>) -> Result<()> {
    out.clear();
    if blocks::decode(input, out, limit, 32768)? != input.len() {
        return Err(Error::Invalid);
    }
    Ok(())
}
