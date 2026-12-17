use std::hint::black_box;
use std::path::Path;

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::var::{Location, Variation};
use sofel_outline::HbExtents;
use sofel_shape::{
    Direction, ResolvedProperties, Scale as ShapeScale, ShapePlan, UnicodeBuffer, shape_fallback,
    shape_with_extents,
};

use super::Case;
use crate::bench_util::{
    leak_td, lines_of, patch_layout_lookups_empty, properties, read_td, shape_checksum,
};

#[derive(Clone, Copy)]
struct ShapeSpec {
    id: &'static str,
    font_rel: &'static str,
    text_rel: &'static str,
    dir: Option<Direction>,
    single_run: bool,
    test_chain_prep: bool,
    test_wght500: bool,
}

const SPECS: [ShapeSpec; 7] = [
    ShapeSpec {
        id: "gulzar",
        font_rel: "harfbuzz/perf/fonts/Gulzar-Regular.ttf",
        text_rel: "harfbuzz/perf/texts/fa-thelittleprince.txt",
        dir: None,
        single_run: false,
        test_chain_prep: true,
        test_wght500: false,
    },
    ShapeSpec {
        id: "mplus1p_lines",
        font_rel: "harfbuzz/test/api/fonts/Mplus1p-Regular.ttf",
        text_rel: "harfbuzz/perf/texts/ja-runs.txt",
        dir: None,
        single_run: false,
        test_chain_prep: false,
        test_wght500: false,
    },
    ShapeSpec {
        id: "mplus1p_lines_ttb",
        font_rel: "harfbuzz/test/api/fonts/Mplus1p-Regular.ttf",
        text_rel: "harfbuzz/perf/texts/ja-runs.txt",
        dir: Some(Direction::Ttb),
        single_run: false,
        test_chain_prep: false,
        test_wght500: false,
    },
    ShapeSpec {
        id: "mplus1p_single",
        font_rel: "harfbuzz/test/api/fonts/Mplus1p-Regular.ttf",
        text_rel: "harfbuzz/perf/texts/ja-runs.txt",
        dir: None,
        single_run: true,
        test_chain_prep: false,
        test_wght500: false,
    },
    ShapeSpec {
        id: "sourceserif",
        font_rel: "harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf",
        text_rel: "harfbuzz/perf/texts/react-dom.txt",
        dir: None,
        single_run: false,
        test_chain_prep: false,
        test_wght500: true,
    },
    ShapeSpec {
        id: "roboto",
        font_rel: "harfbuzz/perf/fonts/Roboto-Regular.ttf",
        text_rel: "harfbuzz/perf/texts/en-thelittleprince.txt",
        dir: None,
        single_run: false,
        test_chain_prep: false,
        test_wght500: false,
    },
    ShapeSpec {
        id: "duployan",
        font_rel: "harfbuzz/perf/fonts/NotoSansDuployan-Regular.otf",
        text_rel: "harfbuzz/perf/texts/duployan.txt",
        dir: None,
        single_run: false,
        test_chain_prep: true,
        test_wght500: false,
    },
];

fn load_text_runs(
    td: &Path,
    spec: ShapeSpec,
) -> (&'static [u8], &'static [(usize, usize)], u64) {
    let raw = read_td(td, spec.text_rel);
    let text_bytes: &'static [u8] = if spec.single_run {
        Box::leak(
            raw.into_iter()
                .filter(|&b| b != b'\n')
                .collect::<Vec<_>>()
                .into_boxed_slice(),
        )
    } else {
        Box::leak(raw.into_boxed_slice())
    };
    let runs: Vec<(usize, usize)> = if spec.single_run {
        vec![(0, text_bytes.len())]
    } else {
        lines_of(text_bytes)
    };
    let runs = Box::leak(runs.into_boxed_slice());
    let chars = String::from_utf8_lossy(text_bytes).chars().count() as u64;
    (text_bytes, runs, chars)
}

fn collect_unique_props(
    text_bytes: &[u8],
    runs: &[(usize, usize)],
    dir: Option<Direction>,
) -> &'static [ResolvedProperties] {
    let mut unique = Vec::new();
    let mut b = UnicodeBuffer::new();
    for &(start, len) in runs {
        b.push_utf8(&text_bytes[start..], 0, Some(len));
        let p = properties(&b, dir);
        if !unique.contains(&p) {
            unique.push(p);
        }
        b.clear();
    }
    Box::leak(unique.into_boxed_slice())
}

fn make_planned_runner(
    sfnt_bytes: &'static [u8],
    text_bytes: &'static [u8],
    runs: &'static [(usize, usize)],
    unique_props: &'static [ResolvedProperties],
    dir: Option<Direction>,
    chain_prep: bool,
) -> Box<dyn FnMut() -> u64> {
    let font = Font::new(sfnt_bytes, 0).expect("valid font");
    let scale = ShapeScale::unscaled(&font);
    let ex = HbExtents::new(font.default_instance());
    let plans: Vec<(ResolvedProperties, ShapePlan<'static>)> = unique_props
        .iter()
        .map(|p| {
            let pl = ShapePlan::new(font.default_instance(), p.clone(), &[]);
            let pl = if chain_prep {
                pl.with_prepared_chain_rules()
            } else {
                pl
            };
            (p.clone(), pl)
        })
        .collect();
    // Warm spare buffer using the longest run so capacity stays steady
    let mut spare = Some(UnicodeBuffer::new());
    if let Some(&(start, len)) = runs.iter().max_by_key(|r| r.1) {
        let mut u = spare.take().unwrap();
        u.push_utf8(&text_bytes[start..], 0, Some(len));
        let pr = properties(&u, dir);
        let pl = &plans.iter().find(|(k, _)| *k == pr).unwrap().1;
        let g = shape_with_extents(font.default_instance(), &scale, pl, u, &|gid| {
            ex.glyph_extents(gid)
        });
        spare = Some(g.into_unicode());
    }
    Box::new(move || {
        let mut sum = 0u64;
        for &(start, len) in runs {
            let mut u = spare.take().unwrap_or_default();
            u.push_utf8(&text_bytes[start..], 0, Some(len));
            let pr = properties(&u, dir);
            let pl = &plans.iter().find(|(k, _)| *k == pr).unwrap().1;
            let g = shape_with_extents(font.default_instance(), &scale, pl, u, &|gid| {
                ex.glyph_extents(gid)
            });
            sum = sum.wrapping_add(shape_checksum(&g));
            spare = Some(g.into_unicode());
        }
        sum
    })
}

pub fn register(td: &Path, cases: &mut Vec<Case>) {
    for spec in SPECS {
        // Compute cheap char count metadata without touching fonts
        let raw_text = read_td(td, spec.text_rel);
        let total_chars = String::from_utf8_lossy(&raw_text).chars().count() as u64;
        let first_line_chars = lines_of(&raw_text)
            .first()
            .map(|&(s, l)| {
                String::from_utf8_lossy(&raw_text[s..s + l])
                    .chars()
                    .count() as u64
            })
            .unwrap_or(1)
            .max(1);
        drop(raw_text);

        let td_buf = td.to_path_buf();
        cases.push(Case {
            name: format!("shape/{}/stage_font_new", spec.id),
            category: "shaping",
            unit_desc: "1 Font::new+HbExtents",
            units_per_iter: 1,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, spec.font_rel);
                    Box::new(move || {
                        let f = Font::new(bytes, 0).unwrap();
                        let ex = HbExtents::new(f.default_instance());
                        black_box(&ex);
                        u64::from(f.num_glyphs())
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("shape/{}/stage_plan_new", spec.id),
            category: "shaping",
            unit_desc: "unique plans",
            units_per_iter: 1,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, spec.font_rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let (text_bytes, runs, _) = load_text_runs(&td, spec);
                    let unique_props = collect_unique_props(text_bytes, runs, spec.dir);
                    Box::new(move || {
                        let mut acc = 0u64;
                        for p in unique_props {
                            let plan = ShapePlan::new(font.default_instance(), p.clone(), &[]);
                            acc = acc.wrapping_add(u64::from(plan.global_mask()));
                            black_box(&plan);
                        }
                        acc
                    })
                })
            },
        });

        if spec.test_chain_prep {
            cases.push(Case {
                name: format!("shape/{}/stage_plan_chain_prep", spec.id),
                category: "shaping",
                unit_desc: "unique plans",
                units_per_iter: 1,
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, spec.font_rel);
                        let font = Font::new(bytes, 0).unwrap();
                        let (text_bytes, runs, _) = load_text_runs(&td, spec);
                        let unique_props = collect_unique_props(text_bytes, runs, spec.dir);
                        let base_plans: &'static [ShapePlan<'static>] = Box::leak(
                            unique_props
                                .iter()
                                .map(|p| ShapePlan::new(font.default_instance(), p.clone(), &[]))
                                .collect::<Vec<_>>()
                                .into_boxed_slice(),
                        );
                        Box::new(move || {
                            let mut acc = 0u64;
                            for p in base_plans {
                                let prep = p.clone().with_prepared_chain_rules();
                                acc = acc.wrapping_add(u64::from(prep.global_mask()));
                                black_box(&prep);
                            }
                            acc
                        })
                    })
                },
            });
        }

        cases.push(Case {
            name: format!("shape/{}/stage_buffer_guess", spec.id),
            category: "shaping",
            unit_desc: "chars",
            units_per_iter: total_chars,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let (text_bytes, runs, _) = load_text_runs(&td, spec);
                    let mut spare = Some(UnicodeBuffer::new());
                    if let Some(&(start, len)) = runs.iter().max_by_key(|r| r.1) {
                        let mut b = spare.take().unwrap();
                        b.push_utf8(&text_bytes[start..], 0, Some(len));
                        b.clear();
                        spare = Some(b);
                    }
                    Box::new(move || {
                        let mut acc = 0u64;
                        let mut b = spare.take().unwrap_or_default();
                        for &(start, len) in runs {
                            b.push_utf8(&text_bytes[start..], 0, Some(len));
                            let p = properties(&b, spec.dir);
                            acc = acc.wrapping_add(u64::from(p.direction as u8));
                            b.clear();
                        }
                        spare = Some(b);
                        acc
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("shape/{}/full_planned", spec.id),
            category: "shaping",
            unit_desc: "chars",
            units_per_iter: total_chars,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, spec.font_rel);
                    let (text_bytes, runs, _) = load_text_runs(&td, spec);
                    let unique_props = collect_unique_props(text_bytes, runs, spec.dir);
                    make_planned_runner(bytes, text_bytes, runs, unique_props, spec.dir, false)
                })
            },
        });

        if spec.test_chain_prep {
            cases.push(Case {
                name: format!("shape/{}/full_planned_chain", spec.id),
                category: "shaping",
                unit_desc: "chars",
                units_per_iter: total_chars,
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, spec.font_rel);
                        let (text_bytes, runs, _) = load_text_runs(&td, spec);
                        let unique_props = collect_unique_props(text_bytes, runs, spec.dir);
                        make_planned_runner(bytes, text_bytes, runs, unique_props, spec.dir, true)
                    })
                },
            });
        }

        cases.push(Case {
            name: format!("shape/{}/full_unplanned", spec.id),
            category: "shaping",
            unit_desc: "chars",
            units_per_iter: total_chars,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, spec.font_rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let scale = ShapeScale::unscaled(&font);
                    let ex = HbExtents::new(font.default_instance());
                    let (text_bytes, runs, _) = load_text_runs(&td, spec);
                    let mut spare = Some(UnicodeBuffer::new());
                    if let Some(&(start, len)) = runs.iter().max_by_key(|r| r.1) {
                        let mut u = spare.take().unwrap();
                        u.push_utf8(&text_bytes[start..], 0, Some(len));
                        let pr = properties(&u, spec.dir);
                        let pl = ShapePlan::new(font.default_instance(), pr, &[]);
                        let g = shape_with_extents(
                            font.default_instance(),
                            &scale,
                            &pl,
                            u,
                            &|gid| ex.glyph_extents(gid),
                        );
                        spare = Some(g.into_unicode());
                    }
                    Box::new(move || {
                        let mut sum = 0u64;
                        for &(start, len) in runs {
                            let mut u = spare.take().unwrap_or_default();
                            u.push_utf8(&text_bytes[start..], 0, Some(len));
                            let pr = properties(&u, spec.dir);
                            let pl = ShapePlan::new(font.default_instance(), pr, &[]);
                            let g = shape_with_extents(
                                font.default_instance(),
                                &scale,
                                &pl,
                                u,
                                &|gid| ex.glyph_extents(gid),
                            );
                            sum = sum.wrapping_add(shape_checksum(&g));
                            spare = Some(g.into_unicode());
                        }
                        sum
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("shape/{}/first_line_cold", spec.id),
            category: "shaping",
            unit_desc: "chars",
            units_per_iter: first_line_chars,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, spec.font_rel);
                    let (text_bytes, runs, _) = load_text_runs(&td, spec);
                    let (start, len) = runs[0];
                    Box::new(move || {
                        let f = Font::new(bytes, 0).unwrap();
                        let ex = HbExtents::new(f.default_instance());
                        let mut u = UnicodeBuffer::new();
                        u.push_utf8(&text_bytes[start..], 0, Some(len));
                        let pr = properties(&u, spec.dir);
                        let pl = ShapePlan::new(f.default_instance(), pr, &[]);
                        let g = shape_with_extents(
                            f.default_instance(),
                            &ShapeScale::unscaled(&f),
                            &pl,
                            u,
                            &|gid| ex.glyph_extents(gid),
                        );
                        shape_checksum(&g)
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("shape/{}/stage_fallback_shape", spec.id),
            category: "shaping",
            unit_desc: "chars",
            units_per_iter: total_chars,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, spec.font_rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let scale = ShapeScale::unscaled(&font);
                    let (text_bytes, runs, _) = load_text_runs(&td, spec);
                    let mut spare = Some(UnicodeBuffer::new());
                    if let Some(&(start, len)) = runs.iter().max_by_key(|r| r.1) {
                        let mut u = spare.take().unwrap();
                        u.push_utf8(&text_bytes[start..], 0, Some(len));
                        let pr = properties(&u, spec.dir);
                        let g = shape_fallback(font.default_instance(), &scale, &pr, u);
                        spare = Some(g.into_unicode());
                    }
                    Box::new(move || {
                        let mut sum = 0u64;
                        for &(start, len) in runs {
                            let mut u = spare.take().unwrap_or_default();
                            u.push_utf8(&text_bytes[start..], 0, Some(len));
                            let pr = properties(&u, spec.dir);
                            let g = shape_fallback(font.default_instance(), &scale, &pr, u);
                            sum = sum.wrapping_add(shape_checksum(&g));
                            spare = Some(g.into_unicode());
                        }
                        sum
                    })
                })
            },
        });

        cases.push(Case {
            name: format!("shape/{}/stage_normalize_only", spec.id),
            category: "shaping",
            unit_desc: "chars",
            units_per_iter: total_chars,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = read_td(&td, spec.font_rel);
                    let patched: &'static [u8] = Box::leak(
                        patch_layout_lookups_empty(&bytes, &[*b"GSUB", *b"GPOS"])
                            .into_boxed_slice(),
                    );
                    let (text_bytes, runs, _) = load_text_runs(&td, spec);
                    let unique_props = collect_unique_props(text_bytes, runs, spec.dir);
                    make_planned_runner(patched, text_bytes, runs, unique_props, spec.dir, false)
                })
            },
        });

        cases.push(Case {
            name: format!("shape/{}/stage_gsub_only", spec.id),
            category: "shaping",
            unit_desc: "chars",
            units_per_iter: total_chars,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = read_td(&td, spec.font_rel);
                    let patched: &'static [u8] = Box::leak(
                        patch_layout_lookups_empty(&bytes, &[*b"GPOS"]).into_boxed_slice(),
                    );
                    let (text_bytes, runs, _) = load_text_runs(&td, spec);
                    let unique_props = collect_unique_props(text_bytes, runs, spec.dir);
                    make_planned_runner(patched, text_bytes, runs, unique_props, spec.dir, false)
                })
            },
        });

        if spec.test_chain_prep {
            cases.push(Case {
                name: format!("shape/{}/stage_gsub_only_chain", spec.id),
                category: "shaping",
                unit_desc: "chars",
                units_per_iter: total_chars,
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = read_td(&td, spec.font_rel);
                        let patched: &'static [u8] = Box::leak(
                            patch_layout_lookups_empty(&bytes, &[*b"GPOS"]).into_boxed_slice(),
                        );
                        let (text_bytes, runs, _) = load_text_runs(&td, spec);
                        let unique_props = collect_unique_props(text_bytes, runs, spec.dir);
                        make_planned_runner(patched, text_bytes, runs, unique_props, spec.dir, true)
                    })
                },
            });
        }

        if spec.test_wght500 {
            cases.push(Case {
                name: format!("shape/{}/full_planned_wght500", spec.id),
                category: "shaping",
                unit_desc: "chars",
                units_per_iter: total_chars,
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, spec.font_rel);
                        let font: &'static Font<'static> =
                            Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                        let loc: &'static Location<'static> = Box::leak(Box::new(Location::new(
                            font,
                            None,
                            &[Variation {
                                tag: Tag::new(b"wght"),
                                value: 500.0,
                            }],
                        )));
                        let inst = font.instance(loc);
                        let scale = ShapeScale::unscaled(font);
                        let ex = HbExtents::new(inst);
                        let (text_bytes, runs, _) = load_text_runs(&td, spec);
                        let unique_props = collect_unique_props(text_bytes, runs, spec.dir);
                        let plans: Vec<(ResolvedProperties, ShapePlan<'static>)> = unique_props
                            .iter()
                            .map(|p| (p.clone(), ShapePlan::new(inst, p.clone(), &[])))
                            .collect();
                        let mut spare = Some(UnicodeBuffer::new());
                        if let Some(&(start, len)) = runs.iter().max_by_key(|r| r.1) {
                            let mut u = spare.take().unwrap();
                            u.push_utf8(&text_bytes[start..], 0, Some(len));
                            let pr = properties(&u, spec.dir);
                            let pl = &plans.iter().find(|(k, _)| *k == pr).unwrap().1;
                            let g = shape_with_extents(inst, &scale, pl, u, &|gid| {
                                ex.glyph_extents(gid)
                            });
                            spare = Some(g.into_unicode());
                        }
                        Box::new(move || {
                            let mut sum = 0u64;
                            for &(start, len) in runs {
                                let mut u = spare.take().unwrap_or_default();
                                u.push_utf8(&text_bytes[start..], 0, Some(len));
                                let pr = properties(&u, spec.dir);
                                let pl = &plans.iter().find(|(k, _)| *k == pr).unwrap().1;
                                let g = shape_with_extents(inst, &scale, pl, u, &|gid| {
                                    ex.glyph_extents(gid)
                                });
                                sum = sum.wrapping_add(shape_checksum(&g));
                                spare = Some(g.into_unicode());
                            }
                            sum
                        })
                    })
                },
            });
        }
    }
}
