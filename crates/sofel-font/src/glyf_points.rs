//! The points of glyf simple glyphs, a glyph at a time.

use alloc::vec::Vec;

use sofel_geom::float::i32_to_f32;
use sofel_read::glyf::{SimpleHeader, X_SAME_OR_POSITIVE, Y_SAME_OR_POSITIVE};
use sofel_simd::{Axis, glyf_coordinates};

/// The flags and coordinates of the last glyph read, in buffers that the
/// next one reuses.
#[derive(Clone, Debug, Default)]
pub struct GlyfPoints {
    len: usize,
    flags: Vec<u8>,
    xs: Vec<[i32; 4]>,
    ys: Vec<[i32; 4]>,
}

/// The first `len` elements of `buffer`, grown if needed.
fn room<T: Copy + Default>(buffer: &mut Vec<T>, len: usize) -> Option<&mut [T]> {
    if buffer.len() < len {
        buffer.resize(len, T::default());
    }
    buffer.get_mut(..len)
}

impl GlyfPoints {
    /// Reads the points of the glyph. `None` when
    /// [`SimpleHeader::simple`] fails; the points mean nothing then.
    #[inline]
    pub fn read(&mut self, header: &SimpleHeader<'_>) -> Option<()> {
        let len = header.num_points();
        let groups = len.div_ceil(4);
        // Room for `read_flags` to write eight flags at once.
        let flags = room(&mut self.flags, len.saturating_add(16))?;
        let data = header.read_flags(flags)?;
        // The last group is filled up with points that take no bytes.
        if let Some(pad) = flags
            .get_mut(len..)
            .and_then(|rest| rest.first_chunk_mut::<4>())
        {
            *pad = [X_SAME_OR_POSITIVE | Y_SAME_OR_POSITIVE; 4];
        }
        let (flags, _) = flags.as_chunks::<4>();
        let flags = flags.get(..groups)?;
        let used = glyf_coordinates(flags, Axis::X, data, room(&mut self.xs, groups)?);
        let data = data.get(used..)?;
        let used = glyf_coordinates(flags, Axis::Y, data, room(&mut self.ys, groups)?);
        self.len = len;
        (used <= data.len()).then_some(())
    }

    /// The flag of each point.
    #[inline]
    pub fn flags(&self) -> &[u8] {
        self.flags.get(..self.len).unwrap_or(&[])
    }

    /// Writes `make` of the x and y of each point to `out`.
    #[inline]
    pub fn write<T>(&self, out: &mut [T], make: impl Fn(i32, i32) -> T) {
        let n = self.len.min(out.len());
        let xs = self.xs.as_flattened().get(..n).unwrap_or(&[]);
        let ys = self.ys.as_flattened().get(..n).unwrap_or(&[]);
        let out = out.get_mut(..n).unwrap_or(&mut []);
        for ((o, &x), &y) in out.iter_mut().zip(xs).zip(ys) {
            *o = make(x, y);
        }
    }

    /// The x and y of each point.
    #[inline]
    pub fn points(&self) -> impl ExactSizeIterator<Item = (i32, i32)> + '_ {
        let xs = self.xs.as_flattened().get(..self.len).unwrap_or(&[]);
        let ys = self.ys.as_flattened().get(..self.len).unwrap_or(&[]);
        xs.iter().zip(ys).map(|(&x, &y)| (x, y))
    }

    /// Appends all points as `[f32; 2]` followed by the four phantom points.
    #[inline(always)]
    pub(crate) fn extend_f32_with_phantoms(
        &self,
        out: &mut Vec<[f32; 2]>,
        phantoms: &[[f32; 2]; 4],
    ) -> Option<()> {
        let xs = self.xs.as_flattened().get(..self.len)?;
        let ys = self.ys.as_flattened().get(..self.len)?;
        out.reserve(self.len.checked_add(4)?);
        out.extend(
            xs.iter()
                .zip(ys)
                .map(|(&x, &y)| [i32_to_f32(x), i32_to_f32(y)]),
        );
        out.extend_from_slice(phantoms);
        Some(())
    }

    /// `[min_x, min_y, max_x, max_y]` of the points, or `None` when empty.
    #[inline]
    pub(crate) fn bounds(&self) -> Option<[i32; 4]> {
        let xs = self.xs.as_flattened().get(..self.len)?;
        let ys = self.ys.as_flattened().get(..self.len)?;
        let (&x0, x_rest) = xs.split_first()?;
        let (&y0, y_rest) = ys.split_first()?;
        let mut min_x = x0;
        let mut max_x = x0;
        for &x in x_rest {
            min_x = min_x.min(x);
            max_x = max_x.max(x);
        }
        let mut min_y = y0;
        let mut max_y = y0;
        for &y in y_rest {
            min_y = min_y.min(y);
            max_y = max_y.max(y);
        }
        Some([min_x, min_y, max_x, max_y])
    }
}
