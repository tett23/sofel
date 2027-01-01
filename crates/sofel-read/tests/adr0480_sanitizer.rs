//! Integration tests for root ADR 0480 (I4):
//! `sofel-read` GDEF local `&mut usize` budget threading without `dyn`,
//! separated non-extension subtable validation with `Option<u16>` sentinel
//! restore, and `TagRecords::find` via `hb_bsearch_records`.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod support;

use sofel_read::layout::LayoutTable;
use sofel_read::layout::sanitize::{Admission, assess};
use sofel_read::{Tag, gdef, gpos, gsub};
use support::build::{
    Buf, coverage1, extension, feature_list, gsubgpos, lookup, lookup_list, script_list,
    simple_layout, u16be,
};

fn single_subst_cov(glyphs: &[u16]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&u16be(6));
    b.extend_from_slice(&u16be(1));
    b.extend_from_slice(&coverage1(glyphs));
    b
}

#[test]
fn adr0480_i4_gdef_local_rem_budget_and_wide_targets() {
    // Valid GDEF 1.4 with wide MarkGlyphSets (format 1) and VariationStore,
    // plus Caret format 3 Device table within budget -> Accepted.
    let cov = coverage1(&[10, 11]);
    let dev = Buf::new().u16(1).u16(2).u16(1).u16(0x5500).done(); // 8B deltaFormat=1
    let caret_fmt3 = Buf::new().u16(3).u16(10).u16(6).bytes(&dev).done();
    let lig_glyph = Buf::new().u16(1).u16(4).bytes(&caret_fmt3).done();
    // Wide LigCaretList: coverageOffset(u32), ligGlyphCount(u16? No, 24-bit count+off: uint width=3!)
    // Actually layout::counted(..., 4, 3, 3) reads a 3-byte count and 3-byte offsets.
    let wide_lig_caret = Buf::new()
        .u32(10)
        .u24(1)
        .u24(10 + cov.len() as u32)
        .bytes(&cov)
        .bytes(&lig_glyph)
        .done();
    let var_regions = Buf::new().u16(1).u16(1).i16(0).i16(0).i16(0x4000).done();
    let var_data = Buf::new().u16(1).u16(0).u16(1).u16(0).u8(1).done();
    let var_store = Buf::new()
        .u16(1)
        .u32(12)
        .u16(1)
        .u32((12 + var_regions.len()) as u32)
        .bytes(&var_regions)
        .bytes(&var_data)
        .done();

    let header_len = 38usize;
    let wide_lig_off = header_len;
    let var_store_off = wide_lig_off + wide_lig_caret.len();
    let gdef_ok = Buf::new()
        .u32(0x0001_0004)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u32(var_store_off as u32)
        .u32(0)
        .u32(0)
        .u32(wide_lig_off as u32)
        .u32(0)
        .u32(0)
        .bytes(&wide_lig_caret)
        .bytes(&var_store)
        .done();
    assert_eq!(assess(gdef::TAG, Some(&gdef_ok)), Admission::Accepted);

    // Exhaustion in GDEF 1.3 VariationStore when shared VarData offsets exceed Budget -> Discarded.
    let huge_regions = Buf::new().u16(1).u16(1).i16(0).i16(0).i16(0).done();
    let mut wide_var_data = Buf::new().u16(20).u16(0).u16(20).done();
    wide_var_data.extend_from_slice(&[0u8; 20 * 2 + 20 * 20]);
    let huge_store_base = 18usize;
    let mut store = Buf::new().u16(1).u32(0).u16(200);
    let rows_off = 8 + 200 * 4;
    let reg_off = rows_off + wide_var_data.len();
    for _ in 0..200 {
        store = store.u32(rows_off as u32);
    }
    let mut store_bytes = store.done();
    store_bytes[2..6].copy_from_slice(&(reg_off as u32).to_be_bytes());
    store_bytes.extend_from_slice(&wide_var_data);
    store_bytes.extend_from_slice(&huge_regions);
    let gdef_exhaust = Buf::new()
        .u32(0x0001_0003)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u16(0)
        .u32(huge_store_base as u32)
        .bytes(&store_bytes)
        .done();
    assert_eq!(assess(gdef::TAG, Some(&gdef_exhaust)), Admission::Discarded);
}

#[test]
fn adr0480_i4_lookup_bytes_const_dispatch_and_tag_records_find() {
    // 1. Separated non-extension subtable dispatch + Extension mismatch restore:
    // GSUB LookupList (v1.0) with Single(1) + ChainContext fmt=3(6) -> Accepted.
    let single = single_subst_cov(&[5, 6, 7]);
    let cov = coverage1(&[5]);
    let chain3 = Buf::new()
        .u16(3)
        .u16(0)
        .u16(1)
        .u16(10)
        .u16(0)
        .u16(0)
        .bytes(&cov)
        .done();
    let table_ok = simple_layout(vec![
        lookup(1, 0, vec![single.clone()], None),
        lookup(6, 0, vec![chain3], None),
    ]);
    assert_eq!(assess(gsub::TAG, Some(&table_ok)), Admission::Accepted);

    // Narrow LookupList fails on heavy Extension + mismatched inner type (Option<u16> sentinel
    // restores rem = saved) so wide LookupList still passes in GPOS 1.2 -> Accepted.
    let heavy_cov: Vec<u16> = (1..=300).collect();
    let gpos_single = Buf::new()
        .u16(1)
        .u16(6)
        .u16(0)
        .bytes(&coverage1(&heavy_cov))
        .done();
    let gpos_small = Buf::new()
        .u16(1)
        .u16(6)
        .u16(0)
        .bytes(&coverage1(&[10, 11]))
        .done();
    let narrow_ll = lookup_list(
        vec![lookup(
            gpos::EXTENSION,
            0,
            vec![
                extension(gpos::SINGLE, gpos_single),
                extension(gpos::PAIR, vec![0, 1, 0, 4, 0, 0]),
            ],
            None,
        )],
        false,
    );
    let wide_ll = lookup_list(
        vec![lookup(
            gpos::EXTENSION,
            0,
            vec![extension(gpos::SINGLE, gpos_small)],
            None,
        )],
        true,
    );
    let lang_sys_tbl = Buf::new().u16(0).u16(0xFFFF).u16(0).done();
    let arab_script = Buf::new()
        .u16(10)
        .u16(1)
        .tag(b"ARA ")
        .u16(10)
        .bytes(&lang_sys_tbl)
        .done();
    let scripts = script_list(vec![
        (b"arab", arab_script),
        (
            b"deva",
            Buf::new().u16(4).u16(0).u16(0).u16(0xFFFF).u16(0).done(),
        ),
        (
            b"latn",
            Buf::new().u16(4).u16(0).u16(0).u16(0xFFFF).u16(0).done(),
        ),
    ]);
    let features = feature_list(&[(b"kern", &[0]), (b"liga", &[0])]);
    let header_len = 26usize;
    let s_off = header_len;
    let f_off = s_off + scripts.len();
    let nl_off = f_off + features.len();
    let wl_off = nl_off + narrow_ll.len();
    let gpos_v12 = Buf::new()
        .u32(0x0001_0002)
        .u16(s_off as u16)
        .u16(f_off as u16)
        .u16(nl_off as u16)
        .u32(0)
        .u32(0)
        .u32(0)
        .u32(wl_off as u32)
        .bytes(&scripts)
        .bytes(&features)
        .bytes(&narrow_ll)
        .bytes(&wide_ll)
        .done();
    assert_eq!(assess(gpos::TAG, Some(&gpos_v12)), Admission::Accepted);

    // 2. TagRecords::find via hb_bsearch_records on ScriptList and Script::find_lang_sys.
    let layout = LayoutTable::new(&gpos_v12).unwrap();
    let sl = layout.script_list().unwrap().unwrap();
    assert_eq!(sl.find(Tag::new(b"arab")), Some(0));
    assert_eq!(sl.find(Tag::new(b"deva")), Some(1));
    assert_eq!(sl.find(Tag::new(b"latn")), Some(2));
    assert_eq!(sl.find(Tag::new(b"khmr")), None);
    let arab = sl.script(0).unwrap().unwrap();
    assert_eq!(arab.find_lang_sys(Tag::new(b"ARA ")), Some(0));
    assert_eq!(arab.find_lang_sys(Tag::new(b"FAR ")), None);

    let _ = gsubgpos;
}
