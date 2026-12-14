//! Differential checks of subsetting and shaping against HarfBuzz (root
//! ADR 0205). HarfBuzz is the static library that `fuzz-hb/build-c.sh`
//! builds from `target/testdata/harfbuzz`; `fuzz-hb/c/shim.c` wraps its
//! public API.
//!
//! The comparisons skip a font that does not open as an sfnt or that has
//! a validator `Error` (root ADR 0022 and ADR 0027 do not promise to agree
//! with HarfBuzz on broken input), and the differences allowed by name
//! below. Among these, a font whose table directory has 16 or more
//! records and is not in ascending order is compared neither by
//! subsetting nor by shaping (root ADR 0218).

use std::os::raw::{c_int, c_long, c_uchar, c_uint, c_void};

use sofel_font::Font;
use sofel_read::sfnt::Sfnt;
use sofel_read::{Kind, Severity, Tag, validate};
use sofel_subset::{Flags, Input, SetKind, SubsetError};

mod ffi {
    use super::{c_int, c_long, c_uchar, c_uint, c_void};

    unsafe extern "C" {
        pub fn fhb_subset(
            data: *const c_uchar,
            len: c_uint,
            flags: c_uint,
            pin_all_axes: c_int,
            glyphs: *const c_uint,
            num_glyphs: c_uint,
            unicodes: *const c_uint,
            num_unicodes: c_uint,
        ) -> *mut c_void;
        pub fn fhb_blob_data(blob: *mut c_void, len: *mut c_uint) -> *const c_uchar;
        pub fn fhb_blob_destroy(blob: *mut c_void);
        pub fn fhb_shape(
            data: *const c_uchar,
            len: c_uint,
            text: *const c_uchar,
            text_len: c_uint,
            glyphs: *mut c_uint,
            clusters: *mut c_uint,
            positions: *mut c_int,
            cap: c_uint,
        ) -> c_long;
    }
}

/// Whether a comparison compared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Compared {
    /// The input is outside what the comparison compares.
    Skipped,
    /// sofel and HarfBuzz gave the same result.
    Same,
}

/// A difference between sofel and HarfBuzz.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Mismatch(pub String);

/// The allowed differences, each named by its reason (root ADR 0205).
/// The first ones are the `upstream:` reasons of
/// `conformance/expected-failures-subset-hb.txt` and
/// `conformance/expected-failures-shape-random.txt`; a new one is added
/// with its reason by a fix or an ADR that allows the difference.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Allowed {
    /// `upstream:varstore-encoding-order`: with every axis pinned, the
    /// order of the equal-priority encodings of GDEF's item variation
    /// store depends on the C library (and so does the GPOS
    /// VariationIndex remapping): the outputs differ only in GDEF and
    /// GPOS.
    VarstoreEncodingOrder,
    /// `warning:warned_variation_reference`: the source font has a
    /// validator `Warning` of a kind that root ADR 0221 adds (a variation
    /// index to a missing row, or a broken VARC store, INDEX or
    /// Coverage) or that root ADR 0225 adds (a COLR DeltaSetIndexMap
    /// that maps to a row while the COLR has no ItemVariationStore).
    /// sofel's subsetting fails on these as root ADR 0109 and ADR 0111
    /// decide, while HarfBuzz drops or rejects them, so any difference
    /// of subsetting or shaping is allowed.
    WarnedVariationReference,
    /// `warning:gvar_glyph_count_below_num_glyphs`: the glyphCount of gvar
    /// or GVAR is below the number of glyphs; for the glyphs from
    /// glyphCount on, HarfBuzz reads offsets beyond the table by the
    /// number of glyphs, and sofel does not vary them (root ADR 0222).
    /// Subsetting is not compared; shaping is.
    GvarGlyphCountBelowNumGlyphs,
    /// `warning:null_ligature_offset`: a LigatureSet of GSUB has a null
    /// Ligature offset; HarfBuzz's subsetting writes a LigatureSubst
    /// whose Coverage and LigatureSet counts differ, and sofel skips the
    /// offset (root ADR 0224). Subsetting is not compared; shaping is.
    NullLigatureOffset,
    /// `warning:seg_count_odd`: a cmap format 4 subtable has an odd
    /// segCountX2; HarfBuzz's sanitize checks the arrays with segCountX2
    /// itself and may reject cmap, while sofel reads segCountX2 / 2
    /// segments (root ADR 0229). Subsetting is not compared, and a
    /// difference of shaping is allowed.
    OddSegCountX2,
    /// `warning:aat_lookup_not_sorted`: an AAT lookup has a unit out of
    /// order or reversed; sofel's and HarfBuzz's binary searches take
    /// their midpoints differently and may find different units (root
    /// ADR 0228). A difference of shaping is allowed; subsetting is
    /// compared.
    UnsortedAatLookup,
    /// `warning:unsorted_table_directory`: the table directory of the
    /// source font has 16 or more records and a `records_not_sorted` or
    /// `duplicate_table` with the table tag `sfnt`. HarfBuzz looks up a
    /// directory of 16 or more records by binary search, so it may read
    /// another table than sofel's linear lookup. Neither subsetting nor
    /// shaping is compared (root ADR 0218).
    UnsortedTableDirectory,
    /// `warning:avar_segment_map_invalid`: an avar segment map lacks the
    /// -1, 0 or 1 map or is out of order; HarfBuzz's default position runs
    /// the default coordinates through it and may map 0 elsewhere, while
    /// sofel's default instance (the empty `Location`) does not use avar
    /// (root ADR 0227). A difference of shaping is allowed; subsetting is
    /// compared.
    InvalidAvarSegmentMap,
}

/// What to subset: HarfBuzz's flags, whether to pin every axis to its
/// default, the glyphs and the characters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SubsetRequest {
    /// `hb_subset_flags_t` (sofel's own flags are not set).
    pub flags: u32,
    /// `hb_subset_input_pin_all_axes_to_default`.
    pub pin_all_axes: bool,
    /// The glyph set.
    pub glyphs: Vec<u32>,
    /// The character set.
    pub unicodes: Vec<u32>,
}

impl SubsetRequest {
    /// The request of the `diff_subset` target: the first six bytes as in
    /// the `subset` target of `fuzz/` (`check_subset`), but with
    /// `PDF_REQUIRED_TABLES` never set; then the font.
    pub fn parse(data: &[u8]) -> Option<(SubsetRequest, &[u8])> {
        let (head, font) = data.split_first_chunk::<6>()?;
        let flags = u32::from(u16::from_be_bytes([head[0], head[1]]));
        let first = u32::from(u16::from_be_bytes([head[2], head[3]]));
        let count = u32::from(head[4] & 0x7F);
        let chars = u32::from(head[5]);
        let request = SubsetRequest {
            flags: flags & 0x7FFF,
            pin_all_axes: flags & 0x8000 != 0,
            glyphs: (first..=first.saturating_add(count)).collect(),
            unicodes: (0x20..=0x20 + chars).collect(),
        };
        Some((request, font))
    }

    /// The same request as sofel's subsetting input.
    pub fn input(&self, font: &Font<'_>) -> Input {
        let input = Input::new()
            .with_flags(Flags(self.flags))
            .map_set(SetKind::Glyphs, |s| {
                for &g in &self.glyphs {
                    s.add_range(g, g);
                }
            })
            .map_set(SetKind::Unicodes, |s| {
                for &u in &self.unicodes {
                    s.add_range(u, u);
                }
            });
        if self.pin_all_axes {
            input.with_all_axes_pinned_to_default(font).unwrap_or(input)
        } else {
            input
        }
    }
}

/// The font at index 0 of `data` when it opens and the validator reports
/// no `Error` for it.
fn valid_font(data: &[u8]) -> Option<Font<'_>> {
    let font = Font::new(data, 0).ok()?;
    (!has_validator_error(&font.sfnt())).then_some(font)
}

fn has_validator_error(sfnt: &Sfnt<'_>) -> bool {
    let mut error = false;
    validate::sfnt(sfnt, &mut |d| error |= d.severity == Severity::Error);
    error
}

/// HarfBuzz's `hb_subset_or_fail` of the font at index 0 of `data`: the
/// output, or `None` when it fails.
pub fn hb_subset(data: &[u8], request: &SubsetRequest) -> Option<Vec<u8>> {
    let len = c_uint::try_from(data.len()).ok()?;
    let num_glyphs = c_uint::try_from(request.glyphs.len()).ok()?;
    let num_unicodes = c_uint::try_from(request.unicodes.len()).ok()?;
    // SAFETY: the pointers are valid for the lengths given; the shim
    // copies nothing out of them after it returns.
    let blob = unsafe {
        ffi::fhb_subset(
            data.as_ptr(),
            len,
            request.flags,
            c_int::from(request.pin_all_axes),
            request.glyphs.as_ptr(),
            num_glyphs,
            request.unicodes.as_ptr(),
            num_unicodes,
        )
    };
    if blob.is_null() {
        return None;
    }
    let mut n: c_uint = 0;
    // SAFETY: `blob` is a live blob from `fhb_subset`; its data is valid
    // for `n` bytes until it is destroyed, after the copy.
    let out = unsafe {
        let p = ffi::fhb_blob_data(blob, &mut n);
        let out = if p.is_null() || n == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(p, n as usize).to_vec()
        };
        ffi::fhb_blob_destroy(blob);
        out
    };
    Some(out)
}

/// Root ADR 0205 I1 and I2: sofel's `subset` against HarfBuzz's
/// `hb_subset_or_fail` on the font at index 0 of `data`.
pub fn compare_subset(data: &[u8], request: &SubsetRequest) -> Result<Compared, Mismatch> {
    let Some(font) = valid_font(data) else {
        return Ok(Compared::Skipped);
    };
    if matches!(
        allowed_source_difference(&font),
        Some(
            Allowed::GvarGlyphCountBelowNumGlyphs
                | Allowed::NullLigatureOffset
                | Allowed::OddSegCountX2
                | Allowed::UnsortedTableDirectory
        )
    ) {
        return Ok(Compared::Skipped);
    }
    let ours = sofel_subset::subset(&font, &request.input(&font));
    let theirs = hb_subset(data, request);
    compare_subset_results(&font, request, &ours, theirs.as_deref())
}

/// The part of [`compare_subset`] that compares the two results of
/// subsetting `source` with `request`.
pub fn compare_subset_results(
    source: &Font<'_>,
    request: &SubsetRequest,
    ours: &Result<Vec<u8>, SubsetError>,
    theirs: Option<&[u8]>,
) -> Result<Compared, Mismatch> {
    let mismatch = match (ours, theirs) {
        (Err(_), None) => return Ok(Compared::Same),
        (Ok(a), Some(b)) if a.as_slice() == b => return Ok(Compared::Same),
        (Ok(a), Some(b)) => match allowed_subset_difference(source, request, a, b) {
            Some(_) => return Ok(Compared::Skipped),
            None => Mismatch(format!(
                "the outputs differ ({} and {} bytes) in {}",
                a.len(),
                b.len(),
                differing_tables(a, b)
            )),
        },
        // Root ADR 0022: sofel's output has no validator Error, so it
        // fails where HarfBuzz's output has one.
        (Err(_), Some(b)) if output_has_error(b) => return Ok(Compared::Skipped),
        (Err(e), Some(b)) => Mismatch(format!(
            "sofel fails ({e}), HarfBuzz gives {} bytes",
            b.len()
        )),
        (Ok(a), None) => Mismatch(format!("sofel gives {} bytes, HarfBuzz fails", a.len())),
    };
    // Root ADR 0221: a source with one of its Warnings.
    match allowed_source_difference(source) {
        Some(Allowed::WarnedVariationReference) => Ok(Compared::Skipped),
        _ => Err(mismatch),
    }
}

/// Whether `kind` is one of the `Warning` kinds of a variation reference
/// that root ADR 0221 and root ADR 0225 add, or the
/// `varc_coverage_not_sorted` of root ADR 0231.
fn is_warned_variation_reference(kind: &Kind) -> bool {
    matches!(
        kind,
        Kind::MissingVariationRow { .. }
            | Kind::VariationIndexWithoutStore { .. }
            | Kind::SparseRegionIndexOutOfRange { .. }
            | Kind::VarcIndexFirstOffsetNotOne { .. }
            | Kind::VarcIndexOffsetsNotSorted { .. }
            | Kind::VarcCoverageExceedsRecords { .. }
            | Kind::VarcCoverageNotSorted { .. }
            | Kind::VarcStoreOutOfBounds { .. }
            | Kind::VarcDataSetUnknownFormat { .. }
    )
}

fn output_has_error(out: &[u8]) -> bool {
    Sfnt::new(out).map_or(true, |s| has_validator_error(&s))
}

/// The tags of the tables that are in one output only or differ.
fn differing_tables(a: &[u8], b: &[u8]) -> String {
    let (Ok(a), Ok(b)) = (Sfnt::new(a), Sfnt::new(b)) else {
        return "the table directory".to_string();
    };
    let tags: Vec<String> = table_differences(&a, &b)
        .iter()
        .map(|t| t.to_string())
        .collect();
    if tags.is_empty() {
        "the table directory".to_string()
    } else {
        tags.join(", ")
    }
}

fn table_differences(a: &Sfnt<'_>, b: &Sfnt<'_>) -> Vec<Tag> {
    let mut tags: Vec<Tag> = a.records().chain(b.records()).map(|r| r.tag).collect();
    tags.sort();
    tags.dedup();
    tags.into_iter()
        .filter(|&t| a.table(t) != b.table(t))
        .collect()
}

/// The allowed difference that two successful outputs fall under.
pub fn allowed_subset_difference(
    source: &Font<'_>,
    request: &SubsetRequest,
    ours: &[u8],
    theirs: &[u8],
) -> Option<Allowed> {
    let (Ok(a), Ok(b)) = (Sfnt::new(ours), Sfnt::new(theirs)) else {
        return None;
    };
    let gdef = Tag::new(b"GDEF");
    let gpos = Tag::new(b"GPOS");
    let differs = table_differences(&a, &b);
    (request.pin_all_axes
        && source.sfnt().table(gdef).is_some()
        && !differs.is_empty()
        && differs.iter().all(|&t| t == gdef || t == gpos))
    .then_some(Allowed::VarstoreEncodingOrder)
}

/// The allowed difference that the source font falls under by a
/// validator `Warning` (the `warning:` reasons), whatever the results:
/// root ADR 0218's, which skips subsetting and shaping, first; then
/// root ADR 0229's, which skips subsetting and a difference of shaping
/// (the order root ADR 0230 decides); then root ADR 0222's and ADR
/// 0224's, which skip subsetting, before root ADR 0221's, which skips a
/// difference of subsetting or shaping, before root ADR 0228's and ADR
/// 0227's, which skip a difference of shaping.
pub fn allowed_source_difference(source: &Font<'_>) -> Option<Allowed> {
    let sfnt = source.sfnt();
    let mut kinds = Vec::new();
    let mut unsorted_directory = false;
    validate::sfnt(&sfnt, &mut |d| {
        if d.severity == Severity::Warning {
            unsorted_directory |= d.table == validate::DIRECTORY
                && matches!(
                    d.kind,
                    Kind::RecordsNotSorted { .. } | Kind::DuplicateTable { .. }
                );
            kinds.push(d.kind);
        }
    });
    // Root ADR 0218: HarfBuzz looks up 16 or more records by binary search.
    if unsorted_directory && sfnt.num_tables() >= 16 {
        return Some(Allowed::UnsortedTableDirectory);
    }
    if kinds.iter().any(|k| matches!(k, Kind::SegCountOdd { .. })) {
        return Some(Allowed::OddSegCountX2);
    }
    if kinds
        .iter()
        .any(|k| matches!(k, Kind::GvarGlyphCountBelowNumGlyphs { .. }))
    {
        return Some(Allowed::GvarGlyphCountBelowNumGlyphs);
    }
    if kinds.iter().any(|k| matches!(k, Kind::NullLigatureOffset)) {
        return Some(Allowed::NullLigatureOffset);
    }
    if kinds.iter().any(is_warned_variation_reference) {
        return Some(Allowed::WarnedVariationReference);
    }
    if kinds
        .iter()
        .any(|k| matches!(k, Kind::AatLookupNotSorted { .. }))
    {
        return Some(Allowed::UnsortedAatLookup);
    }
    kinds
        .iter()
        .any(|k| matches!(k, Kind::AvarSegmentMapInvalid { .. }))
        .then_some(Allowed::InvalidAvarSegmentMap)
}

/// A shaped glyph: its id, its cluster and its four positions.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Glyph {
    /// The glyph id.
    pub glyph: u32,
    /// The cluster.
    pub cluster: u32,
    /// The x advance.
    pub x_advance: i32,
    /// The y advance.
    pub y_advance: i32,
    /// The x offset.
    pub x_offset: i32,
    /// The y offset.
    pub y_offset: i32,
}

/// HarfBuzz's `hb_shape` of UTF-8 `text` with the font at index 0 of
/// `data`, as `fuzz-hb/c/shim.c` runs it; `None` when HarfBuzz cannot
/// take the font's bytes.
pub fn hb_shape(data: &[u8], text: &[u8]) -> Option<Vec<Glyph>> {
    let len = c_uint::try_from(data.len()).ok()?;
    let text_len = c_uint::try_from(text.len()).ok()?;
    let mut cap = text.len().saturating_mul(2).max(16);
    loop {
        let mut glyphs: Vec<c_uint> = vec![0; cap];
        let mut clusters: Vec<c_uint> = vec![0; cap];
        let mut positions: Vec<c_int> = vec![0; cap.checked_mul(4)?];
        // SAFETY: the inputs are valid for their lengths, and the outputs
        // hold `cap` glyphs (four positions each).
        let n = unsafe {
            ffi::fhb_shape(
                data.as_ptr(),
                len,
                text.as_ptr(),
                text_len,
                glyphs.as_mut_ptr(),
                clusters.as_mut_ptr(),
                positions.as_mut_ptr(),
                c_uint::try_from(cap).ok()?,
            )
        };
        let n = usize::try_from(n).ok()?;
        if n <= cap {
            return Some(
                glyphs
                    .iter()
                    .zip(&clusters)
                    .zip(positions.as_chunks::<4>().0)
                    .take(n)
                    .map(
                        |((&glyph, &cluster), &[x_advance, y_advance, x_offset, y_offset])| Glyph {
                            glyph,
                            cluster,
                            x_advance,
                            y_advance,
                            x_offset,
                            y_offset,
                        },
                    )
                    .collect(),
            );
        }
        cap = n;
    }
}

/// sofel's shaping of UTF-8 `text` with `font`, as HarfBuzz's in
/// [`hb_shape`]: the default instance, unscaled, the guessed segment
/// properties without a language, and no features.
pub fn shape_with_sofel(font: &Font<'_>, text: &[u8]) -> Vec<Glyph> {
    use sofel_shape::{Scale, SegmentProperties, ShapePlan, UnicodeBuffer};
    let location = sofel_font::var::Location::default_ref();
    let instance = font.instance(location);
    let mut buffer = UnicodeBuffer::new();
    buffer.push_utf8(text, 0, None);
    let props = SegmentProperties::default().guess(&buffer, None);
    let plan = ShapePlan::new(instance, props, &[]);
    let boxes = sofel_outline::HbExtents::new(instance);
    let shaped =
        sofel_shape::shape_with_extents(instance, &Scale::unscaled(font), &plan, buffer, &|g| {
            boxes.glyph_extents(g)
        });
    shaped
        .glyph_infos()
        .iter()
        .zip(shaped.glyph_positions())
        .map(|(i, p)| Glyph {
            glyph: i.glyph,
            cluster: i.cluster,
            x_advance: p.x_advance,
            y_advance: p.y_advance,
            x_offset: p.x_offset,
            y_offset: p.y_offset,
        })
        .collect()
}

/// Root ADR 0205 I3: sofel's shaping against HarfBuzz's `hb_shape` of
/// UTF-8 `text` with the font at index 0 of `data`.
pub fn compare_shape(data: &[u8], text: &[u8]) -> Result<Compared, Mismatch> {
    let Some(font) = valid_font(data) else {
        return Ok(Compared::Skipped);
    };
    // Root ADR 0218: HarfBuzz may read other tables than sofel.
    if allowed_source_difference(&font) == Some(Allowed::UnsortedTableDirectory) {
        return Ok(Compared::Skipped);
    }
    let Some(theirs) = hb_shape(data, text) else {
        return Err(Mismatch("HarfBuzz does not take the font".to_string()));
    };
    compare_shape_results(&font, &shape_with_sofel(&font, text), &theirs)
}

/// The part of [`compare_shape`] that compares the two glyph runs of
/// shaping with `source`: [`compare_shaped`], and a difference skipped
/// when [`allowed_source_difference`] allows it (root ADR 0221, ADR
/// 0227, ADR 0228 and ADR 0229).
pub fn compare_shape_results(
    source: &Font<'_>,
    ours: &[Glyph],
    theirs: &[Glyph],
) -> Result<Compared, Mismatch> {
    match compare_shaped(ours, theirs) {
        Err(_)
            if matches!(
                allowed_source_difference(source),
                Some(
                    Allowed::WarnedVariationReference
                        | Allowed::OddSegCountX2
                        | Allowed::UnsortedAatLookup
                        | Allowed::InvalidAvarSegmentMap
                )
            ) =>
        {
            Ok(Compared::Skipped)
        }
        result => result,
    }
}

/// The part of [`compare_shape_results`] that compares the two glyph
/// runs; it allows no difference.
pub fn compare_shaped(ours: &[Glyph], theirs: &[Glyph]) -> Result<Compared, Mismatch> {
    if ours == theirs {
        return Ok(Compared::Same);
    }
    let at = ours
        .iter()
        .zip(theirs)
        .position(|(a, b)| a != b)
        .unwrap_or(ours.len().min(theirs.len()));
    Err(Mismatch(format!(
        "{} and {} glyphs, first difference at {at}: sofel {:?}, HarfBuzz {:?}",
        ours.len(),
        theirs.len(),
        ours.get(at),
        theirs.get(at)
    )))
}

/// The `diff_subset` target: panics on a [`Mismatch`].
pub fn check_diff_subset(data: &[u8]) {
    let Some((request, font)) = SubsetRequest::parse(data) else {
        return;
    };
    if let Err(Mismatch(m)) = compare_subset(font, &request) {
        panic!("subsetting differs from HarfBuzz: {m} ({request:?})");
    }
}

/// The input of the `diff_shape` target: the first two bytes give the
/// length of the font (big-endian) and the third is skipped, as in the
/// `shape` target of `fuzz/` (`check_shape`); then the font, then the
/// UTF-8 text up to a 0 byte. What follows the 0 byte is not read.
pub fn parse_shape(input: &[u8]) -> Option<(&[u8], &[u8])> {
    let (&[a, b, _], rest) = input.split_first_chunk::<3>()?;
    let n = usize::from(u16::from_be_bytes([a, b])).min(rest.len());
    let (font, rest) = rest.split_at(n);
    let text = rest.split(|&c| c == 0).next().unwrap_or(rest);
    Some((font, text))
}

/// The `diff_shape` target: panics on a [`Mismatch`].
pub fn check_diff_shape(input: &[u8]) {
    let Some((font, text)) = parse_shape(input) else {
        return;
    };
    if let Err(Mismatch(m)) = compare_shape(font, text) {
        panic!(
            "shaping differs from HarfBuzz: {m} (text {:?})",
            String::from_utf8_lossy(text)
        );
    }
}
