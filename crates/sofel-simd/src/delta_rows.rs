//! The rows of [`crate::scalar::sweep_deltas`] and
//! [`crate::scalar::sweep_deltas_4x4`] over a kernel for 8 cells.
//!
//! The kernel returns the coverage of the next 8 samples of a row, sets
//! their cells to zero, and keeps in `i32` the value of the last sample.

/// [`crate::scalar::sweep_deltas`] with the kernel `sweep_8`.
#[inline(always)]
pub(crate) fn sweep(
    cells: &mut [i32],
    stride: usize,
    dst: &mut [u8],
    width: usize,
    rows: usize,
    sweep_8: impl Fn(&mut [i32; 8], &mut i32) -> [u8; 8],
) {
    if !crate::scalar::deltas_fit(cells.len(), stride, dst.len(), width, rows, 1) {
        return;
    }
    let Some(cells) = cells.get_mut(..stride.wrapping_mul(rows)) else {
        return;
    };
    // A row writes its whole stride: the next rows and the slack after the
    // last one take what is past the width.
    let mut start = 0usize;
    for row in cells.chunks_exact_mut(stride).rev() {
        let Some(out) = dst.get_mut(start..start.wrapping_add(stride)) else {
            return;
        };
        let mut value = 0;
        for (cells, out) in row
            .as_chunks_mut::<8>()
            .0
            .iter_mut()
            .zip(out.as_chunks_mut::<8>().0)
        {
            *out = sweep_8(cells, &mut value);
        }
        start = start.wrapping_add(width);
    }
}

/// [`crate::scalar::sweep_deltas_4x4`] with the kernel `sweep_8`.
#[inline(always)]
pub(crate) fn sweep_4x4(
    cells: &mut [i32],
    stride: usize,
    dst: &mut [u8],
    width: usize,
    rows: usize,
    sweep_8: impl Fn(&mut [i32; 8], &mut i32) -> [u8; 8],
) {
    const LOW_BITS: u64 = 0x0101_0101_0101_0101;
    if !crate::scalar::deltas_fit(cells.len(), stride, dst.len(), width, rows, 4) {
        return;
    }
    let block_len = stride.wrapping_mul(4);
    let Some(cells) = cells.get_mut(..block_len.wrapping_mul(rows)) else {
        return;
    };
    let mut start = 0usize;
    for block in cells.chunks_exact_mut(block_len).rev() {
        let Some(out) = dst.get_mut(start..start.wrapping_add(stride / 4)) else {
            return;
        };
        let (r0, rest) = block.split_at_mut(stride);
        let (r1, rest) = rest.split_at_mut(stride);
        let (r2, r3) = rest.split_at_mut(stride);
        let [r0, r1, r2, r3] = [r0, r1, r2, r3].map(|row| row.as_chunks_mut::<8>().0);
        let mut values = [0i32; 4];
        let [v0, v1, v2, v3] = &mut values;
        for ((((r0, r1), r2), r3), out) in r0
            .iter_mut()
            .zip(r1)
            .zip(r2)
            .zip(r3)
            .zip(out.as_chunks_mut::<2>().0)
        {
            // `(c + 8) >> 4` of the 8 samples, at most 16 each, so the sum
            // of four rows is at most 64 in a byte.
            let samples = |cells: &mut [i32; 8], value: &mut i32| {
                let c = u64::from_le_bytes(sweep_8(cells, value));
                ((c >> 4) & (LOW_BITS * 15)).wrapping_add((c >> 3) & LOW_BITS)
            };
            let sum = samples(r0, v0)
                .wrapping_add(samples(r1, v1))
                .wrapping_add(samples(r2, v2))
                .wrapping_add(samples(r3, v3));
            let pairs =
                (sum & 0x00ff_00ff_00ff_00ff).wrapping_add((sum >> 8) & 0x00ff_00ff_00ff_00ff);
            let pixels = pairs.wrapping_add(pairs >> 16);
            let [a0, a1, _, _, b0, b1, _, _] = pixels.to_le_bytes();
            *out = [[a0, a1], [b0, b1]].map(|p| u16::from_le_bytes(p).min(255).to_le_bytes()[0]);
        }
        start = start.wrapping_add(width);
    }
}
