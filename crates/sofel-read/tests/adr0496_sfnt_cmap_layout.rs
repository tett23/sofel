//! Integration tests for root ADR 0496 I1 and I3 in `sofel-read`.

#![allow(
    clippy::all,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used,
    clippy::expect_used
)]

mod support;

use sofel_read::cmap::Cmap;
use sofel_read::layout::sanitize::{Admission, assess};
use sofel_read::layout::{LayoutTable, ScriptList};
use sofel_read::sfnt::Sfnt;
use sofel_read::{ReadError, Tag};
use support::build::sfnt;

#[test]
fn adr0496_i1_sfnt_record_and_layout_tag_u32_parity() {
    // Unsorted directory with duplicate `cmap` where first record wins.
    let raw_sfnt = sfnt(&[
        (b"post", vec![0, 3, 0, 0]),
        (b"cmap", vec![0, 0, 0, 0]),
        (b"head", vec![0; 54]),
        (b"cmap", vec![0, 0, 0, 1]),
    ]);
    let sfnt_view = Sfnt::new(&raw_sfnt).expect("sfnt");
    assert_eq!(sfnt_view.table(Tag::new(b"cmap")), Some(&[0, 0, 0, 0][..]));
    assert_eq!(
        sfnt_view.table(Tag::new(b"head")).map(<[u8]>::len),
        Some(54)
    );
    assert!(sfnt_view.record(Tag::new(b"GDEF")).is_none());

    // ScriptList::find & Script::find_lang_sys via u32 TagRecords::find.
    let script_list_bytes: Vec<u8> = [
        0, 2, // scriptCount = 2
        b'a', b'r', b'a', b'b', 0, 14, // arab -> 14
        b'l', b'a', b't', b'n', 0, 26, // latn -> 26
        // arab at 14: default=0, langSysCount=1, tag="URD ", off=10 -> 24
        0, 0, 0, 1, b'U', b'R', b'D', b' ', 0, 10, 0, 0, 0xFF, 0xFF, 0, 0,
        // latn at 26: default=0, langSysCount=0
        0, 0, 0, 0,
    ]
    .to_vec();
    let sl = ScriptList::new(&script_list_bytes).expect("script list");
    assert_eq!(sl.find(Tag::new(b"arab")), Some(0));
    assert_eq!(sl.find(Tag::new(b"latn")), Some(1));
    assert_eq!(sl.find(Tag::new(b"hebr")), None);
    let arab = sl.script(0).expect("arab script").expect("present");
    assert_eq!(arab.find_lang_sys(Tag::new(b"URD ")), Some(0));
    assert_eq!(arab.find_lang_sys(Tag::new(b"FAR ")), None);

    // sanitize::lists::feature_rem u32 tag checks for `size`, `ss01`, `cv01`, and `liga`.
    // Minimal GSUB v1.0 with 3 features (liga, size, ss01) where ss01 ends at EOF with 4B params.
    let mut fl = vec![0u8, 3];
    // header = 2 + 3*6 = 20
    fl.extend_from_slice(b"liga");
    fl.extend_from_slice(&20u16.to_be_bytes());
    fl.extend_from_slice(b"size");
    fl.extend_from_slice(&24u16.to_be_bytes());
    fl.extend_from_slice(b"ss01");
    fl.extend_from_slice(&40u16.to_be_bytes());
    // off 20 (4B): liga params=0, count=0
    fl.extend_from_slice(&[0, 0, 0, 0]);
    // off 24 (16B): size params=6, count=0, plus 10B params at 24+6=30 (design=100, rest 0)
    fl.extend_from_slice(&[0, 6, 0, 0, 0, 0, 0, 100, 0, 0, 0, 0, 0, 0, 0, 0]);
    // off 40 (10B): ss01 params=6, count=0, plus 4B params right at EOF
    fl.extend_from_slice(&[0, 6, 0, 0, 0, 0, 0, 0, 0, 0]);
    let mut gsub = vec![0, 1, 0, 0, 0, 10, 0, 12, 0, 10]; // ScriptList=10, FeatureList=12, LookupList=10
    gsub.extend_from_slice(&[0, 0]); // shared empty ScriptList / LookupList at 10
    gsub.extend_from_slice(&fl);
    assert_eq!(assess(Tag::new(b"GSUB"), Some(&gsub)), Admission::Accepted);

    // Replace `ss01` (offset 12 + 14..18) with `cv01`: 4B params < 14B needed -> Discarded.
    let mut gsub_cv = gsub.clone();
    gsub_cv[12 + 14..12 + 18].copy_from_slice(b"cv01");
    assert_eq!(
        assess(Tag::new(b"GSUB"), Some(&gsub_cv)),
        Admission::Discarded
    );

    // Truncate ss01 params to 3B -> Discarded.
    assert_eq!(
        assess(Tag::new(b"GSUB"), Some(&gsub[..gsub.len() - 1])),
        Admission::Discarded
    );
}

#[test]
fn adr0496_i3_cmap_records_and_tag_records_truncation_parity() {
    // 2 whole records + 3 trailing truncated bytes.
    let cmap_bytes = [
        0, 0, 0, 3, // version=0, declared=3
        0, 0, 0, 3, 0, 0, 0, 20, // (0, 3, 20)
        0, 3, 0, 1, 0, 0, 0, 40, // (3, 1, 40)
        0, 3, 0, // truncated 3rd record
    ];
    let cmap = Cmap::new(&cmap_bytes).expect("cmap");
    let fwd: Vec<(u16, u16, u32)> = cmap
        .records()
        .map(|r| (r.platform_id, r.encoding_id, r.offset))
        .collect();
    let rev: Vec<(u16, u16, u32)> = cmap
        .records()
        .rev()
        .map(|r| (r.platform_id, r.encoding_id, r.offset))
        .collect();
    assert_eq!(fwd, vec![(0, 3, 20), (3, 1, 40)]);
    assert_eq!(rev, vec![(3, 1, 40), (0, 3, 20)]);

    // TagRecords readable_prefix truncation boundary + get() OutOfBounds.
    let mut gsub = vec![
        0, 1, 0, 0, 0, 10, 0, 12, 0, 22, // header
        0, 0, // ScriptList at 10
        0, 2, // FeatureList at 12: declared=2, only 1 complete 6B record fits
        b'l', b'i', b'g', b'a', 0, 10, 0, 0, // 8B -> 1 complete record + 2 trailing bytes
    ];
    gsub.extend_from_slice(&[0, 0]); // extra
    let lt = LayoutTable::new(&gsub).expect("layout table");
    let (fl, complete) = lt.feature_list_prefix().expect("prefix").expect("some");
    assert!(!complete);
    assert_eq!(fl.len(), 1);
    assert_eq!(fl.tag(0), Some(Tag::new(b"liga")));
    assert_eq!(fl.tag(1), None);
    assert!(matches!(fl.feature(1), Err(ReadError::OutOfBounds)));
}
