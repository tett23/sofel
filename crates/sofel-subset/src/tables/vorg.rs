//! VORG (`src/hb-ot-vorg-table.hh`): the records of the kept glyphs, in
//! the source order, with their new glyph ids.

use alloc::vec::Vec;

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::read::be::{u16_at, u24_at};
use sofel_write::Serializer;

use crate::error::SubsetError;
use crate::layout::data::bsearch;
use crate::plan::Plan;
use crate::tables::Tables;

/// `VORG::subset`: version 1 has 16-bit glyph ids and count, version 2
/// (beyond 64K) 24-bit ones. A table HarfBuzz's sanitizer rejects fails
/// the subset.
///
/// HarfBuzz's sanitizer does not check that the records ascend by glyph
/// id, and HarfBuzz writes the kept records as they are, repeats and
/// all. A record is kept here only if HarfBuzz's lookup of its glyph
/// (`VORG::get_y_origin`, `hb_bsearch`) finds that record: the output
/// has no repeated or out-of-order glyph (root ADR 0022 asks for no
/// validator `Error`, and leaves broken tables free of the byte match),
/// gives each glyph the origin HarfBuzz reads from the source, and is
/// HarfBuzz's output when the records ascend.
pub(crate) fn subset(
    plan: &Plan,
    _font: &Font<'_>,
    tag: Tag,
    src: &[u8],
    s: &mut Serializer,
    _tables: &mut Tables,
) -> Result<bool, SubsetError> {
    let bad = SubsetError::Failed { tag };
    let major = u16_at(src, 0).ok_or(bad)?;
    let wide = match major {
        1 => false,
        2 => true,
        _ => return Err(bad),
    };
    let default_y = u16_at(src, 4).ok_or(bad)?;
    let (count, records_at, gid_size) = if wide {
        (u24_at(src, 6).ok_or(bad)?, 9usize, 3usize)
    } else {
        (u32::from(u16_at(src, 6).ok_or(bad)?), 8, 2)
    };
    let rec = gid_size.saturating_add(2);
    let end = (count as usize)
        .saturating_mul(rec)
        .saturating_add(records_at);
    if src.len() < end {
        return Err(bad);
    }
    let at = |i: usize| records_at.saturating_add(i.saturating_mul(rec));
    // The records lie inside `src` (checked above), so these reads succeed.
    let glyph = |i: usize| {
        if wide {
            u24_at(src, at(i))
        } else {
            u16_at(src, at(i)).map(u32::from)
        }
        .unwrap_or(0)
    };
    let n = count as usize;
    let kept: Vec<(u32, u16)> = (0..n)
        .filter(|&i| {
            let g = glyph(i);
            plan.glyphset.contains(g) && bsearch(n, |j| g.cmp(&glyph(j))) == Some(i)
        })
        .map(|i| {
            let y = u16_at(src, at(i).saturating_add(gid_size)).unwrap_or(0);
            let new = plan.glyphs.new_gid(glyph(i)).unwrap_or(crate::set::INVALID);
            (new, y)
        })
        .collect();
    s.u16(major);
    s.u16(0);
    s.u16(default_y);
    let len = u32::try_from(kept.len()).unwrap_or(0);
    if wide {
        s.u24(len & 0xFF_FFFF);
    } else {
        s.u16(u16::try_from(len & 0xFFFF).unwrap_or(0));
    }
    kept.into_iter().for_each(|(new, y)| {
        if wide {
            s.u24(new & 0xFF_FFFF);
        } else {
            s.u16(u16::try_from(new & 0xFFFF).unwrap_or(0));
        }
        s.u16(y);
    });
    Ok(true)
}
