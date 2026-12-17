use super::*;

const ADLER_MOD: u32 = 65_521;
const ADLER_NMAX: usize = 5_552;

#[allow(clippy::indexing_slicing)] // Loop bounds `s < 256` into `[_; 256]`.
const LITERAL_CODES: [(u16, u32); 256] = {
    let mut table = [(0u16, 0u32); 256];
    let mut s = 0u16;
    while s < 256 {
        let (code, bits) = if s < 144 {
            (0x30u16.wrapping_add(s), 8u32)
        } else {
            (0x190u16.wrapping_add(s.wrapping_sub(144)), 9u32)
        };
        let rev = code.reverse_bits() >> 16u32.saturating_sub(bits);
        table[s as usize] = (rev, bits);
        s = s.wrapping_add(1);
    }
    table
};

#[allow(clippy::indexing_slicing)] // Loop bounds `len <= 258` and `idx < 29`.
const REPEAT_CODES: [(u32, u32); 259] = {
    const BASE: [u16; 29] = [
        3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99, 115,
        131, 163, 195, 227, 258,
    ];
    let mut table = [(0u32, 0u32); 259];
    let mut len = 3u16;
    while len <= 258 {
        let mut idx = 28u16;
        while idx > 0 && BASE[idx as usize] > len {
            idx = idx.wrapping_sub(1);
        }
        let base = BASE[idx as usize];
        let sym = 257u16.wrapping_add(idx);
        let (code, sym_bits) = if sym <= 279 {
            (sym.wrapping_sub(256), 7u32)
        } else {
            (0xc0u16.wrapping_add(sym.wrapping_sub(280)), 8u32)
        };
        let sym_rev = (code.reverse_bits() as u32) >> 16u32.saturating_sub(sym_bits);
        let extra_bits = if idx == 28 {
            0
        } else {
            (idx.saturating_sub(4) / 4) as u32
        };
        let extra_val = len.wrapping_sub(base) as u32;
        // sym_rev + extra_val + 5-bit distance code 0 (zero bits in MSBs).
        let packed = sym_rev | (extra_val << sym_bits);
        table[len as usize] = (packed, sym_bits.wrapping_add(extra_bits).wrapping_add(5));
        len = len.wrapping_add(1);
    }
    table
};

struct Bits<'a> {
    bytes: &'a mut Vec<u8>,
    pending: u64,
    used: u32,
}

impl<'a> Bits<'a> {
    fn new(bytes: &'a mut Vec<u8>) -> Self {
        Self {
            bytes,
            pending: 0,
            used: 0,
        }
    }

    #[inline]
    fn write(&mut self, value: u32, count: u32) {
        let mask = if count >= 32 {
            u64::MAX
        } else {
            (1u64 << count).wrapping_sub(1)
        };
        self.pending |= (u64::from(value) & mask) << (self.used & 31);
        self.used = self.used.wrapping_add(count);
        if self.used >= 32 {
            let [b0, b1, b2, b3, ..] = self.pending.to_le_bytes();
            self.bytes.extend_from_slice(&[b0, b1, b2, b3]);
            self.pending >>= 32;
            self.used = self.used.wrapping_sub(32);
        }
    }

    fn align(&mut self) {
        while self.used > 0 {
            self.bytes.push(self.pending.to_le_bytes()[0]);
            self.pending >>= 8;
            self.used = self.used.saturating_sub(8);
        }
    }

    #[inline]
    fn literal(&mut self, byte: u8) {
        if let Some(&(code, bits)) = LITERAL_CODES.get(usize::from(byte)) {
            self.write(u32::from(code), bits);
        }
    }

    fn symbol(&mut self, symbol: u16) {
        if symbol < 256 {
            if let Some(&(code, bits)) = LITERAL_CODES.get(usize::from(symbol)) {
                self.write(u32::from(code), bits);
            }
            return;
        }
        let (code, bits) = match symbol {
            256..=279 => (symbol.saturating_sub(256), 7u32),
            _ => (0xc0u16.saturating_add(symbol.saturating_sub(280)), 8u32),
        };
        let reversed = u32::from(code.reverse_bits()) >> 16u32.saturating_sub(bits);
        self.write(reversed, bits);
    }

    #[inline]
    fn repeat(&mut self, len: u16) {
        if let Some(&(packed, bits)) = REPEAT_CODES.get(usize::from(len)) {
            self.write(packed, bits);
        }
    }
}

struct Adler32 {
    s1: u32,
    s2: u32,
    rem: usize,
}

impl Adler32 {
    fn new() -> Self {
        Self {
            s1: 1,
            s2: 0,
            rem: ADLER_NMAX,
        }
    }

    #[inline]
    fn reduce(&mut self) {
        self.s1 %= ADLER_MOD;
        self.s2 %= ADLER_MOD;
        self.rem = ADLER_NMAX;
    }

    #[inline]
    fn push_zero(&mut self) {
        if self.rem == 0 {
            self.reduce();
        }
        self.s2 = self.s2.wrapping_add(self.s1);
        self.rem = self.rem.saturating_sub(1);
    }

    fn push_slice(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            if self.rem == 0 {
                self.reduce();
            }
            let n = data.len().min(self.rem);
            let (head, tail) = data.split_at(n);
            let (chunks, rest) = head.as_chunks::<16>();
            for &c in chunks {
                let b0 = u32::from(c[0]);
                let b1 = u32::from(c[1]);
                let b2 = u32::from(c[2]);
                let b3 = u32::from(c[3]);
                let b4 = u32::from(c[4]);
                let b5 = u32::from(c[5]);
                let b6 = u32::from(c[6]);
                let b7 = u32::from(c[7]);
                let b8 = u32::from(c[8]);
                let b9 = u32::from(c[9]);
                let b10 = u32::from(c[10]);
                let b11 = u32::from(c[11]);
                let b12 = u32::from(c[12]);
                let b13 = u32::from(c[13]);
                let b14 = u32::from(c[14]);
                let b15 = u32::from(c[15]);
                let sum1 = b0
                    .wrapping_add(b1)
                    .wrapping_add(b2)
                    .wrapping_add(b3)
                    .wrapping_add(b4)
                    .wrapping_add(b5)
                    .wrapping_add(b6)
                    .wrapping_add(b7)
                    .wrapping_add(b8)
                    .wrapping_add(b9)
                    .wrapping_add(b10)
                    .wrapping_add(b11)
                    .wrapping_add(b12)
                    .wrapping_add(b13)
                    .wrapping_add(b14)
                    .wrapping_add(b15);
                let sum2 = b0
                    .wrapping_mul(16)
                    .wrapping_add(b1.wrapping_mul(15))
                    .wrapping_add(b2.wrapping_mul(14))
                    .wrapping_add(b3.wrapping_mul(13))
                    .wrapping_add(b4.wrapping_mul(12))
                    .wrapping_add(b5.wrapping_mul(11))
                    .wrapping_add(b6.wrapping_mul(10))
                    .wrapping_add(b7.wrapping_mul(9))
                    .wrapping_add(b8.wrapping_mul(8))
                    .wrapping_add(b9.wrapping_mul(7))
                    .wrapping_add(b10.wrapping_mul(6))
                    .wrapping_add(b11.wrapping_mul(5))
                    .wrapping_add(b12.wrapping_mul(4))
                    .wrapping_add(b13.wrapping_mul(3))
                    .wrapping_add(b14.wrapping_mul(2))
                    .wrapping_add(b15);
                self.s2 = self
                    .s2
                    .wrapping_add(self.s1.wrapping_mul(16))
                    .wrapping_add(sum2);
                self.s1 = self.s1.wrapping_add(sum1);
            }
            for &b in rest {
                self.s1 = self.s1.wrapping_add(u32::from(b));
                self.s2 = self.s2.wrapping_add(self.s1);
            }
            self.rem = self.rem.saturating_sub(n);
            data = tail;
        }
    }

    fn finish(mut self) -> u32 {
        self.reduce();
        (self.s2 << 16) | self.s1
    }
}

struct ZlibEncoder<'a> {
    bits: Bits<'a>,
    last: Option<u8>,
    run: u16,
    adler: Adler32,
}

impl<'a> ZlibEncoder<'a> {
    fn new(out: &'a mut Vec<u8>) -> Self {
        out.extend_from_slice(&[0x78, 0x01]);
        let mut bits = Bits::new(out);
        bits.write(3, 3); // BFINAL = 1, BTYPE = 01 (fixed Huffman)
        Self {
            bits,
            last: None,
            run: 0,
            adler: Adler32::new(),
        }
    }

    fn flush_run(&mut self) {
        let Some(prev) = self.last else {
            return;
        };
        if self.run >= 3 {
            self.bits.repeat(self.run);
        } else {
            for _ in 0..self.run {
                self.bits.literal(prev);
            }
        }
        self.run = 0;
    }

    #[inline]
    fn push_single_deflate(&mut self, byte: u8) {
        if self.last == Some(byte) {
            self.run = self.run.saturating_add(1);
            if self.run == 258 {
                self.bits.repeat(258);
                self.run = 0;
            }
        } else {
            if self.run != 0 {
                self.flush_run();
            }
            self.bits.literal(byte);
            self.last = Some(byte);
        }
    }

    fn encode_slice(&mut self, bytes: &[u8]) {
        let mut i = 0usize;
        let len = bytes.len();
        while i < len {
            let Some(&b) = bytes.get(i) else {
                break;
            };
            if self.last == Some(b) {
                let rest = bytes.get(i..).unwrap_or(&[]);
                if rest.get(1) != Some(&b) {
                    self.run = self.run.saturating_add(1);
                    if self.run == 258 {
                        self.bits.repeat(258);
                        self.run = 0;
                    }
                    i = i.saturating_add(1);
                } else {
                    let k = rest.iter().position(|&x| x != b).unwrap_or(rest.len());
                    let total = usize::from(self.run).saturating_add(k);
                    let full = total / 258;
                    for _ in 0..full {
                        self.bits.repeat(258);
                    }
                    self.run = u16::try_from(total % 258).unwrap_or(0);
                    i = i.saturating_add(k);
                }
            } else {
                if self.run != 0 {
                    self.flush_run();
                }
                self.bits.literal(b);
                self.last = Some(b);
                i = i.saturating_add(1);
            }
        }
    }

    fn push_row(&mut self, row: &[u8]) {
        self.adler.push_zero();
        self.adler.push_slice(row);
        self.push_single_deflate(0);
        self.encode_slice(row);
    }

    fn finish(mut self) {
        self.flush_run();
        self.bits.symbol(256);
        self.bits.align();
        let adler = self.adler.finish();
        self.bits.bytes.extend_from_slice(&adler.to_be_bytes());
    }
}

fn write_chunk(out: &mut Vec<u8>, tag: &[u8; 4], data: &[u8]) -> Result<()> {
    let len = u32::try_from(data.len())
        .ok()
        .filter(|&n| n <= i32::MAX as u32)
        .ok_or(Error::Limit)?;
    out.extend_from_slice(&len.to_be_bytes());
    let crc_start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(data);
    let crc = sofel_inflate::crc32(out.get(crc_start..).ok_or(Error::Limit)?);
    out.extend_from_slice(&crc.to_be_bytes());
    Ok(())
}

pub(super) fn encode_png(
    width: u32,
    height: u32,
    color_type: u8,
    channels: usize,
    pixels: &[u8],
) -> Result<Vec<u8>> {
    if width == 0 || height == 0 || width > i32::MAX as u32 || height > i32::MAX as u32 {
        return Err(Error::Invalid);
    }
    let w = usize::try_from(width).map_err(|_| Error::Limit)?;
    let h = usize::try_from(height).map_err(|_| Error::Limit)?;
    let pixel_count = w.checked_mul(h).ok_or(Error::Limit)?;
    let expected_len = pixel_count.checked_mul(channels).ok_or(Error::Limit)?;
    if pixels.len() != expected_len {
        return Err(Error::Invalid);
    }
    let row_bytes = w.checked_mul(channels).ok_or(Error::Limit)?;
    if row_bytes == 0 {
        return Err(Error::Invalid);
    }

    // Worst-case RFC 1950 + fixed-Huffman byte count:
    // 2 (zlib header) + ceil((3 + 9 * filtered_len + 7) / 8) + 4 (Adler-32).
    let filtered_row = row_bytes.checked_add(1).ok_or(Error::Limit)?;
    let filtered_len = h.checked_mul(filtered_row).ok_or(Error::Limit)?;
    let worst_zlib = filtered_len
        .checked_add(filtered_len.saturating_add(17) / 8)
        .and_then(|n| n.checked_add(6))
        .ok_or(Error::Limit)?;

    let [w0, w1, w2, w3] = width.to_be_bytes();
    let [h0, h1, h2, h3] = height.to_be_bytes();
    let ihdr = [w0, w1, w2, w3, h0, h1, h2, h3, 8, color_type, 0, 0, 0];

    if worst_zlib <= i32::MAX as usize {
        // 8 (signature) + 25 (IHDR) + 12 (IDAT framing) + worst_zlib + 12 (IEND).
        let cap = worst_zlib.checked_add(57).ok_or(Error::Limit)?;
        let mut out = Vec::with_capacity(cap);
        out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        write_chunk(&mut out, b"IHDR", &ihdr)?;

        let idat_len_pos = out.len();
        out.extend_from_slice(&[0, 0, 0, 0]);
        let crc_start = out.len();
        out.extend_from_slice(b"IDAT");
        let idat_data_start = out.len();

        let mut encoder = ZlibEncoder::new(&mut out);
        for row in pixels.chunks_exact(row_bytes) {
            encoder.push_row(row);
        }
        encoder.finish();

        let idat_len = out.len().saturating_sub(idat_data_start);
        let idat_len_u32 = u32::try_from(idat_len)
            .ok()
            .filter(|&n| n <= i32::MAX as u32)
            .ok_or(Error::Limit)?;
        if let Some(len_slot) = out.get_mut(idat_len_pos..idat_len_pos.saturating_add(4)) {
            len_slot.copy_from_slice(&idat_len_u32.to_be_bytes());
        }
        let crc = sofel_inflate::crc32(out.get(crc_start..).ok_or(Error::Limit)?);
        out.extend_from_slice(&crc.to_be_bytes());
        write_chunk(&mut out, b"IEND", &[])?;
        Ok(out)
    } else {
        let mut compressed = Vec::with_capacity(worst_zlib);
        let mut encoder = ZlibEncoder::new(&mut compressed);
        for row in pixels.chunks_exact(row_bytes) {
            encoder.push_row(row);
        }
        encoder.finish();

        let idat_chunks = compressed.len().div_ceil(i32::MAX as usize).max(1);
        let cap = 8usize
            .saturating_add(25)
            .saturating_add(compressed.len())
            .saturating_add(idat_chunks.saturating_mul(12))
            .saturating_add(12);
        let mut out = Vec::with_capacity(cap);
        out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
        write_chunk(&mut out, b"IHDR", &ihdr)?;
        for part in compressed.chunks(i32::MAX as usize) {
            write_chunk(&mut out, b"IDAT", part)?;
        }
        write_chunk(&mut out, b"IEND", &[])?;
        Ok(out)
    }
}

#[cfg(test)]
mod adr0251_tests {
    use super::*;

    fn ref_adler32(data: &[u8]) -> u32 {
        let mut a = 1u32;
        let mut b = 0u32;
        for &byte in data {
            a = a.wrapping_add(u32::from(byte)) % 65_521;
            b = b.wrapping_add(a) % 65_521;
        }
        (b << 16) | a
    }

    #[derive(Default)]
    struct RefBits {
        bytes: Vec<u8>,
        pending: u8,
        used: u8,
    }

    impl RefBits {
        fn write(&mut self, mut value: u32, count: u32) {
            for _ in 0..count {
                self.pending |= u8::from(value & 1 != 0) << self.used;
                value >>= 1;
                self.used = self.used.saturating_add(1);
                if self.used == 8 {
                    self.align();
                }
            }
        }

        fn align(&mut self) {
            if self.used != 0 {
                self.bytes.push(self.pending);
                self.pending = 0;
                self.used = 0;
            }
        }
    }

    #[test]
    fn adr0251_i3_adler32_chunked_and_u64_bits_roundtrip() {
        let mut state = 0x1357_9bdfu32;
        let next_byte = |s: &mut u32| -> u8 {
            *s ^= *s << 13;
            *s ^= *s >> 17;
            *s ^= *s << 5;
            (*s >> 24).to_le_bytes()[0]
        };

        // Test Adler-32 around NMAX = 5552, multiples, and up to 65536 bytes.
        let max_buf: Vec<u8> = (0..65_536).map(|_| next_byte(&mut state)).collect();
        for len in (0usize..=64)
            .chain(5_540..=5_560)
            .chain([11_103, 11_104, 11_105, 65_536])
        {
            let slice = max_buf.get(..len).unwrap_or(&[]);
            let mut a = Adler32::new();
            a.push_slice(slice);
            assert_eq!(a.finish(), ref_adler32(slice), "len={len}");
        }

        // Test incremental push_zero + push_slice across 0..=5555 boundaries.
        let mut inc_raw = Vec::new();
        let mut inc_adler = Adler32::new();
        for step in 0..=256usize {
            let chunk_len = if step % 3 == 0 {
                5_552 / 2
            } else {
                step.saturating_mul(17) % 300
            };
            let row = max_buf.get(..chunk_len).unwrap_or(&[]);
            inc_raw.push(0);
            inc_raw.extend_from_slice(row);
            inc_adler.push_zero();
            inc_adler.push_slice(row);
        }
        assert_eq!(inc_adler.finish(), ref_adler32(&inc_raw));

        // Test u64 Bits writer against bit-by-bit RefBits for widths 0..=32.
        let mut ref_bits = RefBits::default();
        let mut out = Vec::new();
        {
            let mut bits = Bits::new(&mut out);
            for i in 0..2_000u32 {
                let count = (i % 32).saturating_add(1); // 1..=32 bits
                let val = i.wrapping_mul(0x9e37_79b9) ^ (i >> 3);
                ref_bits.write(val, count);
                bits.write(val, count);
            }
            ref_bits.align();
            bits.align();
        }
        assert_eq!(out, ref_bits.bytes);
    }
}
