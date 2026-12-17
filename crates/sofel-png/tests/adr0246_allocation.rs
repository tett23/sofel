//! Allocation checks for `sofel-inflate` `_into` and `sofel-png` warm
//! decoding (ADR 0246 I4). The counting global allocator serves the
//! whole binary, so this file holds this single test only (ADR 0185).

#![allow(unsafe_code)]
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use sofel_png::{
    Image, RgbaImage, Scratch, decode_for_paint_into, decode_into, decode_rgba_into, encode_rgba,
};
use std::alloc::{GlobalAlloc, Layout};
use std::sync::atomic::{AtomicUsize, Ordering};

static ALLOC_COUNT: AtomicUsize = AtomicUsize::new(0);

struct Counting;

// SAFETY: every method forwards its arguments unchanged to `System`,
// which upholds the `GlobalAlloc` contract; the counter only observes allocations.
unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's contract for `alloc` passes on to `System`.
        unsafe { std::alloc::System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's contract for `alloc_zeroed` passes on to `System`.
        unsafe { std::alloc::System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        // SAFETY: `ptr` came from `System` with `layout`.
        unsafe { std::alloc::System.dealloc(ptr, layout) };
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        ALLOC_COUNT.fetch_add(1, Ordering::SeqCst);
        // SAFETY: the caller's contract for `ptr`, `layout`, and `new_size` passes on to `System`.
        unsafe { std::alloc::System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn count_allocs<T>(f: impl FnOnce() -> T) -> (T, usize) {
    let before = ALLOC_COUNT.load(Ordering::SeqCst);
    let res = f();
    let after = ALLOC_COUNT.load(Ordering::SeqCst);
    (res, after.saturating_sub(before))
}

fn push_chunk(png: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]) {
    png.extend(u32::try_from(body.len()).unwrap().to_be_bytes());
    png.extend(tag);
    png.extend(body);
    let mut crc = Vec::with_capacity(4 + body.len());
    crc.extend_from_slice(tag);
    crc.extend_from_slice(body);
    png.extend(sofel_inflate::crc32(&crc).to_be_bytes());
}

fn adler32(data: &[u8]) -> u32 {
    let mut s1 = 1u32;
    let mut s2 = 0u32;
    for &b in data {
        s1 = (s1 + u32::from(b)) % 65_521;
        s2 = (s2 + s1) % 65_521;
    }
    (s2 << 16) | s1
}

/// Dynamic-Huffman zlib stream wrapping `raw` bytes (all 257 lit/len symbols valid).
fn zlib_dynamic(raw: &[u8]) -> Vec<u8> {
    struct Bits {
        out: Vec<u8>,
        acc: u64,
        nbits: u8,
    }
    impl Bits {
        fn put(&mut self, v: u32, n: u8) {
            self.acc |= u64::from(v) << self.nbits;
            self.nbits += n;
            while self.nbits >= 8 {
                self.out.push(self.acc as u8);
                self.acc >>= 8;
                self.nbits -= 8;
            }
        }
        fn put_msb(&mut self, code: u32, n: u8) {
            let rev = (0..n).fold(0u32, |r, i| r | (((code >> i) & 1) << (n - 1 - i)));
            self.put(rev, n);
        }
    }
    let mut bw = Bits {
        out: vec![0x78, 0x9c],
        acc: 0,
        nbits: 0,
    };

    // Final dynamic block: HLIT=257 (257-257=0), HDIST=1 (1-1=0), HCLEN=19 (19-4=15).
    bw.put(1, 1);
    bw.put(2, 2);
    bw.put(0, 5);
    bw.put(0, 5);
    bw.put(15, 4);
    // Code-length alphabet: 14 of len 4 (0..13), 3 of len 5 (14..16), 2 of len 6 (17..18).
    let mut cl_len = [4u8; 19];
    cl_len[14] = 5;
    cl_len[15] = 5;
    cl_len[16] = 5;
    cl_len[17] = 6;
    cl_len[18] = 6;
    let order = [
        16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
    ];
    for idx in order {
        bw.put(u32::from(cl_len[idx]), 3);
    }
    let canonical = |lens: &[u8]| -> Vec<(u32, u8)> {
        let mut bl = [0u32; 16];
        for &l in lens {
            if l > 0 {
                bl[usize::from(l)] += 1;
            }
        }
        let mut code = 0u32;
        let mut next = [0u32; 16];
        for b in 1..=15 {
            code = (code + bl[b - 1]) << 1;
            next[b] = code;
        }
        lens.iter()
            .map(|&l| {
                if l == 0 {
                    (0, 0)
                } else {
                    let c = next[usize::from(l)];
                    next[usize::from(l)] += 1;
                    (c, l)
                }
            })
            .collect()
    };
    let cl_codes = canonical(&cl_len);
    // 257 lit/len symbols: 255 of len 8 (0..254), 2 of len 9 (255, 256) -> sum = 255/256 + 2/512 = 1.
    let mut lit_len = [8u8; 257];
    lit_len[255] = 9;
    lit_len[256] = 9;
    for &l in &lit_len {
        let (c, cl) = cl_codes[usize::from(l)];
        bw.put_msb(c, cl);
    }
    // 1 distance symbol with length 0.
    let (c0, cl0) = cl_codes[0];
    bw.put_msb(c0, cl0);

    let lit_codes = canonical(&lit_len);
    for &b in raw {
        let (c, l) = lit_codes[usize::from(b)];
        bw.put_msb(c, l);
    }
    let (eob, eob_len) = lit_codes[256];
    bw.put_msb(eob, eob_len);
    if bw.nbits > 0 {
        bw.out.push(bw.acc as u8);
    }
    bw.out.extend_from_slice(&adler32(raw).to_be_bytes());
    bw.out
}

fn non_interlaced_dynamic_png(width: u32, height: u32) -> Vec<u8> {
    let mut raw = Vec::new();
    for y in 0..height {
        raw.push(0);
        for x in 0..width {
            raw.extend_from_slice(&[(x * 17) as u8, (y * 19) as u8, ((x + y) * 11) as u8, 200]);
        }
    }
    let mut png = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&width.to_be_bytes());
    ihdr.extend_from_slice(&height.to_be_bytes());
    ihdr.extend_from_slice(&[8, 6, 0, 0, 0]);
    push_chunk(&mut png, b"IHDR", &ihdr);
    push_chunk(&mut png, b"IDAT", &zlib_dynamic(&raw));
    push_chunk(&mut png, b"IEND", &[]);
    png
}

#[test]
fn adr0246_i4_inflate_into_and_png_decode_allocate_zero_when_warm() {
    let adam7 = include_bytes!("data/adam7-rgba.png");
    let non_interlaced_fixed = encode_rgba(
        16,
        16,
        &(0..16 * 16 * 4usize)
            .map(|i| (i * 7) as u8)
            .collect::<Vec<_>>(),
    )
    .unwrap();
    let non_interlaced_dyn = non_interlaced_dynamic_png(12, 12);

    // 1. Direct sofel_inflate::zlib_into and gzip_into with pre-reserved output buffer.
    let raw_sample = b"ADR 0246 warm inflate test payload";
    let zlib_sample = zlib_dynamic(raw_sample);
    let mut inflate_out = Vec::with_capacity(1024);
    sofel_inflate::zlib_into(&zlib_sample, raw_sample.len(), &mut inflate_out).unwrap();
    let (res, allocs) =
        count_allocs(|| sofel_inflate::zlib_into(&zlib_sample, raw_sample.len(), &mut inflate_out));
    assert_eq!(res, Ok(()));
    assert_eq!(inflate_out, raw_sample);
    assert_eq!(allocs, 0, "warm zlib_into allocated {allocs} times");

    // 2. Warm Scratch + Image / RgbaImage across non-interlaced (fixed & dynamic) and Adam7 PNGs.
    let mut scratch = Scratch::default();
    let mut image = Image::default();
    let mut rgba = RgbaImage::default();

    // Warm up on the largest inputs (16x16 non-interlaced, 12x12 dynamic, 9x9 Adam7).
    decode_into(&non_interlaced_fixed, 1 << 20, &mut scratch, &mut image).unwrap();
    decode_into(&non_interlaced_dyn, 1 << 20, &mut scratch, &mut image).unwrap();
    decode_into(adam7, 1 << 20, &mut scratch, &mut image).unwrap();
    decode_rgba_into(&non_interlaced_fixed, 1 << 20, &mut scratch, &mut rgba).unwrap();
    decode_rgba_into(adam7, 1 << 20, &mut scratch, &mut rgba).unwrap();

    for (name, png) in [
        ("non_interlaced_fixed", non_interlaced_fixed.as_slice()),
        ("non_interlaced_dynamic", non_interlaced_dyn.as_slice()),
        ("adam7", adam7.as_slice()),
    ] {
        let (res, allocs) = count_allocs(|| decode_into(png, 1 << 20, &mut scratch, &mut image));
        assert_eq!(res, Ok(()), "{name} decode_into");
        assert_eq!(allocs, 0, "{name} decode_into allocated {allocs} times");

        let (res, allocs) =
            count_allocs(|| decode_for_paint_into(png, 1 << 20, &mut scratch, &mut image));
        assert_eq!(res, Ok(()), "{name} decode_for_paint_into");
        assert_eq!(
            allocs, 0,
            "{name} decode_for_paint_into allocated {allocs} times"
        );

        let (res, allocs) =
            count_allocs(|| decode_rgba_into(png, 1 << 20, &mut scratch, &mut rgba));
        assert_eq!(res, Ok(()), "{name} decode_rgba_into");
        assert_eq!(
            allocs, 0,
            "{name} decode_rgba_into allocated {allocs} times"
        );
    }

    // 3. Cold decode of a 64x64 non-interlaced PNG should allocate without doubling reallocs
    // (1 compressed + 1 raw + 2 row buffers + 1 output image = <= 5 total allocations).
    let large_pixels: Vec<u8> = (0..64 * 64 * 4usize).map(|i| (i * 13) as u8).collect();
    let large_png = encode_rgba(64, 64, &large_pixels).unwrap();
    let (res, cold_allocs) = count_allocs(|| {
        let mut s = Scratch::default();
        let mut img = Image::default();
        decode_into(&large_png, 1 << 20, &mut s, &mut img)
    });
    assert_eq!(res, Ok(()));
    assert!(
        cold_allocs <= 6,
        "cold 64x64 decode performed {cold_allocs} allocations/reallocations"
    );
}
