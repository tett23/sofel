use super::*;

pub(super) struct Header {
    pub width: u32,
    pub height: u32,
    pub depth: u8,
    pub color: u8,
    channels: usize,
    pub interlaced: bool,
    pub output_bytes: usize,
}

#[derive(Clone, Copy)]
pub(super) enum OutputPixel {
    Rgba,
    BgraPremul,
    BgraForPaint,
}

pub(super) struct PaletteTable {
    entries: [[u8; 4]; 256],
    len: usize,
}

impl PaletteTable {
    pub(super) fn new(palette: &[u8], transparent: &[u8], mode: OutputPixel) -> Self {
        let mut entries = [[0u8; 4]; 256];
        let mut len = 0usize;
        for (i, (&[r, g, b], dst)) in palette
            .as_chunks::<3>()
            .0
            .iter()
            .zip(entries.iter_mut())
            .enumerate()
        {
            let a = transparent.get(i).copied().unwrap_or(255);
            *dst = match mode {
                OutputPixel::Rgba => [r, g, b, a],
                OutputPixel::BgraPremul => {
                    [premultiply(b, a), premultiply(g, a), premultiply(r, a), a]
                }
                OutputPixel::BgraForPaint => [
                    premultiply_for_paint(b, a),
                    premultiply_for_paint(g, a),
                    premultiply_for_paint(r, a),
                    a,
                ],
            };
            len = len.saturating_add(1);
        }
        Self { entries, len }
    }

    #[inline(always)]
    #[allow(clippy::indexing_slicing)] // `idx` is `u8` (0..=255) and `entries` has length 256.
    fn get(&self, idx: u8) -> [u8; 4] {
        self.entries[usize::from(idx)]
    }

    fn check_row(&self, indices: &[u8]) -> Result<()> {
        if self.len < 256
            && !indices.is_empty()
            && usize::from(indices.iter().copied().fold(0u8, u8::max)) >= self.len
        {
            return Err(Error::Invalid);
        }
        Ok(())
    }
}

pub(super) struct ColorMap<'a> {
    pub palette: &'a [u8],
    pub transparent: &'a [u8],
    pub table: Option<PaletteTable>,
}

pub(super) enum DrawOut<'a> {
    Append(&'a mut Vec<u8>),
    Scatter(&'a mut [u8]),
}

fn extend_mapped<T: Copy>(out: &mut Vec<u8>, items: &[T], mut map: impl FnMut(T) -> [u8; 4]) {
    let mut buf = [[0u8; 4]; 64];
    for chunk in items.chunks(64) {
        for (dst, &item) in buf.iter_mut().zip(chunk) {
            *dst = map(item);
        }
        if let Some(slice) = buf.get(..chunk.len()) {
            out.extend_from_slice(slice.as_flattened());
        }
    }
}

fn scatter_mapped<T: Copy>(
    out: &mut [u8],
    step: usize,
    items: &[T],
    mut map: impl FnMut(T) -> [u8; 4],
) -> Result<()> {
    if step == 4 {
        for (o, &item) in out.as_chunks_mut::<4>().0.iter_mut().zip(items) {
            *o = map(item);
        }
    } else {
        for (o, &item) in out.chunks_mut(step).zip(items) {
            *o.first_chunk_mut::<4>().ok_or(Error::Invalid)? = map(item);
        }
    }
    Ok(())
}
impl Header {
    pub(super) fn parse(data: &[u8], limit: usize) -> Result<Self> {
        let &[a, b, c, d, e, f, g, h, depth, color, 0, 0, interlace] = data else {
            return Err(Error::Invalid);
        };
        let width = u32::from_be_bytes([a, b, c, d]);
        let height = u32::from_be_bytes([e, f, g, h]);
        if width == 0
            || height == 0
            || width > i32::MAX as u32
            || height > i32::MAX as u32
            || interlace > 1
        {
            return Err(Error::Invalid);
        }
        let channels = match (color, depth) {
            (0, 1 | 2 | 4 | 8 | 16) | (3, 1 | 2 | 4 | 8) => 1,
            (2, 8 | 16) => 3,
            (4, 8 | 16) => 2,
            (6, 8 | 16) => 4,
            _ => return Err(Error::Invalid),
        };
        let count = (width as usize)
            .checked_mul(height as usize)
            .filter(|&n| n <= limit)
            .ok_or(Error::Limit)?;
        let output_bytes = count.checked_mul(4).ok_or(Error::Limit)?;
        Ok(Self {
            width,
            height,
            depth,
            color,
            channels,
            interlaced: interlace == 1,
            output_bytes,
        })
    }
    pub(super) fn passes(&self) -> Result<Passes> {
        let steps: &[(usize, usize, usize, usize)] = if self.interlaced {
            &[
                (0, 0, 8, 8),
                (4, 0, 8, 8),
                (0, 4, 4, 8),
                (2, 0, 4, 4),
                (0, 2, 2, 4),
                (1, 0, 2, 2),
                (0, 1, 1, 2),
            ]
        } else {
            &[(0, 0, 1, 1)]
        };
        let mut items = [Pass::ZERO; 7];
        let mut len = 0u8;
        for &(x, y, dx, dy) in steps {
            let width = (self.width as usize).saturating_sub(x).div_ceil(dx);
            let height = (self.height as usize).saturating_sub(y).div_ceil(dy);
            if width == 0 || height == 0 {
                continue;
            }
            let bpp = self.channels.saturating_mul(usize::from(self.depth));
            let row_bytes = width.checked_mul(bpp).ok_or(Error::Limit)?.div_ceil(8);
            let slot = items.get_mut(usize::from(len)).ok_or(Error::Invalid)?;
            *slot = Pass {
                x,
                y,
                dx,
                dy,
                width,
                height,
                row_bytes,
                stride: bpp.div_ceil(8),
            };
            len = len.saturating_add(1);
        }
        Ok(Passes { items, len })
    }
    fn rgba(&self, s: [u16; 4], palette: &[u8], transparent: &[u8]) -> Result<[u8; 4]> {
        let to_byte = |n: u16| -> u8 {
            let v = match self.depth {
                16 => n >> 8,
                8 => n,
                1 => n.saturating_mul(255),
                2 => n.saturating_mul(85),
                _ => n.saturating_mul(17),
            };
            u8::try_from(v).unwrap_or_default()
        };
        let [r, g, b, a] = s;
        let rgba = match self.color {
            0 => [
                to_byte(r),
                to_byte(r),
                to_byte(r),
                if transparent == r.to_be_bytes() {
                    0
                } else {
                    255
                },
            ],
            2 => [
                to_byte(r),
                to_byte(g),
                to_byte(b),
                if transparent == [r.to_be_bytes(), g.to_be_bytes(), b.to_be_bytes()].as_flattened()
                {
                    0
                } else {
                    255
                },
            ],
            3 => {
                let i = usize::from(r);
                let &[r, g, b] = palette.as_chunks::<3>().0.get(i).ok_or(Error::Invalid)?;
                [r, g, b, transparent.get(i).copied().unwrap_or(255)]
            }
            4 => [to_byte(r), to_byte(r), to_byte(r), to_byte(g)],
            6 => [to_byte(r), to_byte(g), to_byte(b), to_byte(a)],
            _ => return Err(Error::Invalid),
        };
        Ok(rgba)
    }
}

/// Stack-allocated Adam7 (up to 7) or non-interlaced (1) pass list (ADR 0246).
#[derive(Clone, Copy)]
pub(super) struct Passes {
    items: [Pass; 7],
    len: u8,
}

impl Passes {
    pub(super) fn as_slice(&self) -> &[Pass] {
        self.items.get(..usize::from(self.len)).unwrap_or(&[])
    }

    pub(super) fn iter(&self) -> core::slice::Iter<'_, Pass> {
        self.as_slice().iter()
    }
}

impl IntoIterator for Passes {
    type Item = Pass;
    type IntoIter = core::iter::Take<core::array::IntoIter<Pass, 7>>;

    fn into_iter(self) -> Self::IntoIter {
        self.items.into_iter().take(usize::from(self.len))
    }
}

#[derive(Clone, Copy)]
pub(super) struct Pass {
    x: usize,
    y: usize,
    dx: usize,
    dy: usize,
    width: usize,
    height: usize,
    row_bytes: usize,
    stride: usize,
}
impl Pass {
    const ZERO: Self = Self {
        x: 0,
        y: 0,
        dx: 0,
        dy: 0,
        width: 0,
        height: 0,
        row_bytes: 0,
        stride: 0,
    };
    pub(super) fn bytes(&self) -> Option<usize> {
        self.row_bytes.checked_add(1)?.checked_mul(self.height)
    }
    pub(super) fn draw(
        &self,
        h: &Header,
        data: &[u8],
        colors: &ColorMap<'_>,
        out: &mut DrawOut<'_>,
        (previous, current): (&mut Vec<u8>, &mut Vec<u8>),
    ) -> Result<()> {
        let pitch = self.row_bytes.checked_add(1).ok_or(Error::Limit)?;
        previous.clear();
        previous.resize(self.row_bytes, 0);
        if current.len() < self.row_bytes {
            current.resize(self.row_bytes, 0);
        }
        for (y, line) in data.chunks_exact(pitch).enumerate() {
            let (&filter, filtered) = line.split_first().ok_or(Error::Invalid)?;
            unfilter(filter, self.stride, filtered, previous, current)?;
            let row = self.y.saturating_add(y.saturating_mul(self.dy));
            if self.copy_row(h, row, colors, current, out)? {
                core::mem::swap(current, previous);
                continue;
            }
            for x in 0..self.width {
                let mut samples = [0u16; 4];
                for (channel, sample) in samples.iter_mut().take(h.channels).enumerate() {
                    let n = x.saturating_mul(h.channels).saturating_add(channel);
                    let bit = n.saturating_mul(usize::from(h.depth));
                    let bytes = current.get(bit / 8..).ok_or(Error::Invalid)?;
                    *sample = match h.depth {
                        16 => u16::from_be_bytes(*bytes.first_chunk::<2>().ok_or(Error::Invalid)?),
                        depth => {
                            let shift = 8usize
                                .saturating_sub(usize::from(depth))
                                .saturating_sub(bit % 8);
                            (u16::from(*bytes.first().ok_or(Error::Invalid)?) >> shift)
                                & (1u16 << depth).saturating_sub(1)
                        }
                    };
                }
                let rgba = h.rgba(samples, colors.palette, colors.transparent)?;
                match out {
                    DrawOut::Append(vec) => vec.extend_from_slice(&rgba),
                    DrawOut::Scatter(slice) => {
                        let column = self.x.saturating_add(x.saturating_mul(self.dx));
                        let offset = row
                            .saturating_mul(h.width as usize)
                            .saturating_add(column)
                            .saturating_mul(4);
                        slice
                            .get_mut(offset..)
                            .and_then(|p| p.first_chunk_mut::<4>())
                            .ok_or(Error::Invalid)?
                            .copy_from_slice(&rgba);
                    }
                }
            }
            core::mem::swap(current, previous);
        }
        Ok(())
    }

    /// Writes an unfiltered row of 8-bit RGBA, 8-bit RGB without `tRNS`,
    /// or 8-bit palette pixels via `colors.table` to `out` (ADR 0168,
    /// root ADR 0241); returns false for the other formats, which go
    /// pixel by pixel.
    fn copy_row(
        &self,
        h: &Header,
        row: usize,
        colors: &ColorMap<'_>,
        current: &[u8],
        out: &mut DrawOut<'_>,
    ) -> Result<bool> {
        enum FastRow<'a> {
            Rgba(&'a [u8]),
            Rgb(&'a [[u8; 3]]),
            Palette(&'a [u8], &'a PaletteTable),
        }
        let kind = match (h.depth, h.color) {
            (8, 6) => FastRow::Rgba(
                current
                    .get(..self.width.saturating_mul(4))
                    .ok_or(Error::Invalid)?,
            ),
            (8, 2) if colors.transparent.is_empty() => FastRow::Rgb(
                current
                    .get(..self.width.saturating_mul(3))
                    .ok_or(Error::Invalid)?
                    .as_chunks::<3>()
                    .0,
            ),
            (8, 3) => {
                let table = colors.table.as_ref().ok_or(Error::Invalid)?;
                let indices = current.get(..self.width).ok_or(Error::Invalid)?;
                table.check_row(indices)?;
                FastRow::Palette(indices, table)
            }
            _ => return Ok(false),
        };
        match out {
            DrawOut::Append(vec) => match kind {
                FastRow::Rgba(pixels) => vec.extend_from_slice(pixels),
                FastRow::Rgb(pixels) => extend_mapped(vec, pixels, |[r, g, b]| [r, g, b, 255]),
                FastRow::Palette(indices, table) => {
                    extend_mapped(vec, indices, |idx| table.get(idx))
                }
            },
            DrawOut::Scatter(slice) => {
                // The bytes from the first pixel of the row to the end of its last.
                let span = self
                    .width
                    .checked_sub(1)
                    .and_then(|n| n.checked_mul(self.dx))
                    .and_then(|n| n.checked_add(1))
                    .and_then(|n| n.checked_mul(4))
                    .ok_or(Error::Invalid)?;
                let start = row
                    .saturating_mul(h.width as usize)
                    .saturating_add(self.x)
                    .saturating_mul(4);
                let out = slice
                    .get_mut(start..)
                    .and_then(|o| o.get_mut(..span))
                    .ok_or(Error::Invalid)?;
                let step = self.dx.saturating_mul(4);
                match kind {
                    FastRow::Rgba(pixels) => {
                        if step == 4 {
                            out.copy_from_slice(pixels);
                        } else {
                            scatter_mapped(out, step, pixels.as_chunks::<4>().0, |p| p)?;
                        }
                    }
                    FastRow::Rgb(pixels) => {
                        scatter_mapped(out, step, pixels, |[r, g, b]| [r, g, b, 255])?;
                    }
                    FastRow::Palette(indices, table) => {
                        scatter_mapped(out, step, indices, |idx| table.get(idx))?;
                    }
                }
            }
        }
        Ok(true)
    }
}

/// Undoes the row filter `filter` of `filtered` into `current`, with
/// `previous` the row above, as the PNG specification's filters with
/// `stride` bytes per pixel (at least 1). The filter is chosen once for
/// the row, and the lengths are checked once, so that the loops can be
/// vectorized (ADR 0168).
pub(super) fn unfilter(
    filter: u8,
    stride: usize,
    filtered: &[u8],
    previous: &[u8],
    current: &mut [u8],
) -> Result<()> {
    let n = filtered.len();
    let (Some(previous), Some(current)) = (previous.get(..n), current.get_mut(..n)) else {
        return Err(Error::Invalid);
    };
    match filter {
        0 => current.copy_from_slice(filtered),
        2 => {
            for ((c, &f), &b) in current.iter_mut().zip(filtered).zip(previous) {
                *c = f.wrapping_add(b);
            }
        }
        1 | 3 | 4 => {
            let done = match stride {
                1 => unfilter_left::<1>(filter, filtered, previous, current),
                2 => unfilter_left::<2>(filter, filtered, previous, current),
                3 => unfilter_left::<3>(filter, filtered, previous, current),
                4 => unfilter_left::<4>(filter, filtered, previous, current),
                6 => unfilter_left::<6>(filter, filtered, previous, current),
                8 => unfilter_left::<8>(filter, filtered, previous, current),
                _ => false,
            };
            if !done {
                unfilter_bytes(filter, stride, filtered, previous, current);
            }
        }
        _ => return Err(Error::Invalid),
    }
    Ok(())
}

/// The Sub (1), Average (3) and Paeth (4) filters, one pixel of `S`
/// bytes at a time; false when the row is not whole pixels.
#[allow(clippy::indexing_slicing)] // `k` indexes `[u8; S]` arrays and is below `S`.
fn unfilter_left<const S: usize>(
    filter: u8,
    filtered: &[u8],
    previous: &[u8],
    current: &mut [u8],
) -> bool {
    let (out, []) = current.as_chunks_mut::<S>() else {
        return false;
    };
    let (filtered, previous) = (filtered.as_chunks::<S>().0, previous.as_chunks::<S>().0);
    let rows = out.iter_mut().zip(filtered).zip(previous);
    let mut a = [0u8; S];
    let mut c = [0u8; S];
    match filter {
        1 => {
            for ((o, f), _) in rows {
                a = core::array::from_fn(|k| f[k].wrapping_add(a[k]));
                *o = a;
            }
        }
        3 => {
            for ((o, f), b) in rows {
                a = core::array::from_fn(|k| f[k].wrapping_add(u8::midpoint(a[k], b[k])));
                *o = a;
            }
        }
        _ => {
            for ((o, f), b) in rows {
                a = core::array::from_fn(|k| f[k].wrapping_add(paeth(a[k], b[k], c[k])));
                c = *b;
                *o = a;
            }
        }
    }
    true
}

/// The Sub, Average and Paeth filters one byte at a time, for rows that
/// are not whole pixels of 1, 2, 3, 4, 6 or 8 bytes.
fn unfilter_bytes(filter: u8, stride: usize, filtered: &[u8], previous: &[u8], current: &mut [u8]) {
    for (i, &value) in filtered.iter().enumerate() {
        let left = i.checked_sub(stride);
        let a = left.and_then(|i| current.get(i)).copied().unwrap_or(0);
        let b = previous.get(i).copied().unwrap_or(0);
        let c = left.and_then(|i| previous.get(i)).copied().unwrap_or(0);
        let predictor = match filter {
            1 => a,
            3 => u8::midpoint(a, b),
            _ => paeth(a, b, c),
        };
        if let Some(out) = current.get_mut(i) {
            *out = value.wrapping_add(predictor);
        }
    }
}
fn paeth(a: u8, b: u8, c: u8) -> u8 {
    let p = i32::from(a)
        .saturating_add(i32::from(b))
        .saturating_sub(i32::from(c));
    let da = p.abs_diff(i32::from(a));
    let db = p.abs_diff(i32::from(b));
    let dc = p.abs_diff(i32::from(c));
    if da <= db && da <= dc {
        a
    } else if db <= dc {
        b
    } else {
        c
    }
}

#[cfg(test)]
#[allow(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::unwrap_used
)]
mod adr0168_tests {
    use super::*;

    /// A xorshift generator of test bytes.
    struct Rng(u64);
    impl Rng {
        fn byte(&mut self) -> u8 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            (self.0 >> 24) as u8
        }
        fn bytes(&mut self, n: usize) -> Vec<u8> {
            (0..n).map(|_| self.byte()).collect()
        }
    }

    /// The row loop of `Pass::draw` before ADR 0168: one byte at a time.
    fn old_unfilter(
        filter: u8,
        stride: usize,
        filtered: &[u8],
        previous: &[u8],
        current: &mut [u8],
    ) -> Result<()> {
        for (i, &value) in filtered.iter().enumerate() {
            let left = i.checked_sub(stride);
            let a = left.and_then(|i| current.get(i)).copied().unwrap_or(0);
            let b = previous.get(i).copied().ok_or(Error::Invalid)?;
            let c = left.and_then(|i| previous.get(i)).copied().unwrap_or(0);
            let predictor = match filter {
                0 => 0,
                1 => a,
                2 => b,
                3 => u8::midpoint(a, b),
                4 => paeth(a, b, c),
                _ => return Err(Error::Invalid),
            };
            *current.get_mut(i).ok_or(Error::Invalid)? = value.wrapping_add(predictor);
        }
        Ok(())
    }

    /// `Pass::draw` before ADR 0168.
    fn old_draw(
        pass: &Pass,
        h: &Header,
        data: &[u8],
        palette: &[u8],
        transparent: &[u8],
        out: &mut [u8],
    ) -> Result<()> {
        let pitch = pass.row_bytes.checked_add(1).ok_or(Error::Limit)?;
        let mut previous = alloc::vec![0; pass.row_bytes];
        let mut current = alloc::vec![0; pass.row_bytes];
        for (y, line) in data.chunks_exact(pitch).enumerate() {
            let (&filter, filtered) = line.split_first().ok_or(Error::Invalid)?;
            old_unfilter(filter, pass.stride, filtered, &previous, &mut current)?;
            for x in 0..pass.width {
                let mut samples = [0u16; 4];
                for (channel, sample) in samples.iter_mut().take(h.channels).enumerate() {
                    let n = x.saturating_mul(h.channels).saturating_add(channel);
                    let bit = n.saturating_mul(usize::from(h.depth));
                    let bytes = current.get(bit / 8..).ok_or(Error::Invalid)?;
                    *sample = match h.depth {
                        16 => u16::from_be_bytes(*bytes.first_chunk::<2>().ok_or(Error::Invalid)?),
                        depth => {
                            let shift = 8usize
                                .saturating_sub(usize::from(depth))
                                .saturating_sub(bit % 8);
                            (u16::from(*bytes.first().ok_or(Error::Invalid)?) >> shift)
                                & (1u16 << depth).saturating_sub(1)
                        }
                    };
                }
                let row = pass.y.saturating_add(y.saturating_mul(pass.dy));
                let column = pass.x.saturating_add(x.saturating_mul(pass.dx));
                let offset = row
                    .saturating_mul(h.width as usize)
                    .saturating_add(column)
                    .saturating_mul(4);
                out.get_mut(offset..)
                    .and_then(|p| p.first_chunk_mut::<4>())
                    .ok_or(Error::Invalid)?
                    .copy_from_slice(&h.rgba(samples, palette, transparent)?);
            }
            core::mem::swap(&mut current, &mut previous);
        }
        Ok(())
    }

    #[test]
    fn adr0168_i1_unfilter_matches_the_byte_loop() {
        let mut rng = Rng(0x0123_4567_89ab_cdef);
        for filter in 0..=5u8 {
            for stride in [1, 2, 3, 4, 6, 8] {
                for width in [1, 2, 15, 16, 17, 32, 33, 100] {
                    for _ in 0..4 {
                        let n = width * stride;
                        let filtered = rng.bytes(n);
                        let previous = rng.bytes(n);
                        let start = rng.bytes(n);
                        let (mut old, mut new) = (start.clone(), start);
                        let a = old_unfilter(filter, stride, &filtered, &previous, &mut old);
                        let b = unfilter(filter, stride, &filtered, &previous, &mut new);
                        assert_eq!(a, b, "filter {filter} stride {stride} width {width}");
                        if a.is_ok() {
                            assert_eq!(old, new, "filter {filter} stride {stride} width {width}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn adr0168_i1_draw_matches_the_old_draw() {
        let mut rng = Rng(0xfeed_beef_cafe_f00d);
        let kinds = [
            (0, 1),
            (0, 2),
            (0, 4),
            (0, 8),
            (0, 16),
            (2, 8),
            (2, 16),
            (3, 1),
            (3, 2),
            (3, 4),
            (3, 8),
            (4, 8),
            (4, 16),
            (6, 8),
            (6, 16),
        ];
        for (color, depth) in kinds {
            for interlace in [0u8, 1] {
                for width in [1u32, 2, 7, 16, 17, 33] {
                    for trial in 0..3 {
                        let height = 1 + u32::from(rng.byte() % 9);
                        let mut ihdr = [0u8; 13];
                        ihdr[..4].copy_from_slice(&width.to_be_bytes());
                        ihdr[4..8].copy_from_slice(&height.to_be_bytes());
                        ihdr[8] = depth;
                        ihdr[9] = color;
                        ihdr[12] = interlace;
                        let h = Header::parse(&ihdr, 1 << 20).unwrap();
                        let entries = 1 + usize::from(rng.byte());
                        let palette = rng.bytes(3 * entries);
                        let transparent = match (color, trial) {
                            (_, 0) => Vec::new(),
                            (0, _) => alloc::vec![0, rng.byte() % 4],
                            (2, _) => alloc::vec![0, 1, 0, 2, 0, 3],
                            (3, _) => {
                                let n = usize::from(rng.byte());
                                rng.bytes(n)
                            }
                            _ => Vec::new(),
                        };
                        let mut old = alloc::vec![0u8; h.output_bytes];
                        let mut new = Vec::with_capacity(h.output_bytes);
                        if h.interlaced {
                            new.resize(h.output_bytes, 0);
                        }
                        let colors = ColorMap {
                            palette: &palette,
                            transparent: &transparent,
                            table: (h.color == 3 && h.depth == 8).then(|| {
                                PaletteTable::new(&palette, &transparent, OutputPixel::Rgba)
                            }),
                        };
                        let (mut previous, mut current) = (Vec::new(), Vec::new());
                        let mut all_ok = true;
                        for pass in h.passes().unwrap() {
                            let mut data = Vec::new();
                            for _ in 0..pass.height {
                                data.push(rng.byte() % 5);
                                let row = rng.bytes(pass.row_bytes);
                                data.extend(row);
                            }
                            let a = old_draw(&pass, &h, &data, &palette, &transparent, &mut old);
                            let mut target = if h.interlaced {
                                DrawOut::Scatter(&mut new)
                            } else {
                                DrawOut::Append(&mut new)
                            };
                            let b = pass.draw(
                                &h,
                                &data,
                                &colors,
                                &mut target,
                                (&mut previous, &mut current),
                            );
                            assert_eq!(a, b, "color {color} depth {depth} width {width}");
                            all_ok &= a.is_ok();
                        }
                        if all_ok {
                            assert_eq!(old, new, "color {color} depth {depth} width {width}");
                        }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::arithmetic_side_effects)]
mod adr0246_tests {
    use super::*;

    #[test]
    fn adr0246_i2_header_passes_match_adam7_steps() {
        const ADAM7: [(usize, usize, usize, usize); 7] = [
            (0, 0, 8, 8),
            (4, 0, 8, 8),
            (0, 4, 4, 8),
            (2, 0, 4, 4),
            (0, 2, 2, 4),
            (1, 0, 2, 2),
            (0, 1, 1, 2),
        ];
        for interlace in [0u8, 1] {
            for width in 1..=16u32 {
                for height in 1..=16u32 {
                    let mut ihdr = [0u8; 13];
                    ihdr[..4].copy_from_slice(&width.to_be_bytes());
                    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
                    ihdr[8] = 8;
                    ihdr[9] = 6;
                    ihdr[12] = interlace;
                    let h = Header::parse(&ihdr, 256).unwrap();
                    let passes = h.passes().unwrap();
                    let expected: Vec<_> = if interlace == 1 {
                        ADAM7
                            .iter()
                            .filter_map(|&(x, y, dx, dy)| {
                                let pw = (width as usize).saturating_sub(x).div_ceil(dx);
                                let ph = (height as usize).saturating_sub(y).div_ceil(dy);
                                (pw > 0 && ph > 0).then_some((x, y, dx, dy, pw, ph, pw * 4))
                            })
                            .collect()
                    } else {
                        alloc::vec![(
                            0,
                            0,
                            1,
                            1,
                            width as usize,
                            height as usize,
                            width as usize * 4
                        )]
                    };
                    let actual: Vec<_> = passes
                        .iter()
                        .map(|p| (p.x, p.y, p.dx, p.dy, p.width, p.height, p.row_bytes))
                        .collect();
                    assert_eq!(actual, expected, "{interlace} {width}x{height}");
                }
            }
        }
    }
}
