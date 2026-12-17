#![allow(clippy::unwrap_used, clippy::indexing_slicing)]
#[path = "support/deflate.rs"]
mod support;
use sofel_inflate::{Error, deflate, gzip, zlib};
#[test]
fn i1_i3_decode_block_types_with_output_limits() {
    let message = b"OpenType\n".repeat(1300);
    let mut stored = vec![1];
    let len = u16::try_from(message.len()).unwrap();
    stored.extend(len.to_le_bytes());
    stored.extend((!len).to_le_bytes());
    stored.extend(&message);
    assert_eq!(deflate(&stored, message.len()).unwrap(), message);
    assert!(deflate(&stored, message.len() - 1).is_err());
    assert_eq!(
        deflate(
            &[
                243, 47, 72, 205, 11, 169, 44, 72, 229, 242, 31, 101, 140, 50, 70, 25, 163, 140,
                81, 198, 40, 99, 148, 49, 202, 24, 101, 140, 50, 70, 25, 163, 140, 81, 198, 40, 99,
                148, 49, 202, 24, 101, 140, 50, 70, 25, 163, 140, 81, 198, 40, 99, 148, 49, 202,
                24, 101, 140, 50, 70, 25, 163, 140, 81, 198, 40, 99, 148, 49, 202, 24, 101, 140,
                50, 70, 25, 163, 140, 81, 198, 40, 99, 148, 49, 202, 24, 101, 140, 50, 70, 25, 163,
                140, 81, 6, 181, 25, 0
            ],
            message.len()
        )
        .unwrap(),
        message
    );
    assert!(
        deflate(
            &[
                243, 47, 72, 205, 11, 169, 44, 72, 229, 242, 31, 101, 140, 50, 70, 25, 163, 140,
                81, 198, 40, 99, 148, 49, 202, 24, 101, 140, 50, 70, 25, 163, 140, 81, 198, 40, 99,
                148, 49, 202, 24, 101, 140, 50, 70, 25, 163, 140, 81, 198, 40, 99, 148, 49, 202,
                24, 101, 140, 50, 70, 25, 163, 140, 81, 198, 40, 99, 148, 49, 202, 24, 101, 140,
                50, 70, 25, 163, 140, 81, 198, 40, 99, 148, 49, 202, 24, 101, 140, 50, 70, 25, 163,
                140, 81, 6, 181, 25, 0
            ],
            message.len() - 1
        )
        .is_err()
    );
    assert_eq!(
        deflate(
            &[
                237, 198, 33, 17, 0, 64, 8, 0, 48, 255, 229, 48, 95, 1, 203, 97, 105, 79, 9, 228,
                166, 22, 157, 245, 167, 243, 133, 136, 136, 136, 136, 136, 136, 136, 136, 136, 136,
                136, 136, 136, 136, 136, 136, 136, 136, 136, 136, 136, 136, 92, 103, 1
            ],
            message.len()
        )
        .unwrap(),
        message
    );
    assert!(
        deflate(
            &[
                237, 198, 33, 17, 0, 64, 8, 0, 48, 255, 229, 48, 95, 1, 203, 97, 105, 79, 9, 228,
                166, 22, 157, 245, 167, 243, 133, 136, 136, 136, 136, 136, 136, 136, 136, 136, 136,
                136, 136, 136, 136, 136, 136, 136, 136, 136, 136, 136, 136, 92, 103, 1
            ],
            message.len() - 1
        )
        .is_err()
    );
}
#[test]
fn i1_i3_wrappers_verify_trailers_and_gzip_members() {
    let good = &[120, 156, 11, 14, 115, 7, 0, 1, 239, 0, 241];
    assert_eq!(zlib(good, 3).unwrap(), b"SVG");
    let mut corrupt = good.to_vec();
    *corrupt.last_mut().unwrap() ^= 1;
    assert!(zlib(&corrupt, 3).is_err());
    let good = &[
        31, 139, 8, 0, 0, 0, 0, 0, 0, 255, 11, 14, 115, 7, 0, 26, 103, 226, 149, 3, 0, 0, 0,
    ];
    assert_eq!(gzip(good, 3).unwrap(), b"SVG");
    assert_eq!(
        gzip(&[good.as_slice(), good.as_slice()].concat(), 6).unwrap(),
        b"SVGSVG"
    );
    let mut bad = good.to_vec();
    bad[15] ^= 1;
    assert!(gzip(&bad, 3).is_err());
}

#[test]
fn adr0246_i1_i3_stack_inflate_matches_rfc1951_boundaries() {
    // 1. Mixed stored + fixed + dynamic (max HLIT=286, HDIST=32, 15-bit codes) stream.
    let mut bw = support::BitWriter::new();
    let stored = b"stored-prefix";
    bw.put(0, 1);
    bw.put(0, 2);
    bw.align();
    let slen = u16::try_from(stored.len()).unwrap();
    bw.bytes.extend_from_slice(&slen.to_le_bytes());
    bw.bytes.extend_from_slice(&(!slen).to_le_bytes());
    bw.bytes.extend_from_slice(stored);

    bw.put(0, 1);
    bw.put(1, 2);
    let fixed = b"fixed-middle";
    for &b in fixed {
        support::fixed_literal(&mut bw, b);
    }
    bw.put_msb(0, 7);

    let dyn_expected = support::build_max_dynamic_block(&mut bw, true, b"dynamic-suffix");
    let stream = bw.finish();

    let mut expected = Vec::new();
    expected.extend_from_slice(stored);
    expected.extend_from_slice(fixed);
    expected.extend_from_slice(&dyn_expected);

    assert_eq!(deflate(&stream, expected.len()).unwrap(), expected);
    assert_eq!(deflate(&stream, expected.len() - 1), Err(Error::Limit));
    let z = support::wrap_zlib(&stream, &expected);
    assert_eq!(zlib(&z, expected.len()).unwrap(), expected);
    let g = support::wrap_gzip(&stream, &expected, None);
    assert_eq!(gzip(&g, expected.len()).unwrap(), expected);

    // 2. Single-symbol distance tree (HDIST=1, length=1) and empty distance tree (HDIST=1, length=0).
    for dist_len in [0u8, 1u8] {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(2, 2);
        let lit_lengths = support::max_lit_lengths();
        let dist_lengths = [dist_len];
        let cl_lengths = support::order_lengths();
        support::write_dynamic_header(&mut bw, &lit_lengths, &dist_lengths, &cl_lengths);
        let lit_codes = support::canonical_codes(&lit_lengths);
        for &b in b"ok" {
            let (c, l) = lit_codes[usize::from(b)];
            bw.put_msb(c, l);
        }
        if dist_len == 1 {
            let (c257, l257) = lit_codes[257];
            bw.put_msb(c257, l257);
            bw.put_msb(0, 1);
        }
        let (c256, l256) = lit_codes[256];
        bw.put_msb(c256, l256);
        let raw = bw.finish();
        let want: &[u8] = if dist_len == 1 { b"okkkk" } else { b"ok" };
        assert_eq!(deflate(&raw, 64).unwrap(), want);
    }

    // 3. Invalid Huffman trees must return Err(Error::Invalid) without panicking.
    // 3a. Empty code-length tree (all 19 lengths = 0).
    {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(2, 2);
        bw.put(0, 5);
        bw.put(0, 5);
        bw.put(15, 4);
        for _ in 0..19 {
            bw.put(0, 3);
        }
        assert_eq!(deflate(&bw.finish(), 64), Err(Error::Invalid));
    }

    // 3b. Incomplete code-length tree.
    {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(2, 2);
        bw.put(0, 5);
        bw.put(0, 5);
        bw.put(0, 4);
        bw.put(2, 3);
        bw.put(2, 3);
        bw.put(2, 3);
        bw.put(0, 3);
        assert_eq!(deflate(&bw.finish(), 64), Err(Error::Invalid));
    }

    // 3c. Oversubscribed lit/len tree.
    {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(2, 2);
        let mut lit_lengths = [0u8; 257];
        lit_lengths[0] = 1;
        lit_lengths[1] = 1;
        lit_lengths[256] = 1;
        let dist_lengths = [0u8; 1];
        let cl_lengths = support::order_lengths();
        support::write_dynamic_header(&mut bw, &lit_lengths, &dist_lengths, &cl_lengths);
        assert_eq!(deflate(&bw.finish(), 64), Err(Error::Invalid));
    }

    // 3d. Incomplete lit/len tree with >1 symbols (no oversubscription, nonzero remaining slots).
    {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(2, 2);
        let mut lit_lengths = [0u8; 257];
        lit_lengths[0] = 2;
        lit_lengths[256] = 2;
        let dist_lengths = [0u8; 1];
        let cl_lengths = support::order_lengths();
        support::write_dynamic_header(&mut bw, &lit_lengths, &dist_lengths, &cl_lengths);
        assert_eq!(deflate(&bw.finish(), 64), Err(Error::Invalid));
    }

    // 3e. Single-symbol distance tree with length 2 (invalid per RFC 1951).
    {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(2, 2);
        let lit_lengths = support::max_lit_lengths();
        let dist_lengths = [2u8];
        let cl_lengths = support::order_lengths();
        support::write_dynamic_header(&mut bw, &lit_lengths, &dist_lengths, &cl_lengths);
        assert_eq!(deflate(&bw.finish(), 64), Err(Error::Invalid));
    }

    // 3f. HLIT > 286 (HLIT = 287).
    {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(2, 2);
        bw.put(30, 5); // 257 + 30 = 287
        bw.put(0, 5);
        bw.put(0, 4);
        assert_eq!(deflate(&bw.finish(), 64), Err(Error::Invalid));
    }

    // 3g. RLE code 18 overflowing total = HLIT + HDIST.
    {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(2, 2);
        bw.put(0, 5); // 257
        bw.put(0, 5); // 1 -> total = 258
        bw.put(15, 4); // 19
        let cl_lengths = support::order_lengths();
        let order = [
            16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
        ];
        for idx in order {
            bw.put(u32::from(cl_lengths[idx]), 3);
        }
        let cl_codes = support::canonical_codes(&cl_lengths);
        // Repeat 0 for 138 times twice (276 > 258).
        for _ in 0..2 {
            let (c18, l18) = cl_codes[18];
            bw.put_msb(c18, l18);
            bw.put(127, 7);
        }
        assert_eq!(deflate(&bw.finish(), 64), Err(Error::Invalid));
    }

    // 3h. Code 16 at first position (no prior length).
    {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(2, 2);
        bw.put(0, 5);
        bw.put(0, 5);
        bw.put(15, 4);
        let cl_lengths = support::order_lengths();
        let order = [
            16, 17, 18, 0, 8, 7, 9, 6, 10, 5, 11, 4, 12, 3, 13, 2, 14, 1, 15,
        ];
        for idx in order {
            bw.put(u32::from(cl_lengths[idx]), 3);
        }
        let cl_codes = support::canonical_codes(&cl_lengths);
        let (c16, l16) = cl_codes[16];
        bw.put_msb(c16, l16);
        bw.put(0, 2);
        assert_eq!(deflate(&bw.finish(), 64), Err(Error::Invalid));
    }

    // 3i. Symbol 256 (EOB) assigned length 0.
    {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(2, 2);
        let mut lit_lengths = support::max_lit_lengths();
        lit_lengths[256] = 0;
        let dist_lengths = support::max_dist_lengths();
        let cl_lengths = support::order_lengths();
        support::write_dynamic_header(&mut bw, &lit_lengths, &dist_lengths, &cl_lengths);
        assert_eq!(deflate(&bw.finish(), 64), Err(Error::Invalid));
    }

    // 3j. Distance codes 30/31 used in dynamic and fixed blocks must fail.
    {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(2, 2);
        let lit_lengths = support::max_lit_lengths();
        let dist_lengths = support::max_dist_lengths();
        let cl_lengths = support::order_lengths();
        support::write_dynamic_header(&mut bw, &lit_lengths, &dist_lengths, &cl_lengths);
        let lit_codes = support::canonical_codes(&lit_lengths);
        let dist_codes = support::canonical_codes(&dist_lengths);
        let (c65, l65) = lit_codes[usize::from(b'A')];
        bw.put_msb(c65, l65);
        let (c257, l257) = lit_codes[257];
        bw.put_msb(c257, l257);
        let (d30, dl30) = dist_codes[30];
        bw.put_msb(d30, dl30);
        assert_eq!(deflate(&bw.finish(), 64), Err(Error::Invalid));
    }
    {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(1, 2);
        support::fixed_literal(&mut bw, b'A');
        // Fixed symbol 286 (code 0xc6 = 198 in 8 bits).
        bw.put_msb(0xc6, 8);
        assert_eq!(deflate(&bw.finish(), 64), Err(Error::Invalid));
    }
    {
        let mut bw = support::BitWriter::new();
        bw.put(1, 1);
        bw.put(1, 2);
        support::fixed_literal(&mut bw, b'A');
        // Length 3 (symbol 257 -> 7-bit 1) + reserved fixed distance code 30.
        bw.put_msb(1, 7);
        bw.put_msb(30, 5);
        assert_eq!(deflate(&bw.finish(), 64), Err(Error::Invalid));
    }

    // 4. Forged gzip ISIZE keeps limit and checksum semantics unchanged (I1).
    let mut small = support::BitWriter::new();
    small.put(1, 1);
    small.put(1, 2);
    for &b in b"hello" {
        support::fixed_literal(&mut small, b);
    }
    small.put_msb(0, 7);
    let small_stream = small.finish();

    let forged_high = support::wrap_gzip(&small_stream, b"hello", Some(10_000));
    assert_eq!(gzip(&forged_high, 5), Err(Error::Checksum));
    assert_eq!(gzip(&forged_high, 4), Err(Error::Limit));

    let forged_low = support::wrap_gzip(&small_stream, b"hello", Some(1));
    assert_eq!(gzip(&forged_low, 5), Err(Error::Checksum));
    assert_eq!(gzip(&forged_low, 4), Err(Error::Limit));

    let m1 = support::wrap_gzip(&small_stream, b"hello", None);
    let mut small2 = support::BitWriter::new();
    small2.put(1, 1);
    small2.put(1, 2);
    for &b in b"!" {
        support::fixed_literal(&mut small2, b);
    }
    small2.put_msb(0, 7);
    let m2 = support::wrap_gzip(&small2.finish(), b"!", None);
    let multi = [m1.as_slice(), m2.as_slice()].concat();
    assert_eq!(gzip(&multi, 6).unwrap(), b"hello!");
    assert_eq!(gzip(&multi, 5), Err(Error::Limit));
}
