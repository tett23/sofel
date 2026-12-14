//! Structural damage found while validating a layout table (ADR 0059).
//!
//! This adapter preserves every existing validator diagnostic and adds a
//! marker when a referenced branch could not be inspected. It does not
//! allocate or deduplicate: callers count distinct `(table, source)`
//! locations after collecting the events for one face.

use crate::be::{self, to_u32, to_usize};
use crate::item_variation::ItemVariationStore;
use crate::layout::walk::{Walker, one_feature, one_script};
use crate::layout::{Feature, LayoutTable, Lookup, Script, uint};
use crate::{Diagnostic, Kind, ReadError, Tag, gdef, gpos, gsub};

const EXTRA_LIMIT: usize = 1000;

/// An original layout diagnostic or a limit on the completed walk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DamageEvent {
    /// The same diagnostic emitted by the existing table validator.
    Diagnostic(Diagnostic),
    /// A reference at `source` could not be followed far enough to check
    /// its descendants. `reason` is the original diagnostic kind.
    Unchecked {
        /// The layout table containing the reference.
        table: Tag,
        /// Byte position of the reference field in the table.
        source: u32,
        /// Why the descendants could not be checked.
        reason: Kind,
    },
    /// The table walk reached its operation or diagnostic limit.
    WorkLimit {
        /// The layout table whose walk stopped.
        table: Tag,
    },
}

/// Validates one GSUB, GPOS, or GDEF table and reports its structural
/// damage. A caller using this function should not also call the
/// corresponding `validate` function for the same table: the
/// [`DamageEvent::Diagnostic`] events already contain those diagnostics.
///
/// Unsupported tags emit no events. `mark_sets` is passed to GSUB and
/// GPOS exactly as in their ordinary validators.
pub fn inspect_damage(
    tag: Tag,
    data: &[u8],
    mark_sets: Option<u16>,
    report: &mut dyn FnMut(DamageEvent),
) {
    inspect_damage_with_glyphs(tag, data, mark_sets, None, report);
}

/// Validates one GSUB, GPOS, or GDEF table as [`inspect_damage`] does,
/// and checks its glyph ids against `glyphs`, the glyph count, as the
/// `validate_with_glyphs` functions do (ADR 0191; unchecked when `None`).
pub fn inspect_damage_with_glyphs(
    tag: Tag,
    data: &[u8],
    mark_sets: Option<u16>,
    glyphs: Option<u32>,
    report: &mut dyn FnMut(DamageEvent),
) {
    inspect_damage_with_store(tag, data, mark_sets, glyphs, None, report);
}

/// Validates one table as [`inspect_damage_with_glyphs`] does, and for
/// GPOS the rows of its VariationIndex tables against `store`, GDEF's
/// ItemVariationStore, as `validate::sfnt` does (root ADR 0221).
pub(crate) fn inspect_damage_with_store<'d>(
    tag: Tag,
    data: &'d [u8],
    mark_sets: Option<u16>,
    glyphs: Option<u32>,
    store: Option<ItemVariationStore<'d>>,
    report: &mut dyn FnMut(DamageEvent),
) {
    let mut forward = |diagnostic: Diagnostic| forward(diagnostic, report);
    if tag == gsub::TAG {
        gsub::validate_with_glyphs(data, mark_sets, glyphs, &mut forward);
    } else if tag == gpos::TAG {
        gpos::validate_with_store(data, mark_sets, glyphs, store, &mut forward);
    } else if tag == gdef::TAG {
        gdef::validate_with_glyphs(data, glyphs, &mut forward);
    }
    if tag == gsub::TAG || tag == gpos::TAG {
        scan_partial_lists(tag, data, mark_sets, glyphs, store, report);
    }
}

pub(crate) fn forward(diagnostic: Diagnostic, report: &mut dyn FnMut(DamageEvent)) {
    let kind = diagnostic.kind;
    let source = diagnostic.offset;
    report(DamageEvent::Diagnostic(diagnostic));
    match kind {
        Kind::OffsetOutOfBounds { .. }
        | Kind::Truncated { .. }
        | Kind::UnknownFormat { .. }
        | Kind::UnknownConditionFormat { .. }
        | Kind::UnknownVersion { .. } => {
            report(DamageEvent::Unchecked {
                table: diagnostic.table,
                source,
                reason: kind,
            });
        }
        Kind::WorkLimitExceeded => report(DamageEvent::WorkLimit {
            table: diagnostic.table,
        }),
        _ => {}
    }
}

#[derive(Clone, Copy)]
enum PartialList {
    Scripts,
    Features,
    Lookups { wide: bool },
}

impl PartialList {
    fn size(self) -> usize {
        match self {
            Self::Scripts | Self::Features => 6,
            Self::Lookups { wide: true } => 4,
            Self::Lookups { wide: false } => 2,
        }
    }

    fn field(self) -> usize {
        match self {
            Self::Scripts | Self::Features => 4,
            Self::Lookups { .. } => 0,
        }
    }

    fn child(self, data: &[u8]) -> Result<(), ReadError> {
        match self {
            Self::Scripts => Script::new(data).map(|_| ()),
            Self::Features => Feature::new(data).map(|_| ()),
            Self::Lookups { .. } => Lookup::new(data).map(|_| ()),
        }
    }
}

fn scan_partial_lists<'d>(
    tag: Tag,
    data: &'d [u8],
    mark_sets: Option<u16>,
    glyphs: Option<u32>,
    store: Option<ItemVariationStore<'d>>,
    report: &mut dyn FnMut(DamageEvent),
) {
    let Ok(header) = LayoutTable::new(data) else {
        return;
    };
    for (offset, kind) in [
        (header.script_list_offset(), PartialList::Scripts),
        (header.feature_list_offset(), PartialList::Features),
        (
            header.lookup_list_offset(),
            PartialList::Lookups {
                wide: header.has_wide_lookup_list(),
            },
        ),
    ] {
        if offset != 0 {
            let counts = (mark_sets, glyphs, store);
            scan_partial_list(tag, data, to_usize(offset), kind, counts, report);
        }
    }
}

/// The mark set count, the glyph count and GDEF's ItemVariationStore.
type Counts<'d> = (Option<u16>, Option<u32>, Option<ItemVariationStore<'d>>);

fn scan_partial_list<'d>(
    tag: Tag,
    data: &'d [u8],
    at: usize,
    kind: PartialList,
    (mark_sets, glyphs, store): Counts<'d>,
    report: &mut dyn FnMut(DamageEvent),
) {
    let Some(count) = be::u16_at(data, at).map(usize::from) else {
        return;
    };
    let first = at.saturating_add(2);
    let width = kind.size();
    let needed = first.saturating_add(count.saturating_mul(width));
    if needed <= data.len() {
        return;
    }
    let readable = data
        .len()
        .saturating_sub(first)
        .checked_div(width)
        .unwrap_or(0);
    let scanned = readable.min(count).min(EXTRA_LIMIT);
    for i in 0..scanned {
        let field = first
            .saturating_add(i.saturating_mul(width))
            .saturating_add(kind.field());
        let value_width = if matches!(kind, PartialList::Lookups { wide: true }) {
            4
        } else {
            2
        };
        let Some(offset) = uint(data, field, value_width) else {
            continue;
        };
        if offset == 0 {
            continue;
        }
        let child_at = at.saturating_add(to_usize(offset));
        let result = data
            .get(child_at..)
            .ok_or(ReadError::OutOfBounds)
            .and_then(|tail| kind.child(tail));
        if let Err(error) = result {
            let problem = match error {
                ReadError::Truncated { needed, .. } => Kind::OffsetOutOfBounds {
                    offset: to_u32(child_at),
                    length: to_u32(needed),
                    available: to_u32(data.len()),
                },
                ReadError::UnknownFormat(found) => Kind::UnknownFormat {
                    found: u32::from(found),
                },
                ReadError::UnknownVersion(found) => Kind::UnknownVersion { found },
                _ => Kind::OffsetOutOfBounds {
                    offset: to_u32(child_at),
                    length: 0,
                    available: to_u32(data.len()),
                },
            };
            forward(Diagnostic::new(tag, to_u32(field), problem), report);
        } else if let Some(tail) = data.get(child_at..) {
            let mut child_report = |diagnostic| forward(diagnostic, report);
            match kind {
                PartialList::Scripts => {
                    if let Ok(script) = Script::new(tail) {
                        let mut walker = Walker::new(tag, data, &mut child_report);
                        one_script(&mut walker, child_at, &script, usize::MAX);
                    }
                }
                PartialList::Features => {
                    if let Ok(feature) = Feature::new(tail) {
                        let mut walker = Walker::new(tag, data, &mut child_report);
                        one_feature(&mut walker, child_at, &feature);
                    }
                }
                PartialList::Lookups { .. } => {
                    if let Ok(lookup) = Lookup::new(tail) {
                        if tag == gsub::TAG {
                            gsub::inspect_partial_lookup(
                                data,
                                child_at,
                                &lookup,
                                mark_sets,
                                glyphs,
                                &mut child_report,
                            );
                        } else {
                            gpos::inspect_partial_lookup(
                                data,
                                child_at,
                                &lookup,
                                mark_sets,
                                glyphs,
                                store,
                                &mut child_report,
                            );
                        }
                    }
                }
            }
        }
    }
    let unreadable = first.saturating_add(scanned.saturating_mul(width));
    let source = unreadable.saturating_add(kind.field());
    let source = if source < data.len() { source } else { at };
    report(DamageEvent::Unchecked {
        table: tag,
        source: to_u32(source),
        reason: Kind::Truncated {
            needed: to_u32(needed),
            available: to_u32(data.len()),
        },
    });
    if readable > EXTRA_LIMIT {
        forward(Diagnostic::new(tag, 0, Kind::WorkLimitExceeded), report);
    }
}
