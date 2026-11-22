//! Small Type 1 face accepted by pinned FreeType 2.15.0.
#![allow(dead_code)]

pub fn sample() -> (Vec<u8>, Vec<u8>) {
    with_glyph_program(&[
        139, 248, 136, 13, 239, 239, 21, 239, 139, 5, 139, 239, 5, 39, 39, 5, 9, 14,
    ])
}

pub fn with_glyph_program(program: &[u8]) -> (Vec<u8>, Vec<u8>) {
    with_glyph_name(program, "A")
}

pub fn with_glyph_name(program: &[u8], name: &str) -> (Vec<u8>, Vec<u8>) {
    with_glyph_name_and_blues(program, name, "[]")
}

pub fn with_glyph_name_and_blues(program: &[u8], name: &str, blues: &str) -> (Vec<u8>, Vec<u8>) {
    with_glyphs_and_blues(&[(name, program)], &[(65, name)], blues)
}

/// A single glyph with extra Private dictionary entries.
pub fn with_glyph_program_and_private(program: &[u8], extras: &str) -> (Vec<u8>, Vec<u8>) {
    with_glyphs_and_blues_private(&[("A", program)], &[(65, "A")], "[]", extras)
}

/// A single glyph with BlueValues and extra Private dictionary entries.
pub fn with_glyph_program_and_blues_private(
    program: &[u8],
    blues: &str,
    extras: &str,
) -> (Vec<u8>, Vec<u8>) {
    with_glyphs_and_blues_private(&[("A", program)], &[(65, "A")], blues, extras)
}

/// A face with `.notdef` and the given named glyphs, in this order, and
/// the given encoding entries (code, name).
pub fn with_glyphs(glyphs: &[(&str, &[u8])], encoding: &[(u8, &str)]) -> (Vec<u8>, Vec<u8>) {
    with_glyphs_and_blues(glyphs, encoding, "[]")
}

/// [`with_glyphs`] with the Private dictionary's `/BlueValues` array.
pub fn with_glyphs_and_blues(
    glyphs: &[(&str, &[u8])],
    encoding: &[(u8, &str)],
    blues: &str,
) -> (Vec<u8>, Vec<u8>) {
    with_glyphs_and_blues_private(glyphs, encoding, blues, "")
}

fn with_glyphs_and_blues_private(
    glyphs: &[(&str, &[u8])],
    encoding: &[(u8, &str)],
    blues: &str,
    extras: &str,
) -> (Vec<u8>, Vec<u8>) {
    let mut header = b"%!PS-AdobeFont-1.0: Test 1.0\n\
11 dict begin\n/FontName /Test def\n/FontType 1 def\n/PaintType 0 def\n\
/FontMatrix [0.001 0 0 0.001 0 0] readonly def\n\
/FontBBox [0 0 200 200] readonly def\n/Encoding 256 array\n\
0 1 255 {1 index exch /.notdef put} for\n"
        .to_vec();
    for (code, name) in encoding {
        header.extend_from_slice(format!("dup {code} /{name} put\n").as_bytes());
    }
    header.extend_from_slice(b"readonly def\ncurrentdict end\ncurrentfile eexec\n");
    let notdef = [139, 248, 136, 13, 14];
    let private_size = if extras.is_empty() { 8 } else { 12 };
    let mut private = format!(
        "dup /Private {private_size} dict dup begin\n\
/RD {{string currentfile exch readstring pop}} executeonly def\n\
/ND {{noaccess def}} executeonly def\n/NP {{noaccess put}} executeonly def\n\
/lenIV -1 def\n/BlueValues {blues} def\n{extras}/Subrs 0 array\n\
/CharStrings {} dict dup begin\n/.notdef 5 RD ",
        glyphs.len().saturating_add(1)
    )
    .into_bytes();
    private.extend_from_slice(&notdef);
    for (name, program) in glyphs {
        private.extend_from_slice(format!(" ND\n/{name} {} RD ", program.len()).as_bytes());
        private.extend_from_slice(program);
    }
    private.extend_from_slice(
        b" ND\nend\nend\nreadonly put\nnoaccess put\n\
dup /FontName get exch definefont pop\nmark currentfile closefile\n",
    );
    let mut state = 55665u16;
    let cipher: Vec<u8> = b"ABCD"
        .iter()
        .chain(&private)
        .map(|plain| {
            let encoded = plain ^ (state >> 8) as u8;
            state = (u16::from(encoded).wrapping_add(state))
                .wrapping_mul(52845)
                .wrapping_add(22719);
            encoded
        })
        .collect();
    let mut pfa = header.clone();
    for chunk in cipher.chunks(32) {
        for byte in chunk {
            pfa.extend_from_slice(format!("{byte:02x}").as_bytes());
        }
        pfa.push(b'\n');
    }
    pfa.extend_from_slice(&[b'0'; 512]);
    pfa.extend_from_slice(b"\ncleartomark\n");
    let mut pfb = Vec::new();
    section(&mut pfb, 1, &header);
    section(&mut pfb, 2, &cipher);
    section(&mut pfb, 1, b"\ncleartomark\n");
    pfb.extend_from_slice(&[0x80, 3]);
    (pfa, pfb)
}

fn section(out: &mut Vec<u8>, kind: u8, bytes: &[u8]) {
    out.extend_from_slice(&[0x80, kind]);
    out.extend_from_slice(&u32::try_from(bytes.len()).unwrap_or(u32::MAX).to_le_bytes());
    out.extend_from_slice(bytes);
}
