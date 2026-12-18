//! name (`src/OT/name/name.hh`).

use alloc::vec::Vec;

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::read::be::u16_at;
use sofel_write::{Errors, Serializer, Whence};

use crate::error::SubsetError;
use crate::input::Flags;
use crate::plan::Plan;
use crate::tables::Tables;

/// `name::subset`.
pub(crate) fn subset(
    plan: &Plan,
    _font: &Font<'_>,
    tag: Tag,
    src: &[u8],
    s: &mut Serializer,
    _tables: &mut Tables,
) -> Result<bool, SubsetError> {
    let bad = SubsetError::Malformed { tag };
    let format = u16_at(src, 0).ok_or(bad)?;
    let count = usize::from(u16_at(src, 2).ok_or(bad)?);
    let string_offset = usize::from(u16_at(src, 4).ok_or(bad)?);
    if format > 1
        || src.len() < count.saturating_mul(12).saturating_add(6)
        || src.len() < string_offset
    {
        return Err(bad);
    }
    let field = |i: usize, f: usize| {
        u16_at(
            src,
            i.saturating_mul(12)
                .saturating_add(6)
                .saturating_add(f.saturating_mul(2)),
        )
        .unwrap_or(0)
    };
    let mut rec_inline = [[0u16; 6]; 16];
    let mut rec_inline_len = 0usize;
    let mut rec_heap: Vec<[u16; 6]> = Vec::new();
    for i in 0..count {
        let r = [
            field(i, 0),
            field(i, 1),
            field(i, 2),
            field(i, 3),
            field(i, 4),
            field(i, 5),
        ];
        if plan.name_ids.contains(u32::from(r[3]))
            && plan.name_languages.contains(u32::from(r[2]))
            && (plan.flags.has(Flags::NAME_LEGACY)
                || r[0] == 0
                || (r[0] == 3 && matches!(r[1], 0 | 1 | 10)))
        {
            if rec_heap.is_empty() && rec_inline_len < rec_inline.len() {
                if let Some(slot) = rec_inline.get_mut(rec_inline_len) {
                    *slot = r;
                }
                rec_inline_len = rec_inline_len.saturating_add(1);
            } else {
                if rec_heap.is_empty() {
                    rec_heap.reserve(count);
                    rec_heap.extend_from_slice(rec_inline.get(..rec_inline_len).unwrap_or(&[]));
                }
                rec_heap.push(r);
            }
        }
    }
    let key = |r: &[u16; 6]| (r[0], r[1], r[2], r[3]);
    let records: &mut [[u16; 6]] = if !plan.name_overrides.is_empty() {
        if rec_heap.is_empty() {
            rec_heap.reserve(rec_inline_len.saturating_add(plan.name_overrides.len()));
            rec_heap.extend_from_slice(rec_inline.get(..rec_inline_len).unwrap_or(&[]));
        }
        let mut insert: alloc::collections::BTreeSet<_> =
            plan.name_overrides.keys().copied().collect();
        rec_heap.retain(|r| {
            insert.remove(&key(r));
            plan.name_overrides
                .get(&key(r))
                .is_none_or(|value| !value.is_empty())
        });
        for (platform, encoding, language, name) in insert {
            if plan
                .name_overrides
                .get(&(platform, encoding, language, name))
                .is_some_and(|value| !value.is_empty())
            {
                rec_heap.push([platform, encoding, language, name, 0, 0]);
            }
        }
        &mut rec_heap
    } else if rec_heap.is_empty() {
        rec_inline.get_mut(..rec_inline_len).unwrap_or(&mut [])
    } else {
        &mut rec_heap
    };
    for r in &*records {
        let start = string_offset.saturating_add(usize::from(r[5]));
        if start.saturating_add(usize::from(r[4])) > src.len() {
            return Err(bad);
        }
    }
    records.sort_by_key(|r| (r[0], r[1], r[2], r[3], r[4]));
    s.u16(0);
    let at = s.u16(0);
    if !s.check_assign_u16(at, records.len() as u64, Errors::INT_OVERFLOW) {
        return Ok(false);
    }
    let so = s.u16(0);
    for r in &*records {
        let rec = s.len();
        r.iter().take(4).for_each(|&v| {
            s.u16(v);
        });
        let encoded;
        let bytes = if let Some(text) = plan.name_overrides.get(&key(r)) {
            if r[0] == 1 {
                text.as_slice()
            } else {
                let mut result = Vec::new();
                for chunk in text.utf8_chunks() {
                    result.extend(chunk.valid().encode_utf16().flat_map(u16::to_be_bytes));
                    for _ in chunk.invalid() {
                        result.extend(0xfffdu16.to_be_bytes());
                    }
                }
                encoded = result;
                &encoded
            }
        } else {
            let start = string_offset.saturating_add(usize::from(r[5]));
            src.get(start..start.saturating_add(usize::from(r[4])))
                .ok_or(bad)?
        };
        let length = s.u16(0);
        if !s.check_assign_u16(length, bytes.len() as u64, Errors::INT_OVERFLOW) {
            return Ok(false);
        }
        s.u16(0);
        s.push();
        s.extend(bytes);
        let idx = s.pop_pack(true);
        s.add_link(rec.saturating_add(10), 2, false, idx, Whence::Tail, 0);
    }
    let len = s.len();
    s.set_u16(so, u16::try_from(len & 0xFFFF).unwrap_or(0));
    Ok(true)
}
