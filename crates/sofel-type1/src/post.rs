//! Joining the `POST` resources of a Mac resource fork into PFB sections
//! (root ADR 0194).
//!
//! An LWFN file keeps a Type 1 font in `POST` resources. Each resource is
//! a four-byte big-endian length, two flag bytes and a body; the length
//! counts the flag bytes. The high byte of the flags names the PFB section
//! type of the body: 0 is a comment, 1 ASCII, 2 binary, 5 the end of the
//! font. [`to_pfb`](crate::post::to_pfb) joins the resources with the rules of FreeType 2.15.0's
//! `Mac_Read_POST_Resource`, so the result can be read with
//! [`Type1Source::parse_pfb`](crate::source::Type1Source::parse_pfb).

use alloc::vec;
use alloc::vec::Vec;
use core::fmt;

/// The largest resource fork length FreeType accepts (`FT_MAC_RFORK_MAX_LEN`).
const MAX_LEN: u64 = 0x00FF_FFFF;

/// One `POST` resource of the reference list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Resource<'a> {
    /// The resource ID, as a signed 16-bit value.
    pub id: i16,
    /// The resource as it sits in the data region: the four-byte length,
    /// then at least the two flag bytes and the declared body.
    pub bytes: &'a [u8],
}

/// Why the `POST` resources cannot be joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PostError {
    /// A resource length, or the sum of the lengths and six bytes per
    /// resource, exceeds 0x00FFFFFF.
    TooLong,
    /// A section would end past the buffer reserved from the lengths,
    /// or there are no resources.
    Overflow,
    /// A resource is shorter than its length and flags.
    Truncated,
}

impl fmt::Display for PostError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::TooLong => "POST resources exceed the resource fork length limit",
            Self::Overflow => "POST resources overflow the joined buffer",
            Self::Truncated => "POST resource is shorter than its length",
        })
    }
}

impl core::error::Error for PostError {}

fn length(resource: &Resource<'_>) -> Result<u64, PostError> {
    resource
        .bytes
        .first_chunk::<4>()
        .map(|b| u64::from(u32::from_be_bytes(*b)))
        .ok_or(PostError::Truncated)
}

fn flags(resource: &Resource<'_>) -> Result<u16, PostError> {
    resource
        .bytes
        .get(4..6)
        .and_then(|b| b.first_chunk::<2>())
        .map(|b| u16::from_be_bytes(*b))
        .ok_or(PostError::Truncated)
}

fn usize_of(value: u64) -> Result<usize, PostError> {
    usize::try_from(value).map_err(|_| PostError::Overflow)
}

/// Copies `bytes` into `buffer` at `at`.
fn put(buffer: &mut [u8], at: u64, bytes: &[u8]) -> Result<(), PostError> {
    let at = usize_of(at)?;
    buffer
        .get_mut(at..at.saturating_add(bytes.len()))
        .ok_or(PostError::Overflow)?
        .copy_from_slice(bytes);
    Ok(())
}

/// Writes a section's little-endian length at `at`, as FreeType checks it.
fn patch(buffer: &mut [u8], at: u64, capacity: u64, len: u64) -> Result<(), PostError> {
    if at.saturating_add(3) > capacity {
        return Err(PostError::Overflow);
    }
    #[allow(clippy::cast_possible_truncation)] // FreeType keeps the low 32 bits
    put(buffer, at, &(len as u32).to_le_bytes())
}

/// Joins `POST` resources into a PFB, sorting them by ID first.
///
/// Allocates the joined PFB (root ADR 0094): its buffer is the sum of
/// the resource lengths plus six bytes per resource and two more, as in
/// FreeType. Resources with equal IDs keep their order.
pub fn to_pfb(resources: &[Resource<'_>]) -> Result<Vec<u8>, PostError> {
    let mut sorted: Vec<&Resource<'_>> = resources.iter().collect();
    sorted.sort_by_key(|r| r.id);

    // Every length is at most MAX_LEN and so is the running total, so the
    // sums below stay far from u64 overflow; saturation only satisfies
    // the lints.
    let mut total: u64 = 0;
    for resource in &sorted {
        let len = length(resource)?;
        if MAX_LEN < len || MAX_LEN.saturating_sub(len) < total.saturating_add(6) {
            return Err(PostError::TooLong);
        }
        total = total.saturating_add(len).saturating_add(6);
    }
    let capacity = total.saturating_add(2);
    if capacity < 6 {
        return Err(PostError::Overflow);
    }
    let mut buffer = vec![0u8; usize_of(capacity)?];
    put(&mut buffer, 0, &[0x80, 1])?;
    let mut pos: u64 = 6;
    let mut len_pos: u64 = 2;
    let mut len: u64 = 0;
    let mut kind: u16 = 1;

    for resource in &sorted {
        let declared = length(resource)?;
        if declared > 0x7FFF_FFFF {
            return Err(PostError::TooLong);
        }
        let section = flags(resource)? >> 8;
        if section == 0 {
            continue;
        }
        let body_len = declared.saturating_sub(2);
        if section == kind {
            len = len.saturating_add(body_len);
        } else {
            patch(&mut buffer, len_pos, capacity, len)?;
            if section == 5 {
                break;
            }
            if pos.saturating_add(6) > capacity {
                return Err(PostError::Overflow);
            }
            #[allow(clippy::cast_possible_truncation)] // `section` is a high byte
            put(&mut buffer, pos, &[0x80, section as u8, 0, 0, 0, 0])?;
            kind = section;
            len = body_len;
            len_pos = pos.saturating_add(2);
            pos = pos.saturating_add(6);
        }
        if pos > total || pos.saturating_add(body_len) > total {
            return Err(PostError::Overflow);
        }
        let body = resource
            .bytes
            .get(6..usize_of(body_len)?.saturating_add(6))
            .ok_or(PostError::Truncated)?;
        put(&mut buffer, pos, body)?;
        pos = pos.saturating_add(body_len);
    }

    if pos.saturating_add(2) > capacity {
        return Err(PostError::Overflow);
    }
    put(&mut buffer, pos, &[0x80, 3])?;
    pos = pos.saturating_add(2);
    patch(&mut buffer, len_pos, capacity, len)?;
    buffer.truncate(usize_of(pos)?);
    Ok(buffer)
}
