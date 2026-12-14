//! Whole-font validation across sfnt, collections, and legacy formats, plus
//! structural layout damage summaries (ADR 0059, ADR 0065, ADR 0096, ADR 0157).
//! The diagnostics of a result are sorted by kind name first (ADR 0232).

use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::ToString;
use alloc::vec::Vec;
use core::cmp::Ordering;

use sofel_bitmapfont::BdfFont;
use sofel_bitmapfont::noalloc::Problem as BitmapProblem;
use sofel_bitmapfont::pcf::PcfFont;
use sofel_bitmapfont::winfnt::WinFont;
use sofel_pfr::PfrFace;
use sofel_read::layout::damage::DamageEvent;
use sofel_read::sfnt::{FontFile, Sfnt};
use sofel_read::{
    Diagnostic, Kind, ReadError, Severity, Tag, cff, cmap, gdef, gpos, gsub, validate,
};
use sofel_type1::noalloc::Problem as Type1Problem;
use sofel_type1::{cid, source, type42};

/// A BDF or PCF validator (ADR 0096).
type BitmapValidator = fn(&[u8], &mut dyn FnMut(BitmapProblem));
/// A PFA or PFB validator, with its output limit (ADR 0096).
type Type1Validator = fn(&[u8], usize, &mut dyn FnMut(Type1Problem));

/// The largest decoded Type 1, CID and Type 42 data the validators accept.
const MAX_OUTPUT: usize = 67_108_864;

/// One face's GDEF, GSUB and GPOS structural damage summary.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LayoutDamageSummary {
    /// Distinct `(table, offset)` pairs with layout warnings or errors and their reasons.
    pub locations: BTreeMap<(Tag, u32), Vec<Kind>>,
    /// Distinct `(table, source_offset)` pairs where traversal stopped early.
    pub unchecked: BTreeMap<(Tag, u32), Vec<Kind>>,
    /// Layout tables that reached the walk budget.
    pub limits: BTreeSet<Tag>,
}

impl LayoutDamageSummary {
    /// Returns `true` when neither `unchecked` nor `limits` is populated.
    pub fn complete(&self) -> bool {
        self.unchecked.is_empty() && self.limits.is_empty()
    }

    /// Returns the number of distinct damaged locations recorded.
    pub fn damage_count(&self) -> usize {
        self.locations.len()
    }

    fn record(&mut self, d: Diagnostic) {
        if is_layout_table(d.table)
            && !matches!(
                d.kind,
                Kind::LayoutTableDiscarded { .. } | Kind::WorkLimitExceeded
            )
        {
            let reasons = self.locations.entry((d.table, d.offset)).or_default();
            if !reasons.contains(&d.kind) {
                reasons.push(d.kind);
            }
        }
    }

    fn extra(&mut self, event: DamageEvent) {
        match event {
            DamageEvent::Unchecked {
                table,
                source,
                reason,
            } => {
                let reasons = self.unchecked.entry((table, source)).or_default();
                if !reasons.contains(&reason) {
                    reasons.push(reason);
                }
            }
            DamageEvent::WorkLimit { table } => {
                self.limits.insert(table);
            }
            DamageEvent::Diagnostic(_) => {}
        }
    }
}

/// A validation diagnostic paired with an optional 0-based collection face index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontDiagnostic {
    /// 0-based face index inside a collection, dfont, or multi-face container; `None` for single faces or file/header diagnostics.
    pub font: Option<u32>,
    /// The underlying table or container diagnostic.
    pub diagnostic: Diagnostic,
}

/// One face's layout damage summary paired with its collection face index when inside a collection or dfont.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceLayoutDamage {
    /// 0-based face index inside a collection or dfont; `None` for a single sfnt or Type 42 face.
    pub font: Option<u32>,
    /// Layout structural damage summary for that face.
    pub summary: LayoutDamageSummary,
}

/// Validation result for one font file.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileValidation {
    /// Diagnostics in the order of [`diagnostic_order`] (ADR 0232).
    pub diagnostics: Vec<FontDiagnostic>,
    /// Layout damage summaries for faces that have GDEF, GSUB, or GPOS tables.
    pub layout_damage: Vec<FaceLayoutDamage>,
    /// Total layout damage across `layout_damage` when validated as a collection or dfont with at least one layout summary.
    pub total_layout_damage: Option<CollectionLayoutDamage>,
}

/// Aggregated layout damage across faces of a TTC, OTC, or dfont container.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CollectionLayoutDamage {
    /// Number of faces in the collection or dfont that had layout tables.
    pub face_count: usize,
    /// Sum of `damage_count()` across those faces.
    pub damage_count: usize,
    /// `true` when every summarized face in the collection completed layout traversal.
    pub complete: bool,
}

impl FileValidation {
    /// Returns `true` when at least one diagnostic has [`Severity::Error`].
    pub fn has_errors(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|d| d.diagnostic.severity == Severity::Error)
    }

    /// Returns the number of [`Severity::Error`] diagnostics.
    pub fn error_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.diagnostic.severity == Severity::Error)
            .count()
    }

    /// Returns the number of [`Severity::Warning`] diagnostics.
    pub fn warning_count(&self) -> usize {
        self.diagnostics
            .iter()
            .filter(|d| d.diagnostic.severity == Severity::Warning)
            .count()
    }
}

fn is_layout_table(tag: Tag) -> bool {
    tag == gdef::TAG || tag == gsub::TAG || tag == gpos::TAG
}

/// Validates a single sfnt face and returns its diagnostics and layout damage summary if layout tables exist.
pub fn validate_sfnt(sfnt: &Sfnt<'_>) -> (Vec<Diagnostic>, Option<LayoutDamageSummary>) {
    let has_layout = [gdef::TAG, gsub::TAG, gpos::TAG]
        .iter()
        .any(|&tag| sfnt.table(tag).is_some());
    let mut diagnostics = Vec::new();
    let mut summary = LayoutDamageSummary::default();
    validate::sfnt_with_layout_damage(sfnt, &mut |d| diagnostics.push(d), &mut |event| {
        summary.extra(event)
    });
    if has_layout {
        for &d in &diagnostics {
            summary.record(d);
        }
        (diagnostics, Some(summary))
    } else {
        (diagnostics, None)
    }
}

/// Orders two diagnostics by kind name ([`Kind::id`]), font index (`None`
/// first), table tag, offset, message ([`Kind`]'s `Display`), and the rest
/// of the kind (its `Debug`) (ADR 0232). Severity is not a key.
pub fn diagnostic_order(a: &FontDiagnostic, b: &FontDiagnostic) -> Ordering {
    let (x, y) = (&a.diagnostic, &b.diagnostic);
    x.kind
        .id()
        .cmp(y.kind.id())
        .then_with(|| a.font.cmp(&b.font))
        .then_with(|| x.table.cmp(&y.table))
        .then_with(|| x.offset.cmp(&y.offset))
        .then_with(|| x.kind.to_string().cmp(&y.kind.to_string()))
        .then_with(|| format!("{:?}", x.kind).cmp(&format!("{:?}", y.kind)))
}

/// Sorts `diagnostics` by [`diagnostic_order`] (ADR 0232). The result does
/// not depend on the order the diagnostics are in before.
pub fn sort_diagnostics(diagnostics: &mut [FontDiagnostic]) {
    diagnostics.sort_by(diagnostic_order);
}

/// Validates already-unwrapped font file bytes across all supported formats.
/// The diagnostics are sorted by [`sort_diagnostics`] (ADR 0232).
pub fn validate_unwrapped(bytes: &[u8]) -> FileValidation {
    let mut out = collect_unwrapped(bytes);
    sort_diagnostics(&mut out.diagnostics);
    out
}

/// The diagnostics of [`validate_unwrapped`] in the order the validators find them.
fn collect_unwrapped(bytes: &[u8]) -> FileValidation {
    let mut out = FileValidation::default();
    let container = |tag: &[u8; 4], offset: usize, reason: &'static str| Diagnostic {
        table: Tag::new(tag),
        offset: u32::try_from(offset).unwrap_or(u32::MAX),
        severity: Severity::Error,
        kind: Kind::InvalidFontContainer { reason },
    };

    if WinFont::is_win_font(bytes) {
        let tag = if bytes.starts_with(b"MZ") {
            b"FON "
        } else {
            b"FNT "
        };
        WinFont::validate(bytes, &mut |p| {
            out.diagnostics.push(FontDiagnostic {
                font: p.face,
                diagnostic: container(tag, p.offset, p.reason),
            });
        });
        return out;
    }

    let bitmap_validator: Option<(&[u8; 4], BitmapValidator)> = if BdfFont::is_bdf(bytes) {
        Some((b"BDF ", BdfFont::validate))
    } else if PcfFont::is_pcf(bytes) {
        Some((b"PCF ", PcfFont::validate))
    } else {
        None
    };
    if let Some((tag, validator)) = bitmap_validator {
        validator(bytes, &mut |p| {
            out.diagnostics.push(FontDiagnostic {
                font: None,
                diagnostic: container(tag, p.offset, p.reason),
            });
        });
        return out;
    }

    let pfa = crate::Type1Source::has_text_header(bytes);
    if pfa || bytes.first() == Some(&0x80) {
        let (tag, validator): (&[u8; 4], Type1Validator) = if pfa {
            (b"PFA ", source::validate_pfa)
        } else {
            (b"PFB ", source::validate_pfb)
        };
        validator(bytes, MAX_OUTPUT, &mut |p| {
            out.diagnostics.push(FontDiagnostic {
                font: None,
                diagnostic: container(tag, p.offset, p.reason),
            });
        });
        return out;
    }

    if bytes.first() == Some(&1) {
        cff::validate_bare(bytes, &mut |diagnostic| {
            out.diagnostics.push(FontDiagnostic {
                font: None,
                diagnostic,
            });
        });
        return out;
    }

    if bytes.starts_with(b"%!PS-TrueTypeFont") {
        let mut wrapper_ok = true;
        type42::validate(bytes, MAX_OUTPUT, &mut |p| {
            wrapper_ok = false;
            out.diagnostics.push(FontDiagnostic {
                font: None,
                diagnostic: container(b"T42 ", p.offset, p.reason),
            });
        });
        // The sfnt inside is validated like any sfnt; joining it is the
        // caller's allocation, not the validator's.
        if wrapper_ok && let Ok(parsed) = type42::Type42Source::parse(bytes, MAX_OUTPUT) {
            match Sfnt::new(parsed.sfnt()) {
                Ok(sfnt) => push_single_sfnt(&sfnt, &mut out),
                Err(error) => out.diagnostics.push(FontDiagnostic {
                    font: None,
                    diagnostic: file_diagnostic(error),
                }),
            }
        }
        return out;
    }

    if bytes.starts_with(b"PFR0") {
        let pfr_diag = |offset| Diagnostic {
            table: Tag::new(b"PFR "),
            offset: u32::try_from(offset).unwrap_or(u32::MAX),
            severity: Severity::Error,
            kind: Kind::InvalidFontContainer {
                reason: "invalid PFR resource",
            },
        };
        let count = match PfrFace::read_positioned(bytes, 0) {
            Ok(face) => u32::from(face.face_count()),
            Err((_, offset)) => {
                out.diagnostics.push(FontDiagnostic {
                    font: None,
                    diagnostic: pfr_diag(offset),
                });
                return out;
            }
        };
        for index in 1..count {
            if let Err((_, offset)) = PfrFace::read_positioned(bytes, index) {
                out.diagnostics.push(FontDiagnostic {
                    font: Some(index),
                    diagnostic: pfr_diag(offset),
                });
            }
        }
        return out;
    }

    if bytes.starts_with(b"%!PS-Adobe-3.0 Resource-CIDFont") {
        cid::validate(bytes, MAX_OUTPUT, &mut |p| {
            out.diagnostics.push(FontDiagnostic {
                font: None,
                diagnostic: container(b"CID ", p.offset, p.reason),
            });
        });
        return out;
    }

    match FontFile::new(bytes) {
        Err(error) => out.diagnostics.push(FontDiagnostic {
            font: None,
            diagnostic: file_diagnostic(error),
        }),
        Ok(FontFile::Sfnt(s)) if cff::is_cef(&s) => {
            let mut report = |diagnostic| {
                out.diagnostics.push(FontDiagnostic {
                    font: None,
                    diagnostic,
                });
            };
            validate::directory(&s, &mut report);
            if let Some(data) = s.table(cff::TAG) {
                cff::validate_bare(data, &mut report);
            }
            if let Some(data) = s.table(cmap::TAG) {
                cmap::validate(data, None, &mut report);
            }
        }
        Ok(FontFile::Sfnt(s)) => push_single_sfnt(&s, &mut out),
        Ok(FontFile::Collection(c)) => {
            validate::collection(&c, &mut |diagnostic| {
                out.diagnostics.push(FontDiagnostic {
                    font: None,
                    diagnostic,
                });
            });
            validate_faces(
                (0..c.num_fonts()).filter_map(|i| c.font(i).ok().map(|s| (i, s))),
                &mut out,
            );
        }
        Ok(FontFile::Dfont(d)) => {
            validate_faces(
                (0..d.num_fonts()).filter_map(|i| d.font(i).ok().map(|s| (i, s))),
                &mut out,
            );
        }
    }

    out
}

fn push_single_sfnt(sfnt: &Sfnt<'_>, out: &mut FileValidation) {
    let (diagnostics, summary) = validate_sfnt(sfnt);
    for diagnostic in diagnostics {
        out.diagnostics.push(FontDiagnostic {
            font: None,
            diagnostic,
        });
    }
    if let Some(summary) = summary {
        out.layout_damage.push(FaceLayoutDamage {
            font: None,
            summary,
        });
    }
}

fn validate_faces<'a>(faces: impl Iterator<Item = (u32, Sfnt<'a>)>, out: &mut FileValidation) {
    for (i, face) in faces {
        let (diagnostics, summary) = validate_sfnt(&face);
        for diagnostic in diagnostics {
            out.diagnostics.push(FontDiagnostic {
                font: Some(i),
                diagnostic,
            });
        }
        if let Some(summary) = summary {
            out.layout_damage.push(FaceLayoutDamage {
                font: Some(i),
                summary,
            });
        }
    }
    if !out.layout_damage.is_empty() {
        let face_count = out.layout_damage.len();
        let damage_count = out.layout_damage.iter().fold(0usize, |acc, f| {
            acc.saturating_add(f.summary.damage_count())
        });
        let complete = out.layout_damage.iter().all(|f| f.summary.complete());
        out.total_layout_damage = Some(CollectionLayoutDamage {
            face_count,
            damage_count,
            complete,
        });
    }
}

/// A diagnostic for a file that is neither an sfnt nor a collection.
fn file_diagnostic(e: ReadError) -> Diagnostic {
    let kind = match e {
        ReadError::UnknownVersion(found) => Kind::UnknownVersion { found },
        ReadError::Truncated { needed, available } => Kind::Truncated {
            needed: u32::try_from(needed).unwrap_or(u32::MAX),
            available: u32::try_from(available).unwrap_or(u32::MAX),
        },
        ReadError::UnknownFormat(f) => Kind::UnknownFormat {
            found: u32::from(f),
        },
        ReadError::OutOfBounds | ReadError::InvalidValue => Kind::Truncated {
            needed: 0,
            available: 0,
        },
    };
    Diagnostic {
        table: validate::DIRECTORY,
        offset: 0,
        severity: kind.severity(),
        kind,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::vec;

    #[test]
    fn adr0059_i4_structural_warnings_count_as_damage() {
        let mut summary = LayoutDamageSummary::default();
        for kind in [
            Kind::ReservedBitsSet { found: 0x20 },
            Kind::LayoutTableDiscarded { table: gsub::TAG },
        ] {
            summary.record(Diagnostic {
                table: gsub::TAG,
                offset: 0,
                severity: kind.severity(),
                kind,
            });
        }
        assert_eq!(
            summary.locations.get(&(gsub::TAG, 0)),
            Some(&vec![Kind::ReservedBitsSet { found: 0x20 }])
        );
        assert_eq!(summary.damage_count(), 1);
        assert!(summary.complete());
    }

    #[test]
    fn adr0059_i4_damage_summary_deduplicates_locations_and_reasons() {
        let mut summary = LayoutDamageSummary::default();
        for kind in [
            Kind::UnknownFormat { found: 3 },
            Kind::UnknownFormat { found: 3 },
            Kind::OffsetOutOfBounds {
                offset: 50,
                length: 2,
                available: 10,
            },
        ] {
            summary.record(Diagnostic {
                table: gsub::TAG,
                offset: 4,
                severity: kind.severity(),
                kind,
            });
            summary.extra(DamageEvent::Unchecked {
                table: gsub::TAG,
                source: 4,
                reason: kind,
            });
        }
        summary.record(Diagnostic {
            table: gsub::TAG,
            offset: 0,
            severity: Severity::Error,
            kind: Kind::WorkLimitExceeded,
        });
        summary.extra(DamageEvent::WorkLimit { table: gsub::TAG });
        assert_eq!(summary.damage_count(), 1);
        assert_eq!(summary.locations.len(), 1);
        assert_eq!(
            summary.locations.get(&(gsub::TAG, 4)).map(Vec::len),
            Some(2)
        );
        assert_eq!(summary.unchecked.len(), 1);
        assert_eq!(
            summary.unchecked.get(&(gsub::TAG, 4)).map(Vec::len),
            Some(2)
        );
        assert_eq!(summary.limits.len(), 1);
        assert!(!summary.complete());
    }

    #[test]
    fn adr0157_i2_summary_complete_only_when_unchecked_and_limits_empty() {
        let mut summary = LayoutDamageSummary::default();
        assert!(summary.complete());
        assert_eq!(summary.damage_count(), 0);

        summary.record(Diagnostic {
            table: gpos::TAG,
            offset: 12,
            severity: Severity::Error,
            kind: Kind::UnknownFormat { found: 9 },
        });
        summary.record(Diagnostic {
            table: gpos::TAG,
            offset: 12,
            severity: Severity::Error,
            kind: Kind::UnknownFormat { found: 9 },
        });
        assert!(summary.complete());
        assert_eq!(summary.damage_count(), 1);

        summary.extra(DamageEvent::Unchecked {
            table: gpos::TAG,
            source: 12,
            reason: Kind::UnknownFormat { found: 9 },
        });
        assert!(!summary.complete());

        let mut limit_only = LayoutDamageSummary::default();
        limit_only.extra(DamageEvent::WorkLimit { table: gpos::TAG });
        assert!(!limit_only.complete());
        assert_eq!(limit_only.damage_count(), 0);
    }
}
