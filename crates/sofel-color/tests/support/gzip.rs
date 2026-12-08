//! Test-only gzip members for long runs of one byte (ADR 0181): a
//! prefix of literals, then the fill byte once and matches of distance 1,
//! in one fixed-Huffman DEFLATE block. Builds documents of gigabytes in a
//! few megabytes without a compression dependency.

struct Bits {
    out: Vec<u8>,
    acc: u64,
    n: u32,
}

impl Bits {
    /// Appends `len` bits of `v`, least significant first.
    fn put(&mut self, v: u64, len: u32) {
        self.acc |= v << self.n;
        self.n += len;
        while self.n >= 8 {
            self.out.push(self.acc as u8);
            self.acc >>= 8;
            self.n -= 8;
        }
    }
    /// Appends a Huffman code, most significant bit first.
    fn code(&mut self, code: u32, len: u32) {
        let reversed = (0..len).fold(0u64, |r, i| r | u64::from((code >> i) & 1) << (len - 1 - i));
        self.put(reversed, len);
    }
    fn literal(&mut self, byte: u8) {
        match byte {
            0..=143 => self.code(0x30 + u32::from(byte), 8),
            _ => self.code(0x190 + u32::from(byte) - 144, 9),
        }
    }
    /// A match of `len` (3..=258) bytes at distance 1.
    fn repeat(&mut self, len: usize) {
        const BASES: [usize; 29] = [
            3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99,
            115, 131, 163, 195, 227, 258,
        ];
        let index = BASES.iter().rposition(|&b| b <= len).unwrap();
        let index = if len == 258 { 28 } else { index.min(27) };
        let symbol = 257 + index as u32;
        if symbol < 280 {
            self.code(symbol - 256, 7);
        } else {
            self.code(0xc0 + symbol - 280, 8);
        }
        let extra = if index < 8 || index == 28 {
            0
        } else {
            (index as u32 - 4) / 4
        };
        self.put((len - BASES[index]) as u64, extra);
        // Distance code 0 (distance 1), five bits, no extra bits.
        self.code(0, 5);
    }
}

/// CRC-32 (IEEE) of `prefix` followed by `count` copies of `fill`.
fn crc32(prefix: &[u8], fill: u8, count: usize) -> u32 {
    let table: Vec<u32> = (0..256u32)
        .map(|i| {
            (0..8).fold(i, |c, _| {
                if c & 1 != 0 {
                    0xedb8_8320 ^ (c >> 1)
                } else {
                    c >> 1
                }
            })
        })
        .collect();
    let step = |c: u32, b: u8| table[((c ^ u32::from(b)) & 0xff) as usize] ^ (c >> 8);
    let c = prefix.iter().fold(!0u32, |c, &b| step(c, b));
    !(0..count).fold(c, |c, _| step(c, fill))
}

/// A gzip member whose content is `prefix` then `count` bytes of `fill`.
/// The CRC is computed only when `crc` is true (it is zero otherwise, for
/// documents that must be refused before their trailer is read).
pub fn gzip_run(prefix: &[u8], fill: u8, count: usize, crc: bool) -> Vec<u8> {
    let mut bits = Bits {
        out: vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff],
        acc: 0,
        n: 0,
    };
    // Final block, fixed Huffman codes.
    bits.put(1, 1);
    bits.put(1, 2);
    prefix.iter().for_each(|&b| bits.literal(b));
    let mut rest = count;
    if rest > 0 {
        bits.literal(fill);
        rest -= 1;
    }
    while rest >= 3 {
        // Never leave one or two bytes that a match cannot cover.
        let take = match rest {
            259 | 260 => rest - 3,
            _ => rest.min(258),
        };
        bits.repeat(take);
        rest -= take;
    }
    (0..rest).for_each(|_| bits.literal(fill));
    bits.code(0, 7);
    if bits.n > 0 {
        bits.put(0, 8 - bits.n);
    }
    let mut out = bits.out;
    let sum = if crc { crc32(prefix, fill, count) } else { 0 };
    out.extend(sum.to_le_bytes());
    out.extend(((prefix.len() + count) as u32).to_le_bytes());
    out
}

/// Replaces the ISIZE field, the last four bytes of `member`.
pub fn with_isize(mut member: Vec<u8>, isize: u32) -> Vec<u8> {
    let at = member.len() - 4;
    member[at..].copy_from_slice(&isize.to_le_bytes());
    member
}
