//! Regression and contract tests for root ADR 0157 (`sofel-validate` and `sofel_font::validate`).
#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::cast_possible_wrap,
    clippy::cast_sign_loss,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic
)]

#[allow(dead_code)]
#[path = "../../sofel-read/tests/support/build.rs"]
mod build;
#[allow(dead_code)]
#[path = "../../sofel-container/tests/support/inputs.rs"]
mod container_inputs;
#[allow(dead_code)]
#[path = "support/pfr.rs"]
mod pfr;
#[allow(dead_code)]
#[path = "../../sofel-type1/tests/support/type1_triangle.rs"]
mod type1_fixture;

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use build::*;

struct Dir(PathBuf);

impl Dir {
    fn new(name: &str) -> Dir {
        let base = std::env::var_os("TMPDIR")
            .map(PathBuf::from)
            .unwrap_or_else(std::env::temp_dir);
        let d = base.join(format!("sofel-adr0157-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        Dir(d)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let p = self.0.join(name);
        std::fs::write(&p, bytes).unwrap();
        p
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn type42_wrap(sfnt_bytes: &[u8]) -> Vec<u8> {
    let mut out = b"%!PS-TrueTypeFont-1.0\n/FontType 42 def\n/Encoding 256 array\ndup 65 /A put\nreadonly def\n/CharStrings 2 dict dup begin\n/.notdef 0 def\n/A 1 def\nend readonly def\n/sfnts [\n".to_vec();
    let cut = (sfnt_bytes.len() / 2) & !1;
    for chunk in [&sfnt_bytes[..cut], &sfnt_bytes[cut..]] {
        out.push(b'<');
        for byte in chunk {
            out.extend_from_slice(format!("{byte:02X}").as_bytes());
        }
        out.extend_from_slice(b">\n");
    }
    out.extend_from_slice(b"] def\n");
    out
}

fn broken_head_sfnt() -> Vec<u8> {
    let mut tables = sample_tables();
    for (t, d) in tables.iter_mut() {
        if *t == b"head" {
            *d = head(HeadSpec {
                magic: 1,
                index_to_loc_format: 2,
                ..Default::default()
            });
        }
    }
    sfnt(&tables)
}

fn warning_head_tables() -> Vec<(&'static [u8; 4], Vec<u8>)> {
    let mut tables = sample_tables();
    for (t, d) in tables.iter_mut() {
        if *t == b"head" {
            *d = head(HeadSpec {
                magic: 1,
                ..Default::default()
            });
        }
    }
    tables
}

fn gpos_dup_and_work_limit() -> Vec<u8> {
    // Build a GPOS table whose lookup list reaches the report/work limit (1000+ errors)
    // and also has duplicate Kind at the same offset.
    let n = 1100usize;
    let mut ll = Buf::new().u16(u16::try_from(n).unwrap());
    for _ in 0..n {
        ll = ll.u16(0xffff);
    }
    let gpos = gsubgpos(
        0x0001_0000,
        script_list(vec![]),
        feature_list(&[]),
        ll.done(),
    );
    let mut tables = sample_tables();
    tables.push((b"GPOS", gpos));
    tables.sort_by_key(|(tag, _)| **tag);
    sfnt(&tables)
}

fn damaged_gsub_tables() -> Vec<(&'static [u8; 4], Vec<u8>)> {
    let mut tables = sample_tables();
    tables.push((b"GSUB", vec![0, 1, 0, 0, 0, 255, 0, 0, 0, 0]));
    tables.sort_by_key(|(tag, _)| **tag);
    tables
}

fn valid_layout_tables() -> Vec<(&'static [u8; 4], Vec<u8>)> {
    let mut tables = sample_tables();
    let sub = link(
        Buf::new().u16(1).u16(0).u16(0).done(),
        vec![(2, 2, coverage2(&[(0, 0, 0)]))],
    );
    tables.push((b"GSUB", simple_layout(vec![lookup(1, 0, vec![sub], None)])));
    tables.sort_by_key(|(tag, _)| **tag);
    tables
}

fn cff2_fdselect4_otf() -> Vec<u8> {
    let mut fd_select = vec![4];
    fd_select.extend(2u32.to_be_bytes());
    fd_select.extend(0u32.to_be_bytes());
    fd_select.extend(0u16.to_be_bytes());
    fd_select.extend(1u32.to_be_bytes());
    fd_select.extend(1u16.to_be_bytes());
    fd_select.extend(3u32.to_be_bytes());
    otto_font(
        3,
        vec![(
            b"CFF2",
            cff2(&Cff2Spec {
                charstrings: vec![
                    Vec::new(),
                    charstring(&[Cs::I(0), Cs::Op(22)]),
                    charstring(&[Cs::I(0), Cs::Op(22)]),
                ],
                fds: vec![(Vec::new(), Vec::new()); 2],
                fd_select,
                ..Default::default()
            }),
        )],
    )
}

fn pfr_two_faces_second_broken() -> Vec<u8> {
    let mut data = pfr::triangle();
    let dir_at = data.len();
    data[10..12].copy_from_slice(&12u16.to_be_bytes());
    data[12..14].copy_from_slice(&u16::try_from(dir_at).unwrap().to_be_bytes());
    data.extend_from_slice(&2u16.to_be_bytes());
    // Face 0: valid logical size 18 at offset 65.
    data.extend_from_slice(&18u16.to_be_bytes());
    data.extend_from_slice(&65u32.to_be_bytes()[1..]);
    // Face 1: out-of-bounds logical offset.
    data.extend_from_slice(&18u16.to_be_bytes());
    data.extend_from_slice(&0xff_ffffu32.to_be_bytes()[1..]);
    data
}

fn synthetic_cases(repo: &Path) -> Vec<(String, Vec<u8>)> {
    let read = |rel: &str| std::fs::read(repo.join(rel)).unwrap();
    let ok_sfnt = sample_font();
    let broken_sfnt = broken_head_sfnt();
    let warn_tables = warning_head_tables();
    let valid_layout = valid_layout_tables();
    let damaged_gsub = damaged_gsub_tables();
    let mut two_damaged = sample_tables();
    two_damaged.push((b"GSUB", vec![0, 1, 0, 0, 0, 255, 0, 254, 0, 0]));
    two_damaged.push((b"GPOS", vec![0, 1, 0, 0, 0, 253, 0, 0, 0, 0]));
    two_damaged.sort_by_key(|(tag, _)| **tag);

    let (pfa_ok, pfb_ok) = type1_fixture::sample();
    let cid_ok = b"%!PS-Adobe-3.0 Resource-CIDFont\n\
/CIDFontName /TestCID def\n/CIDFontType 0 def\n\
/Registry (Adobe) def\n/Ordering (Identity) def\n/Supplement 0 def\n\
/CIDCount 1 def\n/FDBytes 1 def\n/GDBytes 2 def\n/CIDMapOffset 0 def\n\
/FDArray 1 array\n%ADOBeginFontDict\n\
dup 0 10 dict begin\n/FontName /TestCID def\n/FontType 1 def\n\
/FontMatrix [0.001 0 0 0.001 0 0] def\n\
/Private 1 dict begin /lenIV -1 def end\n\
end put\n%ADOEndFontDict\ndef\n(Binary) 24 StartData\n\x00\x00\x06\x00\x00\x18\x8b\xf8\x88\x0d\xef\xef\x15\xef\x8b\x05\x8b\xef\x05\x27\x27\x05\x09\x0e"
        .to_vec();
    let cid_bad = b"%!PS-Adobe-3.0 Resource-CIDFont\n".to_vec();

    const BARE_CFF_OK: &[u8] = &[
        1, 0, 4, 4, 0, 2, 1, 1, 2, 3, b'A', b'B', 0, 2, 1, 1, 3, 7, 167, 17, 167, 17, 181, 13, 0,
        0, 0, 0, 0, 1, 1, 1, 2, 14,
    ];
    const BARE_CFF_BAD: &[u8] = &[
        1, 0, 4, 4, 0, 2, 1, 1, 2, 3, b'A', b'B', 0, 2, 1, 1, 3, 5, 165, 17, 181, 13, 0, 0, 0, 0,
        0, 1, 1, 1, 2, 14,
    ];
    let mut cef_ok =
        b"OTTO\x00\x01\x00\x10\x00\x00\x00\x00CFF \x00\x00\x00\x00\x00\x00\x00\x1c".to_vec();
    cef_ok.extend_from_slice(&u32::try_from(BARE_CFF_OK.len()).unwrap().to_be_bytes());
    cef_ok.extend_from_slice(BARE_CFF_OK);
    let mut cef_bad = cef_ok.clone();
    cef_bad.truncate(24);
    cef_bad.extend_from_slice(&u32::MAX.to_be_bytes());

    let mut ttc_bad_header = ttc(false, &[sample_tables(), warn_tables.clone()]);
    let len = ttc_bad_header.len();
    ttc_bad_header[len - 10..].fill(0);

    let woff2_data = read("crates/sofel-container/tests/data/stat.woff2");
    let mut fnt_bad = read("crates/sofel-bitmapfont/tests/data/mono.fnt");
    fnt_bad[88..90].fill(0);
    let mut fon_bad = read("crates/sofel-bitmapfont/tests/data/two.fon");
    let second = usize::from(u16::from_le_bytes([fon_bad[0x96], fon_bad[0x97]]));
    fon_bad[second + 88..second + 90].fill(0);
    let mut pcf_bad = read("crates/sofel-bitmapfont/tests/data/mono.pcf");
    pcf_bad.truncate(10);
    let mut pfr_bad0 = pfr::triangle();
    pfr_bad0[113] = u8::MAX;

    let gsub_subset = read("crates/sofel-subset/tests/data/adr0109-gsub13-hb15.ttf");
    let woff_layout = sofel_woff::encode(&gsub_subset, sofel_woff::Format::Woff).unwrap();
    let woff2_layout = sofel_woff::encode(&gsub_subset, sofel_woff::Format::Woff2).unwrap();

    vec![
        ("empty.ttf".into(), Vec::new()),
        ("trunc10.ttf".into(), vec![0, 1, 0, 0, 0, 1, 0, 16, 0, 0]),
        ("corrupt.ttf.gz".into(), vec![0x1f, 0x8b, 8, 0, 1, 2, 3]),
        ("ok.ttf.gz".into(), container_inputs::gzip_stored(&ok_sfnt)),
        (
            "broken.ttf.gz".into(),
            container_inputs::gzip_stored(&broken_sfnt),
        ),
        (
            "stat.woff2.gz".into(),
            container_inputs::gzip_stored(&woff2_data),
        ),
        ("layout.woff".into(), woff_layout),
        ("layout.woff2".into(), woff2_layout),
        ("trunc.Z".into(), vec![0x1f, 0x9d, 0x90]),
        ("trunc.bz2".into(), b"BZh91AY".to_vec()),
        ("trunc.woff".into(), b"wOFF\x00\x01\x00\x00".to_vec()),
        ("trunc.woff2".into(), b"wOF2\x00\x01\x00\x00".to_vec()),
        ("ok.ttf".into(), ok_sfnt.clone()),
        ("ok_layout.ttf".into(), sfnt(&valid_layout)),
        ("warn.ttf".into(), sfnt(&warn_tables)),
        ("broken.ttf".into(), broken_sfnt.clone()),
        ("damaged_layout.ttf".into(), sfnt(&two_damaged)),
        ("gpos_limit.ttf".into(), gpos_dup_and_work_limit()),
        (
            "ttc_mixed.ttc".into(),
            ttc(false, &[sample_tables(), damaged_gsub.clone()]),
        ),
        (
            "ttc_silent_face0_layout.ttc".into(),
            ttc(false, &[valid_layout.clone(), damaged_gsub.clone()]),
        ),
        (
            "ttc_two_gsub.ttc".into(),
            ttc(true, &[damaged_gsub.clone(), valid_layout]),
        ),
        ("ttc_bad_header.ttc".into(), ttc_bad_header),
        ("cff2_fd4.otf".into(), cff2_fdselect4_otf()),
        (
            "dfont_two.dfont".into(),
            dfont(&[(
                b"sfnt",
                vec![(1, sfnt(&damaged_gsub)), (2, sfnt(&damaged_gsub))],
            )]),
        ),
        (
            "dfont_plain.dfont".into(),
            dfont(&[(b"sfnt", vec![(1, ok_sfnt.clone()), (2, sfnt(&warn_tables))])]),
        ),
        ("valid.t42".into(), type42_wrap(&ok_sfnt)),
        (
            "bad_wrapper.t42".into(),
            b"%!PS-TrueTypeFont\n/FontType 42 def\n/sfnts [<0Z>] def\n".to_vec(),
        ),
        ("bad_inner.t42".into(), type42_wrap(&broken_sfnt)),
        ("cef_ok.otf".into(), cef_ok),
        ("cef_bad.otf".into(), cef_bad),
        ("bare_ok.cff".into(), BARE_CFF_OK.to_vec()),
        ("bare_bad.cff".into(), BARE_CFF_BAD.to_vec()),
        ("valid.pfa".into(), pfa_ok),
        ("bad.pfa".into(), b"%!PS-AdobeFont-1.0\n".to_vec()),
        ("valid.pfb".into(), pfb_ok),
        ("bad.pfb".into(), b"\x80\x01\x08\x00\x00\x00ab".to_vec()),
        ("valid.cid".into(), cid_ok),
        ("bad.cid".into(), cid_bad),
        ("valid.pfr".into(), pfr::triangle()),
        ("bad0.pfr".into(), pfr_bad0),
        ("bad_face1.pfr".into(), pfr_two_faces_second_broken()),
        (
            "bad.bdf".into(),
            b"STARTFONT 2.1\r\nFONT Test\r\nSIZE broken\r\n".to_vec(),
        ),
        ("bad.pcf".into(), pcf_bad),
        ("bad.fnt".into(), fnt_bad),
        ("bad.fon".into(), fon_bad),
    ]
}

fn corpus_cases(repo: &Path) -> Vec<(String, Vec<u8>)> {
    let mut files = Vec::new();
    for dir in [
        "crates/sofel-bitmapfont/tests/data",
        "crates/sofel-container/tests/data",
        "crates/sofel-subset/tests/data",
    ] {
        for entry in std::fs::read_dir(repo.join(dir)).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_str().unwrap();
            if name.ends_with(".md") || name.ends_with(".txt") {
                continue;
            }
            files.push((
                path.strip_prefix(repo).unwrap().display().to_string(),
                std::fs::read(&path).unwrap(),
            ));
        }
    }
    for dir in std::fs::read_dir(repo.join("fuzz/corpus")).unwrap() {
        for entry in std::fs::read_dir(dir.unwrap().path()).unwrap() {
            let path = entry.unwrap().path();
            files.push((
                path.strip_prefix(repo).unwrap().display().to_string(),
                std::fs::read(&path).unwrap(),
            ));
        }
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

fn escape_bytes(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len());
    for &b in bytes {
        match b {
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0x20..=0x7e => out.push(char::from(b)),
            _ => out.push_str(&format!("\\x{b:02x}")),
        }
    }
    out
}

fn record_line(name: &str, mode: &str, code: i32, stdout: &[u8], stderr: &[u8]) -> String {
    let body = if stdout.len() <= 8192 {
        escape_bytes(stdout)
    } else {
        String::from("<large>")
    };
    let err_len = if name.starts_with("<multi-") {
        usize::from(!stderr.is_empty())
    } else {
        stderr.len()
    };
    let err_hash = if name.starts_with("<multi-") {
        0
    } else {
        container_inputs::fnv1a(stderr)
    };
    format!(
        "{name}\t{mode}\t{code}\t{}\t{:016x}\t{err_len}\t{err_hash:016x}\t{body}",
        stdout.len(),
        container_inputs::fnv1a(stdout),
    )
}

#[test]
fn adr0157_i1_cli_validate_bytes_and_exit_code_match_before() {
    let repo = repo();
    let dir = Dir::new("i1-cli-parity");
    let prefix = format!("{}/", dir.0.display());
    let mut lines = Vec::new();

    for (index, (name, bytes)) in synthetic_cases(&repo)
        .into_iter()
        .chain(corpus_cases(&repo))
        .enumerate()
    {
        let file_name = format!("case-{index:04}.bin");
        let path = dir.file(&file_name, &bytes);
        for (mode, json) in [("text", false), ("json", true)] {
            let mut args = Vec::new();
            if json {
                args.push(OsString::from("--json"));
            }
            args.push(path.as_os_str().to_owned());
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let code = sofel_cli::validate::run(&args, &mut out, &mut err);
            let normalized_out = String::from_utf8(out)
                .unwrap()
                .replace(&prefix, "<DIR>/")
                .into_bytes();
            let normalized_err = String::from_utf8(err)
                .unwrap()
                .replace(&prefix, "<DIR>/")
                .into_bytes();
            lines.push(record_line(
                &name,
                mode,
                code,
                &normalized_out,
                &normalized_err,
            ));
        }
    }

    // Multi-file invocation with an unreadable path before valid/broken fonts.
    let missing = dir.0.join("missing.ttf");
    let warn_path = dir.file("multi-warn.ttf", &sfnt(&warning_head_tables()));
    let broken_path = dir.file("multi-broken.ttf", &broken_head_sfnt());
    for (mode, json) in [("text", false), ("json", true)] {
        let mut args = Vec::new();
        if json {
            args.push(OsString::from("--json"));
        }
        args.push(missing.as_os_str().to_owned());
        args.push(warn_path.as_os_str().to_owned());
        args.push(broken_path.as_os_str().to_owned());
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let code = sofel_cli::validate::run(&args, &mut out, &mut err);
        let normalized_out = String::from_utf8(out)
            .unwrap()
            .replace(&prefix, "<DIR>/")
            .into_bytes();
        let normalized_err = String::from_utf8(err).unwrap();
        assert!(normalized_err.contains("missing.ttf"), "{normalized_err}");
        lines.push(record_line(
            "<multi-missing-warn-broken>",
            mode,
            code,
            &normalized_out,
            normalized_err.as_bytes(),
        ));
    }

    let actual = lines.join("\n") + "\n";
    let fixture = repo.join("crates/sofel-cli/tests/data/adr0157-i1-expected.txt");
    // Root ADR 0232 changed the order of the lines; rewrite with
    // SOFEL_UPDATE_FIXTURE=1 when the output changes on purpose.
    if std::env::var_os("SOFEL_UPDATE_FIXTURE").is_some() {
        std::fs::write(&fixture, &actual).unwrap();
    }
    let expected = std::fs::read_to_string(&fixture).unwrap();
    assert_eq!(actual.lines().count(), expected.lines().count());
    for (a, e) in actual.lines().zip(expected.lines()) {
        assert_eq!(a, e);
    }
}

#[test]
fn adr0157_a1_cli_uses_sofel_validate_and_matches_library_counts() {
    let repo = repo();
    let validate_rs =
        std::fs::read_to_string(repo.join("crates/sofel-cli/src/validate.rs")).unwrap();
    assert!(
        validate_rs.contains("sofel_validate::validate"),
        "crates/sofel-cli/src/validate.rs must delegate validation to sofel_validate::validate"
    );

    let dir = Dir::new("a1-cli-library");
    for (index, (name, bytes)) in synthetic_cases(&repo)
        .into_iter()
        .chain(corpus_cases(&repo))
        .enumerate()
    {
        let path = dir.file(&format!("case-{index:04}.bin"), &bytes);
        let validation = sofel_validate::validate(&bytes);
        let expected_code = i32::from(validation.has_errors());
        let expected_lines = validation.diagnostics.len()
            + validation.layout_damage.len()
            + usize::from(validation.total_layout_damage.is_some());
        let mut json_out = Vec::new();
        let mut json_err = Vec::new();
        let code = sofel_cli::validate::run(
            &[OsString::from("--json"), path.as_os_str().to_owned()],
            &mut json_out,
            &mut json_err,
        );
        assert_eq!(code, expected_code, "{name}");
        assert!(json_err.is_empty(), "{name}");
        let json_text = String::from_utf8(json_out).unwrap();
        assert_eq!(json_text.lines().count(), expected_lines, "{name}");
        let errors = json_text
            .lines()
            .filter(|l| l.contains("\"severity\":\"error\""))
            .count();
        let warnings = json_text
            .lines()
            .filter(|l| l.contains("\"severity\":\"warning\""))
            .count();
        assert_eq!(errors, validation.error_count(), "{name}");
        assert_eq!(warnings, validation.warning_count(), "{name}");
    }
}
