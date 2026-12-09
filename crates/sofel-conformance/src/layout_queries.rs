//! The table queries of sofel ADR 0189 against HarfBuzz, from `hb-dump
//! --layout-queries`.
//!
//! For each face `hb-dump --layout-queries` writes `face <index>`, the
//! lines that [`sofel_lines`] writes from sofel's queries, and `end`
//! (the format is in `tools/hb-dump/hb-dump.cc`). [`parse`] keeps the
//! lines of each face; the `name id` of a `feat-type` line, which
//! HarfBuzz sign-extends, and the disable values of its selectors are
//! kept as their low 16 bits (ADR 0189 I2, ADR 0196).

use std::fmt::Write as _;

use sofel_font::layout_query::{LayoutQueries, TextDirection};
use sofel_font::read::{GlyphId, Tag};
use sofel_font::{AatSelector, Font, GlyphClass, HbScale, LayoutTable};

/// The output of `hb-dump --layout-queries` for one face.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct HbFace {
    /// The face index.
    pub index: u32,
    /// HarfBuzz's glyph count of the face.
    pub num_glyphs: u32,
    /// The lines after `face`, before `end`.
    pub lines: Vec<String>,
}

/// Parses the output of `hb-dump --layout-queries`.
pub fn parse(text: &str) -> Result<Vec<HbFace>, String> {
    let mut faces: Vec<HbFace> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        let bad = || format!("bad line: {line}");
        match words.as_slice() {
            ["face", i] => faces.push(HbFace {
                index: i.parse().map_err(|_| bad())?,
                ..HbFace::default()
            }),
            ["end"] | [""] => {}
            _ => {
                let face = faces
                    .last_mut()
                    .ok_or_else(|| format!("line before any face: {line}"))?;
                if let ["glyphs", n] = words.as_slice() {
                    face.num_glyphs = n.parse().map_err(|_| bad())?;
                }
                let line = match words.as_slice() {
                    ["feat-type", kind, name, rest @ ..] => {
                        let name: u32 = name.parse().map_err(|_| bad())?;
                        let rest = rest
                            .iter()
                            .map(|w| low_disable(w).ok_or_else(bad))
                            .collect::<Result<Vec<_>, _>>()?;
                        std::iter::once(format!("feat-type {kind} {}", name & 0xFFFF))
                            .chain(rest)
                            .collect::<Vec<_>>()
                            .join(" ")
                    }
                    _ => line.to_string(),
                };
                face.lines.push(line);
            }
        }
    }
    Ok(faces)
}

/// A word of a `feat-type` line, with the disable value of a
/// `name:enable:disable` selector kept as its low 16 bits: HarfBuzz gives
/// 0x10000 for a setting of 0xFFFF, which sofel's 16-bit value cannot
/// hold (ADR 0196).
fn low_disable(word: &str) -> Option<String> {
    match word.split(':').collect::<Vec<_>>().as_slice() {
        [name, enable, disable] => {
            let disable: u32 = disable.parse().ok()?;
            Some(format!("{name}:{enable}:{}", disable & 0xFFFF))
        }
        _ => Some(word.to_string()),
    }
}

fn tag_hex(tag: Tag) -> String {
    format!("{:08x}", tag.to_u32())
}

fn table_name(table: LayoutTable) -> &'static str {
    match table {
        LayoutTable::Gsub => "GSUB",
        LayoutTable::Gpos => "GPOS",
    }
}

/// The number of lookups of the GSUB or GPOS table shaping uses
/// (`hb_ot_layout_table_get_lookup_count`).
pub fn lookup_count(font: &Font<'_>, table: LayoutTable) -> u32 {
    let tag = Tag::new(match table {
        LayoutTable::Gsub => b"GSUB",
        LayoutTable::Gpos => b"GPOS",
    });
    font.shaping_table(tag)
        .and_then(|data| sofel_font::read::layout::LayoutTable::new(data).ok())
        .and_then(|t| t.lookup_list().ok().flatten())
        .map_or(0, |l| u32::try_from(l.len()).unwrap_or(u32::MAX))
}

/// One page line: `<prefix> <start> <capacity> <written> <total>` and
/// the values.
fn page_line<T: Copy>(
    prefix: &str,
    start: u32,
    capacity: usize,
    fill: T,
    query: impl Fn(u32, &mut [T]) -> (usize, usize),
    show: impl Fn(T) -> String,
) -> String {
    let mut out = vec![fill; capacity];
    let (written, total) = query(start, &mut out);
    let mut line = format!("{prefix} {start} {capacity} {written} {total}");
    out.iter().take(written).for_each(|v| {
        line.push(' ');
        line.push_str(&show(*v));
    });
    line
}

/// The page at start 0 with the total as the capacity and the page at
/// start 1 with capacity 1, when the total is not 0.
fn full_lines<T: Copy>(
    prefix: &str,
    fill: T,
    query: impl Fn(u32, &mut [T]) -> (usize, usize),
    show: impl Fn(T) -> String,
) -> Vec<String> {
    let (_, total) = query(0, &mut []);
    if total == 0 {
        return Vec::new();
    }
    vec![
        page_line(prefix, 0, total, fill, &query, &show),
        page_line(prefix, 1, 1, fill, &query, &show),
    ]
}

const STARTS: [u32; 3] = [0, 1, 0xFFFF_FFFF];

/// The glyphs HarfBuzz queried `lookup` of `table` with: the `probe`
/// line of `hb` (empty without one, which shows as a difference).
pub fn lookup_probes(hb: &HbFace, table: &str, lookup: u32) -> Vec<u32> {
    let prefix = format!("probe {table} {lookup} ");
    hb.lines
        .iter()
        .find_map(|l| l.strip_prefix(&prefix))
        .filter(|list| *list != "-")
        .map(|list| list.split(',').filter_map(|g| g.parse().ok()).collect())
        .unwrap_or_default()
}

fn probe_line(table: &str, lookup: u32, glyphs: &[u32]) -> String {
    let list = glyphs
        .iter()
        .map(u32::to_string)
        .collect::<Vec<_>>()
        .join(",");
    let list = if list.is_empty() {
        "-".to_string()
    } else {
        list
    };
    format!("probe {table} {lookup} {list}")
}

/// The lines `hb-dump --layout-queries` writes for the face `hb` (its
/// glyph count is HarfBuzz's, and the glyphs of the `alt` and `bound`
/// lines are those of its `probe` lines), from sofel's queries;
/// `bounds` adds the `bound` lines.
pub fn sofel_lines(font: &Font<'_>, hb: &HbFace, bounds: bool) -> Vec<String> {
    let num_glyphs = hb.num_glyphs;
    let mut lines = vec![format!("glyphs {num_glyphs}")];
    let probes: Vec<u32> = (0..=num_glyphs)
        .chain((num_glyphs < 0xFFFF).then_some(0xFFFF))
        .collect();
    let u = |v: u32| v.to_string();

    // meta
    let (_, meta_total) = font.meta_tags(0, &mut []);
    lines.push(format!("meta {meta_total}"));
    let meta = |start: u32, out: &mut [Tag]| font.meta_tags(start, out);
    for start in STARTS {
        for capacity in 0..3 {
            lines.push(page_line(
                "meta-page",
                start,
                capacity,
                Tag::new(&[0; 4]),
                meta,
                tag_hex,
            ));
        }
    }
    let mut tags = vec![Tag::new(&[0; 4]); meta_total];
    font.meta_tags(0, &mut tags);
    for tag in tags {
        let data = font.meta_entry(tag).unwrap_or_default();
        let hex = if data.is_empty() {
            "-".to_string()
        } else {
            data.iter().fold(String::new(), |mut s, b| {
                let _ = write!(s, "{b:02x}");
                s
            })
        };
        lines.push(format!("meta-entry {} {} {hex}", tag_hex(tag), data.len()));
    }

    // size
    lines.push(match font.size_params() {
        Some(p) => format!(
            "size 1 {} {} {} {} {}",
            p.design_size, p.subfamily_id, p.subfamily_name_id, p.range_start, p.range_end
        ),
        None => "size 0 0 0 65535 0 0".to_string(),
    });

    // GDEF
    lines.extend(probes.iter().filter_map(|&g| {
        let class = font.glyph_class(GlyphId(g)).0;
        (class != 0).then(|| format!("class {g} {class}"))
    }));
    for class in (0..=16u16).chain([0xFFFF]) {
        let ranges: Vec<String> = font
            .glyphs_in_class(GlyphClass(class))
            .map(|r| format!("{}-{}", r.start().0, r.end().0))
            .collect();
        let ranges = if ranges.is_empty() {
            "-".to_string()
        } else {
            ranges.join(",")
        };
        lines.push(format!("in-class {class} {ranges}"));
    }
    for &g in &probes {
        lines.extend(full_lines(
            &format!("attach {g}"),
            0,
            |start, out: &mut [u16]| font.attach_points(GlyphId(g), start, out),
            |v| v.to_string(),
        ));
    }

    // FeatureParams
    for table in [LayoutTable::Gsub, LayoutTable::Gpos] {
        let name = table_name(table);
        let (_, count) = font.feature_tags(table, 0, &mut []);
        for i in 0..=u32::try_from(count).unwrap_or(u32::MAX) {
            let id = |v: Option<u16>| v.map_or(65535, u32::from);
            lines.push(match font.feature_name_ids(table, i) {
                Some(n) => format!(
                    "fname {name} {i} 1 {} {} {} {} {}",
                    id(n.label),
                    id(n.tooltip),
                    id(n.sample),
                    n.num_named_parameters,
                    id(n.first_param_label)
                ),
                None => format!("fname {name} {i} 0 65535 65535 65535 0 65535"),
            });
            let chars = |start: u32, out: &mut [u32]| font.feature_characters(table, i, start, out);
            let (_, total) = chars(0, &mut []);
            if total > 0 {
                let prefix = format!("fchars {name} {i}");
                lines.push(page_line(&prefix, 0, total, 0, chars, u));
                lines.push(page_line(&prefix, 1, 1, 0, chars, u));
                lines.push(page_line(&prefix, 0xFFFF_FFFF, 1, 0, chars, u));
            }
        }
    }

    // GSUB alternates
    for lookup in 0..lookup_count(font, LayoutTable::Gsub) {
        let glyphs = lookup_probes(hb, "GSUB", lookup);
        lines.push(probe_line("GSUB", lookup, &glyphs));
        for g in glyphs {
            lines.extend(full_lines(
                &format!("alt {lookup} {g}"),
                GlyphId(0),
                |start, out: &mut [GlyphId]| font.glyph_alternates(lookup, GlyphId(g), start, out),
                |v| v.0.to_string(),
            ));
        }
    }

    // GPOS optical bounds
    for lookup in 0..lookup_count(font, LayoutTable::Gpos) {
        lines.push(probe_line(
            "GPOS",
            lookup,
            &lookup_probes(hb, "GPOS", lookup),
        ));
    }
    if bounds {
        lines.extend(bound_lines(font, hb));
    }

    // feat
    let (_, feat_total) = font.aat_feature_types(0, &mut []);
    lines.push(format!("feat {feat_total}"));
    let feat = |start: u32, out: &mut [u16]| font.aat_feature_types(start, out);
    for start in STARTS {
        for capacity in 0..3 {
            lines.push(page_line("feat-page", start, capacity, 0, feat, |v| {
                v.to_string()
            }));
        }
    }
    let mut types = vec![0u16; feat_total];
    font.aat_feature_types(0, &mut types);
    types.push(0xFFFF);
    for kind in types {
        let total = font.aat_feature_selectors(kind, 0, &mut []).total;
        let mut out = vec![AatSelector::default(); total];
        let page = font.aat_feature_selectors(kind, 0, &mut out);
        let default = page
            .default_index
            .map_or_else(|| "-".to_string(), |i| i.to_string());
        let mut line = format!(
            "feat-type {kind} {} {default} {} {}",
            font.aat_feature_name_id(kind),
            page.written,
            page.total
        );
        out.iter().take(page.written).for_each(|s| {
            let _ = write!(line, " {}:{}:{}", s.name_id, s.enable, s.disable);
        });
        lines.push(line);
    }
    lines
}

/// The `bound` lines: every GPOS lookup, glyph of its `probe` line of
/// `hb` and direction, at the
/// upem without ppem and at twice the upem with ppem 12, when not 0.
pub fn bound_lines(font: &Font<'_>, hb: &HbFace) -> Vec<String> {
    let lookups = lookup_count(font, LayoutTable::Gpos);
    if lookups == 0 {
        return Vec::new();
    }
    let upem = i32::from(font.hb_units_per_em());
    let instance = font.default_instance();
    let directions = [
        (TextDirection::Ltr, 4),
        (TextDirection::Rtl, 5),
        (TextDirection::Ttb, 6),
        (TextDirection::Btt, 7),
    ];
    [(1, 0u32), (2, 12)]
        .into_iter()
        .flat_map(|(factor, ppem)| {
            let query: LayoutQueries<'_, '_, '_, '_> = instance.layout_queries(
                HbScale::for_font(font, factor * upem, factor * upem),
                ppem,
                ppem,
            );
            (0..lookups)
                .flat_map(move |lookup| {
                    lookup_probes(hb, "GPOS", lookup)
                        .into_iter()
                        .flat_map(move |g| {
                            directions.into_iter().filter_map(move |(direction, d)| {
                                let v = query.optical_bound(lookup, direction, GlyphId(g));
                                (v != 0).then(|| format!("bound {ppem} {lookup} {g} {d} {v}"))
                            })
                        })
                })
                .collect::<Vec<_>>()
        })
        .collect()
}

/// Whether a line is a `bound` line.
pub fn is_bound(line: &str) -> bool {
    line.starts_with("bound ")
}
