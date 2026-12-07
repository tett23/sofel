//! `coverage_row` in steps of eight pixels (NEON and simd128).
//!
//! A step adds the changes of its eight cells to the coverage carried in
//! from the left two lanes at a time: within a pair, [c0, c0 + c1]; each
//! pair then adds the last lane of the pair before it, and all add the
//! carried coverage, so that only one addition waits for the step before.
//! The rest of a pixel is [`crate::scalar::coverage_pixel`] lane by lane,
//! with the same wrapping steps.

use crate::scalar::coverage_pixel;

/// The pixels of one step.
pub(crate) const PIXELS: usize = 8;

/// `coverage_row` with `step`, which writes eight pixels from the
/// coverage carried in and returns the coverage after them.
#[inline(always)]
pub(crate) fn coverage_row(
    dst: &mut [u8],
    cells: &[[i64; 2]],
    step: impl Fn(&mut [u8; PIXELS], &[[i64; 2]; PIXELS], i64) -> i64,
) {
    let n = dst.len().min(cells.len());
    let (Some(dst), Some(cells)) = (dst.get_mut(..n), cells.get(..n)) else {
        return;
    };
    let (dst_steps, dst_tail) = dst.as_chunks_mut::<PIXELS>();
    let (cell_steps, cell_tail) = cells.as_chunks::<PIXELS>();
    let cover = dst_steps
        .iter_mut()
        .zip(cell_steps)
        .fold(0i64, |cover, (d, c)| step(d, c, cover));
    dst_tail
        .iter_mut()
        .zip(cell_tail)
        .fold(cover, |cover, (d, &[change, area])| {
            let cover = cover.wrapping_add(change);
            *d = coverage_pixel(*d, cover, area);
            cover
        });
}
