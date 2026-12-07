//! FreeType TrueType driver policies for native hinting (sofel ADR 0064).
//! The known face names and table signatures are from ttobjs.c, FreeType Project License.
use sofel_font::{
    Font,
    read::{Tag, validate::checksum},
};

const FAMILIES: &[&str] = &[
    "cpop",
    "DFGirl-W6-WIN-BF",
    "DFGothic-EB",
    "DFGyoSho-Lt",
    "DFHei",
    "DFHSGothic-W5",
    "DFHSMincho-W3",
    "DFHSMincho-W7",
    "DFKaiSho-SB",
    "DFKaiShu",
    "DFKai-SB",
    "DFMing",
    "DLC",
    "HuaTianKaiTi?",
    "HuaTianSongTi?",
    "Ming(for ISO10646)",
    "MingLiU",
    "MingMedium",
    "PMingLiU",
    "MingLi43",
];
#[rustfmt::skip]
const SIGNATURES: &[[(u32,usize);3]] = &[
    [(0x05BCF058, 0x000002E4), (0x28233BF1, 0x000087C4), (0xA344A1EA, 0x000001E1)],
    [(0x05BCF058, 0x000002E4), (0x28233BF1, 0x000087C4), (0xA344A1EB, 0x000001E1)],
    [(0x12C3EBB2, 0x00000350), (0xB680EE64, 0x000087A7), (0xCE939563, 0x00000758)],
    [(0x11E5EAD4, 0x00000350), (0xCE5956E9, 0x0000BC85), (0x8272F416, 0x00000045)],
    [(0x1257EB46, 0x00000350), (0xF699D160, 0x0000715F), (0xD222F568, 0x000003BC)],
    [(0x1262EB4E, 0x00000350), (0xE86A5D64, 0x00007940), (0x7850F729, 0x000005FF)],
    [(0x122DEB0A, 0x00000350), (0x3D16328A, 0x0000859B), (0xA93FC33B, 0x000002CB)],
    [(0x125FEB26, 0x00000350), (0xA5ACC982, 0x00007EE1), (0x90999196, 0x0000041F)],
    [(0x11E5EAD4, 0x00000350), (0x5A30CA3B, 0x00009063), (0x13A42602, 0x0000007E)],
    [(0x11E5EAD4, 0x00000350), (0xA6E78C01, 0x00008998), (0x13A42602, 0x0000007E)],
    [(0x11E5EAD4, 0x00000360), (0x9DB282B2, 0x0000C06E), (0x53E6D7CA, 0x00000082)],
    [(0x1243EB18, 0x00000350), (0xBA0A8C30, 0x000074AD), (0xF3D83409, 0x0000037B)],
    [(0x07DCF546, 0x00000308), (0x40FE7C90, 0x00008E2A), (0x608174B5, 0x0000007A)],
    [(0xEB891238, 0x00000308), (0xD2E4DCD4, 0x0000676F), (0x8EA5F293, 0x000003B8)],
    [(0xFFFBFFFC, 0x00000008), (0x9C9E48B8, 0x0000BEA2), (0x70020112, 0x00000008)],
    [(0xFFFBFFFC, 0x00000008), (0x0A5A0483, 0x00017C39), (0x70020112, 0x00000008)],
    [(0x00000000, 0x00000000), (0x40C92555, 0x000000E5), (0xA39B58E3, 0x0000117C)],
    [(0x00000000, 0x00000000), (0x33C41652, 0x000000E5), (0x26D6C52A, 0x00000F6A)],
    [(0x00000000, 0x00000000), (0x6DB1651D, 0x0000019D), (0x6C6E4B03, 0x00002492)],
    [(0x00000000, 0x00000000), (0x40C92555, 0x000000E5), (0xDE51FAD0, 0x0000117C)],
    [(0x00000000, 0x00000000), (0x85E47664, 0x000000E5), (0xA6C62831, 0x00001CAA)],
    [(0x00000000, 0x00000000), (0x2D891CFD, 0x0000019D), (0xA0604633, 0x00001DE8)],
    [(0x00000000, 0x00000000), (0x40AA774C, 0x000001CB), (0x9B5CAA96, 0x00001F9A)],
    [(0x00000000, 0x00000000), (0x0D3DE9CB, 0x00000141), (0xD4127766, 0x00002280)],
    [(0x00000000, 0x00000000), (0x4A692698, 0x000001F0), (0x340D4346, 0x00001FCA)],
    [(0x00000000, 0x00000000), (0xCD34C604, 0x00000166), (0x6CF31046, 0x000022B0)],
    [(0x00000000, 0x00000000), (0x5DA75315, 0x0000019D), (0x40745A5F, 0x000022E0)],
    [(0x00000000, 0x00000000), (0xF055FC48, 0x000001C2), (0x3900DED3, 0x00001E18)],
    [(0x00170003, 0x00000060), (0xDBB4306E, 0x000058AA), (0xD643482A, 0x00000035)],
    [(0x1269EB58, 0x00000350), (0x5CD5957A, 0x00006A4E), (0xF758323A, 0x00000380)],
    [(0x122FEB0B, 0x00000350), (0x7F10919A, 0x000070A9), (0x7CD7E7B7, 0x0000025C)],
];

// sfobjs.c's tt_face_get_name: Windows English, then Macintosh, then
// Unicode; the last English record wins. Family names use ASCII, with
// non-ASCII code units replaced by '?', rather than UTF-8 name lookup.
fn ascii_name<'a>(font: &Font<'a>, id: u16) -> Option<AsciiName<'a>> {
    let mut apple_roman = None;
    let mut apple_english = None;
    let mut windows = None;
    let mut unicode = None;
    let mut english = false;
    for record in font.sfnt_names() {
        if record.name_id != id || record.string.is_empty() {
            continue;
        }
        match record.platform_id {
            0 | 2 => unicode = Some(record),
            1 if record.language_id == 0 => apple_english = Some(record),
            1 if record.encoding_id == 0 => apple_roman = Some(record),
            3 if windows.is_none() || record.language_id & 0x3ff == 9 => {
                if matches!(record.encoding_id, 0 | 1 | 10) {
                    english = record.language_id & 0x3ff == 9;
                    windows = Some(record);
                }
            }
            _ => {}
        }
    }
    let apple = apple_english.or(apple_roman);
    let chosen = if windows.is_some() && (apple.is_none() || english) {
        windows
    } else {
        apple.or(unicode)
    }?;
    let string = chosen.string;
    let wide = chosen.platform_id != 1;
    // A zero code unit ends the name.
    let len = if wide {
        let (pairs, _) = string.as_chunks::<2>();
        pairs.iter().take_while(|&&v| v != [0, 0]).count()
    } else {
        string.iter().take_while(|&&v| v != 0).count()
    };
    Some(AsciiName {
        string,
        wide,
        start: 0,
        len,
    })
}

/// A family name read in place as FreeType's ASCII copy of it: code units
/// `start..start + len` of the record's string, one byte each on the
/// Macintosh platform and two (big-endian) on the others. It holds no
/// copy (ADR 0166).
#[derive(Clone, Copy)]
struct AsciiName<'a> {
    string: &'a [u8],
    wide: bool,
    start: usize,
    len: usize,
}

impl AsciiName<'_> {
    /// Code unit `index` as ASCII; non-ASCII code units read as '?'.
    fn at(&self, index: usize) -> Option<u8> {
        let index = self.start.checked_add(index)?;
        let code = if self.wide {
            let (pairs, _) = self.string.as_chunks::<2>();
            u16::from_be_bytes(*pairs.get(index)?)
        } else {
            u16::from(*self.string.get(index)?)
        };
        Some(if (32..=127).contains(&code) {
            u8::try_from(code).unwrap_or(b'?')
        } else {
            b'?'
        })
    }

    /// The name without the subset prefix of six capitals and `+`.
    fn without_subset_prefix(self) -> Self {
        let prefixed = self.len > 7
            && (0..6).all(|i| self.at(i).is_some_and(|c| c.is_ascii_uppercase()))
            && self.at(6) == Some(b'+');
        match (prefixed, self.start.checked_add(7), self.len.checked_sub(7)) {
            (true, Some(start), Some(len)) => Self { start, len, ..self },
            _ => self,
        }
    }

    fn contains(&self, needle: &[u8]) -> bool {
        self.len.checked_sub(needle.len()).is_some_and(|last| {
            (0..=last).any(|from| {
                needle
                    .iter()
                    .enumerate()
                    .all(|(i, &c)| from.checked_add(i).and_then(|i| self.at(i)) == Some(c))
            })
        })
    }
}

pub(super) fn tricky(font: &Font<'_>) -> bool {
    let wws = font
        .os2()
        .is_some_and(|table| table.fs_selection() & 256 != 0);
    let ids: &[u16] = if wws { &[16, 1] } else { &[21, 16, 1] };
    if let Some(family) = ids.iter().find_map(|&id| ascii_name(font, id)) {
        let name = family.without_subset_prefix();
        if FAMILIES
            .iter()
            .any(|family| name.contains(family.as_bytes()))
        {
            return true;
        }
    }
    let tags = [Tag::new(b"cvt "), Tag::new(b"fpgm"), Tag::new(b"prep")];
    let tables = tags.map(|t| font.table(t).unwrap_or_default());
    let lengths = tables.map(<[u8]>::len);
    let mut sums = None;
    SIGNATURES.iter().any(|id| {
        if lengths != id.map(|(_, len)| len) {
            return false;
        }
        let actual = sums.get_or_insert_with(|| {
            tags.map(|tag| checksum(tag, font.table(tag).unwrap_or_default()))
        });
        *actual == id.map(|(sum, _)| sum)
    })
}

pub(super) fn gasp(data: &[u8], ppem: u16) -> Option<u16> {
    let ([vh, vl, ch, cl], ranges) = data.split_first_chunk::<4>()?;
    if u16::from_be_bytes([*vh, *vl]) != 1 {
        return None;
    }
    let count = usize::from(u16::from_be_bytes([*ch, *cl]));
    let records = ranges.as_chunks::<4>().0.get(..count)?;
    records.iter().find_map(|&[hi, lo, fh, fl]| {
        (ppem <= u16::from_be_bytes([hi, lo])).then(|| u16::from_be_bytes([fh, fl]))
    })
}

pub(super) fn device_width(font: &Font<'_>, glyph: u32, ppem: u16) -> Option<i32> {
    use sofel_font::read::post;
    if font
        .table(post::TAG)
        .and_then(|b| post::Post::new(b).ok())
        .is_some_and(|p| p.is_fixed_pitch() != 0)
    {
        return None;
    }
    let (header, records) = font.table(Tag::new(b"hdmx"))?.split_first_chunk::<8>()?;
    let [_, _, ch, cl, a, b, c, d] = *header;
    let count = usize::from(u16::from_be_bytes([ch, cl]));
    let mut size = u32::from_be_bytes([a, b, c, d]);
    if size >= 0xffff0000 {
        size &= 0xffff;
    }
    if !(1..=255).contains(&count) || size != font.num_glyphs().checked_add(5)? & !3 {
        return None;
    }
    let record = records
        .chunks_exact(usize::try_from(size).ok()?)
        .take(count)
        .find(|r| r.first().copied().map(u16::from) == Some(ppem))?;
    Some(i32::from(*record.get(usize::try_from(glyph).ok()?.checked_add(2)?)?) << 6)
}

#[cfg(test)]
mod tests {
    #![allow(
        clippy::arithmetic_side_effects,
        clippy::cast_possible_truncation,
        clippy::indexing_slicing,
        clippy::unwrap_used,
        clippy::panic
    )]
    extern crate std;
    use alloc::{string::String, vec, vec::Vec};
    use sofel_font::{Font, read::Tag, read::validate::checksum};

    /// The judgment before ADR 0166, kept as the reference for I1.
    mod reference {
        use super::super::{FAMILIES, SIGNATURES};
        use sofel_font::{
            Font,
            read::{Tag, validate::checksum},
        };

        fn ascii_name(font: &Font<'_>, id: u16) -> Option<alloc::vec::Vec<u8>> {
            let mut apple_roman = None;
            let mut apple_english = None;
            let mut windows = None;
            let mut unicode = None;
            let mut english = false;
            for record in (0..font.sfnt_name_count()).filter_map(|n| font.sfnt_name(n)) {
                if record.name_id != id || record.string.is_empty() {
                    continue;
                }
                match record.platform_id {
                    0 | 2 => unicode = Some(record),
                    1 if record.language_id == 0 => apple_english = Some(record),
                    1 if record.encoding_id == 0 => apple_roman = Some(record),
                    3 if windows.is_none() || record.language_id & 0x3ff == 9 => {
                        if matches!(record.encoding_id, 0 | 1 | 10) {
                            english = record.language_id & 0x3ff == 9;
                            windows = Some(record);
                        }
                    }
                    _ => {}
                }
            }
            let apple = apple_english.or(apple_roman);
            let chosen = if windows.is_some() && (apple.is_none() || english) {
                windows
            } else {
                apple.or(unicode)
            }?;
            let ascii = |code: u16| {
                if (32..=127).contains(&code) {
                    u8::try_from(code).unwrap_or(b'?')
                } else {
                    b'?'
                }
            };
            Some(if chosen.platform_id == 1 {
                chosen
                    .string
                    .iter()
                    .copied()
                    .take_while(|&v| v != 0)
                    .map(|v| ascii(u16::from(v)))
                    .collect()
            } else {
                chosen
                    .string
                    .as_chunks::<2>()
                    .0
                    .iter()
                    .map(|&v| u16::from_be_bytes(v))
                    .take_while(|&v| v != 0)
                    .map(ascii)
                    .collect()
            })
        }

        pub(super) fn tricky(font: &Font<'_>) -> bool {
            let wws = font
                .os2()
                .is_some_and(|table| table.fs_selection() & 256 != 0);
            let ids: &[u16] = if wws { &[16, 1] } else { &[21, 16, 1] };
            if let Some(family) = ids.iter().find_map(|&id| ascii_name(font, id)) {
                let name = if family
                    .get(..6)
                    .is_some_and(|s| s.iter().all(u8::is_ascii_uppercase))
                    && family.get(6) == Some(&b'+')
                    && family.len() > 7
                {
                    family.get(7..).unwrap_or_default()
                } else {
                    &family
                };
                if FAMILIES
                    .iter()
                    .any(|family| name.windows(family.len()).any(|s| s == family.as_bytes()))
                {
                    return true;
                }
            }
            let tags = [Tag::new(b"cvt "), Tag::new(b"fpgm"), Tag::new(b"prep")];
            let tables = tags.map(|t| font.table(t).unwrap_or_default());
            let lengths = tables.map(<[u8]>::len);
            let mut sums = None;
            SIGNATURES.iter().any(|id| {
                if lengths != id.map(|(_, len)| len) {
                    return false;
                }
                let actual = sums.get_or_insert_with(|| {
                    tags.map(|tag| checksum(tag, font.table(tag).unwrap_or_default()))
                });
                *actual == id.map(|(sum, _)| sum)
            })
        }
    }

    type Record = (u16, u16, u16, u16, Vec<u8>);

    fn sfnt(version: &[u8; 4], mut tables: Vec<([u8; 4], Vec<u8>)>) -> Vec<u8> {
        let mut head = vec![0; 54];
        head[1] = 1;
        head[18] = 0x04;
        tables.push((*b"head", head));
        tables.sort_by_key(|(tag, _)| *tag);
        let count = tables.len();
        let mut out = Vec::new();
        out.extend(version);
        out.extend((count as u16).to_be_bytes());
        out.extend([0; 6]);
        let start = 12 + 16 * count;
        let mut data = Vec::new();
        for (tag, table) in &tables {
            out.extend(tag);
            out.extend(checksum(Tag::new(tag), table).to_be_bytes());
            out.extend(((start + data.len()) as u32).to_be_bytes());
            out.extend((table.len() as u32).to_be_bytes());
            data.extend(table);
            while data.len() % 4 != 0 {
                data.push(0);
            }
        }
        out.extend(data);
        out
    }

    fn name(records: &[Record]) -> Vec<u8> {
        let mut out = Vec::new();
        out.extend(0u16.to_be_bytes());
        out.extend((records.len() as u16).to_be_bytes());
        out.extend((6 + 12 * records.len() as u16).to_be_bytes());
        let mut strings: Vec<u8> = Vec::new();
        for (platform, encoding, language, id, string) in records {
            for v in [
                *platform,
                *encoding,
                *language,
                *id,
                string.len() as u16,
                strings.len() as u16,
            ] {
                out.extend(v.to_be_bytes());
            }
            strings.extend(string);
        }
        out.extend(strings);
        out
    }

    fn os2(fs_selection: u16) -> Vec<u8> {
        let mut out = vec![0; 78];
        out[62..64].copy_from_slice(&fs_selection.to_be_bytes());
        out
    }

    fn utf16(s: &str) -> Vec<u8> {
        s.encode_utf16().flat_map(u16::to_be_bytes).collect()
    }

    fn win(id: u16, s: &str) -> Record {
        (3, 1, 0x409, id, utf16(s))
    }

    /// A table of `len` bytes whose checksum is `sum`.
    fn summed(sum: u32, len: usize) -> Vec<u8> {
        let mut out = vec![0; len];
        out[..4].copy_from_slice(&sum.to_be_bytes());
        out
    }

    /// Checks that the judgment and the decisions `Outlines` holds equal
    /// the reference, and returns the reference.
    fn check(case: &str, data: &[u8], index: u32) -> bool {
        let font = Font::new(data, index).unwrap();
        let expected = reference::tricky(&font);
        assert_eq!(super::tricky(&font), expected, "{case}");
        // The single pass yields the records sfnt_name gives one by one.
        fn fields(r: sofel_font::SfntName<'_>) -> (u16, u16, u16, u16, &[u8]) {
            (
                r.platform_id,
                r.encoding_id,
                r.language_id,
                r.name_id,
                r.string,
            )
        }
        assert!(
            font.sfnt_names().map(fields).eq((0..font.sfnt_name_count())
                .filter_map(|n| font.sfnt_name(n))
                .map(fields)),
            "{case}"
        );
        let outlines = crate::Outlines::new(font.default_instance());
        let glyf = matches!(outlines.format, crate::Format::Glyf);
        // The automatic hinter's entry checks the format first.
        assert_eq!(outlines.tricky, glyf && expected, "{case}");
        // The native interpreter judged every face it prepared.
        assert_eq!(outlines.native_tricky(), expected, "{case}");
        assert_eq!(
            outlines.with_location(outlines.location).tricky,
            outlines.tricky,
            "{case}"
        );
        expected
    }

    #[test]
    fn adr0166_i1_tricky_decision_matches_reference_on_hand_built_fonts() {
        let mut odd = utf16("DLC");
        odd.push(b'x');
        let cases: Vec<(&str, Option<u16>, Vec<Record>, bool)> = vec![
            ("listed family", None, vec![win(1, "MingLiU")], true),
            (
                "listed family, WWS",
                Some(256),
                vec![win(1, "MingLiU")],
                true,
            ),
            (
                "listed family inside a name",
                None,
                vec![win(1, "xxDFKaiShuyy")],
                true,
            ),
            ("ordinary family", None, vec![win(1, "Ordinary")], false),
            (
                "ordinary family, WWS",
                Some(256),
                vec![win(1, "Ordinary")],
                false,
            ),
            (
                "family 21 first without WWS",
                Some(0),
                vec![win(21, "Ordinary"), win(1, "MingLiU")],
                false,
            ),
            (
                "family 21 skipped with WWS",
                Some(256),
                vec![win(21, "Ordinary"), win(1, "MingLiU")],
                true,
            ),
            (
                "family 16 before 1",
                Some(256),
                vec![win(16, "DFKaiShu"), win(1, "Ordinary")],
                true,
            ),
            ("subset prefix", None, vec![win(1, "ABCDEF+MingLiU")], true),
            (
                "subset prefix hides a family",
                None,
                vec![win(1, "DLCABC+Ordinary")],
                false,
            ),
            (
                "prefix with nothing after",
                None,
                vec![win(1, "DLCABC+")],
                true,
            ),
            (
                "lowercase prefix",
                None,
                vec![win(1, "DLCABc+Ordinary")],
                true,
            ),
            ("short prefix", None, vec![win(1, "DLCAB+Ordinary")], true),
            (
                "listed family after a prefix",
                None,
                vec![win(1, "ABCDEF+cpop")],
                true,
            ),
            (
                "non-ASCII replaced",
                None,
                vec![win(1, "HuaTianKaiTi字")],
                true,
            ),
            (
                "replacement mark required",
                None,
                vec![win(1, "HuaTianKaiTi")],
                false,
            ),
            (
                "zero ends a UTF-16 name",
                None,
                vec![win(1, "Ming\0LiU")],
                false,
            ),
            ("odd UTF-16 length", None, vec![(3, 1, 0x409, 1, odd)], true),
            (
                "Japanese Windows loses to Macintosh",
                None,
                vec![
                    (3, 1, 0x411, 1, utf16("MingLiU")),
                    (1, 0, 0, 1, b"Ordinary".to_vec()),
                ],
                false,
            ),
            (
                "English Windows wins over Macintosh",
                None,
                vec![win(1, "Ordinary"), (1, 0, 0, 1, b"MingLiU".to_vec())],
                false,
            ),
            (
                "Macintosh only",
                None,
                vec![(1, 0, 0, 1, b"MingLiU".to_vec())],
                true,
            ),
            (
                "Macintosh Roman, other language",
                None,
                vec![(1, 0, 11, 1, b"MingLiU".to_vec())],
                true,
            ),
            (
                "zero ends a Macintosh name",
                None,
                vec![(1, 0, 0, 1, b"Ming\0LiU".to_vec())],
                false,
            ),
            (
                "Unicode only",
                None,
                vec![(0, 3, 0, 1, utf16("DFHei"))],
                true,
            ),
            (
                "Windows symbol",
                None,
                vec![(3, 0, 0x409, 1, utf16("DFHei"))],
                true,
            ),
            (
                "Windows other encoding",
                None,
                vec![(3, 2, 0x409, 1, utf16("DFHei"))],
                false,
            ),
            (
                "empty string skipped",
                None,
                vec![win(1, ""), (0, 3, 0, 1, utf16("DFHei"))],
                true,
            ),
            ("empty family", None, vec![win(1, "\0")], false),
            ("no name records", None, vec![], false),
        ];
        for (case, fs_selection, records, expected) in cases {
            let mut tables = vec![(*b"name", name(&records))];
            if let Some(fs) = fs_selection {
                tables.push((*b"OS/2", os2(fs)));
            }
            let data = sfnt(&[0, 1, 0, 0], tables.clone());
            assert_eq!(check(case, &data, 0), expected, "{case}");
            // A font without glyf (OTTO) gets the same answers.
            let data = sfnt(b"OTTO", tables);
            assert_eq!(check(case, &data, 0), expected, "{case}, OTTO");
        }

        let signature = |cvt: Vec<u8>, fpgm: Vec<u8>, prep: Vec<u8>| {
            let mut tables = vec![(*b"name", name(&[win(1, "Ordinary")]))];
            for (tag, table) in [(*b"cvt ", cvt), (*b"fpgm", fpgm), (*b"prep", prep)] {
                if !table.is_empty() {
                    tables.push((tag, table));
                }
            }
            tables
        };
        let cases = [
            (
                "signature without cvt",
                signature(
                    vec![],
                    summed(0x40C9_2555, 0xE5),
                    summed(0xA39B_58E3, 0x117C),
                ),
                true,
            ),
            (
                "signature with all three",
                signature(
                    summed(0xFFFB_FFFC, 8),
                    summed(0x9C9E_48B8, 0xBEA2),
                    summed(0x7002_0112, 8),
                ),
                true,
            ),
            (
                "lengths match, checksum differs",
                signature(
                    vec![],
                    summed(0x40C9_2555, 0xE5),
                    summed(0xA39B_58E4, 0x117C),
                ),
                false,
            ),
            (
                "checksums match, length differs",
                signature(
                    vec![],
                    summed(0x40C9_2555, 0xE6),
                    summed(0xA39B_58E3, 0x117C),
                ),
                false,
            ),
            (
                "no hinting tables",
                signature(vec![], vec![], vec![]),
                false,
            ),
        ];
        for (case, tables, expected) in cases {
            let data = sfnt(&[0, 1, 0, 0], tables.clone());
            assert_eq!(check(case, &data, 0), expected, "{case}");
            let data = sfnt(b"OTTO", tables);
            assert_eq!(check(case, &data, 0), expected, "{case}, OTTO");
        }

        // No name table, with and without glyf.
        assert!(!check("no name table", &sfnt(&[0, 1, 0, 0], vec![]), 0));
        assert!(!check("no name table, OTTO", &sfnt(b"OTTO", vec![]), 0));
    }

    #[test]
    fn adr0166_i1_tricky_decision_matches_reference_on_test_fonts() {
        use std::path::PathBuf;
        let root = std::env::var_os("SOFEL_TESTDATA").map_or_else(
            || PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"),
            PathBuf::from,
        );
        let mut pending = vec![root.join("harfbuzz/test"), root.join("harfbuzz/perf/fonts")];
        let mut faces = 0usize;
        while let Some(dir) = pending.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else {
                continue;
            };
            for path in entries.flatten().map(|e| e.path()) {
                if path.is_dir() {
                    pending.push(path);
                    continue;
                }
                let extension = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_ascii_lowercase);
                if !matches!(extension.as_deref(), Some("ttf" | "otf" | "ttc" | "otc")) {
                    continue;
                }
                let data = std::fs::read(&path).unwrap();
                for index in 0..256 {
                    if Font::new(&data, index).is_err() {
                        break;
                    }
                    let case: String = std::format!("{} #{index}", path.display());
                    check(&case, &data, index);
                    faces += 1;
                }
            }
        }
        assert!(
            faces > 0 || std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
            "no test fonts under {}",
            root.display()
        );
    }
}
