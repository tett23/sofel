//! Type 1 and CID inputs for the charstring limits of sofel ADR 0176.
//!
//! The Type 1 faces are `type1_triangle.pfa` with `/lenIV`, `/Subrs` and
//! the glyphs after `.notdef` replaced. The CID faces have the header of
//! the existing CID tests with a SubrMap added.
#![allow(dead_code)]

use std::format;
use std::vec;
use std::vec::Vec;

/// The face the Type 1 inputs start from.
pub const TRIANGLE: &[u8] = include_bytes!("../../../sofel-shape/tests/support/type1_triangle.pfa");

/// `hsbw` with side bearing 0 and advance 500: three non-outline tokens.
pub const HSBW: [u8; 4] = [139, 248, 136, 13];

/// The charstring number token for `value`.
pub fn number(value: i32) -> Vec<u8> {
    match value {
        -107..=107 => vec![u8::try_from(value + 139).unwrap_or(139)],
        _ => {
            let mut out = vec![255];
            out.extend_from_slice(&value.to_be_bytes());
            out
        }
    }
}

fn step(state: &mut u16, plain: u8) -> u8 {
    let cipher = plain ^ (*state >> 8) as u8;
    *state = u16::from(cipher)
        .wrapping_add(*state)
        .wrapping_mul(52845)
        .wrapping_add(22719);
    cipher
}

fn decrypt(cipher: &[u8], seed: u16) -> Vec<u8> {
    let mut state = seed;
    cipher
        .iter()
        .map(|&byte| {
            let plain = byte ^ (state >> 8) as u8;
            state = u16::from(byte)
                .wrapping_add(state)
                .wrapping_mul(52845)
                .wrapping_add(22719);
            plain
        })
        .collect()
}

fn encrypt(plain: &[u8], seed: u16) -> Vec<u8> {
    let mut state = seed;
    plain.iter().map(|&byte| step(&mut state, byte)).collect()
}

fn find(haystack: &[u8], needle: &[u8]) -> usize {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
        .unwrap_or(haystack.len())
}

fn charstring(program: &[u8], len_iv: i32) -> Vec<u8> {
    match usize::try_from(len_iv) {
        Ok(prefix) => {
            let mut plain = vec![0u8; prefix];
            plain.extend_from_slice(program);
            encrypt(&plain, 4330)
        }
        Err(_) => program.to_vec(),
    }
}

/// `type1_triangle.pfa` with `/lenIV len_iv`, the given `/Subrs`, and the
/// given glyphs after `.notdef`.
pub fn pfa(len_iv: i32, subrs: &[Vec<u8>], glyphs: &[(&str, Vec<u8>)]) -> Vec<u8> {
    let start = find(TRIANGLE, b"eexec\n").saturating_add(6);
    let header = TRIANGLE.get(..start).unwrap_or_default();
    let tail = TRIANGLE.get(start..).unwrap_or_default();
    let zeros = find(tail, &[b'0'; 64]);
    let hex: Vec<u8> = tail
        .get(..zeros)
        .unwrap_or_default()
        .iter()
        .copied()
        .filter(u8::is_ascii_hexdigit)
        .collect();
    let cipher: Vec<u8> = hex
        .chunks(2)
        .filter_map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok())
        .collect();
    let plain = decrypt(&cipher, 55665);
    let lead = plain.get(..4).unwrap_or_default();
    let private = plain.get(4..).unwrap_or_default();
    let subrs_at = find(private, b"/Subrs 0 array\n");
    let end_at = find(private, b"end\nend\n");
    let before = private.get(..subrs_at).unwrap_or_default();
    let after = private.get(end_at..).unwrap_or_default();
    let mut body = Vec::new();
    body.extend_from_slice(lead);
    body.extend_from_slice(
        &before
            .split(|&byte| byte == b'\n')
            .map(|line| {
                if line == b"/lenIV -1 def" {
                    format!("/lenIV {len_iv} def").into_bytes()
                } else {
                    line.to_vec()
                }
            })
            .collect::<Vec<_>>()
            .join(&b'\n'),
    );
    body.extend_from_slice(format!("/Subrs {} array\n", subrs.len()).as_bytes());
    for (index, subr) in subrs.iter().enumerate() {
        let bytes = charstring(subr, len_iv);
        body.extend_from_slice(format!("dup {index} {} RD ", bytes.len()).as_bytes());
        body.extend_from_slice(&bytes);
        body.extend_from_slice(b" NP\n");
    }
    body.extend_from_slice(
        format!(
            "/CharStrings {} dict dup begin\n",
            glyphs.len().saturating_add(1)
        )
        .as_bytes(),
    );
    for (name, program) in [(".notdef", vec![139, 248, 136, 13, 14])]
        .iter()
        .map(|(name, program)| (*name, program))
        .chain(glyphs.iter().map(|(name, program)| (*name, program)))
    {
        let bytes = charstring(program, len_iv);
        body.extend_from_slice(format!("/{name} {} RD ", bytes.len()).as_bytes());
        body.extend_from_slice(&bytes);
        body.extend_from_slice(b" ND\n");
    }
    body.extend_from_slice(after);
    let mut out = header.to_vec();
    for chunk in encrypt(&body, 55665).chunks(32) {
        for byte in chunk {
            out.extend_from_slice(format!("{byte:02x}").as_bytes());
        }
        out.push(b'\n');
    }
    out.extend_from_slice(tail.get(zeros..).unwrap_or_default());
    out
}

/// A CID-keyed face with one CID, `program`, and the given subroutines,
/// built like the existing CID tests with a SubrMap of 4-byte offsets.
pub fn cid(subrs: &[Vec<u8>], program: &[u8]) -> Vec<u8> {
    let map_len = 10usize;
    let subr_map = map_len;
    let first = subr_map.saturating_add(subrs.len().saturating_add(1).saturating_mul(4));
    let program_end = first.saturating_add(program.len());
    let mut data = Vec::new();
    for offset in [first, program_end] {
        data.push(0);
        data.extend_from_slice(&u32::try_from(offset).unwrap_or(u32::MAX).to_be_bytes());
    }
    let mut offset = program_end;
    for subr in subrs.iter().map(Some).chain([None]) {
        data.extend_from_slice(&u32::try_from(offset).unwrap_or(u32::MAX).to_be_bytes());
        offset = offset.saturating_add(subr.map_or(0, Vec::len));
    }
    data.extend_from_slice(program);
    for subr in subrs {
        data.extend_from_slice(subr);
    }
    let mut source = format!(
        "%!PS-Adobe-3.0 Resource-CIDFont\n\
/CIDFontName /TestCID def\n/CIDFontType 0 def\n\
/Registry (Adobe) def\n/Ordering (Identity) def\n/Supplement 0 def\n\
/CIDCount 1 def\n/FDBytes 1 def\n/GDBytes 4 def\n/CIDMapOffset 0 def\n\
/FDArray 1 array\n%ADOBeginFontDict\n\
dup 0 13 dict begin\n/FontName /TestCID def\n/FontType 1 def\n\
/FontMatrix [0.001 0 0 0.001 0 0] def\n\
/SubrCount {} def\n/SDBytes 4 def\n/SubrMapOffset {subr_map} def\n\
/Private 1 dict begin /lenIV -1 def end\n\
end put\n%ADOEndFontDict\ndef\n(Binary) {} StartData\n",
        subrs.len(),
        data.len()
    )
    .into_bytes();
    source.extend_from_slice(&data);
    source
}

/// Subroutine 0: 1000 times `0 drop`, then `return`.
const LEAF: i32 = 0;
/// Subroutine 1: 100 calls of subroutine 0, then `return`.
const BRANCH: i32 = 1;
/// Subroutine 2: 1000 `closepath`, then `return`.
const CLOSEPATHS: i32 = 2;
/// Subroutine 3: 100 times `0 drop`, then `return`.
const TWIG: i32 = 3;

const LEAF_TOKENS: u64 = 2001;
const BRANCH_TOKENS: u64 = 100 * (2 + LEAF_TOKENS) + 1;
const TWIG_TOKENS: u64 = 201;

/// The subroutines that [`body`] calls.
pub fn weight_subrs() -> Vec<Vec<u8>> {
    let drops = |count: usize| {
        let mut out = [139u8, 12, 18].repeat(count);
        out.push(11);
        out
    };
    let mut branch = [139u8 + LEAF as u8, 10].repeat(100);
    branch.push(11);
    let mut closepaths = vec![9u8; 1000];
    closepaths.push(11);
    vec![drops(1000), branch, closepaths, drops(100)]
}

fn call(subr: i32) -> Vec<u8> {
    let mut out = number(subr);
    out.push(10);
    out
}

/// Charstring bytes of exactly `non_outline` tokens that are not outline
/// operators and `outline` outline operators, with [`weight_subrs`],
/// leaving the operand stack empty.
pub fn body(non_outline: u64, outline: u64) -> Vec<u8> {
    let closepath_calls = outline / 1000;
    let mut left = non_outline.saturating_sub(closepath_calls * 3);
    let mut out = call(CLOSEPATHS).repeat(usize::try_from(closepath_calls).unwrap_or(0));
    out.extend(vec![9u8; usize::try_from(outline % 1000).unwrap_or(0)]);
    for (subr, tokens) in [
        (BRANCH, BRANCH_TOKENS),
        (LEAF, LEAF_TOKENS),
        (TWIG, TWIG_TOKENS),
    ] {
        let calls = left / (tokens + 2);
        out.extend(call(subr).repeat(usize::try_from(calls).unwrap_or(0)));
        left -= calls * (tokens + 2);
    }
    out.extend([139u8, 12, 18].repeat(usize::try_from(left / 2).unwrap_or(0)));
    if left % 2 == 1 {
        out.extend([12u8, 0]); // dotsection
    }
    out
}

/// A glyph whose weight (ADR 0176) is `2 * non_outline + outline`,
/// counting `hsbw` and `endchar` among the `non_outline` tokens.
pub fn glyph(non_outline: u64, outline: u64) -> Vec<u8> {
    let mut out = HSBW.to_vec();
    out.extend(body(non_outline.saturating_sub(4), outline));
    out.push(14);
    out
}

/// A `seac` glyph of the base `A` and the accent `acute` whose tokens
/// up to and including `seac` number `before_seac`.
pub fn seac_glyph(before_seac: u64) -> Vec<u8> {
    let mut out = HSBW.to_vec();
    out.extend(body(before_seac.saturating_sub(9), 0));
    // 30 80 20 65 194 seac: base A, accent acute.
    out.extend([169, 219, 159, 204, 247, 86, 12, 6]);
    out
}

/// `levels` subroutines where subroutine `i` calls `i + 1`, and a main
/// charstring that calls subroutine 0: the nesting depth is `levels`.
pub fn chain(levels: usize) -> (Vec<Vec<u8>>, Vec<u8>) {
    let subrs = (0..levels)
        .map(|level| {
            if level.saturating_add(1) < levels {
                let mut out = call(i32::try_from(level).unwrap_or(0).saturating_add(1));
                out.push(11);
                out
            } else {
                vec![11]
            }
        })
        .collect();
    let mut main = HSBW.to_vec();
    main.extend(call(0));
    main.extend([239, 239, 21, 239, 139, 5, 139, 239, 5, 9, 14]);
    (subrs, main)
}
