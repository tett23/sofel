use std::fs;
use std::path::Path;

use sofel_color::{PaintOptions, Scratch as ColorScratchRaw, color_formats};
use sofel_font::{
    Cff, Font, GlyphScratch,
    read::{GlyphId, Tag},
    var::{AdvanceCache, Location, Variation},
};
use sofel_geom::{Pen, Point};
use sofel_glyph_render::{ColorScratch, RenderedImage, render as render_glyph, render_glyph_color_with};
use sofel_outline::{AutoHintCache, HbExtents, HintMode, HintTarget, Outlines, Scale, Scratch};
use sofel_raster::Rasterizer;

use super::Case;
use crate::bench_util::{is_renderable_cp, leak_td};

#[derive(Default)]
struct CountPen(u64);

impl Pen for CountPen {
    fn move_to(&mut self, p: Point) {
        self.0 = self.0.wrapping_add(p.x as u64 ^ p.y as u64);
    }
    fn line_to(&mut self, p: Point) {
        self.0 = self.0.wrapping_add(p.x as u64 ^ p.y as u64);
    }
    fn quad_to(&mut self, c: Point, p: Point) {
        self.0 = self.0.wrapping_add((c.x + p.x) as u64 ^ (c.y + p.y) as u64);
    }
    fn cubic_to(&mut self, c1: Point, c2: Point, p: Point) {
        self.0 = self
            .0
            .wrapping_add((c1.x + c2.x + p.x) as u64 ^ (c1.y + c2.y + p.y) as u64);
    }
    fn close(&mut self) {
        self.0 = self.0.wrapping_add(1);
    }
}

pub fn register(td: &Path, cases: &mut Vec<Case>) {
    register_outlines_and_hinting(td, cases);
    register_cff_cmap_var(td, cases);
    register_diverse_corpus(td, cases);
}

fn register_outlines_and_hinting(td: &Path, cases: &mut Vec<Case>) {
    let td_buf = td.to_path_buf();

    for (tag, rel) in [
        ("roboto", "harfbuzz/perf/fonts/Roboto-Regular.ttf"),
        ("gulzar", "harfbuzz/perf/fonts/Gulzar-Regular.ttf"),
        ("adobevf", "harfbuzz/test/subset/data/fonts/AdobeVFPrototype.otf"),
        ("sourcehansans", "harfbuzz/test/subset/data/fonts/SourceHanSans-Regular_subset.otf"),
        ("robotoflex", "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf"),
    ] {
        cases.push(Case {
            name: format!("hint_other/outlines_new/{tag}"),
            category: "hint_other",
            unit_desc: "calls",
            units_per_iter: 1,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    Box::new(move || {
                        let o = std::hint::black_box(Outlines::new(font.default_instance()));
                        u64::from(font.num_glyphs()) ^ (o.glyph_extents(GlyphId(1)).map_or(0, |b| b.width) as u64)
                    })
                })
            },
        });
    }

    // Native TrueType hinting warm vs cold (fpgm/prep)
    {
        let rel = "harfbuzz/perf/fonts/Roboto-Regular.ttf";
        let bytes = fs::read(td.join(rel)).unwrap();
        let n = Font::new(&bytes, 0).unwrap().num_glyphs();
        drop(bytes);

        cases.push(Case {
            name: "hint_other/tt_hint_warm_16px/roboto".into(),
            category: "hint_other",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    let mut scratch = Scratch::default();
                    Box::new(move || {
                        let mut acc = 0u64;
                        for g in 0..n {
                            if let Ok((info, adv)) =
                                outlines.load_truetype_v40(GlyphId(g), 16, HintTarget::Normal, &mut scratch)
                            {
                                acc = acc.wrapping_add(u64::from(info.overlap)).wrapping_add(adv as u64);
                            }
                        }
                        acc
                    })
                })
            },
        });

        cases.push(Case {
            name: "hint_other/tt_hint_cold_first_16px/roboto".into(),
            category: "hint_other",
            unit_desc: "calls",
            units_per_iter: 1,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    let gid = font.nominal_glyph(u32::from('A')).unwrap_or(GlyphId(1));
                    let mut scratch = Scratch::default();
                    Box::new(move || {
                        let outlines = Outlines::new(font.default_instance());
                        outlines
                            .load_truetype_v40(gid, 16, HintTarget::Normal, &mut scratch)
                            .map_or(0, |(info, adv)| u64::from(info.overlap).wrapping_add(adv as u64))
                    })
                })
            },
        });
    }

    // RobotoFlex wght=500 TrueType hinting
    {
        let rel = "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf";
        let bytes = fs::read(td.join(rel)).unwrap();
        let n = Font::new(&bytes, 0).unwrap().num_glyphs();
        drop(bytes);

        cases.push(Case {
            name: "hint_other/tt_hint_warm_16px/robotoflex_wght500".into(),
            category: "hint_other",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    let loc: &'static Location<'static> = Box::leak(Box::new(Location::new(
                        font,
                        None,
                        &[Variation {
                            tag: Tag::new(b"wght"),
                            value: 500.0,
                        }],
                    )));
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.instance(loc))));
                    let mut scratch = Scratch::default();
                    Box::new(move || {
                        let mut acc = 0u64;
                        for g in 0..n {
                            if let Ok((info, adv)) =
                                outlines.load_truetype_v40(GlyphId(g), 16, HintTarget::Normal, &mut scratch)
                            {
                                acc = acc.wrapping_add(u64::from(info.overlap)).wrapping_add(adv as u64);
                            }
                        }
                        acc
                    })
                })
            },
        });
    }

    // Autofit: AutoHintCache::new vs cached load_auto_hinted vs uncached HintMode::Auto
    for (tag, rel) in [
        ("roboto", "harfbuzz/perf/fonts/Roboto-Regular.ttf"),
        ("gulzar", "harfbuzz/perf/fonts/Gulzar-Regular.ttf"),
        ("sourcehansans", "harfbuzz/test/subset/data/fonts/SourceHanSans-Regular_subset.otf"),
    ] {
        let bytes = fs::read(td.join(rel)).unwrap();
        let n = Font::new(&bytes, 0).unwrap().num_glyphs();
        drop(bytes);

        cases.push(Case {
            name: format!("hint_other/autofit_cache_new/{tag}"),
            category: "hint_other",
            unit_desc: "calls",
            units_per_iter: 1,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let outlines: &'static Outlines<'static, 'static, 'static> =
                        Box::leak(Box::new(Outlines::new(font.default_instance())));
                    Box::new(move || {
                        let cache = std::hint::black_box(AutoHintCache::new(outlines));
                        std::mem::size_of_val(&cache) as u64
                    })
                })
            },
        });

        for (target_name, target) in [
            ("normal", HintTarget::Normal),
            ("light", HintTarget::Light),
        ] {
            if tag == "gulzar" && target_name == "light" {
                continue;
            }
            cases.push(Case {
                name: format!("hint_other/autofit_warm_16px_{target_name}/{tag}"),
                category: "hint_other",
                unit_desc: "glyphs",
                units_per_iter: u64::from(n),
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, rel);
                        let font = Font::new(bytes, 0).unwrap();
                        let outlines: &'static Outlines<'static, 'static, 'static> =
                            Box::leak(Box::new(Outlines::new(font.default_instance())));
                        let mut cache = AutoHintCache::new(outlines);
                        let mut scratch = Scratch::default();
                        Box::new(move || {
                            let mut acc = 0u64;
                            for g in 0..n {
                                if let Ok((info, adv)) =
                                    outlines.load_auto_hinted(GlyphId(g), 16, target, &mut cache, &mut scratch)
                                {
                                    acc = acc.wrapping_add(u64::from(info.overlap)).wrapping_add(adv as u64);
                                }
                            }
                            acc
                        })
                    })
                },
            });
        }
    }

    // Compare uncached load_with_hint(..., HintMode::Auto) on 100 glyphs of Roboto
    cases.push(Case {
        name: "hint_other/autofit_uncached_100g_16px/roboto".into(),
        category: "hint_other",
        unit_desc: "glyphs",
        units_per_iter: 100,
        init: {
            let td = td_buf.clone();
            Box::new(move || {
                let bytes = leak_td(&td, "harfbuzz/perf/fonts/Roboto-Regular.ttf");
                let font = Font::new(bytes, 0).unwrap();
                let outlines: &'static Outlines<'static, 'static, 'static> =
                    Box::leak(Box::new(Outlines::new(font.default_instance())));
                let mut scratch = Scratch::default();
                let limit = font.num_glyphs().min(100);
                Box::new(move || {
                    let mut acc = 0u64;
                    for g in 0..limit {
                        if let Ok((info, adv)) = outlines.load_with_hint(
                            GlyphId(g),
                            16,
                            HintMode::Auto,
                            HintTarget::Normal,
                            &mut scratch,
                        ) {
                            acc = acc.wrapping_add(u64::from(info.overlap)).wrapping_add(adv as u64);
                        }
                    }
                    acc
                })
            })
        },
    });

    // AdobeVFPrototype CFF2 draw & raster at default and wght=500
    {
        let rel = "harfbuzz/test/subset/data/fonts/AdobeVFPrototype.otf";
        let bytes = fs::read(td.join(rel)).unwrap();
        let n = Font::new(&bytes, 0).unwrap().num_glyphs();
        drop(bytes);

        for weighted in [false, true] {
            let wname = if weighted { "wght500" } else { "default" };
            cases.push(Case {
                name: format!("hint_other/adobevf/unscaled_draw_{wname}"),
                category: "hint_other",
                unit_desc: "glyphs",
                units_per_iter: u64::from(n),
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, rel);
                        let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                        let loc: Option<&'static Location<'static>> = if weighted {
                            Some(Box::leak(Box::new(Location::new(
                                font,
                                None,
                                &[Variation {
                                    tag: Tag::new(b"wght"),
                                    value: 500.0,
                                }],
                            ))))
                        } else {
                            None
                        };
                        let inst = match loc {
                            Some(l) => font.instance(l),
                            None => font.default_instance(),
                        };
                        let outlines: &'static Outlines<'static, 'static, 'static> =
                            Box::leak(Box::new(Outlines::new(inst)));
                        let mut scratch = Scratch::default();
                        let mut pen = CountPen::default();
                        Box::new(move || {
                            pen.0 = 0;
                            for g in 0..n {
                                let _ = outlines.draw(GlyphId(g), Scale::Unscaled, &mut scratch, &mut pen);
                            }
                            pen.0
                        })
                    })
                },
            });

            cases.push(Case {
                name: format!("hint_other/adobevf/raster_24px_{wname}"),
                category: "hint_other",
                unit_desc: "glyphs",
                units_per_iter: u64::from(n),
                init: {
                    let td = td_buf.clone();
                    Box::new(move || {
                        let bytes = leak_td(&td, rel);
                        let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                        let loc: Option<&'static Location<'static>> = if weighted {
                            Some(Box::leak(Box::new(Location::new(
                                font,
                                None,
                                &[Variation {
                                    tag: Tag::new(b"wght"),
                                    value: 500.0,
                                }],
                            ))))
                        } else {
                            None
                        };
                        let inst = match loc {
                            Some(l) => font.instance(l),
                            None => font.default_instance(),
                        };
                        let outlines: &'static Outlines<'static, 'static, 'static> =
                            Box::leak(Box::new(Outlines::new(inst)));
                        let mut scratch = Scratch::default();
                        let mut raster = Rasterizer::new();
                        Box::new(move || {
                            let mut acc = 0u64;
                            for g in 0..n {
                                if let Ok(bm) = render_glyph(outlines, GlyphId(g), 24, &mut scratch, &mut raster) {
                                    acc = acc.wrapping_add(u64::from(bm.width)).wrapping_add(bm.pixels.len() as u64);
                                }
                            }
                            acc
                        })
                    })
                },
            });
        }
    }
}

fn register_cff_cmap_var(td: &Path, cases: &mut Vec<Case>) {
    let td_buf = td.to_path_buf();

    // Cff::new and CharsetIndex/cid
    {
        let rel = "harfbuzz/test/subset/data/fonts/SourceHanSans-Regular_subset.otf";
        let bytes = fs::read(td.join(rel)).unwrap();
        let n = Font::new(&bytes, 0).unwrap().num_glyphs();
        drop(bytes);

        cases.push(Case {
            name: "hint_other/cff_new/sourcehansans".into(),
            category: "hint_other",
            unit_desc: "calls",
            units_per_iter: 1,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    Box::new(move || {
                        let cff = Cff::new(font).unwrap();
                        u64::from(cff.num_glyphs()) ^ u64::from(cff.is_cid_keyed())
                    })
                })
            },
        });

        cases.push(Case {
            name: "hint_other/cff_cid_lookup_with_index/sourcehansans".into(),
            category: "hint_other",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    let cff: &'static Cff<'static> = Box::leak(Box::new(Cff::new(font).unwrap()));
                    let charset = cff.charset().unwrap();
                    let starts = Box::leak(vec![0u32; usize::from(charset.num_ranges())].into_boxed_slice());
                    let idx = Box::leak(Box::new(charset.index_into(starts).unwrap()));
                    Box::new(move || {
                        let mut acc = 0u64;
                        for g in 0..n {
                            acc = acc.wrapping_add(u64::from(cff.cid_with(idx, GlyphId(g)).unwrap_or(0)));
                        }
                        acc
                    })
                })
            },
        });

        cases.push(Case {
            name: "hint_other/cff_cid_lookup_raw/sourcehansans".into(),
            category: "hint_other",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    let cff: &'static Cff<'static> = Box::leak(Box::new(Cff::new(font).unwrap()));
                    Box::new(move || {
                        let mut acc = 0u64;
                        for g in 0..n {
                            acc = acc.wrapping_add(u64::from(cff.cid(GlyphId(g)).unwrap_or(0)));
                        }
                        acc
                    })
                })
            },
        });

        cases.push(Case {
            name: "hint_other/hb_extents_new/sourcehansans".into(),
            category: "hint_other",
            unit_desc: "calls",
            units_per_iter: 1,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    Box::new(move || {
                        let e = HbExtents::new(font.default_instance());
                        e.glyph_extents(GlyphId(1)).map_or(0, |g| g.width as u64)
                    })
                })
            },
        });

        cases.push(Case {
            name: "hint_other/hb_extents_all/sourcehansans".into(),
            category: "hint_other",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font = Font::new(bytes, 0).unwrap();
                    let ext: &'static HbExtents<'static, 'static, 'static> =
                        Box::leak(Box::new(HbExtents::new(font.default_instance())));
                    Box::new(move || {
                        let mut acc = 0u64;
                        for g in 0..n {
                            if let Some(b) = ext.glyph_extents(GlyphId(g)) {
                                acc = acc.wrapping_add(b.width as u64 ^ b.height as u64);
                            }
                        }
                        acc
                    })
                })
            },
        });
    }

    // AdobeVFPrototype HbExtents new + query
    {
        let rel = "harfbuzz/test/subset/data/fonts/AdobeVFPrototype.otf";
        let bytes = fs::read(td.join(rel)).unwrap();
        let n = Font::new(&bytes, 0).unwrap().num_glyphs();
        drop(bytes);

        cases.push(Case {
            name: "hint_other/hb_extents_all/adobevf_wght500".into(),
            category: "hint_other",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    let loc: &'static Location<'static> = Box::leak(Box::new(Location::new(
                        font,
                        None,
                        &[Variation {
                            tag: Tag::new(b"wght"),
                            value: 500.0,
                        }],
                    )));
                    let ext: &'static HbExtents<'static, 'static, 'static> =
                        Box::leak(Box::new(HbExtents::new(font.instance(loc))));
                    Box::new(move || {
                        let mut acc = 0u64;
                        for g in 0..n {
                            if let Some(b) = ext.glyph_extents(GlyphId(g)) {
                                acc = acc.wrapping_add(b.width as u64 ^ b.height as u64);
                            }
                        }
                        acc
                    })
                })
            },
        });
    }

    // Font::new & cmap lookups across large/medium fonts
    for (tag, rel) in [
        ("roboto", "harfbuzz/perf/fonts/Roboto-Regular.ttf"),
        ("gulzar", "harfbuzz/perf/fonts/Gulzar-Regular.ttf"),
        ("sourcehansans", "harfbuzz/test/subset/data/fonts/SourceHanSans-Regular_subset.otf"),
        ("babelstone", "diverse-extra-fonts/BabelStoneHan.ttf"),
    ] {
        if !td.join(rel).exists() {
            continue;
        }
        cases.push(Case {
            name: format!("hint_other/font_new/{tag}"),
            category: "hint_other",
            unit_desc: "calls",
            units_per_iter: 1,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    Box::new(move || {
                        let f = Font::new(bytes, 0).unwrap();
                        u64::from(f.num_glyphs())
                    })
                })
            },
        });
    }

    for (tag, rel) in [
        ("roboto", "harfbuzz/perf/fonts/Roboto-Regular.ttf"),
        ("babelstone", "diverse-extra-fonts/BabelStoneHan.ttf"),
    ] {
        if !td.join(rel).exists() {
            continue;
        }
        cases.push(Case {
            name: format!("hint_other/cmap_1000/{tag}"),
            category: "hint_other",
            unit_desc: "cps",
            units_per_iter: 1000,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    let cps: &'static [u32] = Box::leak(
                        (0..1000u32)
                            .map(|i| match tag {
                                "babelstone" => 0x4E00 + i * 20,
                                _ => 0x0020 + (i % 0x0250),
                            })
                            .collect::<Vec<_>>()
                            .into_boxed_slice(),
                    );
                    Box::new(move || {
                        let mut acc = 0u64;
                        for &cp in cps {
                            if let Some(g) = font.nominal_glyph(cp) {
                                acc = acc.wrapping_add(u64::from(g.0));
                            }
                        }
                        acc
                    })
                })
            },
        });
    }

    // Variable font Location::new and Advance vs AdvanceCache
    for (tag, rel) in [
        ("robotoflex", "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf"),
        ("adobevf", "harfbuzz/test/subset/data/fonts/AdobeVFPrototype.otf"),
    ] {
        cases.push(Case {
            name: format!("hint_other/location_new/{tag}"),
            category: "hint_other",
            unit_desc: "calls",
            units_per_iter: 1,
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    let vars = [Variation {
                        tag: Tag::new(b"wght"),
                        value: 500.0,
                    }];
                    Box::new(move || {
                        let loc = Location::new(font, None, &vars);
                        u64::from(loc.ft_error().is_none()) ^ (loc.coords_normalized().len() as u64)
                    })
                })
            },
        });
    }

    {
        let rel = "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf";
        let bytes = fs::read(td.join(rel)).unwrap();
        let n = Font::new(&bytes, 0).unwrap().num_glyphs();
        drop(bytes);

        cases.push(Case {
            name: "hint_other/var_advance_uncached/robotoflex_wght500".into(),
            category: "hint_other",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    let loc: &'static Location<'static> = Box::leak(Box::new(Location::new(
                        font,
                        None,
                        &[Variation {
                            tag: Tag::new(b"wght"),
                            value: 500.0,
                        }],
                    )));
                    let inst = font.instance(loc);
                    let mut scratch = GlyphScratch::default();
                    Box::new(move || {
                        let mut acc = 0u64;
                        for g in 0..n {
                            acc = acc.wrapping_add(u64::from(inst.advance_with_scratch(GlyphId(g), &mut scratch)));
                        }
                        acc
                    })
                })
            },
        });

        cases.push(Case {
            name: "hint_other/var_advance_cached/robotoflex_wght500".into(),
            category: "hint_other",
            unit_desc: "glyphs",
            units_per_iter: u64::from(n),
            init: {
                let td = td_buf.clone();
                Box::new(move || {
                    let bytes = leak_td(&td, rel);
                    let font: &'static Font<'static> = Box::leak(Box::new(Font::new(bytes, 0).unwrap()));
                    let loc: &'static Location<'static> = Box::leak(Box::new(Location::new(
                        font,
                        None,
                        &[Variation {
                            tag: Tag::new(b"wght"),
                            value: 500.0,
                        }],
                    )));
                    let inst = font.instance(loc);
                    let mut cache = AdvanceCache::new(inst);
                    let mut scratch = GlyphScratch::default();
                    Box::new(move || {
                        let mut acc = 0u64;
                        for g in 0..n {
                            acc = acc.wrapping_add(u64::from(cache.advance_with_scratch(GlyphId(g), &mut scratch)));
                        }
                        acc
                    })
                })
            },
        });
    }
}

fn register_diverse_corpus(td: &Path, cases: &mut Vec<Case>) {
    let td_buf = td.to_path_buf();
    let sample_n = 2000usize;

    let build_corpus = move |td: &Path| {
        let rels = [
            "harfbuzz/perf/fonts/Roboto-Regular.ttf",
            "harfbuzz/perf/fonts/Gulzar-Regular.ttf",
            "harfbuzz/test/api/fonts/Mplus1p-Regular.ttf",
            "harfbuzz/test/subset/data/fonts/SourceHanSans-Regular_subset.otf",
            "harfbuzz/test/subset/data/fonts/RobotoFlex-Variable.ttf",
            "harfbuzz/test/subset/data/fonts/AdobeVFPrototype.otf",
            "harfbuzz/test/subset/data/fonts/TwemojiMozilla.subset.ttf",
            "harfbuzz/test/subset/data/fonts/NotoColorEmoji.subset.ttf",
            "extra-fonts/fonts/color-noto-colrv1.ttf",
            "extra-fonts/fonts/color-noto-cbdt.ttf",
            "extra-fonts/fonts/color-sbix.ttf",
            "extra-fonts/fonts/arabic.ttf",
            "extra-fonts/fonts/devanagari.ttf",
            "extra-fonts/fonts/khmer.ttf",
            "extra-fonts/fonts/myanmar.ttf",
            "extra-fonts/fonts/stix-math.otf",
            "diverse-extra-fonts/PlangothicP1-Regular.otf",
            "diverse-extra-fonts/BabelStoneHan.ttf",
        ];

        struct LoadedFace {
            outlines: &'static Outlines<'static, 'static, 'static>,
            cache: AutoHintCache,
            is_color: bool,
            candidates: Vec<u32>,
        }

        let mut faces: Vec<LoadedFace> = Vec::new();
        for rel in rels {
            if !td.join(rel).exists() {
                continue;
            }
            let bytes = leak_td(td, rel);
            let Ok(font) = Font::new(bytes, 0) else {
                continue;
            };
            let cf = color_formats(&font);
            let is_color = (cf.0 & !sofel_color::ColorFormats::EBDT) != 0;
            let ng = font.num_glyphs();
            if ng <= 1 {
                continue;
            }
            let outlines: &'static Outlines<'static, 'static, 'static> =
                Box::leak(Box::new(Outlines::new(font.default_instance())));
            let cache = AutoHintCache::new(outlines);

            // Collect valid glyph IDs via cmap probes (diverse Unicode planes) or fallback stride
            let mut candidates = Vec::new();
            let step = (ng / 128).max(1);
            for g in (1..ng).step_by(step as usize) {
                candidates.push(g);
            }
            for cp in [
                0x0041u32..0x007Au32,
                0x0627..0x064A,
                0x3042..0x3093,
                0x4E00..0x4E80,
                0x1F600..0x1F64F,
            ] {
                for c in cp {
                    if is_renderable_cp(c)
                        && let Some(gid) = font.nominal_glyph(c)
                        && gid.0 != 0
                    {
                        candidates.push(gid.0);
                    }
                }
            }
            if candidates.is_empty() {
                continue;
            }
            faces.push(LoadedFace {
                outlines,
                cache,
                is_color,
                candidates,
            });
        }

        let mut items: Vec<(usize, u32)> = Vec::with_capacity(sample_n);
        let mut rng = 0x50FE_2026_1217u64;
        for _ in 0..sample_n {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            let f_idx = (rng as usize) % faces.len();
            let cands = &faces[f_idx].candidates;
            let g = cands[((rng >> 16) as usize) % cands.len()];
            items.push((f_idx, g));
        }
        (faces, items)
    };

    cases.push(Case {
        name: "diverse/mixed_2000_32px_cached".into(),
        category: "diverse",
        unit_desc: "glyphs",
        units_per_iter: sample_n as u64,
        init: {
            let td = td_buf.clone();
            Box::new(move || {
                let (mut faces, items) = build_corpus(&td);
                let _ = ColorScratchRaw::default();
                let options: &'static PaintOptions<'static> = Box::leak(Box::new(PaintOptions::default()));
                let mut scratch = Scratch::default();
                let mut color = ColorScratch::default();
                let mut raster = Rasterizer::new();
                Box::new(move || {
                    let mut acc = 0u64;
                    for &(f_idx, g) in &items {
                        let face = &mut faces[f_idx];
                        if !face.is_color && f_idx % 2 == 0 {
                            let _ = face.outlines.load_auto_hinted(
                                GlyphId(g),
                                32,
                                HintTarget::Normal,
                                &mut face.cache,
                                &mut scratch,
                            );
                        }
                        if let Ok(img) = render_glyph_color_with(
                            face.outlines,
                            GlyphId(g),
                            32,
                            options,
                            true,
                            &mut scratch,
                            &mut color,
                            &mut raster,
                        ) {
                            match img {
                                RenderedImage::Gray(im) => acc = acc.wrapping_add(im.pixels.len() as u64),
                                RenderedImage::Rgba(im) => acc = acc.wrapping_add(im.pixels.len() as u64),
                            }
                        }
                    }
                    acc
                })
            })
        },
    });

    cases.push(Case {
        name: "diverse/unhinted_render_color_cached_2000_32px".into(),
        category: "diverse",
        unit_desc: "glyphs",
        units_per_iter: sample_n as u64,
        init: {
            let td = td_buf;
            Box::new(move || {
                let (faces, items) = build_corpus(&td);
                let options: &'static PaintOptions<'static> = Box::leak(Box::new(PaintOptions::default()));
                let mut scratch = Scratch::default();
                let mut color = ColorScratch::default();
                let mut raster = Rasterizer::new();
                Box::new(move || {
                    let mut acc = 0u64;
                    for &(f_idx, g) in &items {
                        let face = &faces[f_idx];
                        if let Ok(img) = render_glyph_color_with(
                            face.outlines,
                            GlyphId(g),
                            32,
                            options,
                            true,
                            &mut scratch,
                            &mut color,
                            &mut raster,
                        ) {
                            match img {
                                RenderedImage::Gray(im) => acc = acc.wrapping_add(im.pixels.len() as u64),
                                RenderedImage::Rgba(im) => acc = acc.wrapping_add(im.pixels.len() as u64),
                            }
                        }
                    }
                    acc
                })
            })
        },
    });
}
