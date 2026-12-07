use super::*;

#[derive(Default)]
struct Bits {
    bytes: Vec<u8>,
    pending: u8,
    used: u8,
}

impl Bits {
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

    fn symbol(&mut self, symbol: u16) {
        let (code, bits) = match symbol {
            0..=143 => (0x30u16.saturating_add(symbol), 8u32),
            144..=255 => (0x190u16.saturating_add(symbol.saturating_sub(144)), 9u32),
            256..=279 => (symbol.saturating_sub(256), 7u32),
            _ => (0xc0u16.saturating_add(symbol.saturating_sub(280)), 8u32),
        };
        let reversed = u32::from(code.reverse_bits()) >> 16u32.saturating_sub(bits);
        self.write(reversed, bits);
    }

    fn repeat(&mut self, len: u16) {
        // RFC 1951 section 3.2.5, literal/length codes 257..285.
        const BASE: [u16; 29] = [
            3, 4, 5, 6, 7, 8, 9, 10, 11, 13, 15, 17, 19, 23, 27, 31, 35, 43, 51, 59, 67, 83, 99,
            115, 131, 163, 195, 227, 258,
        ];
        let (index, &base) = BASE
            .iter()
            .enumerate()
            .rev()
            .find(|(_, n)| **n <= len)
            .unwrap_or((0, &3));
        let index = u16::try_from(index).unwrap_or_default();
        self.symbol(257u16.saturating_add(index));
        let extra = if index == 28 {
            0
        } else {
            index.saturating_sub(4) / 4
        };
        self.write(u32::from(len.saturating_sub(base)), u32::from(extra));
        self.write(0, 5); // distance code 0 (distance 1)
    }
}

struct ZlibEncoder {
    bits: Bits,
    last: Option<u8>,
    run: u16,
    adler_a: u32,
    adler_b: u32,
}

impl ZlibEncoder {
    fn new() -> Self {
        let mut bits = Bits {
            bytes: alloc::vec![0x78, 0x01],
            pending: 0,
            used: 0,
        };
        bits.write(3, 3); // BFINAL = 1, BTYPE = 01 (fixed Huffman)
        Self {
            bits,
            last: None,
            run: 0,
            adler_a: 1,
            adler_b: 0,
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
                self.bits.symbol(u16::from(prev));
            }
        }
        self.run = 0;
    }

    fn push_byte(&mut self, byte: u8) {
        self.adler_a = self.adler_a.wrapping_add(u32::from(byte)) % 65521;
        self.adler_b = self.adler_b.wrapping_add(self.adler_a) % 65521;
        if self.last == Some(byte) {
            self.run = self.run.saturating_add(1);
            if self.run == 258 {
                self.bits.repeat(258);
                self.run = 0;
            }
        } else {
            self.flush_run();
            self.bits.symbol(u16::from(byte));
            self.last = Some(byte);
        }
    }

    fn push_bytes(&mut self, bytes: &[u8]) {
        for &byte in bytes {
            self.push_byte(byte);
        }
    }

    fn finish(mut self) -> Vec<u8> {
        self.flush_run();
        self.bits.symbol(256);
        self.bits.align();
        let adler = (self.adler_b << 16) | self.adler_a;
        self.bits.bytes.extend_from_slice(&adler.to_be_bytes());
        self.bits.bytes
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

    let mut encoder = ZlibEncoder::new();
    for row in pixels.chunks_exact(row_bytes) {
        encoder.push_byte(0); // filter type 0 (None)
        encoder.push_bytes(row);
    }
    let compressed = encoder.finish();

    let [w0, w1, w2, w3] = width.to_be_bytes();
    let [h0, h1, h2, h3] = height.to_be_bytes();
    let ihdr = [w0, w1, w2, w3, h0, h1, h2, h3, 8, color_type, 0, 0, 0];

    let mut out = Vec::with_capacity(
        8usize
            .saturating_add(25)
            .saturating_add(compressed.len())
            .saturating_add(12)
            .saturating_add(12),
    );
    out.extend_from_slice(b"\x89PNG\r\n\x1a\n");
    write_chunk(&mut out, b"IHDR", &ihdr)?;
    for part in compressed.chunks(i32::MAX as usize) {
        write_chunk(&mut out, b"IDAT", part)?;
    }
    write_chunk(&mut out, b"IEND", &[])?;
    Ok(out)
}
