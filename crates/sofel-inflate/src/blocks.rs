use super::*;

// Counts and prefixes below are bounded by DEFLATE's 15-bit code length
// and alphabets of at most 288 symbols.
struct Bits<'a> {
    rest: &'a [u8],
    pending: u32,
    available: u8,
}
impl<'a> Bits<'a> {
    fn take(&mut self, n: u8) -> Result<u32> {
        while self.available < n {
            let (&byte, rest) = self.rest.split_first().ok_or(Error::Invalid)?;
            self.rest = rest;
            self.pending |= u32::from(byte) << self.available;
            self.available = self.available.saturating_add(8);
        }
        let result = self.pending & (1u32 << n).saturating_sub(1);
        self.pending >>= n;
        self.available = self.available.saturating_sub(n);
        Ok(result)
    }
    fn aligned(&mut self, n: usize) -> Result<&'a [u8]> {
        self.available = 0;
        self.pending = 0;
        let (data, rest) = self.rest.split_at_checked(n).ok_or(Error::Invalid)?;
        self.rest = rest;
        Ok(data)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Tree<const CAP: usize> {
    counts: [u16; 16],
    symbols: [u16; CAP],
    len: u16,
}

#[derive(Clone, Copy)]
struct TreeRef<'a> {
    counts: &'a [u16; 16],
    symbols: &'a [u16],
}

impl<const CAP: usize> Tree<CAP> {
    #[allow(clippy::indexing_slicing)] // Every index is bounds-checked before access.
    const fn build_raw(lengths: &[u8]) -> Result<(Self, u32, u16)> {
        if lengths.len() > CAP || lengths.len() > u16::MAX as usize {
            return Err(Error::Invalid);
        }
        let mut counts = [0u16; 16];
        let mut non_zero = 0u16;
        let mut i = 0usize;
        while i < lengths.len() {
            let length = lengths[i];
            if length != 0 {
                let idx = length as usize;
                if idx >= counts.len() {
                    return Err(Error::Invalid);
                }
                counts[idx] = counts[idx].saturating_add(1);
                non_zero = non_zero.saturating_add(1);
            }
            i = i.saturating_add(1);
        }
        let mut slots = 1u32;
        let mut len = 1usize;
        while len < 16 {
            let Some(rem) = (slots << 1).checked_sub(counts[len] as u32) else {
                return Err(Error::Invalid);
            };
            slots = rem;
            len = len.saturating_add(1);
        }
        let mut offsets = [0u16; 16];
        let mut total = 0u16;
        let mut len = 1usize;
        while len < 16 {
            offsets[len] = total;
            total = total.saturating_add(counts[len]);
            len = len.saturating_add(1);
        }
        let mut symbols = [0u16; CAP];
        let mut sym = 0usize;
        let mut sym_u16 = 0u16;
        while sym < lengths.len() {
            let length = lengths[sym];
            if length != 0 {
                let idx = length as usize;
                if idx >= offsets.len() {
                    return Err(Error::Invalid);
                }
                let pos = offsets[idx] as usize;
                offsets[idx] = offsets[idx].saturating_add(1);
                if pos >= symbols.len() {
                    return Err(Error::Invalid);
                }
                symbols[pos] = sym_u16;
            }
            sym = sym.saturating_add(1);
            sym_u16 = sym_u16.saturating_add(1);
        }
        Ok((
            Self {
                counts,
                symbols,
                len: non_zero,
            },
            slots,
            non_zero,
        ))
    }

    fn new(lengths: &[u8], require_complete: bool) -> Result<Self> {
        let (tree, slots, non_zero) = Self::build_raw(lengths)?;
        if slots != 0
            && (require_complete
                || (non_zero == 1 && tree.counts.get(1) != Some(&1))
                || non_zero > 1)
        {
            return Err(Error::Invalid);
        }
        Ok(tree)
    }

    fn as_ref(&self) -> TreeRef<'_> {
        TreeRef {
            counts: &self.counts,
            symbols: self.symbols.get(..usize::from(self.len)).unwrap_or(&[]),
        }
    }
}

impl TreeRef<'_> {
    fn symbol(self, bits: &mut Bits<'_>) -> Result<u16> {
        let mut prefix = 0u32;
        let mut first = 0u32;
        let mut index = 0u32;
        for &count in self.counts.iter().skip(1) {
            prefix = (prefix << 1) | bits.take(1)?;
            let delta = prefix.checked_sub(first).ok_or(Error::Invalid)?;
            if delta < u32::from(count) {
                return self
                    .symbols
                    .get(index.saturating_add(delta) as usize)
                    .copied()
                    .ok_or(Error::Invalid);
            }
            first = first.saturating_add(u32::from(count)) << 1;
            index = index.saturating_add(u32::from(count));
        }
        Err(Error::Invalid)
    }
}

#[allow(clippy::indexing_slicing)] // Loop bounds stay within the 288-element array.
const fn fixed_lit_lengths() -> [u8; 288] {
    let mut lengths = [8u8; 288];
    let mut i = 144usize;
    while i < 256 {
        lengths[i] = 9;
        i = i.saturating_add(1);
    }
    while i < 280 {
        lengths[i] = 7;
        i = i.saturating_add(1);
    }
    lengths
}

const fn fixed_tree<const CAP: usize>(lengths: [u8; CAP]) -> Tree<CAP> {
    match Tree::build_raw(&lengths) {
        Ok((tree, 0, _)) => tree,
        _ => Tree {
            counts: [0; 16],
            symbols: [0; CAP],
            len: 0,
        },
    }
}

static FIXED_LIT: Tree<288> = fixed_tree(fixed_lit_lengths());
static FIXED_DIST: Tree<32> = fixed_tree([5; 32]);
const _: () = assert!(matches!(
    Tree::<288>::build_raw(&fixed_lit_lengths()),
    Ok((_, 0, 288))
));
const _: () = assert!(matches!(Tree::<32>::build_raw(&[5; 32]), Ok((_, 0, 32))));

fn dynamic(bits: &mut Bits<'_>) -> Result<(Tree<288>, Tree<32>)> {
    let literals = (257u32.saturating_add(bits.take(5)?)) as usize;
    let distances = (1u32.saturating_add(bits.take(5)?)) as usize;
    let codes = (4u32.saturating_add(bits.take(4)?)) as usize;
    if literals > 286 {
        return Err(Error::Invalid);
    }
    let mut lengths = [0u8; 19];
    for i in [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ]
    .into_iter()
    .take(codes)
    {
        *lengths.get_mut(i).ok_or(Error::Invalid)? =
            u8::try_from(bits.take(3)?).map_err(|_| Error::Invalid)?;
    }
    let order = Tree::<19>::new(&lengths, true)?;
    let total = literals.saturating_add(distances);
    let mut lengths = [0u8; 320];
    let mut len = 0usize;
    while len < total {
        let code = order.as_ref().symbol(bits)?;
        let (value, n) = match code {
            0..=15 => (u8::try_from(code).map_err(|_| Error::Invalid)?, 1),
            16 => {
                let prev = len
                    .checked_sub(1)
                    .and_then(|idx| lengths.get(idx))
                    .copied()
                    .ok_or(Error::Invalid)?;
                (prev, 3u32.saturating_add(bits.take(2)?))
            }
            17 => (0, 3u32.saturating_add(bits.take(3)?)),
            18 => (0, 11u32.saturating_add(bits.take(7)?)),
            _ => return Err(Error::Invalid),
        };
        let end = len.saturating_add(n as usize);
        if end > total {
            return Err(Error::Invalid);
        }
        lengths.get_mut(len..end).ok_or(Error::Invalid)?.fill(value);
        len = end;
    }
    if lengths.get(256) == Some(&0) {
        return Err(Error::Invalid);
    }
    let used = lengths.get(..total).ok_or(Error::Invalid)?;
    let (a, b) = used.split_at_checked(literals).ok_or(Error::Invalid)?;
    Ok((Tree::new(a, false)?, Tree::new(b, false)?))
}

fn compressed(
    bits: &mut Bits<'_>,
    lit: TreeRef<'_>,
    dist: TreeRef<'_>,
    out: &mut Vec<u8>,
    limit: usize,
    start: usize,
    window: usize,
) -> Result<()> {
    const LENGTHS: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    loop {
        let code = lit.symbol(bits)?;
        match code {
            0..=255 => {
                if out.len() >= limit {
                    return Err(Error::Limit);
                }
                out.push(u8::try_from(code).map_err(|_| Error::Invalid)?);
            }
            256 => return Ok(()),
            257..=285 => {
                let index = code.saturating_sub(257);
                let base = *LENGTHS.get(usize::from(index)).ok_or(Error::Invalid)?;
                let extra = if index == 28 {
                    0
                } else {
                    index.saturating_sub(4) / 4
                };
                let length = usize::from(base).saturating_add(
                    bits.take(u8::try_from(extra).map_err(|_| Error::Invalid)?)? as usize,
                );
                let code = dist.symbol(bits)?;
                if code >= 30 {
                    return Err(Error::Invalid);
                }
                let extra = (code / 2).saturating_sub(1);
                let base = if code < 4 {
                    u32::from(code) + 1
                } else {
                    ((2 + u32::from(code % 2)) << extra).saturating_add(1)
                };
                let distance = base
                    .saturating_add(bits.take(u8::try_from(extra).map_err(|_| Error::Invalid)?)?)
                    as usize;
                if distance > window || distance > out.len().saturating_sub(start) {
                    return Err(Error::Invalid);
                }
                if length > limit.saturating_sub(out.len()) {
                    return Err(Error::Limit);
                }
                copy_match(out, distance, length)?;
            }
            _ => return Err(Error::Invalid),
        }
    }
}
/// Appends the `length` bytes that start `distance` bytes before the end
/// of `out`. A match that does not overlap its own output is one
/// `extend_from_within`, a memory copy; an overlapping one repeats the
/// bytes one at a time (ADR 0168).
fn copy_match(out: &mut Vec<u8>, distance: usize, length: usize) -> Result<()> {
    let from = out.len().checked_sub(distance).ok_or(Error::Invalid)?;
    if distance >= length {
        out.extend_from_within(from..from.saturating_add(length));
        return Ok(());
    }
    for _ in 0..length {
        let byte = *out
            .get(out.len().saturating_sub(distance))
            .ok_or(Error::Invalid)?;
        out.push(byte);
    }
    Ok(())
}

pub(super) fn decode(
    input: &[u8],
    out: &mut Vec<u8>,
    limit: usize,
    window: usize,
) -> Result<usize> {
    let start = out.len();
    let mut bits = Bits {
        rest: input,
        pending: 0,
        available: 0,
    };
    loop {
        let last = bits.take(1)? != 0;
        match bits.take(2)? {
            0 => {
                let header = bits.aligned(4)?.first_chunk::<4>().ok_or(Error::Invalid)?;
                let &[a, b, c, d] = header;
                let len = u16::from_le_bytes([a, b]);
                if len != !u16::from_le_bytes([c, d]) {
                    return Err(Error::Invalid);
                }
                if usize::from(len) > limit.saturating_sub(out.len()) {
                    return Err(Error::Limit);
                }
                out.extend(bits.aligned(usize::from(len))?);
            }
            1 => {
                compressed(
                    &mut bits,
                    FIXED_LIT.as_ref(),
                    FIXED_DIST.as_ref(),
                    out,
                    limit,
                    start,
                    window,
                )?;
            }
            2 => {
                let (lit, dist) = dynamic(&mut bits)?;
                compressed(
                    &mut bits,
                    lit.as_ref(),
                    dist.as_ref(),
                    out,
                    limit,
                    start,
                    window,
                )?;
            }
            _ => return Err(Error::Invalid),
        }
        if last {
            return Ok(input.len().saturating_sub(bits.rest.len()));
        }
    }
}

#[cfg(test)]
#[allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation)]
mod adr0168_tests {
    use super::*;

    /// The match copy of `compressed` before ADR 0168: a byte at a time.
    fn old_copy(out: &mut Vec<u8>, distance: usize, length: usize) -> Result<()> {
        for _ in 0..length {
            let byte = *out
                .get(out.len().saturating_sub(distance))
                .ok_or(Error::Invalid)?;
            out.push(byte);
        }
        Ok(())
    }

    #[test]
    fn adr0168_i1_match_copy_matches_the_byte_loop() {
        let mut state = 0x3c6e_f372_fe94_f82bu64;
        let mut next = move || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        for history in [1usize, 2, 3, 4, 8, 31, 258, 300, 32768] {
            let start: Vec<u8> = (0..history).map(|_| (next() >> 24) as u8).collect();
            let mut cases = alloc::vec![
                (1, 3),
                (1, 258),
                (2, 3),
                (3, 3),
                (4, 4),
                (4, 5),
                (5, 4),
                (16, 15),
                (16, 16),
                (16, 17),
                (258, 258),
                (259, 258),
            ];
            for _ in 0..32 {
                let distance = 1 + (next() as usize) % history;
                let length = 3 + (next() as usize) % 256;
                cases.push((distance, length));
            }
            for (distance, length) in cases {
                if distance > history {
                    continue;
                }
                let mut old = start.clone();
                let a = old_copy(&mut old, distance, length);
                let mut new = start.clone();
                let b = copy_match(&mut new, distance, length);
                assert_eq!(a, b, "{history} {distance} {length}");
                assert_eq!(old, new, "{history} {distance} {length}");
            }
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod adr0246_tests {
    use super::*;

    #[test]
    fn adr0246_i3_tree_bounds_and_fixed_tables() {
        assert_eq!(FIXED_LIT, Tree::new(&fixed_lit_lengths(), true).unwrap());
        assert_eq!(FIXED_DIST, Tree::new(&[5; 32], true).unwrap());
        assert_eq!(Tree::<19>::new(&[16; 19], true).err(), Some(Error::Invalid));
        assert_eq!(Tree::<19>::new(&[1; 20], true).err(), Some(Error::Invalid));
        assert_eq!(Tree::<32>::new(&[0; 32], true).err(), Some(Error::Invalid));
        assert!(Tree::<32>::new(&[0; 32], false).is_ok());
        let mut single = [0u8; 32];
        single[0] = 1;
        assert!(Tree::<32>::new(&single, false).is_ok());
        single[0] = 2;
        assert_eq!(Tree::<32>::new(&single, false).err(), Some(Error::Invalid));
    }
}
