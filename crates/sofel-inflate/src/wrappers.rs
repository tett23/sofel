use super::*;

/// IEEE CRC-32 as stored in PNG chunks and gzip members.
///
/// The value of [`sofel_simd::crc32`] (ADR 0169).
pub fn crc32(data: &[u8]) -> u32 {
    sofel_simd::crc32(data)
}
// Adler-32 with the remainders taken once per 5,552 bytes, as zlib's
// `NMAX` (ADR 0168), from sofel-simd (ADR 0169).
use sofel_simd::adler32;

/// Decodes a complete zlib stream with an explicit byte limit.
///
/// # Errors
/// Rejects preset dictionaries, malformed data, oversized output and invalid checksums.
pub fn zlib(data: &[u8], limit: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    zlib_into(data, limit, &mut out)?;
    Ok(out)
}

/// Maximum uncompressed-to-compressed expansion ratio of DEFLATE (258 bytes per 2 bits).
const MAX_DEFLATE_EXPANSION: usize = 1032;

/// [`zlib`] into `out`, reusing its allocation. `out` is cleared first,
/// so the result does not depend on its previous contents; after an
/// error its contents are unspecified.
///
/// # Errors
/// As [`zlib`].
pub fn zlib_into(data: &[u8], limit: usize, out: &mut Vec<u8>) -> Result<()> {
    zlib_into_with_hint(data, limit, data.len(), out)
}

/// [`zlib_into`] with an expected output size hint. Reserves up to
/// `expected_bytes.min(limit)` clamped by the maximum DEFLATE expansion
/// of the compressed payload before decoding.
///
/// # Errors
/// As [`zlib`].
pub fn zlib_into_with_hint(
    data: &[u8],
    limit: usize,
    expected_bytes: usize,
    out: &mut Vec<u8>,
) -> Result<()> {
    out.clear();
    let (&[cmf, flg], body) = data.split_first_chunk::<2>().ok_or(Error::Invalid)?;
    if cmf & 15 != 8
        || cmf >> 4 > 7
        || flg & 32 != 0
        || !u16::from_be_bytes([cmf, flg]).is_multiple_of(31)
    {
        return Err(Error::Invalid);
    }
    let (payload, footer) = body.split_last_chunk::<4>().ok_or(Error::Invalid)?;
    let hint = expected_bytes
        .min(limit)
        .min(payload.len().saturating_mul(MAX_DEFLATE_EXPANSION));
    out.reserve(hint);
    if blocks::decode(payload, out, limit, 1usize << 8u8.saturating_add(cmf >> 4))? != payload.len()
    {
        return Err(Error::Invalid);
    }
    if adler32(out) != u32::from_be_bytes(*footer) {
        return Err(Error::Checksum);
    }
    Ok(())
}

fn member_data(header: &[u8]) -> Result<&[u8]> {
    let (fixed, mut rest) = header.split_first_chunk::<10>().ok_or(Error::Invalid)?;
    let &[0x1f, 0x8b, 8, flags, ..] = fixed else {
        return Err(Error::Invalid);
    };
    if flags & 0xe0 != 0 {
        return Err(Error::Invalid);
    }
    if flags & 4 != 0 {
        let (len, fields) = rest.split_first_chunk::<2>().ok_or(Error::Invalid)?;
        rest = fields
            .get(usize::from(u16::from_le_bytes(*len))..)
            .ok_or(Error::Invalid)?;
    }
    for flag in [8, 16] {
        if flags & flag != 0 {
            let end = rest
                .iter()
                .position(|b| *b == 0)
                .ok_or(Error::Invalid)?
                .saturating_add(1);
            rest = rest.get(end..).ok_or(Error::Invalid)?;
        }
    }
    if flags & 2 != 0 {
        let consumed = header.len().saturating_sub(rest.len());
        let (sum, body) = rest.split_first_chunk::<2>().ok_or(Error::Invalid)?;
        let crc = crc32(header.get(..consumed).ok_or(Error::Invalid)?);
        if u32::from(u16::from_le_bytes(*sum)) != crc & 0xffff {
            return Err(Error::Checksum);
        }
        rest = body;
    }
    Ok(rest)
}

/// Decodes all gzip members, verifying each trailer and bounding total output.
///
/// # Errors
/// Returns an error for malformed members, invalid checksums or oversized output.
pub fn gzip(input: &[u8], limit: usize) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    gzip_into(input, limit, &mut out)?;
    Ok(out)
}

/// [`gzip`] into `out`, reusing its allocation, so that a caller can
/// reserve the output first (ADR 0181). `out` is cleared first, so the
/// result does not depend on its previous contents; after an error its
/// contents are unspecified.
///
/// # Errors
/// As [`gzip`].
pub fn gzip_into(mut input: &[u8], limit: usize, out: &mut Vec<u8>) -> Result<()> {
    out.clear();
    let mut first = true;
    loop {
        let payload = member_data(input)?;
        if first {
            first = false;
            if let Some(isize_bytes) = input.last_chunk::<4>()
                && payload.len() >= 8
            {
                let isize_hint =
                    usize::try_from(u32::from_le_bytes(*isize_bytes)).unwrap_or(usize::MAX);
                let max_deflate = payload
                    .len()
                    .saturating_sub(8)
                    .saturating_mul(MAX_DEFLATE_EXPANSION);
                out.reserve(isize_hint.min(limit).min(max_deflate));
            }
        }
        let start = out.len();
        let used = blocks::decode(payload, out, limit, 32768)?;
        let (trailer, rest) = payload
            .get(used..)
            .and_then(|d| d.split_first_chunk::<8>())
            .ok_or(Error::Invalid)?;
        let member = out.get(start..).ok_or(Error::Invalid)?;
        let &[a, b, c, d, e, f, g, h] = trailer;
        if u32::from_le_bytes([a, b, c, d]) != crc32(member)
            || u64::from(u32::from_le_bytes([e, f, g, h])) != member.len() as u64 & 0xffff_ffff
        {
            return Err(Error::Checksum);
        }
        if rest.is_empty() {
            return Ok(());
        }
        input = rest;
    }
}

#[cfg(test)]
#[allow(clippy::cast_possible_truncation)]
mod adr0168_tests {
    use super::*;

    /// `adler32` before ADR 0168: the remainders at every byte.
    fn old_adler32(data: &[u8]) -> u32 {
        let (a, b) = data.iter().fold((1u32, 0u32), |(a, b), byte| {
            let a = a.wrapping_add(u32::from(*byte)) % 65521;
            (a, b.wrapping_add(a) % 65521)
        });
        b << 16 | a
    }

    #[test]
    fn adr0168_i1_adler32_matches_the_byte_remainders() {
        let mut state = 0xa54f_f53a_5f1d_36f1u64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            (state >> 24) as u8
        };
        let lengths = [
            0usize, 1, 2, 5551, 5552, 5553, 11103, 11104, 11105, 16656, 65521, 100_000,
        ];
        for len in lengths {
            for fill in [Some(0u8), Some(255), None] {
                let data: Vec<u8> = (0..len).map(|_| fill.unwrap_or_else(&mut next)).collect();
                assert_eq!(adler32(&data), old_adler32(&data), "{len} {fill:?}");
            }
        }
    }

    #[test]
    fn adr0168_i1_zlib_streams_across_5552_bytes_decode() {
        // Stored blocks of 0xff bytes, the largest sums, around the
        // lengths at which the checksum takes its remainders.
        for len in [5551usize, 5552, 5553, 11104, 11105] {
            let data = alloc::vec![0xffu8; len];
            let mut stream = alloc::vec![0x78, 0x01];
            let chunks: Vec<&[u8]> = data.chunks(65535).collect();
            for (i, chunk) in chunks.iter().enumerate() {
                let n = u16::try_from(chunk.len()).unwrap_or(u16::MAX);
                stream.push(u8::from(i + 1 == chunks.len()));
                stream.extend(n.to_le_bytes());
                stream.extend((!n).to_le_bytes());
                stream.extend_from_slice(chunk);
            }
            stream.extend(old_adler32(&data).to_be_bytes());
            assert_eq!(zlib(&stream, len), Ok(data), "{len}");
        }
    }
}
