//! The limits of one outline load (root ADR 0179): FreeType's glyph
//! loader holds at most 65535 points and 65535 contours
//! (`FT_OUTLINE_POINTS_MAX`, `FT_OUTLINE_CONTOURS_MAX`,
//! `src/base/ftgloadr.c` `FT_GlyphLoader_CheckPoints`), and a glyf load
//! follows at most 16384 component edges, as HarfBuzz's glyf drawing does
//! (`HB_MAX_GRAPH_EDGE_COUNT`).

use crate::OutlineError;

/// `FT_OUTLINE_POINTS_MAX`.
pub(crate) const MAX_POINTS: usize = 65535;
/// `FT_OUTLINE_CONTOURS_MAX`.
pub(crate) const MAX_CONTOURS: usize = 65535;
/// The component edges one glyf load follows at most.
pub(crate) const MAX_COMPONENT_EDGES: usize = 16384;

/// Which limit stopped a load.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[cfg_attr(not(test), allow(dead_code))]
pub(crate) enum Limit {
    /// More than [`MAX_POINTS`] points.
    Points,
    /// More than [`MAX_CONTOURS`] contours.
    Contours,
    /// More than [`MAX_COMPONENT_EDGES`] component edges.
    ComponentEdges,
}

/// `FT_GlyphLoader_CheckPoints`: whether `points` and `contours` already
/// loaded leave room for `add_points` and `add_contours` more.
pub(crate) fn check(
    points: usize,
    contours: usize,
    add_points: usize,
    add_contours: usize,
) -> Result<(), Limit> {
    if points.saturating_add(add_points) > MAX_POINTS {
        return Err(Limit::Points);
    }
    if contours.saturating_add(add_contours) > MAX_CONTOURS {
        return Err(Limit::Contours);
    }
    Ok(())
}

/// The points and contours FreeType's PostScript builder holds while a
/// Type 1 or CID charstring is interpreted (`ps_builder_start_point`,
/// `ps_builder_add_point1`, `cf2_builder_cubeTo`,
/// `ps_builder_close_contour`).
#[derive(Clone, Copy, Default, Debug)]
pub(crate) struct Count {
    points: usize,
    contours: usize,
}

impl Count {
    /// Checks for and adds `points` and `contours`.
    pub(crate) fn add(&mut self, points: usize, contours: usize) -> Result<(), OutlineError> {
        check(self.points, self.contours, points, contours)
            .map_err(|_| OutlineError::InvalidCharString)?;
        self.points = self.points.saturating_add(points);
        self.contours = self.contours.saturating_add(contours);
        Ok(())
    }

    /// A contour starts: `ps_builder_add_contour`, then its first point.
    pub(crate) fn start(&mut self) -> Result<(), OutlineError> {
        self.add(0, 1)?;
        self.add(1, 0)
    }

    /// The closing line to the start point: FreeType checks room for its
    /// point, then `ps_builder_close_contour` drops it again.
    pub(crate) fn close_with_line(&mut self) -> Result<(), OutlineError> {
        self.add(1, 0)?;
        self.points = self.points.saturating_sub(1);
        Ok(())
    }
}
