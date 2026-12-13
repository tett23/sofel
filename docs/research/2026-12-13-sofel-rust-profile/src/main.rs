use sofel_font::Font;
use sofel_font::read::{Tag, layout::LayoutTable};
use sofel_outline::HbExtents;
use sofel_shape::{Direction, Language, ResolvedProperties, Scale, ShapePlan, UnicodeBuffer};
use sofel_unicode::Script;
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

fn median(values: &mut [u128]) -> u128 {
    values.sort_unstable();
    values[values.len() / 2]
}

#[inline(never)]
fn direct(font: &Font<'_>, input: &[u32], output: &mut [Option<u32>]) {
    for (&cp, dst) in input.iter().zip(output) {
        *dst = font.nominal_glyph_raw(cp).map(|id| id.0);
    }
}

#[inline(never)]
fn cached(font: &Font<'_>, input: &[u32], output: &mut [Option<u32>]) {
    let mut slots = [0u64; 512];
    for (&cp, dst) in input.iter().zip(output) {
        let slot = &mut slots[cp as usize & 511];
        let tag = (cp + 1) << 1;
        let stored = (*slot >> 32) as u32;
        *dst = if stored & !1 == tag {
            (stored & 1 != 0).then_some(*slot as u32)
        } else {
            let glyph = font.nominal_glyph_raw(cp).map(|id| id.0);
            *slot =
                (u64::from(tag | u32::from(glyph.is_some())) << 32) | u64::from(glyph.unwrap_or(0));
            glyph
        };
    }
}

#[inline(never)]
fn select_scripts(
    font: &Font<'_>,
    script_tags: &[Tag],
    language_tags: &[Tag],
) -> sofel_shape::LayoutSelection {
    let selected = [Tag(*b"GSUB"), Tag(*b"GPOS")].map(|table| {
        let list = font
            .shaping_table(table)
            .and_then(|data| LayoutTable::new(data).ok())
            .and_then(|table| table.script_list().ok().flatten());
        let matched = script_tags
            .iter()
            .copied()
            .map(|tag| (true, tag))
            .chain(
                [Tag(*b"DFLT"), Tag(*b"dflt"), Tag(*b"latn")]
                    .into_iter()
                    .map(|tag| (false, tag)),
            )
            .find_map(|(found, tag)| Some((found, list?.find(tag)?, tag)));
        let Some((found, index, tag)) = matched else {
            return (false, None, None, None);
        };
        let script = list.and_then(|list| list.script(index).ok().flatten());
        let language = language_tags
            .iter()
            .chain(std::iter::once(&Tag(*b"dflt")))
            .find_map(|&tag| script?.find_lang_sys(tag));
        (found, Some(index), Some(tag), language)
    });
    sofel_shape::LayoutSelection {
        found_script: selected.map(|v| v.0),
        script_index: selected.map(|v| v.1),
        chosen_script: selected.map(|v| v.2),
        language_index: selected.map(|v| v.3),
    }
}

fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    let font_bytes = std::fs::read(&args[2]).unwrap();
    let text = std::fs::read_to_string(&args[3]).unwrap();
    let font = Font::new(&font_bytes, 0).unwrap();
    let single = args[6] == "single";
    let runs = if single {
        vec![text.as_str()]
    } else {
        text.lines()
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
    };
    let instance = font.default_instance();
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(args[4].as_bytes().try_into().unwrap())),
        language: Language::new(args[5].as_bytes()),
    };
    let plan = ShapePlan::new(instance, props.clone(), &[]);
    let scale = Scale::unscaled(&font);
    let extents = HbExtents::new(instance);
    let mut buffer = UnicodeBuffer::new();
    let mut shape = |fresh_plan: bool| {
        let mut digest = 0u64;
        for run in &runs {
            buffer.push_utf8(run.as_bytes(), 0, None);
            let local_plan;
            let active_plan = if fresh_plan {
                local_plan = ShapePlan::new(instance, props.clone(), &[]);
                &local_plan
            } else {
                &plan
            };
            let result = sofel_shape::shape_with_extents(
                instance,
                &scale,
                active_plan,
                std::mem::take(&mut buffer),
                &|gid| extents.glyph_extents(gid),
            );
            for (info, pos) in result.glyph_infos().iter().zip(result.glyph_positions()) {
                for field in [
                    info.glyph,
                    info.cluster,
                    info.flags.0,
                    pos.x_advance as u32,
                    pos.y_advance as u32,
                    pos.x_offset as u32,
                    pos.y_offset as u32,
                ] {
                    digest =
                        digest.rotate_left(7).wrapping_mul(0x9e3779b97f4a7c15) ^ u64::from(field);
                }
            }
            buffer = result.into_unicode();
        }
        digest
    };
    let mode = args[1].as_str();
    println!(
        "mode={mode} bytes={} runs={} scalars={}",
        text.len(),
        runs.len(),
        text.chars().count()
    );
    match mode {
        "layout" => {
            let script_sets = [
                vec![Tag(*b"hani")],
                vec![Tag(*b"latn")],
                vec![Tag(*b"xxxx")],
                vec![],
                vec![Tag(*b"xxxx"), Tag(*b"latn")],
            ];
            let language_sets = [
                vec![],
                vec![Tag(*b"JAN ")],
                vec![Tag(*b"ENG ")],
                vec![Tag(*b"xxxx"), Tag(*b"JAN ")],
            ];
            for scripts in &script_sets {
                for languages in &language_sets {
                    assert_eq!(
                        sofel_shape::layout_selection(&font, scripts, languages),
                        select_scripts(&font, scripts, languages)
                    );
                }
            }
            for (i, tag) in [Tag(*b"GSUB"), Tag(*b"GPOS")].into_iter().enumerate() {
                let total = font
                    .shaping_table(tag)
                    .and_then(|t| LayoutTable::new(t).ok())
                    .and_then(|t| t.lookup_list().ok().flatten())
                    .map_or(0, |l| l.len());
                let selected = plan
                    .stage_lookups(i)
                    .into_iter()
                    .flatten()
                    .map(|(id, _)| id)
                    .collect::<std::collections::BTreeSet<_>>()
                    .len();
                println!("table={i} selected_root_lookups={selected} all={total}");
            }
            let mut observations = [Vec::new(), Vec::new()];
            let mut pairs = Vec::new();
            for i in 0..6 {
                let mut pair = Vec::new();
                let order = if i % 2 == 0 {
                    [0, 1, 1, 0]
                } else {
                    [1, 0, 0, 1]
                };
                for variant in order {
                    let start = Instant::now();
                    for _ in 0..100 {
                        for scripts in &script_sets {
                            for languages in &language_sets {
                                let (font, scripts, languages) =
                                    black_box((&font, &scripts[..], &languages[..]));
                                let result = if variant == 0 {
                                    sofel_shape::layout_selection(font, scripts, languages)
                                } else {
                                    select_scripts(font, scripts, languages)
                                };
                                black_box(result);
                            }
                        }
                    }
                    let duration = start.elapsed().as_nanos() / 2000;
                    observations[variant].push(duration);
                    pair.push(duration);
                }
                pairs.push((order, pair));
            }
            for (variant, samples) in observations.iter().enumerate() {
                let center = median(&mut samples.clone());
                let mad = median(
                    &mut samples
                        .iter()
                        .map(|t| t.abs_diff(center))
                        .collect::<Vec<_>>(),
                );
                println!("variant={variant} ns_median={center} mad={mad}");
            }
            println!("pairs={pairs:?}");
        }
        "cpu" | "cpu-fresh" => {
            let fresh = mode == "cpu-fresh";
            let duration = args.get(7).map_or(8, |v| v.parse::<u64>().unwrap());
            let start = Instant::now();
            println!("READY");
            while start.elapsed() < Duration::from_secs(duration) {
                black_box(shape(fresh));
            }
        }
        "time" => {
            let digest = shape(false);
            assert_eq!(digest, shape(true));
            let repeats = if runs.len() > 1 { 1 } else { 12 };
            let mut times = [Vec::new(), Vec::new()];
            for block in 0..6 {
                let order = if block % 2 == 0 {
                    [0, 1, 1, 0]
                } else {
                    [1, 0, 0, 1]
                };
                for variant in order {
                    let start = Instant::now();
                    for _ in 0..repeats {
                        black_box(shape(variant == 1));
                    }
                    times[variant].push(start.elapsed().as_nanos() / repeats as u128);
                }
            }
            for (variant, samples) in times.iter().enumerate() {
                let center = median(&mut samples.clone());
                let mad = median(
                    &mut samples
                        .iter()
                        .map(|t| t.abs_diff(center))
                        .collect::<Vec<_>>(),
                );
                println!(
                    "variant={variant} ns_median={center} mad={mad} digest={digest} raw={samples:?}"
                );
            }
        }
        "cmap" => {
            let runs = runs
                .iter()
                .map(|s| s.chars().map(u32::from).collect::<Vec<_>>())
                .collect::<Vec<_>>();
            let longest = runs.iter().map(Vec::len).max().unwrap();
            let mut result = vec![None; longest];
            let mut candidate = result.clone();
            for run in &runs {
                direct(&font, run, &mut result);
                cached(&font, run, &mut candidate);
                assert_eq!(result[..run.len()], candidate[..run.len()]);
            }
            println!(
                "eligible_runs_256={} total_runs={}",
                runs.iter().filter(|r| r.len() >= 256).count(),
                runs.len()
            );
            let mut measure = |use_cache: bool| {
                let start = Instant::now();
                for _ in 0..500 {
                    for run in &runs {
                        let run = black_box(run);
                        let out = black_box(&mut result[..run.len()]);
                        if use_cache && run.len() >= 256 {
                            cached(&font, run, out);
                        } else {
                            direct(&font, run, out);
                        }
                    }
                }
                start.elapsed().as_nanos() / 500
            };
            let mut base = Vec::new();
            let mut trial = Vec::new();
            let mut pairs = Vec::new();
            for block in 0..6 {
                let pair = if block % 2 == 0 {
                    [measure(false), measure(true), measure(true), measure(false)]
                } else {
                    let [b1, a1, a2, b2] =
                        [measure(true), measure(false), measure(false), measure(true)];
                    [a1, b1, b2, a2]
                };
                let [a1, b1, b2, a2] = pair;
                base.extend([a1, a2]);
                trial.extend([b1, b2]);
                pairs.push(pair);
            }
            println!(
                "ns base={} trial={} pairs_ABBA_normalized={pairs:?}",
                median(&mut base),
                median(&mut trial)
            );
        }
        _ => panic!("unknown mode"),
    }
}
