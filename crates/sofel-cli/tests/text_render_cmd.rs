#![allow(clippy::all, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "../../sofel-shape/tests/support/mod.rs"]
mod support;

use std::path::PathBuf;
use std::process::Command;
use support::build::{Pt, glyf_loca, simple_glyph};
use support::{lookup, pair_pos, simple_layout};

fn font() -> PathBuf {
    static FONT: std::sync::OnceLock<PathBuf> = std::sync::OnceLock::new();
    FONT.get_or_init(build_font).clone()
}

fn build_font() -> PathBuf {
    let square = simple_glyph(
        &[&[
            Pt::On(0, 0),
            Pt::On(0, 700),
            Pt::On(400, 700),
            Pt::On(400, 0),
        ]],
        false,
        &[],
    );
    let (glyf, loca) = glyf_loca(&[Vec::new(), square.clone(), square], false);
    let gpos = simple_layout(&[b"kern"], vec![lookup(2, 0, vec![pair_pos(1, 2, -50)])]);
    let bytes = support::font(
        3,
        &[(0x41, 1), (0x56, 2)],
        &[1000, 500, 600],
        vec![(b"GPOS", gpos), (b"glyf", glyf), (b"loca", loca)],
    );
    let path = std::env::temp_dir().join(format!("sofel-text-font-{}.ttf", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

fn run(args: &[&str]) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_sofel"))
        .arg("render")
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn adr0071_i5_text_pixels() {
    let f = font();
    let f = f.to_str().unwrap();
    let empty = run(&["--ppem", "48", "--text", "", f]);
    assert!(
        empty.status.success(),
        "{}",
        String::from_utf8_lossy(&empty.stderr)
    );
    assert_eq!(empty.stdout, b"P5\n1 1\n255\n\xff");
    let one = run(&["--ppem", "10", "--text", "A", f]);
    let mut expected = b"P5\n5 7\n255\n".to_vec();
    for _ in 0..7 {
        expected.extend([0, 0, 0, 0, 255]);
    }
    assert_eq!(one.stdout, expected);
    let space = run(&["--ppem", "10", "--text", " ", f]);
    assert_eq!(
        space.stdout,
        b"P5\n10 1\n255\n\xff\xff\xff\xff\xff\xff\xff\xff\xff\xff"
    );
    let a = run(&["--ppem", "48", "--text", "AV", f]);
    assert!(a.status.success(), "{}", String::from_utf8_lossy(&a.stderr));
    assert!(a.stdout.starts_with(b"P5\n"));
    assert!(a.stdout.len() > 100);
    let no_liga = run(&["--ppem", "48", "--features=-kern", "--text", "AV", f]);
    assert!(no_liga.status.success());
    assert_ne!(a.stdout, no_liga.stdout);
}

#[test]
fn adr0071_i6_text_usage() {
    let f = font();
    let f = f.to_str().unwrap();
    for args in [
        vec!["--ppem", "48", "--text", "A", "--text", "B", f],
        vec!["--ppem", "48", "--text", "A", "--glyph", "1", f],
        vec!["--ppem", "48", "--text", "A", "--text-file", "x", f],
        vec!["--ppem", "48", "--text", "A\nB", f],
    ] {
        let o = run(&args);
        assert_eq!(o.status.code(), Some(2), "{args:?}");
        assert!(o.stdout.is_empty());
        assert!(!o.stderr.is_empty());
    }
}

fn color_text_font(tag: &str) -> PathBuf {
    use support::build::{Buf, SizeSpec, cblc, colr_v0, cpal, index_offsets};
    let square = |size: i16| {
        simple_glyph(
            &[&[
                Pt::On(0, 0),
                Pt::On(0, size),
                Pt::On(size, size),
                Pt::On(size, 0),
            ]],
            false,
            &[],
        )
    };
    // Glyph 1: 500x500 outline (layer); Glyph 2: 300x300 outline (layer / monochrome)
    // Glyph 3: COLRv0 (layer 1 in palette idx 0, layer 2 in foreground 0xFFFF)
    // Glyph 4: monochrome outline 'M'
    let colr = colr_v0(&[(3, 0, 2)], &[(1, 0), (2, 0xFFFF)]);
    // Palette 0: red [0,0,255,255] (light bg -> black fg)
    // Palette 1: blue [255,0,0,255] (dark bg flag 2 -> white fg)
    let cpal_t = cpal(
        1,
        &[0, 1],
        &[[0, 0, 255, 255], [255, 0, 0, 255]],
        Some((Some(vec![0, 2]), None, None)),
    );
    let png = [
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 1, 8, 6,
        0, 0, 0, 244, 34, 127, 138, 0, 0, 0, 17, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 208,
        192, 240, 159, 225, 63, 0, 14, 125, 3, 126, 234, 246, 147, 192, 0, 0, 0, 0, 73, 69, 78, 68,
        174, 66, 96, 130,
    ];
    let cbdt_img = Buf::new()
        .bytes(&[1, 2, 0, 1, 3])
        .u32(u32::try_from(png.len()).unwrap())
        .bytes(&png)
        .done();
    let cbdt = Buf::new().u16(3).u16(0).bytes(&cbdt_img).done();
    let cblc_t = cblc(
        3,
        &[SizeSpec {
            ppem_x: 10,
            ppem_y: 10,
            bit_depth: 32,
            start_glyph: 5,
            end_glyph: 5,
            subtables: vec![(
                5,
                5,
                index_offsets(1, 17, 4, &[0, u32::try_from(cbdt_img.len()).unwrap()]),
            )],
            ..SizeSpec::default()
        }],
    );
    let (glyf, loca) = glyf_loca(
        &[
            Vec::new(),
            square(500),
            square(300),
            Vec::new(),
            square(400),
            Vec::new(),
        ],
        false,
    );
    let bytes = support::font(
        6,
        &[(0x43, 3), (0x4D, 4), (0x1F600, 5)],
        &[600, 600, 600, 600, 500, 300],
        vec![
            (b"COLR", colr),
            (b"CPAL", cpal_t),
            (b"CBDT", cbdt),
            (b"CBLC", cblc_t),
            (b"glyf", glyf),
            (b"loca", loca),
        ],
    );
    let path =
        std::env::temp_dir().join(format!("sofel-color-text-{tag}-{}.ttf", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    path
}

fn parse_pam(bytes: &[u8]) -> (u32, u32, &[u8]) {
    let end = b"ENDHDR\n";
    let pos = bytes.windows(end.len()).position(|w| w == end).unwrap();
    let header = std::str::from_utf8(bytes.get(..pos).unwrap()).unwrap();
    let mut w = None;
    let mut h = None;
    let mut depth = None;
    let mut maxval = None;
    let mut tuple = None;
    for line in header.lines() {
        if let Some(v) = line.strip_prefix("WIDTH ") {
            w = Some(v.parse::<u32>().unwrap());
        } else if let Some(v) = line.strip_prefix("HEIGHT ") {
            h = Some(v.parse::<u32>().unwrap());
        } else if let Some(v) = line.strip_prefix("DEPTH ") {
            depth = Some(v);
        } else if let Some(v) = line.strip_prefix("MAXVAL ") {
            maxval = Some(v);
        } else if let Some(v) = line.strip_prefix("TUPLTYPE ") {
            tuple = Some(v);
        }
    }
    assert!(bytes.starts_with(b"P7\n"));
    assert_eq!(depth, Some("4"));
    assert_eq!(maxval, Some("255"));
    assert_eq!(tuple, Some("RGB_ALPHA"));
    (
        w.unwrap(),
        h.unwrap(),
        bytes.get(pos.saturating_add(end.len())..).unwrap(),
    )
}

#[test]
fn adr0158_i5_cli_render_allows_color_text_and_rejects_bare_palette() {
    let f = color_text_font("i5");
    let f = f.to_str().unwrap();

    // --text with --color succeeds and outputs P7 PAM.
    let o = run(&["--ppem", "10", "--color", "--text", "C😀", f]);
    assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
    let (w, h, px) = parse_pam(&o.stdout);
    assert_eq!((w, h), (9, 5));
    assert_eq!(px.len(), (w as usize) * (h as usize) * 4);
    // Palette 0: red outer (x=4,y=0), black foreground inner (x=0,y=4), CBDT PNG at x=6,y=4.
    assert_eq!(px.get(4 * 4..5 * 4), Some([255, 0, 0, 255].as_slice()));
    assert_eq!(
        px.get((4 * 9) * 4..(4 * 9 + 1) * 4),
        Some([0, 0, 0, 255].as_slice())
    );
    assert_eq!(
        px.get((4 * 9 + 6) * 4..(4 * 9 + 7) * 4),
        Some([255, 0, 0, 128].as_slice())
    );
    assert_eq!(
        px.get((4 * 9 + 7) * 4..(4 * 9 + 8) * 4),
        Some([0, 255, 0, 255].as_slice())
    );

    // --text-file with --color matches --text byte-for-byte.
    let txt = std::env::temp_dir().join(format!("sofel-color-text-{}.txt", std::process::id()));
    std::fs::write(&txt, "C😀\n").unwrap();
    let tf = run(&[
        "--ppem",
        "10",
        "--color",
        "--text-file",
        txt.to_str().unwrap(),
        f,
    ]);
    assert!(
        tf.status.success(),
        "{}",
        String::from_utf8_lossy(&tf.stderr)
    );
    assert_eq!(tf.stdout, o.stdout);

    // --color --palette 1 --text uses palette 1 (blue + white foreground).
    let p1 = run(&[
        "--ppem",
        "10",
        "--color",
        "--palette",
        "1",
        "--text",
        "C",
        f,
    ]);
    assert!(
        p1.status.success(),
        "{}",
        String::from_utf8_lossy(&p1.stderr)
    );
    let (pw, ph, ppx) = parse_pam(&p1.stdout);
    assert_eq!((pw, ph), (6, 5));
    assert_eq!(ppx.get(4 * 4..5 * 4), Some([0, 0, 255, 255].as_slice()));
    assert_eq!(
        ppx.get((4 * 6) * 4..(4 * 6 + 1) * 4),
        Some([255, 255, 255, 255].as_slice())
    );

    // --palette without --color is still rejected with exit code 2.
    for args in [
        vec!["--ppem", "10", "--text", "C", "--palette", "0", f],
        vec![
            "--ppem",
            "10",
            "--text-file",
            txt.to_str().unwrap(),
            "--palette",
            "0",
            f,
        ],
    ] {
        let bad = run(&args);
        assert_eq!(bad.status.code(), Some(2), "{args:?}");
        assert!(bad.stdout.is_empty());
        assert!(!bad.stderr.is_empty());
    }

    std::fs::remove_file(txt).unwrap();
    std::fs::remove_file(f).unwrap();
}

#[test]
fn adr0158_a1_cli_bitmap_and_text_outputs_match_library() {
    use sofel_font::Font;
    use sofel_font::read::GlyphId;
    use sofel_glyph_render::{RenderedImage, render_bitmap_strike};

    let f = color_text_font("a1");
    let bytes = std::fs::read(&f).unwrap();
    let font = Font::new(&bytes, 0).unwrap();
    let expected = render_bitmap_strike(&font, GlyphId(5), 10).unwrap();
    let RenderedImage::Rgba(expected) = expected else {
        panic!("expected rgba");
    };
    let cli = sofel_cli::render::bitmap_image(&font, 5, 10).unwrap();
    let header = format!(
        "P7\n# left {} top {}\nWIDTH {}\nHEIGHT {}\nDEPTH 4\nMAXVAL 255\nTUPLTYPE RGB_ALPHA\nENDHDR\n",
        expected.left, expected.top, expected.width, expected.rows
    );
    assert_eq!(cli.get(..header.len()), Some(header.as_bytes()));
    assert_eq!(cli.get(header.len()..), Some(expected.pixels.as_slice()));

    // Grayscale --text remains byte-for-byte P5 PGM.
    let gray = run(&["--ppem", "10", "--text", "M", f.to_str().unwrap()]);
    assert!(gray.status.success());
    let mut expected_pgm = b"P5\n5 4\n255\n".to_vec();
    for _ in 0..4 {
        expected_pgm.extend([0, 0, 0, 0, 255]);
    }
    assert_eq!(gray.stdout, expected_pgm);

    std::fs::remove_file(f).unwrap();
}

#[test]
fn adr0071_i7_text_file_parity() {
    let f = font();
    let f = f.to_str().unwrap();
    let path = std::env::temp_dir().join(format!("sofel-text-{}.txt", std::process::id()));
    let arg = run(&["--ppem", "48", "--text", " office ", f]);
    assert!(arg.status.success());
    for contents in [b" office ".as_slice(), b" office \n", b" office \r\n"] {
        std::fs::write(&path, contents).unwrap();
        let o = run(&["--ppem", "48", "--text-file", path.to_str().unwrap(), f]);
        assert!(o.status.success(), "{}", String::from_utf8_lossy(&o.stderr));
        assert_eq!(arg.stdout, o.stdout);
    }
    std::fs::write(&path, b"A\nB").unwrap();
    let o = run(&["--ppem", "48", "--text-file", path.to_str().unwrap(), f]);
    assert_eq!(o.status.code(), Some(2));
    assert!(o.stdout.is_empty());
    std::fs::write(&path, [0xff]).unwrap();
    let o = run(&["--ppem", "48", "--text-file", path.to_str().unwrap(), f]);
    assert_eq!(o.status.code(), Some(2));
    assert!(o.stdout.is_empty());
    std::fs::remove_file(path).unwrap();
}

#[test]
fn adr0071_i8_text_file_read_error() {
    let path = format!("/nonexistent/sofel-text-{}.txt", std::process::id());
    let o = run(&[
        "--ppem",
        "48",
        "--text-file",
        &path,
        font().to_str().unwrap(),
    ]);
    assert_eq!(o.status.code(), Some(1));
    assert!(o.stdout.is_empty());
    assert!(String::from_utf8_lossy(&o.stderr).contains(&path));
}

#[test]
fn adr0071_i3_legacy_render_parity_without_text() {
    let f = font();
    let f = f.to_str().unwrap();
    for args in [
        vec!["--ppem", "10", "--glyph", "1", f],
        vec!["--ppem", "10", "--features=-kern", "--glyph", "1", f],
        vec!["--ppem", "10", "--glyph", "--text", f],
        vec!["--face", "--text", "--ppem", "10", "--glyph", "1", f],
    ] {
        let unified = run(&args);
        let legacy = Command::new(env!("CARGO_BIN_EXE_sofel-render"))
            .args(&args)
            .output()
            .unwrap();
        assert_eq!(unified.status.code(), legacy.status.code(), "{args:?}");
        assert_eq!(unified.stdout, legacy.stdout, "{args:?}");
        assert_eq!(unified.stderr, legacy.stderr, "{args:?}");
    }
}
