//! Root ADR 0235: CFF2 subroutine call tracing stops at explicit `return`
//! (`0x0b`) or `endchar` (`0x0e`) and truncates unreachable trailing bytes
//! (I1, I3), while leaving full CFF2 programs and non-immediate calls
//! before termination unchanged (I2).

#![allow(
    clippy::all,
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

#[path = "../../sofel-read/tests/support/build.rs"]
mod build;

use build::{
    Cff2Spec, Cs, HeadSpec, cff2, charstring, cmap, cmap4, d_int, d_op, d_real, head, hhea, hmtx,
    item_variation_store, maxp05, otto_font, seg, sfnt_with_version,
};
use sofel_font::read::{Severity, Tag, validate};
use sofel_font::{Font, HbCff2};
use sofel_subset::{Flags, Input, Plan, Prepared, SetKind, SubsetError, subset};

const CFF2: Tag = Tag::new(b"CFF2");

/// Synthetic minimal reproduction of `crash-b79a0a23`: glyph 1 calls local
/// subroutine 0, which has `endchar` (`0x0e`) followed by unreachable bytes
/// including a non-immediate `callsubr` and reserved operator 2.
const FUZZ_SUBR_ENDCHAR: &[u8] = include_bytes!("fuzz-inputs/adr0235-fuzz-cff2-subr-endchar.bin");

fn synthetic_fuzz_subr_endchar() -> Vec<u8> {
    let lsubr0 = charstring(&[
        Cs::I(0),
        Cs::I(0),
        Cs::Op(21),
        Cs::I(100),
        Cs::Op(6),
        Cs::Op(14),
        Cs::I(50),
        Cs::Op(6),
        Cs::Op(2),
    ]);
    let glyph1 = charstring(&[Cs::I(-107), Cs::Op(10)]);
    let cff2_bytes = cff2(&Cff2Spec {
        charstrings: vec![Vec::new(), glyph1],
        fds: vec![(Vec::new(), vec![lsubr0])],
        ..Cff2Spec::default()
    });
    let mut tables = vec![
        (b"CFF2", cff2_bytes),
        (
            b"cmap",
            cmap(&[(
                3,
                1,
                cmap4(&[seg(0x0041, 0x0041, -64), seg(0xFFFF, 0xFFFF, 1)]),
            )]),
        ),
        (b"head", head(HeadSpec::default())),
        (b"hhea", hhea(2)),
        (b"hmtx", hmtx(&[(500, 0), (501, 0)], &[])),
        (b"maxp", maxp05(2)),
    ];
    tables.sort_by_key(|(tag, _)| *tag);
    sfnt_with_version(u32::from_be_bytes(*b"OTTO"), &tables)
}

fn fvar() -> Vec<u8> {
    let mut d = vec![0, 1, 0, 0];
    for v in [16u16, 2, 1, 20, 0, 10] {
        d.extend(v.to_be_bytes());
    }
    d.extend(*b"wght");
    for v in [100i32, 400, 900] {
        d.extend((v * 65536).to_be_bytes());
    }
    d.extend([0, 0, 1, 0]);
    d
}

fn var_cff2_font(gsubrs: Vec<Vec<u8>>, lsubrs: Vec<Vec<u8>>, charstrings: Vec<Vec<u8>>) -> Vec<u8> {
    let vstore = item_variation_store(
        1,
        &[vec![(0, 16384, 16384)], vec![(-16384, -16384, 0)]],
        &[vec![0, 1]],
    );
    let count = u16::try_from(charstrings.len()).unwrap();
    let spec = Cff2Spec {
        gsubrs,
        charstrings,
        fds: vec![(Vec::new(), lsubrs)],
        vstore: Some(vstore),
        ..Cff2Spec::default()
    };
    otto_font(count, vec![(b"CFF2", cff2(&spec)), (b"fvar", fvar())])
}

fn glyphs_input(ids: &[u32], flags: Flags) -> Input {
    Input::new()
        .with_flags(flags)
        .map_set(SetKind::Glyphs, |s| {
            for &id in ids {
                s.add(id);
            }
        })
}

fn run_with_prepared(bytes: &[u8], input: &Input) -> Result<Vec<u8>, SubsetError> {
    let font = Font::new(bytes, 0).unwrap();
    let plain = subset(&font, input);
    let prepared = Prepared::new(&font);
    let fast = Plan::with_prepared(&font, &prepared, input).and_then(|p| p.execute(&font));
    assert_eq!(plain, fast, "Prepared mismatch for {input:?}");
    plain
}

#[test]
fn adr0235_i1_i3_cff2_subr_stops_at_endchar_and_return() {
    // 1. Minimal synthetic fuzz input: local subr with `endchar` + trailing
    // non-immediate `callsubr` and unknown op.
    assert_eq!(FUZZ_SUBR_ENDCHAR, synthetic_fuzz_subr_endchar().as_slice());
    let font = Font::new(FUZZ_SUBR_ENDCHAR, 0).unwrap();
    let mut errors = Vec::new();
    validate::sfnt(&font.sfnt(), &mut |d| {
        if d.severity == Severity::Error {
            errors.push(d.kind);
        }
    });
    assert!(errors.is_empty(), "{errors:?}");
    let out = run_with_prepared(FUZZ_SUBR_ENDCHAR, &glyphs_input(&[1], Flags::DEFAULT)).unwrap();
    let out_font = Font::new(&out, 0).unwrap();
    let cff2_out = HbCff2::new(&out_font).unwrap();
    assert_eq!(
        cff2_out.private(0).0.get(0),
        Some(
            charstring(&[
                Cs::I(0),
                Cs::I(0),
                Cs::Op(21),
                Cs::I(100),
                Cs::Op(6),
                Cs::Op(14)
            ])
            .as_slice()
        )
    );

    // 2. Local and global subroutines with `return` (`0x0b`) and `endchar`
    // (`0x0e`) followed by unreachable trailing bytes including non-immediate
    // `callsubr` (`blend` + `callsubr`) and reserved op 2.
    let trailing_garbage = charstring(&[
        Cs::I(-107),
        Cs::I(0),
        Cs::I(0),
        Cs::I(1),
        Cs::Op(16),
        Cs::Op(10),
        Cs::Op(2),
    ]);
    let mut lsubr_return = charstring(&[Cs::I(0), Cs::I(0), Cs::Op(21), Cs::Op(11)]);
    lsubr_return.extend_from_slice(&trailing_garbage);
    let mut gsubr_return = charstring(&[Cs::I(100), Cs::Op(6), Cs::Op(11)]);
    gsubr_return.extend_from_slice(&trailing_garbage);
    let mut lsubr_endchar = charstring(&[Cs::I(50), Cs::Op(7), Cs::Op(14)]);
    lsubr_endchar.extend_from_slice(&trailing_garbage);

    let g1 = charstring(&[Cs::I(-107), Cs::Op(10), Cs::I(-107), Cs::Op(29)]);
    let mut g2 = charstring(&[Cs::I(-106), Cs::Op(10)]);
    g2.extend_from_slice(&trailing_garbage);
    let mut g3 = charstring(&[Cs::I(10), Cs::I(10), Cs::Op(21), Cs::Op(14)]);
    g3.extend_from_slice(&trailing_garbage);

    let bytes = var_cff2_font(
        vec![gsubr_return],
        vec![lsubr_return, lsubr_endchar],
        vec![Vec::new(), g1, g2, g3],
    );
    let out = run_with_prepared(&bytes, &glyphs_input(&[1, 2, 3], Flags::DEFAULT)).unwrap();
    let out_font = Font::new(&out, 0).unwrap();
    let cff2_out = HbCff2::new(&out_font).unwrap();
    assert_eq!(
        cff2_out.global_subrs().get(0),
        Some(charstring(&[Cs::I(100), Cs::Op(6), Cs::Op(11)]).as_slice())
    );
    assert_eq!(
        cff2_out.private(0).0.get(0),
        Some(charstring(&[Cs::I(0), Cs::I(0), Cs::Op(21), Cs::Op(11)]).as_slice())
    );
    assert_eq!(
        cff2_out.private(0).0.get(1),
        Some(charstring(&[Cs::I(50), Cs::Op(7), Cs::Op(14)]).as_slice())
    );
    // Caller glyph 2 stops right after `callsubr` since callee executed `endchar`.
    assert_eq!(
        cff2_out.char_string(2),
        Some(charstring(&[Cs::I(-106), Cs::Op(10)]).as_slice())
    );
    // Glyph 3 stops right after its own `endchar`.
    assert_eq!(
        cff2_out.char_string(3),
        Some(charstring(&[Cs::I(10), Cs::I(10), Cs::Op(21), Cs::Op(14)]).as_slice())
    );

    // 3. NO_HINTING also drops hints and `return`/`endchar`, and removes a
    // subroutine that contains only hints + `return` + trailing bytes.
    let mut hint_only = charstring(&[Cs::I(0), Cs::I(10), Cs::Op(1), Cs::Op(11)]);
    hint_only.extend_from_slice(&trailing_garbage);
    let mut path_with_hint = charstring(&[
        Cs::I(0),
        Cs::I(10),
        Cs::Op(1),
        Cs::I(0),
        Cs::I(0),
        Cs::Op(21),
        Cs::I(100),
        Cs::Op(6),
        Cs::Op(11),
    ]);
    path_with_hint.extend_from_slice(&trailing_garbage);
    let g1_hint = charstring(&[Cs::I(-107), Cs::Op(10), Cs::I(-106), Cs::Op(10)]);
    let bytes_hint = var_cff2_font(
        Vec::new(),
        vec![hint_only, path_with_hint],
        vec![Vec::new(), g1_hint],
    );
    let out_hint = run_with_prepared(
        &bytes_hint,
        &glyphs_input(&[1], Flags::DEFAULT | Flags::NO_HINTING),
    )
    .unwrap();
    let out_hint_font = Font::new(&out_hint, 0).unwrap();
    let cff2_hint = HbCff2::new(&out_hint_font).unwrap();
    assert_eq!(cff2_hint.private(0).0.len(), 1);
    assert_eq!(
        cff2_hint.private(0).0.get(0),
        Some(charstring(&[Cs::I(0), Cs::I(0), Cs::Op(21), Cs::I(100), Cs::Op(6)]).as_slice())
    );
    assert_eq!(
        cff2_hint.char_string(1),
        Some(charstring(&[Cs::I(-107), Cs::Op(10)]).as_slice())
    );
}

#[test]
fn adr0235_i2_cff2_full_subrs_unchanged() {
    // 1. Existing full-program CFF2 subroutine test (`cff2-called-subrs-hb15.otf`)
    // stays byte-identical.
    let f = |v: f64| Cs::F((v * 65536.0) as i32);
    let g1 = charstring(&[
        f(10.25),
        f(20.75),
        Cs::I(5),
        Cs::I(-5),
        Cs::I(3),
        Cs::I(-3),
        Cs::I(2),
        Cs::Op(16),
        Cs::Op(21),
        f(1.5),
        f(2.5),
        Cs::Op(5),
    ]);
    let mut g3 = vec![
        f(2.5),
        Cs::I(1),
        Cs::I(1),
        Cs::I(1),
        Cs::Op(16),
        Cs::I(0),
        Cs::Op(21),
    ];
    g3.extend([10, 0, 10, 0, 10, 0, 10, 0, 10, 0, 10].map(Cs::I));
    g3.push(Cs::Op(0x0C25));
    let mut private = Vec::new();
    for v in [-10, 0, 1, 1, 1, 1, 2] {
        private.extend(d_int(v));
    }
    private.extend(d_op(23));
    private.extend(d_op(6));
    private.extend(d_real(".039625"));
    private.extend(d_op(0x0C09));
    private.extend(d_real(".06"));
    private.extend(d_op(0x0C12));
    private.extend(d_int(50));
    private.extend(d_op(10));
    let mut top = Vec::new();
    for r in [".001", "0", "0", ".001", "0", "0"] {
        top.extend(d_real(r));
    }
    top.extend(d_op(0x0C07));
    let vstore = item_variation_store(
        1,
        &[vec![(0, 16384, 16384)], vec![(-16384, -16384, 0)]],
        &[vec![0, 1]],
    );
    let gsubrs = vec![
        vec![11],
        vec![11],
        charstring(&[Cs::I(-105), Cs::Op(10), Cs::Op(11)]),
    ];
    let lsubrs = vec![
        vec![11],
        vec![11],
        charstring(&[Cs::I(-106), Cs::Op(29), Cs::Op(11)]),
    ];
    let g2 = charstring(&[Cs::I(-105), Cs::Op(29)]);
    let bytes = otto_font(
        4,
        vec![
            (
                b"CFF2",
                cff2(&Cff2Spec {
                    top,
                    gsubrs,
                    charstrings: vec![Vec::new(), g1, g2, charstring(&g3)],
                    fds: vec![(private, lsubrs)],
                    vstore: Some(vstore),
                    ..Cff2Spec::default()
                }),
            ),
            (b"fvar", fvar()),
        ],
    );
    let out = run_with_prepared(&bytes, &glyphs_input(&[2], Flags::DEFAULT)).unwrap();
    assert_eq!(out, include_bytes!("data/cff2-called-subrs-hb15.otf"));

    // 2. Non-immediate `callsubr` BEFORE `endchar` remains `Unsupported`.
    let non_immediate_subr = charstring(&[
        Cs::I(-107),
        Cs::I(0),
        Cs::I(0),
        Cs::I(1),
        Cs::Op(16),
        Cs::Op(10),
        Cs::Op(14),
    ]);
    let bad_caller = charstring(&[Cs::I(-107), Cs::Op(10)]);
    let bad_bytes = var_cff2_font(
        Vec::new(),
        vec![non_immediate_subr],
        vec![Vec::new(), bad_caller],
    );
    assert!(matches!(
        run_with_prepared(&bad_bytes, &glyphs_input(&[1], Flags::DEFAULT)),
        Err(SubsetError::Unsupported { tag, .. }) if tag == CFF2
    ));

    // 3. Same subroutine reaching two different termination positions across
    // call paths is rejected as `Unsupported`.
    let ambiguous = vec![19, 14, 11];
    let stem_caller = charstring(&[Cs::I(0), Cs::I(10), Cs::Op(1), Cs::I(-107), Cs::Op(29)]);
    let nostem_caller = charstring(&[Cs::I(-107), Cs::Op(29)]);
    let ambiguous_bytes = var_cff2_font(
        vec![ambiguous],
        Vec::new(),
        vec![Vec::new(), stem_caller, nostem_caller],
    );
    assert!(matches!(
        run_with_prepared(&ambiguous_bytes, &glyphs_input(&[1, 2], Flags::DEFAULT)),
        Err(SubsetError::Unsupported { tag, .. }) if tag == CFF2
    ));
}
