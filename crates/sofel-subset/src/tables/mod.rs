//! Writing the tables (`hb_subset_plan_execute_or_fail` and the tables'
//! `subset` functions).

pub(crate) mod avar;
mod avar2;
pub(crate) mod base;
mod cblc;
pub(crate) mod cff;
pub(crate) mod cmap;
pub(crate) mod colr;
pub(crate) mod cpal;
mod fvar;
pub(crate) mod glyf;
mod gvar;
mod hdmx;
pub(crate) mod hmtx;
pub(crate) mod hvar;
pub(crate) mod math;
mod maxp;
mod mvar;
mod name;
mod os2;
mod post;
mod sbix;
pub(crate) mod stat;
pub(crate) mod varc;
pub(crate) mod varc_complex;
mod variation_region;
mod vorg;

use alloc::vec::Vec;

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_write::{Errors, Serializer, WriteError};

use crate::error::SubsetError;
use crate::input::Flags;
use crate::layout::Gsubgpos;
use crate::layout::common::Sub;
use crate::plan::Plan;
use crate::room;

/// `hb_face_get_upem`.
pub(crate) fn hb_upem(font: &Font<'_>) -> u32 {
    u32::from(font.hb_units_per_em())
}

/// Single contiguous arena storing all serialized output tables (`plan->add_table`).
#[derive(Default)]
pub(crate) struct TableArena {
    pub data: Vec<u8>,
    pub entries: Vec<(Tag, core::ops::Range<usize>)>,
}

impl TableArena {
    pub fn with_capacity(bytes: usize, tables: usize) -> Self {
        Self {
            data: Vec::with_capacity(bytes),
            entries: Vec::with_capacity(tables),
        }
    }

    pub fn contains(&self, tag: Tag) -> bool {
        self.entries.iter().any(|&(t, _)| t == tag)
    }

    pub fn get(&self, tag: Tag) -> Option<&[u8]> {
        let (_, range) = self.entries.iter().rfind(|&&(t, _)| t == tag)?;
        self.data.get(range.clone())
    }

    fn set_entry(&mut self, tag: Tag, range: core::ops::Range<usize>) {
        if let Some(slot) = self.entries.iter_mut().find(|(t, _)| *t == tag) {
            slot.1 = range;
        } else {
            self.entries.push((tag, range));
        }
    }

    /// Forgets the table `tag` (its bytes, if any, are not reclaimed).
    pub fn remove(&mut self, tag: Tag) {
        self.entries.retain(|(t, _)| *t != tag);
    }

    pub fn insert(&mut self, tag: Tag, bytes: &[u8]) {
        let start = self.data.len();
        self.data.extend_from_slice(bytes);
        let end = self.data.len();
        self.set_entry(tag, start..end);
    }

    pub fn push_with<E>(
        &mut self,
        tag: Tag,
        f: impl FnOnce(&mut Vec<u8>) -> Result<(), E>,
    ) -> Result<core::ops::Range<usize>, E> {
        let start = self.data.len();
        if let Err(e) = f(&mut self.data) {
            self.data.truncate(start);
            return Err(e);
        }
        let end = self.data.len();
        let range = start..end;
        self.set_entry(tag, range.clone());
        Ok(range)
    }

    pub fn push_serializer(
        &mut self,
        tag: Tag,
        s: &mut Serializer,
    ) -> Result<core::ops::Range<usize>, SubsetError> {
        let start = self.data.len();
        s.finish_into(tag, &mut self.data).map_err(|e| match e {
            WriteError::Serialize(_) => SubsetError::Failed { tag },
            _ => SubsetError::OffsetOverflow { tag },
        })?;
        let end = self.data.len();
        let range = start..end;
        self.set_entry(tag, range.clone());
        Ok(range)
    }
}

/// The tables of the subset font (`plan->add_table`; a later add replaces).
pub(crate) type Tables = TableArena;

const fn t(b: &[u8; 4]) -> Tag {
    Tag::new(b)
}

impl Plan {
    /// `_should_drop_table`.
    pub(crate) fn should_drop(&self, tag: Tag) -> bool {
        if self.drop_tables.contains(tag.to_u32()) {
            return true;
        }
        let pinned = self.var.all_axes_pinned();
        match &tag.0 {
            b"cvar" => pinned || self.flags.has(Flags::NO_HINTING),
            b"cvt " | b"fpgm" | b"prep" | b"hdmx" | b"VDMX" => self.flags.has(Flags::NO_HINTING),
            b"gvar" | b"GVAR" => pinned || (self.var.instancing() && self.inert_gvar),
            b"avar"
                if self.var.n.avar2
                    && (self.var.all_axes_pinned()
                        || (self.var.n.old_intermediates.is_empty()
                            && !self.var.user().is_empty()
                            && self.var.user().values().all(|range| range.min == range.max))) =>
            {
                true
            }
            b"avar" | b"fvar" | b"HVAR" | b"VVAR" | b"MVAR" => pinned,
            _ => false,
        }
    }

    /// Writes the tables and assembles the font
    /// (`hb_subset_plan_execute_or_fail` and `hb_face_reference_blob`).
    ///
    /// # Errors
    ///
    /// [`SubsetError::Malformed`] for a table that cannot be read,
    /// [`SubsetError::Failed`] where HarfBuzz fails too,
    /// [`SubsetError::OffsetOverflow`] for offsets that do not fit and
    /// [`SubsetError::Unsupported`] for the inputs `unsupported.tsv` lists.
    pub fn execute(&self, font: &Font<'_>) -> Result<Vec<u8>, SubsetError> {
        let table_count = font.sfnt().records().count();
        let mut pending_inline = [(Tag::new(b"\0\0\0\0"), false); 64];
        let mut pending_inline_len = 0usize;
        let mut pending_heap: Vec<(Tag, bool)> = Vec::new();
        let mut total_src = 0usize;
        for r in font.sfnt().records() {
            if !self.should_drop(r.tag) {
                if pending_heap.is_empty() && pending_inline_len < pending_inline.len() {
                    if let Some(slot) = pending_inline.get_mut(pending_inline_len) {
                        *slot = (r.tag, false);
                    }
                    pending_inline_len = pending_inline_len.saturating_add(1);
                } else {
                    if pending_heap.is_empty() {
                        pending_heap.reserve(table_count);
                        pending_heap.extend_from_slice(
                            pending_inline.get(..pending_inline_len).unwrap_or(&[]),
                        );
                    }
                    pending_heap.push((r.tag, false));
                }
                total_src = total_src.saturating_add(r.length as usize);
            }
        }
        let pending: &mut [(Tag, bool)] = if pending_heap.is_empty() {
            let slice = pending_inline
                .get_mut(..pending_inline_len)
                .unwrap_or(&mut []);
            slice.sort_unstable_by_key(|p| p.0.to_u32());
            let mut u = 0usize;
            for i in 0..slice.len() {
                if let Some(&item) = slice.get(i)
                    && (u == 0 || slice.get(u.saturating_sub(1)).map(|p| p.0) != Some(item.0))
                {
                    if let Some(slot) = slice.get_mut(u) {
                        *slot = item;
                    }
                    u = u.saturating_add(1);
                }
            }
            slice.get_mut(..u).unwrap_or(&mut [])
        } else {
            pending_heap.sort_unstable_by_key(|p| p.0.to_u32());
            pending_heap.dedup_by_key(|p| p.0.to_u32());
            &mut pending_heap
        };
        let arena_cap = room::arena_capacity(
            total_src,
            self.glyphs.new_to_old.len(),
            self.source_glyphs as usize,
            self.num_output_glyphs,
            pending.iter().map(|&(tag, _)| tag),
        );
        let mut tables = TableArena::with_capacity(arena_cap, pending.len().saturating_add(4));
        let mut serializer = Serializer::new();
        let mut room = room::initial();
        // Delay the tables whose dependencies are pending, as
        // `hb_subset_plan_execute_or_fail` does.
        let mut changed = true;
        while changed {
            changed = false;
            for idx in 0..pending.len() {
                let Some(&(tag, done)) = pending.get(idx) else {
                    continue;
                };
                if done || !self.dependencies_satisfied(tag, pending) {
                    continue;
                }
                if let Some(slot) = pending.get_mut(idx) {
                    slot.1 = true;
                }
                changed = true;
                room = self.subset_table(font, tag, room, &mut serializer, &mut tables)?;
            }
        }
        if let Some(&(tag, _)) = pending.iter().find(|&&(_, done)| !done) {
            // "Table dependencies unable to be satisfied. Subset failed."
            return Err(SubsetError::Failed { tag });
        }
        check_head_loc_format(&tables)?;
        let need_pdf_tables = self.flags.has(Flags::PDF_REQUIRED_TABLES)
            && tables.contains(t(b"glyf"))
            && !tables.contains(t(b"CFF "))
            && !tables.contains(t(b"CFF2"));
        let total_tables = tables.entries.len().saturating_add(3);
        if total_tables <= 64 {
            let mut list_inline: [(Tag, &[u8]); 64] = [(Tag::new(b"\0\0\0\0"), &[]); 64];
            let mut len = 0usize;
            for &(tag, ref range) in &tables.entries {
                if let Some(slot) = list_inline.get_mut(len) {
                    *slot = (tag, tables.data.get(range.clone()).unwrap_or(&[]));
                }
                len = len.saturating_add(1);
            }
            if need_pdf_tables {
                for tag in [b"cvt ", b"fpgm", b"prep"] {
                    if !tables.contains(t(tag)) {
                        if let Some(slot) = list_inline.get_mut(len) {
                            *slot = (t(tag), &[]);
                        }
                        len = len.saturating_add(1);
                    }
                }
            }
            sofel_write::build_sfnt(list_inline.get(..len).unwrap_or(&[]))
                .map_err(|_| SubsetError::Failed { tag: t(b"sfnt") })
        } else {
            let mut list: Vec<(Tag, &[u8])> = Vec::with_capacity(total_tables);
            for &(tag, ref range) in &tables.entries {
                list.push((tag, tables.data.get(range.clone()).unwrap_or(&[])));
            }
            self.push_pdf_required_tables(&tables, &mut list);
            sofel_write::build_sfnt(&list).map_err(|_| SubsetError::Failed { tag: t(b"sfnt") })
        }
    }

    /// The hint tables (`cvt `, `fpgm`, `prep`) to add as zero-length
    /// tables with [`Flags::PDF_REQUIRED_TABLES`] (ADR 0173): those
    /// missing from a glyf output without `CFF ` or `CFF2`.
    fn push_pdf_required_tables(&self, tables: &TableArena, list: &mut Vec<(Tag, &[u8])>) {
        let has = |tag: &[u8; 4]| tables.contains(t(tag));
        if !self.flags.has(Flags::PDF_REQUIRED_TABLES)
            || !has(b"glyf")
            || has(b"CFF ")
            || has(b"CFF2")
        {
            return;
        }
        for tag in [b"cvt ", b"fpgm", b"prep"] {
            if !has(tag) {
                list.push((t(tag), &[]));
            }
        }
    }

    /// `_dependencies_satisfied`: with instancing, the metrics tables
    /// wait for the outlines; GSUB and GPOS wait for GDEF unless every
    /// axis is pinned.
    fn dependencies_satisfied(&self, tag: Tag, pending: &[(Tag, bool)]) -> bool {
        let has = |t: &[u8; 4]| pending.iter().any(|&(p, done)| !done && p == Tag::new(t));
        match &tag.0 {
            b"hmtx" | b"vmtx" | b"maxp" | b"HMTX" | b"VMTX" | b"MAXP" | b"OS/2" => {
                !self.var.instancing() || !(has(b"glyf") || has(b"GLYF"))
            }
            b"GPOS" | b"GSUB" => self.var.all_axes_pinned() || !has(b"GDEF"),
            _ => true,
        }
    }

    /// Copies `tag` unchanged. A table whose record points outside the
    /// file is [`SubsetError::Malformed`]: HarfBuzz would copy an empty
    /// table, which the validator rejects (ADR 0022, `0022:57` and
    /// `0022:261`).
    fn passthrough(
        &self,
        font: &Font<'_>,
        tag: Tag,
        tables: &mut TableArena,
    ) -> Result<(), SubsetError> {
        let data = font.table(tag).ok_or(SubsetError::Malformed { tag })?;
        tables.insert(tag, data);
        Ok(())
    }

    fn estimate_bytes(&self, font: &Font<'_>, tag: Tag, src: &[u8]) -> u32 {
        let len = u32::try_from(src.len()).unwrap_or(u32::MAX);
        room::estimate(self.flags, font.num_glyphs(), self.room_scale, len, tag)
    }

    /// The room of HarfBuzz's buffer after subsetting `tag` from `src`
    /// with a serializer that held at most `peak` bytes;
    /// [`SubsetError::Limit`] when HarfBuzz's buffer cannot grow enough
    /// (see [`room`]).
    fn room_after(
        &self,
        font: &Font<'_>,
        tag: Tag,
        src: &[u8],
        room: u32,
        peak: usize,
    ) -> Result<u32, SubsetError> {
        let len = u32::try_from(src.len()).unwrap_or(u32::MAX);
        let estimate = self.estimate_bytes(font, tag, src);
        match room::fit(room, estimate, peak, len) {
            (room, true) => Ok(room),
            (_, false) => Err(SubsetError::Limit { tag }),
        }
    }

    /// `_subset_table`; returns the room of HarfBuzz's buffer after the
    /// table.
    fn subset_table(
        &self,
        font: &Font<'_>,
        tag: Tag,
        room: u32,
        serializer: &mut Serializer,
        tables: &mut TableArena,
    ) -> Result<u32, SubsetError> {
        if self.no_subset_tables.contains(tag.to_u32()) {
            self.passthrough(font, tag, tables)?;
            return Ok(room);
        }
        type F = fn(
            &Plan,
            &Font<'_>,
            Tag,
            &[u8],
            &mut Serializer,
            &mut Tables,
        ) -> Result<bool, SubsetError>;
        let f: Option<F> = match &tag.0 {
            b"glyf" | b"GLYF" => Some(|p, f, tag, _, s, out| glyf::subset(p, f, tag, s, out)),
            b"gvar" | b"GVAR" => Some(gvar::subset),
            b"hdmx" => Some(hdmx::subset),
            b"HVAR" | b"VVAR" => Some(hvar::subset),
            b"name" => Some(name::subset),
            b"hmtx" | b"HMTX" | b"vmtx" | b"VMTX" => {
                let src = font.table(tag).unwrap_or(&[]);
                serializer.reset_with_estimate(0);
                hmtx::subset(self, font, tag, src, serializer, tables)?;
                let room = self.room_after(font, tag, src, room, serializer.peak_len())?;
                if serializer.in_error() && serializer.errors() != Errors::OFFSET_OVERFLOW {
                    return Err(SubsetError::Failed { tag });
                }
                return Ok(room);
            }
            b"maxp" | b"MAXP" => Some(maxp::subset),
            b"cmap" => Some(|p, f, _, d, s, out| cmap::subset(p, f, d, false, s, out)),
            b"DMAP" => Some(|p, f, _, d, s, out| cmap::subset(p, f, d, true, s, out)),
            b"OS/2" => Some(os2::subset),
            b"post" => Some(post::subset),
            b"GDEF" => Some(gdef),
            b"GSUB" | b"GPOS" => Some(gsubgpos),
            b"BASE" => Some(base::subset),
            b"MATH" => Some(math::subset),
            b"CFF " => Some(cff::subset),
            b"CFF2" => Some(cff::subset2),
            b"VORG" => Some(vorg::subset),
            b"VARC" => Some(varc::subset),
            b"COLR" => Some(colr::subset),
            b"CPAL" => Some(cpal::subset),
            b"CBLC" => Some(cblc::subset),
            b"sbix" => Some(sbix::subset),
            // Written by CBLC.
            b"CBDT" => return Ok(room),
            b"hhea" | b"HHEA" | b"vhea" | b"VHEA" | b"loca" | b"LOCA" => return Ok(room),
            b"fvar" | b"avar" | b"cvar" | b"MVAR" | b"STAT" if self.var.user().is_empty() => {
                self.passthrough(font, tag, tables)?;
                return Ok(room);
            }
            b"MVAR" if !self.var.instancing() => {
                self.passthrough(font, tag, tables)?;
                return Ok(room);
            }
            b"MVAR" => Some(mvar::subset),
            b"cvar" => Some(gvar::cvar::subset),
            b"STAT" => Some(stat::subset),
            b"fvar" if !self.var.user().is_empty() => {
                let src = font.table(tag).unwrap_or(&[]);
                let bytes = fvar::subset(self, src)?;
                let room = self.room_after(font, tag, src, room, bytes.len())?;
                tables.insert(tag, &bytes);
                return Ok(room);
            }
            b"avar" if !self.var.user().is_empty() => {
                let src = font.table(tag).unwrap_or(&[]);
                let bytes = avar::subset(self, font, src)?;
                if bytes.is_empty() {
                    return Ok(room);
                }
                let room = self.room_after(font, tag, src, room, bytes.len())?;
                tables.insert(tag, &bytes);
                return Ok(room);
            }
            b"head" => {
                let present = |t: Tag| font.sfnt().record(t).is_some() && !self.should_drop(t);
                if present(Tag::new(b"glyf")) || present(Tag::new(b"GLYF")) {
                    return Ok(room);
                }
                let range = tables.push_with(tag, |out| head_into(self, font, out))?;
                let len = range.end.saturating_sub(range.start);
                // `head::subset` embeds the 54 bytes.
                return self.room_after(font, tag, font.table(tag).unwrap_or(&[]), room, len);
            }
            b"cvt "
                if !self.var.n.pinned_at_default
                    && !self.var.n.normalized_coords.is_empty()
                    && font.table(Tag::new(b"cvar")).is_some() =>
            {
                let cvar = font.table(Tag::new(b"cvar")).unwrap_or_default();
                let range = tables.push_with(tag, |out| {
                    let start = out.len();
                    out.extend_from_slice(font.table(tag).unwrap_or_default());
                    if let Some(slice) = out.get_mut(start..) {
                        sofel_font::var::gvar::apply_cvar_hb(
                            slice,
                            cvar,
                            &self.var.n.normalized_coords,
                        )
                        .map_err(|_| SubsetError::Malformed {
                            tag: Tag::new(b"cvar"),
                        })?;
                    }
                    Ok(())
                })?;
                let _ = range;
                return Ok(room);
            }
            b"cvt " => {
                self.passthrough(font, tag, tables)?;
                return Ok(room);
            }
            _ => None,
        };
        let Some(f) = f else {
            if self.flags.has(Flags::PASSTHROUGH_UNRECOGNIZED) {
                self.passthrough(font, tag, tables)?;
            }
            return Ok(room);
        };
        let src = font.table(tag).unwrap_or(&[]);
        let est = self.estimate_bytes(font, tag, src);
        serializer.reset_with_estimate((est as usize).max(1024));
        let needed = f(self, font, tag, src, serializer, tables)?;
        let room = self.room_after(font, tag, src, room, serializer.peak_len())?;
        if serializer.in_error() && serializer.errors() != Errors::OFFSET_OVERFLOW {
            return Err(SubsetError::Failed { tag });
        }
        if needed {
            let range = tables.push_serializer(tag, serializer)?;
            if matches!(&tag.0, b"OS/2" | b"post")
                && let Some(slice) = tables.data.get_mut(range)
            {
                mvar::apply(self, font, tag, slice)?;
            }
        }
        Ok(room)
    }
}

/// GDEF (`GDEF::subset`).
fn gdef(
    p: &Plan,
    _font: &Font<'_>,
    tag: Tag,
    src: &[u8],
    s: &mut Serializer,
    _out: &mut Tables,
) -> Result<bool, SubsetError> {
    use sofel_font::read::layout::sanitize::{Admission, assess};

    // HarfBuzz's sanitizer gives the empty blob, and `_hb_subset_table`
    // fails the subset (root ADR 0236).
    if assess(tag, Some(src)) != Admission::Accepted {
        return Err(SubsetError::Malformed { tag });
    }
    let mut c = Sub::new(p, s, false);
    let needed = crate::layout::gdef::subset(&mut c, src);
    c.finish(tag, needed)
}

/// GSUB and GPOS (`GSUBGPOS::subset`).
fn gsubgpos(
    p: &Plan,
    _font: &Font<'_>,
    tag: Tag,
    src: &[u8],
    s: &mut Serializer,
    _out: &mut Tables,
) -> Result<bool, SubsetError> {
    let gsub = tag == t(b"GSUB");
    // HarfBuzz's sanitizer gives the empty blob, and `_hb_subset_table`
    // fails the subset.
    if !crate::layout::sanitizes(src) {
        return Err(SubsetError::Malformed { tag });
    }
    let mut c = Sub::new(p, s, gsub);
    let needed = c.gsubgpos(Gsubgpos::new(src, gsub));
    c.finish(tag, needed)
}

/// The end of `_hb_subset_table`: the table's bytes from the serializer
/// (none when the writer found it not needed), repacked as
/// `_hb_subset_repack` does when an offset overflowed.
#[cfg(test)]
fn finish_table(tag: Tag, s: Serializer, needed: bool) -> Result<Option<Vec<u8>>, SubsetError> {
    if s.in_error() && s.errors() != Errors::OFFSET_OVERFLOW {
        return Err(SubsetError::Failed { tag });
    }
    if !needed {
        return Ok(None);
    }
    let packed = s.end().map_err(|_| SubsetError::Failed { tag })?;
    let bytes = packed.repack(tag).map_err(|e| match e {
        WriteError::Serialize(_) => SubsetError::Failed { tag },
        _ => SubsetError::OffsetOverflow { tag },
    })?;
    Ok(Some(bytes))
}

/// Rejects an output head whose `indexToLocFormat` (offset 50) is
/// neither 0 nor 1, or that is too short to hold it, whichever path
/// wrote the head (root ADR 0188).
fn check_head_loc_format(tables: &TableArena) -> Result<(), SubsetError> {
    let tag = t(b"head");
    match tables.get(tag) {
        None => Ok(()),
        Some(h) => match sofel_font::read::be::u16_at(h, 50) {
            Some(0 | 1) => Ok(()),
            _ => Err(SubsetError::Malformed { tag }),
        },
    }
}

/// head without glyf (`head::subset`): copied, with the bounds of the
/// instanced outlines when instancing.
fn head_into(plan: &Plan, font: &Font<'_>, out: &mut Vec<u8>) -> Result<(), SubsetError> {
    let h = font
        .table(t(b"head"))
        .ok_or(SubsetError::Failed { tag: t(b"head") })?;
    // HarfBuzz's `head::sanitize` (root ADR 0215, root ADR 0220).
    if font.hb_head().is_none() {
        return Err(SubsetError::Malformed { tag: t(b"head") });
    }
    let start = out.len();
    out.extend_from_slice(h.get(..54).unwrap_or(h));
    if plan.var.instancing() {
        let m = &plan.var.metrics.head_maxp;
        for (at, v) in [
            (36usize, m.x_min),
            (38, m.y_min),
            (40, m.x_max),
            (42, m.y_max),
        ] {
            let v = i16::try_from(v).map_err(|_| SubsetError::Failed { tag: t(b"head") })?;
            if let Some(f) =
                out.get_mut(start.saturating_add(at)..start.saturating_add(at).saturating_add(2))
            {
                f.copy_from_slice(&v.to_be_bytes());
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
    use super::*;

    fn object(s: &mut Serializer, bytes: &[u8], children: &[u32]) -> u32 {
        s.push();
        s.extend(bytes);
        for &c in children {
            let at = s.zeros(2);
            s.link16(at, c);
        }
        s.pop_pack(false)
    }

    #[test]
    fn overflowing_tables_are_repacked() {
        // test-repacker.cc's dedup overflow: resolved by duplicating the
        // shared leaf.
        let mut s = Serializer::new();
        let leaf = object(&mut s, b"def", &[]);
        let mid = object(&mut s, &[b'a'; 60000], &[leaf]);
        s.extend(&[b'a'; 10000]);
        let at = s.zeros(4);
        s.link16(at, mid);
        s.link16(at + 2, leaf);
        let out = finish_table(Tag::new(b"test"), s, true).unwrap().unwrap();
        assert_eq!(out.len(), 10000 + 2 * 2 + 60000 + 2 + 3 * 2);
    }

    #[test]
    fn unresolved_overflows_are_reported() {
        // A 16-bit offset past a 70000-byte object cannot be resolved.
        let mut s = Serializer::new();
        let leaf = object(&mut s, b"x", &[]);
        let large = object(&mut s, &[b'a'; 70000], &[leaf]);
        let small = object(&mut s, b"s", &[leaf]);
        let at = s.zeros(4);
        s.link16(at, small);
        s.link16(at + 2, large);
        let tag = Tag::new(b"test");
        assert_eq!(
            finish_table(tag, s, true),
            Err(SubsetError::OffsetOverflow { tag })
        );
    }
}
