//! Assembling an sfnt file from its tables, as HarfBuzz 15.1.0's face
//! builder does (`src/hb-face-builder.cc`, `src/hb-open-file.hh`).

use alloc::vec::Vec;

use sofel_read::Tag;

use crate::WriteError;

const HEAD: Tag = Tag::new(b"head");
const CFF: Tag = Tag::new(b"CFF ");
const CFF2: Tag = Tag::new(b"CFF2");
/// `head`'s fixed size in HarfBuzz (`head::static_size`).
const HEAD_SIZE: usize = 54;
const CHECKSUM_ADJUSTMENT: usize = 8;

/// Builds an sfnt file from `tables`, as HarfBuzz's face builder.
///
/// The version is `OTTO` when there is a `CFF ` or `CFF2` table and
/// `0x00010000` otherwise. The table data are laid out from the shortest
/// to the longest (equal lengths by tag), each padded with zeros to a
/// multiple of 4; the table records are sorted by tag. Each record's
/// checksum covers the padded data, with `head`'s `checkSumAdjustment`
/// taken as 0; `checkSumAdjustment` is then `0xB1B0AFBA` minus the sum
/// of the directory's and the tables' checksums.
///
/// # Errors
///
/// [`WriteError::DuplicateTable`] for a tag given twice,
/// [`WriteError::TooManyTables`] for more than 65535 tables and
/// [`WriteError::TooLarge`] for 2 GiB or more of output.
pub fn build_sfnt(tables: &[(Tag, &[u8])]) -> Result<Vec<u8>, WriteError> {
    build_sfnt_ordered(tables, &[])
}

/// [`build_sfnt`] with the tables of `order` first, in that order
/// (`hb_face_builder_sort_tables`); the other tables follow as in
/// [`build_sfnt`]. Tags of `order` without a table are ignored.
///
/// # Errors
///
/// As [`build_sfnt`].
pub fn build_sfnt_ordered(tables: &[(Tag, &[u8])], order: &[Tag]) -> Result<Vec<u8>, WriteError> {
    struct Entry<'a> {
        rank_or_offset: u32,
        tag: Tag,
        data: &'a [u8],
        sum: u32,
        len: u32,
    }

    let mut entries: Vec<Entry<'_>> = Vec::with_capacity(tables.len());
    for &(tag, data) in tables {
        entries.push(Entry {
            rank_or_offset: u32::MAX,
            tag,
            data,
            sum: 0,
            len: to_u32(data.len()),
        });
    }
    entries.sort_by_key(|e| e.tag);
    if let Some(w) = entries
        .windows(2)
        .find(|w| w.first().map(|a| a.tag) == w.get(1).map(|b| b.tag))
    {
        return Err(WriteError::DuplicateTable(
            w.first().map_or(HEAD, |a| a.tag),
        ));
    }
    let count = u16::try_from(entries.len()).map_err(|_| WriteError::TooManyTables)?;
    if count == u16::MAX {
        return Err(WriteError::TooManyTables);
    }
    if !order.is_empty() {
        // The first occurrence wins, as `hb_face_builder_sort_tables`
        // counts each tag found (a repeated tag gets the later order).
        let mut next_rank = 0u32;
        for t in order {
            if let Ok(idx) = entries.binary_search_by_key(t, |e| e.tag) {
                if let Some(slot) = entries.get_mut(idx) {
                    slot.rank_or_offset = next_rank;
                }
                next_rank = next_rank.saturating_add(1);
            }
        }
    }
    let is_cff = entries.iter().any(|e| e.tag == CFF || e.tag == CFF2);
    entries.sort_by(|a, b| {
        a.rank_or_offset
            .cmp(&b.rank_or_offset)
            .then(a.data.len().cmp(&b.data.len()))
            .then(a.tag.cmp(&b.tag))
    });

    let dir_len = 12usize.saturating_add(usize::from(count).saturating_mul(16));
    let total = entries
        .iter()
        .try_fold(dir_len, |acc, e| {
            acc.checked_add(e.data.len().checked_add(3)? & !3)
        })
        .ok_or(WriteError::TooLarge)?;
    if total >= 1 << 31 {
        return Err(WriteError::TooLarge);
    }

    let version: u32 = if is_cff { 0x4F54_544F } else { 0x0001_0000 };
    let mut out = Vec::with_capacity(total);
    out.extend_from_slice(&version.to_be_bytes());
    let entry_selector = u16::BITS
        .saturating_sub(count.leading_zeros())
        .max(1)
        .saturating_sub(1);
    let search_range = 16u32 << entry_selector;
    let range_shift = (16 * u32::from(count)).saturating_sub(search_range);
    out.extend_from_slice(&count.to_be_bytes());
    out.extend_from_slice(&be16(search_range));
    out.extend_from_slice(&be16(entry_selector));
    out.extend_from_slice(&be16(range_shift));
    out.resize(dir_len, 0);

    // Records in data order first; sorted by tag below.
    let mut adjustment_at = None;
    for entry in &mut entries {
        let start = out.len();
        out.extend_from_slice(entry.data);
        let pad = 4usize.wrapping_sub(entry.data.len()) & 3;
        if let Some(zeros) = [0u8; 3].get(..pad)
            && !zeros.is_empty()
        {
            out.extend_from_slice(zeros);
        }
        if entry.tag == HEAD && out.len().saturating_sub(start) >= HEAD_SIZE {
            let at = start.saturating_add(CHECKSUM_ADJUSTMENT);
            if let Some(s) = out.get_mut(at..at.saturating_add(4)) {
                s.fill(0);
            }
            adjustment_at = Some(at);
        }
        entry.sum = checksum(out.get(start..).unwrap_or(&[]));
        entry.rank_or_offset = to_u32(start);
    }
    entries.sort_by_key(|e| e.tag);
    for (i, entry) in entries.iter().enumerate() {
        let at = 12usize.saturating_add(i.saturating_mul(16));
        let mut rec = [0u8; 16];
        rec[..4].copy_from_slice(&entry.tag.0);
        rec[4..8].copy_from_slice(&entry.sum.to_be_bytes());
        rec[8..12].copy_from_slice(&entry.rank_or_offset.to_be_bytes());
        rec[12..].copy_from_slice(&entry.len.to_be_bytes());
        if let Some(s) = out.get_mut(at..at.saturating_add(16)) {
            s.copy_from_slice(&rec);
        }
    }
    if let Some(at) = adjustment_at {
        let sum = entries
            .iter()
            .fold(checksum(out.get(..dir_len).unwrap_or(&[])), |acc, e| {
                acc.wrapping_add(e.sum)
            });
        let v = 0xB1B0_AFBAu32.wrapping_sub(sum);
        if let Some(s) = out.get_mut(at..at.saturating_add(4)) {
            s.copy_from_slice(&v.to_be_bytes());
        }
    }
    Ok(out)
}

/// The sfnt checksum of `data`: the sum of its big-endian 32-bit words,
/// the last one padded with zeros.
pub fn checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    let mut rest = data;
    if rest.len() >= 64 {
        let mut acc = [0u32; 16];
        let (blocks, tail) = rest.as_chunks::<64>();
        for block in blocks {
            let (words, _) = block.as_chunks::<4>();
            for (a, &w) in acc.iter_mut().zip(words) {
                *a = a.wrapping_add(u32::from_be_bytes(w));
            }
        }
        for a in acc {
            sum = sum.wrapping_add(a);
        }
        rest = tail;
    }
    let (words, tail) = rest.as_chunks::<4>();
    for &word in words {
        sum = sum.wrapping_add(u32::from_be_bytes(word));
    }
    if !tail.is_empty() {
        let mut last = [0u8; 4];
        if let Some(prefix) = last.get_mut(..tail.len()) {
            prefix.copy_from_slice(tail);
        }
        sum = sum.wrapping_add(u32::from_be_bytes(last));
    }
    sum
}

fn be16(v: u32) -> [u8; 2] {
    u16::try_from(v).unwrap_or(u16::MAX).to_be_bytes()
}

fn to_u32(v: usize) -> u32 {
    u32::try_from(v).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod adr0133_checksum_tests {
    use super::checksum;

    #[test]
    fn adr0133_i3_empty_and_every_partial_word() {
        assert_eq!(checksum(&[]), 0);
        assert_eq!(checksum(&[0x12]), 0x1200_0000);
        assert_eq!(checksum(&[0x12, 0x34]), 0x1234_0000);
        assert_eq!(checksum(&[0x12, 0x34, 0x56]), 0x1234_5600);
        assert_eq!(checksum(&[0x12, 0x34, 0x56, 0x78]), 0x1234_5678);
        assert_eq!(checksum(&[0, 0, 0, 1, 0x12, 0x34, 0x56]), 0x1234_5601);
    }

    #[test]
    fn adr0133_i3_wrapping_sum_with_unaligned_input_and_trailing_byte() {
        let data = [0xaa, 255, 255, 255, 255, 0, 0, 0, 2, 0x12];
        assert_eq!(checksum(data.get(1..).unwrap_or_default()), 0x1200_0001);
    }

    #[test]
    fn adr0432_i4_checksum_chunked_parity() {
        fn checksum_reference(data: &[u8]) -> u32 {
            let (words, tail) = data.as_chunks::<4>();
            let mut last = [0u8; 4];
            if let Some(prefix) = last.get_mut(..tail.len()) {
                prefix.copy_from_slice(tail);
            }
            words.iter().fold(u32::from_be_bytes(last), |sum, &word| {
                sum.wrapping_add(u32::from_be_bytes(word))
            })
        }

        let mut pattern = [0u8; 1028];
        for (i, slot) in pattern.iter_mut().enumerate() {
            *slot = u8::try_from((i.wrapping_mul(131).wrapping_add(17)) & 0xFF).unwrap_or(0);
        }
        for len in [0usize, 1, 3, 4, 7, 15, 16, 63, 64, 65, 1024] {
            for offset in 0..4usize {
                let slice = pattern
                    .get(offset..offset.saturating_add(len))
                    .unwrap_or(&[]);
                assert_eq!(
                    checksum(slice),
                    checksum_reference(slice),
                    "len={len} offset={offset}"
                );
            }
        }
    }
}
