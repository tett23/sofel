//! Test-only RFC 1951/1950/1952 stream builder for ADR 0246 boundary tests.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

pub struct BitWriter {
    pub bytes: Vec<u8>,
    acc: u64,
    bits: u8,
}

impl BitWriter {
    pub fn new() -> Self {
        Self {
            bytes: Vec::new(),
            acc: 0,
            bits: 0,
        }
    }

    pub fn put(&mut self, value: u32, len: u8) {
        self.acc |= u64::from(value) << self.bits;
        self.bits += len;
        while self.bits >= 8 {
            self.bytes.push(self.acc as u8);
            self.acc >>= 8;
            self.bits -= 8;
        }
    }

    pub fn put_msb(&mut self, code: u32, len: u8) {
        let rev = (0..len).fold(0u32, |acc, i| acc | (((code >> i) & 1) << (len - 1 - i)));
        self.put(rev, len);
    }

    pub fn align(&mut self) {
        if self.bits > 0 {
            self.bytes.push(self.acc as u8);
            self.acc = 0;
            self.bits = 0;
        }
    }

    pub fn finish(mut self) -> Vec<u8> {
        self.align();
        self.bytes
    }
}

pub fn canonical_codes(lengths: &[u8]) -> Vec<(u32, u8)> {
    let mut bl_count = [0u32; 16];
    for &len in lengths {
        if len > 0 {
            bl_count[usize::from(len)] += 1;
        }
    }
    let mut code = 0u32;
    let mut next_code = [0u32; 16];
    for bits in 1..=15 {
        code = (code + bl_count[bits - 1]) << 1;
        next_code[bits] = code;
    }
    lengths
        .iter()
        .map(|&len| {
            if len == 0 {
                (0, 0)
            } else {
                let c = next_code[usize::from(len)];
                next_code[usize::from(len)] += 1;
                (c, len)
            }
        })
        .collect()
}

/// Complete 286-symbol literal/length tree with lengths spanning 8..=15 bits.
pub fn max_lit_lengths() -> [u8; 286] {
    let mut lengths = [8u8; 286];
    for l in &mut lengths[232..279] {
        *l = 9;
    }
    lengths[279] = 10;
    lengths[280] = 11;
    lengths[281] = 12;
    lengths[282] = 13;
    lengths[283] = 14;
    lengths[284] = 15;
    lengths[285] = 15;
    lengths
}

/// Complete 32-symbol distance tree with lengths spanning 4..=15 bits.
pub fn max_dist_lengths() -> [u8; 32] {
    let mut lengths = [4u8; 32];
    for l in &mut lengths[10..21] {
        *l = 5;
    }
    for (idx, len) in (21..30).zip(6u8..=14) {
        lengths[idx] = len;
    }
    lengths[30] = 15;
    lengths[31] = 15;
    lengths
}

/// Complete 19-symbol code-length alphabet (14 of len 4, 3 of len 5, 2 of len 6).
pub fn order_lengths() -> [u8; 19] {
    let mut lengths = [4u8; 19];
    lengths[14] = 5;
    lengths[15] = 5;
    lengths[16] = 5;
    lengths[17] = 6;
    lengths[18] = 6;
    lengths
}

pub fn write_dynamic_header(
    bw: &mut BitWriter,
    lit_lengths: &[u8],
    dist_lengths: &[u8],
    cl_lengths: &[u8; 19],
) {
    bw.put((lit_lengths.len() - 257) as u32, 5);
    bw.put((dist_lengths.len() - 1) as u32, 5);
    bw.put(19 - 4, 4);

    let order = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    for idx in order {
        bw.put(u32::from(cl_lengths[idx]), 3);
    }

    let cl_codes = canonical_codes(cl_lengths);
    for &len in lit_lengths.iter().chain(dist_lengths.iter()) {
        let (c, l) = cl_codes[usize::from(len)];
        bw.put_msb(c, l);
    }
}

pub fn adler32(data: &[u8]) -> u32 {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in data {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    (s2 << 16) | s1
}

pub fn wrap_zlib(deflate_stream: &[u8], raw: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x9c];
    out.extend_from_slice(deflate_stream);
    out.extend_from_slice(&adler32(raw).to_be_bytes());
    out
}

pub fn wrap_gzip(deflate_stream: &[u8], raw: &[u8], isize_override: Option<u32>) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    out.extend_from_slice(deflate_stream);
    out.extend_from_slice(&sofel_inflate::crc32(raw).to_le_bytes());
    let isize = isize_override.unwrap_or(raw.len() as u32);
    out.extend_from_slice(&isize.to_le_bytes());
    out
}

pub fn fixed_literal(bw: &mut BitWriter, byte: u8) {
    if byte <= 143 {
        bw.put_msb(0x30 + u32::from(byte), 8);
    } else {
        bw.put_msb(0x190 + u32::from(byte - 144), 9);
    }
}

pub fn build_max_dynamic_block(bw: &mut BitWriter, last: bool, extra_literals: &[u8]) -> Vec<u8> {
    let lit_lengths = max_lit_lengths();
    let dist_lengths = max_dist_lengths();
    let cl_lengths = order_lengths();
    let lit_codes = canonical_codes(&lit_lengths);
    let dist_codes = canonical_codes(&dist_lengths);

    bw.put(u32::from(last), 1);
    bw.put(2, 2);
    write_dynamic_header(bw, &lit_lengths, &dist_lengths, &cl_lengths);

    let mut expected = Vec::new();
    for &b in extra_literals {
        let (c, l) = lit_codes[usize::from(b)];
        bw.put_msb(c, l);
        expected.push(b);
    }
    // Exercise 15-bit literal codes (284 and 285 -> length 258) and distance codes 0..=29.
    // Ensure history is large enough for distance code 29 (max distance 24577 + 8191 = 32768).
    let (c_zero, l_zero) = lit_codes[0];
    for _ in 0..32768 {
        bw.put_msb(c_zero, l_zero);
    }
    expected.extend(std::iter::repeat_n(0u8, 32768));
    // Emit a match of length 258 (symbol 285, 15-bit code) at distance 1 (code 0).
    let (c285, l285) = lit_codes[285];
    bw.put_msb(c285, l285);
    let (d0, dl0) = dist_codes[0];
    bw.put_msb(d0, dl0);
    expected.extend(std::iter::repeat_n(0u8, 258));

    // Emit a match of length 3 (symbol 257) at distance 24577 (code 29, 13 extra bits = 0).
    let (c257, l257) = lit_codes[257];
    bw.put_msb(c257, l257);
    let (d29, dl29) = dist_codes[29];
    bw.put_msb(d29, dl29);
    bw.put(0, 13);
    expected.extend(std::iter::repeat_n(0u8, 3));

    // Emit EOB (symbol 256).
    let (c256, l256) = lit_codes[256];
    bw.put_msb(c256, l256);
    expected
}
