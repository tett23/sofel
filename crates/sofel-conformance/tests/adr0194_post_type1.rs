//! A Type 1 face read from `POST` resources compared with pinned FreeType
//! (root ADR 0194 I1, A2), and `sofel info` on HarfBuzz's `DFONT.dfont`
//! compared with each standalone sfnt (root ADR 0194 I4).
#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::panic
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::process::Command;

use sofel_conformance::paths;
use sofel_font::inspect::FontInspection;
use sofel_font::read::GlyphId;
use sofel_font::read::sfnt::FontFile;
use sofel_font::{FaceData, OpenedFace};
use sofel_geom::{Command as PathCommand, FnPen};
use sofel_outline::{Scale, draw_type1};

fn ft_dump(args: &[&str], path: &std::path::Path) -> String {
    let output = Command::new(paths::ft_dump())
        .args(args)
        .arg(path)
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).unwrap()
}

/// cmr10's PFB as an LWFN-style resource fork: each section in `POST`
/// resources of at most 2000 bytes, a leading comment resource, and the
/// reference list in reverse ID order.
fn cmr10_post() -> (Vec<u8>, Vec<u8>) {
    let pfb_path = paths::testdata().join("extra-fonts/fonts/cmr10.pfb");
    paths::require(&pfb_path, "cmr10.pfb").unwrap();
    let pfb = std::fs::read(&pfb_path).unwrap();
    let mut resources = build::pfb_to_post(&pfb, 2000, 501);
    resources.push((500, build::post_resource(0x0000, b"comment")));
    resources.reverse();
    (pfb, build::dfont_raw(&[(b"POST", resources)]))
}

fn outlines(text: &str) -> BTreeMap<u32, Vec<String>> {
    let mut glyphs = BTreeMap::<u32, Vec<String>>::new();
    let mut current = None;
    for line in text.lines() {
        if let Some(id) = line.strip_prefix("glyph ") {
            let id = id.parse::<u32>().unwrap();
            current = Some(id);
            glyphs.entry(id).or_default();
        } else if ["M ", "L ", "Q ", "C "].iter().any(|p| line.starts_with(p)) || line == "Z" {
            glyphs
                .get_mut(&current.unwrap())
                .unwrap()
                .push(line.to_string());
        }
    }
    glyphs
}

#[test]
fn adr0194_i1_a2_post_type1_outlines_and_metrics_match_freetype() {
    let (pfb, post) = cmr10_post();
    let dir = std::env::temp_dir();
    let post_path = dir.join(format!("sofel-adr0194-cmr10-{}.lwfn", std::process::id()));
    let pfb_path = dir.join(format!("sofel-adr0194-cmr10-{}.pfb", std::process::id()));
    std::fs::write(&post_path, &post).unwrap();
    std::fs::write(&pfb_path, &pfb).unwrap();
    let dump = ft_dump(&[], &post_path);
    let outline_dump = ft_dump(&["--outline", "unscaled"], &post_path);
    // FreeType opens the resource fork as the same face as the PFB.
    assert_eq!(dump, ft_dump(&[], &pfb_path));
    assert_eq!(outline_dump, ft_dump(&["--outline", "unscaled"], &pfb_path));
    std::fs::remove_file(&post_path).unwrap();
    std::fs::remove_file(&pfb_path).unwrap();

    let data = FaceData::new(&post).unwrap();
    assert_eq!(data.face_count(), Ok(1));
    let opened = data.open(0).unwrap();
    let OpenedFace::Type1(type1) = &opened else {
        panic!("not a Type 1 face");
    };
    let face = opened.as_face();
    let scale = sofel_geom::div_fix(20 * 64, 1000);
    let mut faces = 0;
    let mut advances = 0;
    for line in dump.lines() {
        match line.split_ascii_whitespace().collect::<Vec<_>>().as_slice() {
            ["face", index] => {
                assert_eq!(*index, "0");
                faces += 1;
            }
            ["num_glyphs", count] => {
                assert_eq!(face.glyph_count(), count.parse::<u32>().unwrap());
            }
            ["font_format", rest @ ..] => assert_eq!(face.font_format(), rest.join(" ")),
            ["advance", id, raw] => {
                let raw = raw.parse::<i32>().unwrap();
                assert_eq!(
                    face.h_advance(GlyphId(id.parse().unwrap()), 20, None),
                    Ok(sofel_geom::mul_fix(raw, scale)),
                    "{line}"
                );
                advances += 1;
            }
            _ => {}
        }
    }
    assert_eq!(faces, 1);
    assert_eq!(advances, face.glyph_count());

    let expected = outlines(&outline_dump);
    assert_eq!(expected.len(), type1.num_glyphs());
    for glyph in 0..type1.num_glyphs() {
        let mut actual = Vec::new();
        draw_type1(
            type1,
            glyph,
            Scale::Unscaled,
            &mut FnPen(|c| {
                actual.push(match c {
                    PathCommand::MoveTo(p) => format!("M {} {}", p.x, p.y),
                    PathCommand::LineTo(p) => format!("L {} {}", p.x, p.y),
                    PathCommand::QuadTo(c, p) => format!("Q {} {} {} {}", c.x, c.y, p.x, p.y),
                    PathCommand::CubicTo(a, b, p) => {
                        format!("C {} {} {} {} {} {}", a.x, a.y, b.x, b.y, p.x, p.y)
                    }
                    PathCommand::Close => "Z".to_string(),
                });
            }),
        )
        .unwrap();
        let id = u32::try_from(glyph).unwrap();
        assert_eq!(expected.get(&id), Some(&actual), "glyph {glyph}");
    }
    eprintln!(
        "cmr10 POST: {} glyphs, {advances} advances and outlines matched",
        type1.num_glyphs()
    );
}

/// Runs `sofel info` on `bytes` written to a file and returns its stdout;
/// fails unless it exits with 0 and writes nothing to stderr.
fn info(bytes: &[u8], label: &str, args: &[&str]) -> String {
    let path =
        std::env::temp_dir().join(format!("sofel-adr0194-info-{}-{label}", std::process::id()));
    std::fs::write(&path, bytes).unwrap();
    let mut argv: Vec<OsString> = args.iter().map(OsString::from).collect();
    argv.push(path.clone().into_os_string());
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = sofel_cli::info::run(&argv, &mut out, &mut err);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&err));
    assert!(err.is_empty(), "{}", String::from_utf8_lossy(&err));
    String::from_utf8(out).unwrap()
}

/// The JSON of face 0 of a single-face report with its `face_index` set to
/// `index`. `face_index` is the first field of each face object.
fn reindexed_face_json(report: &str, index: u32) -> String {
    let face = report
        .strip_prefix("{\"faces\":[{\"face_index\":0,")
        .and_then(|rest| rest.strip_suffix("]}\n"))
        .unwrap_or_else(|| panic!("not a single-face report: {report}"));
    format!("{{\"face_index\":{index},{face}")
}

#[test]
fn adr0194_i4_info_on_harfbuzz_dfont_matches_each_standalone_sfnt() {
    let path = paths::testdata().join("harfbuzz/test/shape/data/in-house/fonts/DFONT.dfont");
    paths::require(&path, "DFONT.dfont").unwrap();
    let bytes = std::fs::read(&path).unwrap();
    let FontFile::Dfont(dfont) = FontFile::new(&bytes).unwrap() else {
        panic!("not a dfont");
    };
    assert!(dfont.num_fonts() > 0);

    let inspection = FontInspection::new(&bytes).unwrap();
    assert_eq!(inspection.face_count(), dfont.num_fonts());
    let mut all_text = String::new();
    let mut all_json = Vec::new();
    for index in 0..dfont.num_fonts() {
        let body = dfont.font(index).unwrap().file();
        let alone = FontInspection::new(body).unwrap();
        let mut expected = alone.inspect_face(0).unwrap();
        expected.face_index = index;
        assert_eq!(inspection.inspect_face(index), Ok(expected));
        assert_eq!(inspection.inspect_license(index), alone.inspect_license(0));

        let face = index.to_string();
        let expected_text =
            info(body, "alone", &[]).replacen("Face 0\n", &format!("Face {index}\n"), 1);
        assert_eq!(
            info(&bytes, "dfont", &["--face-index", &face]),
            expected_text
        );
        all_text.push_str(&expected_text);

        let face_json = reindexed_face_json(&info(body, "alone", &["--json"]), index);
        assert_eq!(
            info(&bytes, "dfont", &["--json", "--face-index", &face]),
            format!("{{\"faces\":[{face_json}]}}\n")
        );
        all_json.push(face_json);
    }
    assert!(inspection.inspect_face(dfont.num_fonts()).is_err());
    assert_eq!(info(&bytes, "dfont", &[]), all_text);
    assert_eq!(
        info(&bytes, "dfont", &["--json"]),
        format!("{{\"faces\":[{}]}}\n", all_json.join(","))
    );
}
