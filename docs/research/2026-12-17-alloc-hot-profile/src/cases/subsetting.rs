use std::collections::BTreeSet;
use std::hint::black_box;
use std::path::Path;

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_subset::{Flags, Input, Plan, Prepared, SetKind, subset};

use super::Case;
use crate::bench_util::{leak_td, read_td};

fn make_input(glyphs: &[u32], unicodes: &[u32], flags: Flags, drop: &[&[u8; 4]]) -> Input {
    let mut inp = Input::new()
        .map_set(SetKind::Glyphs, |s| glyphs.iter().for_each(|&g| s.add(g)))
        .map_set(SetKind::Unicodes, |s| {
            unicodes.iter().for_each(|&c| s.add(c))
        })
        .with_flags(flags);
    if !drop.is_empty() {
        inp = inp.map_set(SetKind::DropTables, |s| {
            for t in drop {
                s.add(Tag::new(t).to_u32());
            }
        });
    }
    inp
}

fn shs_inputs(td: &Path, font: &Font<'_>) -> (&'static [u32], &'static [u32]) {
    let mut chars: BTreeSet<u32> = BTreeSet::new();
    for t in [
        "harfbuzz/perf/texts/ja-runs.txt",
        "harfbuzz/perf/texts/en-paragraph.txt",
    ] {
        let s = String::from_utf8(read_td(td, t)).unwrap();
        for ch in s.chars() {
            chars.insert(u32::from(ch));
        }
    }
    let mut glyphs1918: BTreeSet<u32> = chars
        .iter()
        .filter_map(|&c| font.nominal_glyph(c).map(|g| g.0))
        .collect();
    glyphs1918.insert(1);
    glyphs1918.insert(font.num_glyphs().saturating_sub(1));
    let glyphs1918: &'static [u32] =
        Box::leak(glyphs1918.into_iter().collect::<Vec<_>>().into_boxed_slice());

    let mut first10 = Vec::new();
    for cp in 0u32..=0x10_FFFF {
        if font.nominal_glyph(cp).is_some_and(|g| g.0 != 0) {
            first10.push(cp);
            if first10.len() == 10 {
                break;
            }
        }
    }
    let first10: &'static [u32] = Box::leak(first10.into_boxed_slice());
    (glyphs1918, first10)
}

pub fn register(td: &Path, cases: &mut Vec<Case>) {
    let td_buf = td.to_path_buf();
    let shs_rel = "harfbuzz/test/subset/data/fonts/SourceHanSans-Regular_subset.otf";

    cases.push(Case {
        name: "subset/shs/prepare_new".into(),
        category: "subsetting",
        unit_desc: "1 Prepared::new",
        units_per_iter: 1,
        init: {
            let td = td_buf.clone();
            Box::new(move || {
                let bytes = leak_td(&td, shs_rel);
                let font = Font::new(bytes, 0).unwrap();
                Box::new(move || {
                    let p = Prepared::new(&font);
                    black_box(&p);
                    u64::from(font.num_glyphs())
                })
            })
        },
    });

    for label in ["10c", "1918g"] {
        for (mode_lbl, flags) in [
            ("default", Flags::DEFAULT),
            ("retain", Flags::RETAIN_GIDS),
        ] {
            for is_prep in [false, true] {
                let prep_lbl = if is_prep { "prepared" } else { "unprepared" };
                for stage in ["full", "stage_plan", "stage_execute"] {
                    cases.push(Case {
                        name: format!("subset/shs/{label}_{mode_lbl}_{prep_lbl}/{stage}"),
                        category: "subsetting",
                        unit_desc: "1 subset",
                        units_per_iter: 1,
                        init: {
                            let td = td_buf.clone();
                            Box::new(move || {
                                let bytes = leak_td(&td, shs_rel);
                                let font = Font::new(bytes, 0).unwrap();
                                let (g1918, first10) = shs_inputs(&td, &font);
                                let (glyphs, unicodes) = if label == "10c" {
                                    (&[][..], first10)
                                } else {
                                    (g1918, &[][..])
                                };
                                let inp = make_input(glyphs, unicodes, flags, &[]);
                                let prep: Option<&'static Prepared> =
                                    is_prep.then(|| Box::leak(Box::new(Prepared::new(&font))) as &_ );
                                let plan_pre: &'static Plan = Box::leak(Box::new(if let Some(p) = prep {
                                    Plan::with_prepared(&font, p, &inp).unwrap()
                                } else {
                                    Plan::new(&font, &inp).unwrap()
                                }));
                                let inp: &'static Input = Box::leak(Box::new(inp));
                                match stage {
                                    "full" => Box::new(move || {
                                        let out = if let Some(p) = prep {
                                            Plan::with_prepared(&font, p, inp)
                                                .and_then(|pl| pl.execute(&font))
                                                .unwrap()
                                        } else {
                                            subset(&font, inp).unwrap()
                                        };
                                        out.len() as u64
                                    }),
                                    "stage_plan" => Box::new(move || {
                                        let pl = if let Some(p) = prep {
                                            Plan::with_prepared(&font, p, inp).unwrap()
                                        } else {
                                            Plan::new(&font, inp).unwrap()
                                        };
                                        u64::from(pl.num_output_glyphs())
                                    }),
                                    _ => Box::new(move || plan_pre.execute(&font).unwrap().len() as u64),
                                }
                            })
                        },
                    });
                }
            }
        }
    }

    // Table-level isolation + NO_LAYOUT_CLOSURE isolation
    let iso_specs = [
        ("1918g_retain_unprepared", false, Flags::RETAIN_GIDS, false),
        ("1918g_retain_prepared", false, Flags::RETAIN_GIDS, true),
        ("1918g_default_prepared", false, Flags::DEFAULT, true),
        ("10c_retain_unprepared", true, Flags::RETAIN_GIDS, false),
        ("10c_default_unprepared", true, Flags::DEFAULT, false),
    ];
    for (prefix, is_10c, flags, is_prep) in iso_specs {
        for (iso_lbl, drop, extra_flag) in [
            ("drop_layout", &[b"GSUB", b"GPOS", b"GDEF"][..], Flags::DEFAULT),
            ("drop_cff", &[b"CFF "][..], Flags::DEFAULT),
            ("drop_cff_layout", &[b"CFF ", b"GSUB", b"GPOS", b"GDEF"][..], Flags::DEFAULT),
            ("no_layout_closure", &[][..], Flags::NO_LAYOUT_CLOSURE),
        ] {
            cases.push(Case {
                name: format!("subset/shs/{prefix}/iso_{iso_lbl}"),
                category: "subsetting",
                unit_desc: "1 subset",
                units_per_iter: 1,
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, shs_rel);
                        let font = Font::new(bytes, 0).unwrap();
                        let (g1918, first10) = shs_inputs(&td, &font);
                        let (glyphs, unicodes) = if is_10c {
                            (&[][..], first10)
                        } else {
                            (g1918, &[][..])
                        };
                        let inp: &'static Input = Box::leak(Box::new(make_input(
                            glyphs,
                            unicodes,
                            flags | extra_flag,
                            drop,
                        )));
                        let prep: Option<&'static Prepared> =
                            is_prep.then(|| Box::leak(Box::new(Prepared::new(&font))) as &_);
                        Box::new(move || {
                            let out = if let Some(p) = prep {
                                Plan::with_prepared(&font, p, inp)
                                    .and_then(|pl| pl.execute(&font))
                                    .unwrap()
                            } else {
                                subset(&font, inp).unwrap()
                            };
                            out.len() as u64
                        })
                    })
                },
            });
        }
    }

    for (name, rel) in [
        ("roboto", "harfbuzz/test/subset/data/fonts/Roboto-Regular.ttf"),
        ("nastaliq", "harfbuzz/test/subset/data/fonts/NotoNastaliqUrdu-Bold.ttf"),
    ] {
        cases.push(Case {
            name: format!("subset/{name}/retain_unprepared_full"),
            category: "subsetting",
            unit_desc: "1 subset",
            units_per_iter: 1,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let b = leak_td(&td, rel);
                    let f = Font::new(b, 0).unwrap();
                    let mut chars = BTreeSet::new();
                    for t in [
                        "harfbuzz/perf/texts/ja-runs.txt",
                        "harfbuzz/perf/texts/en-paragraph.txt",
                    ] {
                        let s = String::from_utf8(read_td(&td, t)).unwrap();
                        for ch in s.chars() {
                            chars.insert(u32::from(ch));
                        }
                    }
                    let mut gs: BTreeSet<u32> = chars
                        .iter()
                        .filter_map(|&c| f.nominal_glyph(c).map(|g| g.0))
                        .collect();
                    gs.insert(1);
                    gs.insert(f.num_glyphs().saturating_sub(1));
                    let gs: Vec<u32> = gs.into_iter().collect();
                    let inp: &'static Input =
                        Box::leak(Box::new(make_input(&gs, &[], Flags::RETAIN_GIDS, &[])));
                    Box::new(move || subset(&f, inp).unwrap().len() as u64)
                })
            },
        });
    }
}
