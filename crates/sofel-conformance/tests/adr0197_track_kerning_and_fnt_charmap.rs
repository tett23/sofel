//! Saturated AFM track kerning and the charmap of a Windows FNT face,
//! compared with pinned FreeType through `ft-dump` (root ADR 0197).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

use std::fmt::Write;
use std::path::{Path, PathBuf};
use std::process::Command;

use sofel_conformance::paths;
use sofel_font::{BitmapFormat, TrackKerning, Type1Face, Type1Source};
use sofel_geom::Fixed;

fn legacy(name: &str) -> PathBuf {
    paths::testdata().join("extra-fonts/fonts").join(name)
}

/// Writes `bytes` to a file of its own for `ft-dump`.
fn scratch(name: &str, bytes: &[u8]) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("sofel-adr0197-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join(name);
    std::fs::write(&path, bytes).unwrap();
    path
}

fn ft_dump(args: &[&Path]) -> String {
    let output = Command::new(paths::ft_dump()).args(args).output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

// ------------------------------------------------------ track kerning (I1)

/// Degree 2: equal sizes, a positive smallest amount and a larger
/// largest amount. Degree -2: equal sizes, a smallest amount of -3 and a
/// smaller largest amount. Degree 0: equal sizes and a smallest amount of
/// 0. Degree 1: an interpolated range. No line has degree -3 or 3.
const TRACKS: &str = "StartFontMetrics 4.1
FontName CMR10
StartKernData
StartTrackKern 4
TrackKern 2 20 1 20 3
TrackKern -2 20 -3 20 -4
TrackKern 0 10 0 10 5
TrackKern 1 5 -0.1 50 -4.0
EndTrackKern
StartKernPairs 1
KPX A V -80
EndKernPairs
EndKernData
EndFontMetrics
";

fn cmr10_with(afm: &'static str) -> Type1Face<'static> {
    let bytes: &'static [u8] = std::fs::read(legacy("cmr10.pfb")).unwrap().leak();
    let source: &'static Type1Source = Box::leak(Box::new(
        Type1Source::parse_pfb(bytes, bytes.len() * 8).unwrap(),
    ));
    let mut face = Type1Face::new(source).unwrap();
    face.attach_afm(afm.as_bytes()).unwrap();
    face
}

/// `ft-dump --track-kerning` on cmr10 and `afm` with its values saturated
/// to 32 bits, and sofel's lines; both leave out FreeType's error codes.
/// Also gives `ft-dump`'s raw output.
fn track_lines(afm: &'static str, name: &str) -> (String, String, String) {
    let path = scratch(name, afm.as_bytes());
    let text = ft_dump(&[Path::new("--track-kerning"), &legacy("cmr10.pfb"), &path]);
    // FreeType keeps the result in a 64-bit `long` (LP64); sofel's 16.16
    // `Fixed` saturates it to 32 bits.
    let freetype = text
        .lines()
        .map(|line| match line.split(' ').collect::<Vec<_>>()[..] {
            ["track", degree, points, _, "none"] => format!("track {degree} {points} none\n"),
            ["track", degree, points, _, value] => {
                let value = value.parse::<i64>().unwrap();
                let value = value.clamp(i32::MIN.into(), i32::MAX.into());
                format!("track {degree} {points} {value}\n")
            }
            _ => format!("{line}\n"),
        })
        .collect();
    let face = cmr10_with(afm);
    let mut ours = String::from("attach 0\n");
    for degree in -3..=3 {
        for points in 1..=100 {
            match face.track_kerning(Fixed(points << 16), degree) {
                Some(v) => writeln!(ours, "track {degree} {points} {}", v.0).unwrap(),
                None => writeln!(ours, "track {degree} {points} none").unwrap(),
            }
        }
    }
    (freetype, ours, text)
}

#[test]
fn adr0197_i1_track_kerning_saturates_freetype() {
    let (freetype, ours, text) = track_lines(TRACKS, "saturate.afm");
    assert_eq!(freetype, ours);
    // The saturating lines do go outside 32 bits in FreeType.
    for (degree, value) in [
        (2, 0x7FFF_FFFF_i64 + 0x1_0000),
        (-2, -0x7FFF_FFFF - 0x3_0000),
    ] {
        let line = format!("track {degree} 20 0 {value}");
        assert!(text.lines().any(|l| l == line), "{line}");
    }
    // FreeType keeps no AFM data without kerning pairs, so no line counts.
    let unpaired: &'static str = TRACKS
        .replace("StartKernPairs 1\nKPX A V -80\nEndKernPairs\n", "")
        .leak();
    let (freetype, ours, _) = track_lines(unpaired, "unpaired.afm");
    assert!(freetype.lines().skip(1).all(|l| l.ends_with(" none")));
    assert_eq!(freetype, ours);
}

#[test]
fn adr0197_i1_track_kerning_boundaries() {
    let face = cmr10_with(TRACKS);
    let at = |points: i32| Fixed(points << 16);
    assert_eq!(face.track_kerning(at(20), 2), Some(Fixed(i32::MAX)));
    assert_eq!(face.track_kerning(at(20), -2), Some(Fixed(i32::MIN)));
    assert_eq!(face.track_kerning(at(10), 0), Some(Fixed(0x7FFF_FFFF)));
    // Degree 1 between its sizes is FreeType's value itself, which
    // `adr0197_i1_track_kerning_saturates_freetype` compares; here only
    // that it lies between the two amounts (-0.1 and -4.0).
    let middle = face.track_kerning(at(27), 1).unwrap().0;
    assert!((-0x4_0000..-0x1999).contains(&middle), "{middle}");
    assert_eq!(face.track_kerning(at(12), 3), None);
    assert_eq!(face.track_kerning(at(12), -3), None);
}

// ------------------------------------------------------ FNT charmaps (I2, A2)

fn word(data: &mut [u8], offset: usize, value: u16) {
    data[offset..offset + 2].copy_from_slice(&value.to_le_bytes());
}

fn dword(data: &mut [u8], offset: usize, value: u32) {
    data[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
}

/// A version 2 FNT with one 8x8 glyph `A` and the header character set
/// `charset` (offset 85).
fn fnt(charset: u8) -> Vec<u8> {
    let mut data = vec![0; 160];
    for (offset, value) in [
        (0, 0x200),
        (68, 8),
        (70, 72),
        (72, 72),
        (74, 8),
        (83, 400),
        (86, 8),
        (88, 8),
        (91, 8),
        (93, 8),
        (99, 1),
        (118, 8),
        (120, 122),
    ] {
        word(&mut data, offset, value);
    }
    for (offset, value) in [(2, 160), (105, 130), (113, 122)] {
        dword(&mut data, offset, value);
    }
    data[85] = charset;
    data[95..97].copy_from_slice(b"AA");
    data[122..130].copy_from_slice(&[0x18, 0x24, 0x42, 0x7e, 0x42, 0x42, 0x42, 0]);
    data[130..135].copy_from_slice(b"Test\0");
    data
}

/// FreeType's charmaps of face 0 of `path`.
fn freetype_charmaps(path: &Path) -> Vec<String> {
    ft_dump(&[Path::new("--bdf-props"), path])
        .lines()
        .filter(|line| line.starts_with("cmap "))
        .map(String::from)
        .collect()
}

/// sofel's charmaps of face `index` of `bytes`, as `ft-dump` prints them.
fn sofel_charmaps(bytes: &[u8], index: u32) -> Vec<String> {
    BitmapFormat::Windows
        .open(bytes, index)
        .unwrap()
        .ft_charmaps()
        .iter()
        .map(|c| format!("cmap {} {} {}", c.platform_id, c.encoding_id, c.format))
        .collect()
}

#[test]
fn adr0197_i2_built_fnt_charmaps_match_freetype() {
    for (charset, expected) in [
        (0, "cmap 0 0 -1"),
        (77, "cmap 1 0 -1"),
        (128, "cmap 0 0 -1"),
        (2, "cmap 0 0 -1"),
        (255, "cmap 0 0 -1"),
    ] {
        let bytes = fnt(charset);
        let freetype = freetype_charmaps(&scratch(&format!("charset{charset}.fnt"), &bytes));
        assert_eq!(freetype, [expected], "FreeType, charset {charset}");
        assert_eq!(sofel_charmaps(&bytes, 0), freetype, "charset {charset}");
    }
}

#[test]
fn adr0197_a2_legacy_fon_charmaps_match_freetype() {
    let path = legacy("spleen-8x16.fon");
    let bytes = std::fs::read(&path).unwrap();
    // `ft-dump` opens face 0 only; the fixture has no face 1.
    assert!(BitmapFormat::Windows.open(&bytes, 1).is_err());
    let freetype = freetype_charmaps(&path);
    assert_eq!(freetype.len(), 1);
    assert_eq!(sofel_charmaps(&bytes, 0), freetype);
}
