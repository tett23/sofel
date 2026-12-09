//! AFM pair metrics used by Type 1 faces (sofel ADR 0065).

use alloc::vec::Vec;

pub use crate::noalloc::afm::{AfmError, TrackKern, validate};
use crate::noalloc::afm::{Pair, scan};

/// Parsed AFM pair metrics and track kerning, borrowing glyph names from
/// the input.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Afm<'a> {
    pairs: Vec<Pair<'a>>,
    tracks: Vec<TrackKern>,
}

impl<'a> Afm<'a> {
    /// Parse an AFM file with checked pair counts and a required end marker.
    /// A malformed `TrackKern` section fails the whole file, as in FreeType
    /// (root ADR 0193).
    ///
    /// Allocates the tables of kerning pairs and track kerning lines (ADR 0094).
    pub fn parse(data: &'a [u8]) -> Result<Self, AfmError> {
        let mut pairs = Vec::new();
        let mut tracks = Vec::new();
        scan(data, &mut |pair| pairs.push(pair), &mut |track| {
            tracks.push(track)
        })
        .map_err(|_| AfmError)?;
        pairs.sort_by(|a, b| (a.left, a.right).cmp(&(b.left, b.right)));
        Ok(Self { pairs, tracks })
    }

    /// The lines of the `TrackKern` section in file order (root ADR 0193).
    pub fn track_kerns(&self) -> &[TrackKern] {
        &self.tracks
    }

    /// Whether the file has a kerning pair. FreeType keeps an attached
    /// AFM only when it has one (root ADR 0197).
    pub(crate) fn has_pairs(&self) -> bool {
        !self.pairs.is_empty()
    }

    /// Return the horizontal and vertical adjustment for two glyph names.
    pub fn kerning(&self, left: &[u8], right: &[u8]) -> (i32, i32) {
        self.pairs
            .binary_search_by(|pair| (pair.left, pair.right).cmp(&(left, right)))
            .ok()
            .and_then(|index| self.pairs.get(index))
            .map_or((0, 0), |pair| (pair.x, pair.y))
    }
}
