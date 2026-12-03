//! The MATH values of ADR 0114 as the lines `hb-dump --math` writes for
//! one case (scale, ppem and location), from any source of the values:
//! sofel's Rust queries here, the C functions in the sofel-capi tests.
//! Shared by the HarfBuzz comparison of sofel-conformance and the C ABI
//! tests, which compare these lines with those of `hb-dump --math`.

#![allow(
    dead_code,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

use sofel_font::layout_query::LayoutQueries;
use sofel_font::read::math::Corner;
use sofel_font::read::{GlyphId, Tag};
use sofel_font::var::{Location, Variation};
use sofel_font::{Direction, Font, HbScale};

/// The number of `hb_ot_math_constant_t` values.
pub const CONSTANTS: u32 = 56;

/// One assembly part: glyph, start and end connector lengths, full
/// advance and flags.
pub type Part = (u32, i32, i32, i32, u16);

/// The MATH values of one case.
pub trait MathSource {
    fn constant(&self, constant: u32) -> i32;
    fn overlap(&self, vertical: bool) -> i32;
    fn italics_correction(&self, glyph: u32) -> i32;
    fn top_accent(&self, glyph: u32) -> i32;
    /// `(max correction height, kern value)` entries.
    fn kernings(&self, glyph: u32, corner: u32) -> Vec<(i32, i32)>;
    fn kerning(&self, glyph: u32, corner: u32, height: i32) -> i32;
    /// `(glyph, advance)` variants.
    fn variants(&self, glyph: u32, vertical: bool) -> Vec<(u32, i32)>;
    /// The italics correction and the parts.
    fn assembly(&self, glyph: u32, vertical: bool) -> (i32, Vec<Part>);
}

fn join<T>(items: &[T], f: impl Fn(&T) -> String) -> String {
    items.iter().map(|i| format!(" {}", f(i))).collect()
}

/// The lines of `hb-dump --math` between `case` and `endcase`.
pub fn lines(src: &dyn MathSource, glyphs: u32) -> Vec<String> {
    let mut out = Vec::new();
    let constants: Vec<i32> = (0..CONSTANTS).map(|c| src.constant(c)).collect();
    out.push(format!("const{}", join(&constants, |v| v.to_string())));
    out.push(format!(
        "overlap {} {}",
        src.overlap(false),
        src.overlap(true)
    ));
    for g in 0..glyphs {
        out.push(format!(
            "glyph {g} {} {}",
            src.italics_correction(g),
            src.top_accent(g)
        ));
        for corner in 0..4 {
            let entries = src.kernings(g, corner);
            if entries.is_empty() {
                continue;
            }
            out.push(format!(
                "kerns {g} {corner}{}",
                join(&entries, |(h, k)| format!("{h}:{k}"))
            ));
            let mut heights = vec![0];
            for &(h, _) in &entries {
                if h == i32::MAX {
                    continue;
                }
                heights.push(h);
                if h > i32::MIN {
                    heights.push(h - 1);
                }
                heights.push(h.wrapping_add(1));
            }
            out.push(format!(
                "kernat {g} {corner}{}",
                join(&heights, |h| format!("{h}:{}", src.kerning(g, corner, *h)))
            ));
        }
        for (vertical, name) in [(false, 'h'), (true, 'v')] {
            let variants = src.variants(g, vertical);
            if !variants.is_empty() {
                out.push(format!(
                    "variants {g} {name}{}",
                    join(&variants, |(v, a)| format!("{v}:{a}"))
                ));
            }
            let (italics, parts) = src.assembly(g, vertical);
            if parts.is_empty() && italics == 0 {
                continue;
            }
            out.push(format!(
                "assembly {g} {name} {italics}{}",
                join(&parts, |(p, s, e, f, fl)| format!("{p},{s},{e},{f},{fl}"))
            ));
        }
    }
    out
}

/// One case of `hb-dump --math`: the scale, the ppem (0 for none) and
/// the variation of one axis (none for the default location).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Case {
    pub scale: i32,
    pub ppem: u32,
    pub variation: Option<(Tag, f32)>,
}

impl Case {
    /// Parses the words after `case`.
    pub fn parse(words: &str) -> Option<Case> {
        let mut w = words.split(' ');
        let scale = w.next()?.parse().ok()?;
        let ppem = w.next()?.parse().ok()?;
        let location = w.next()?;
        let variation = if location == "-" {
            None
        } else {
            let (tag, value) = location.split_once('=')?;
            let tag: [u8; 4] = tag.as_bytes().try_into().ok()?;
            Some((Tag(tag), value.parse().ok()?))
        };
        Some(Case {
            scale,
            ppem,
            variation,
        })
    }

    /// The cases `hb-dump --math` writes for `font`: the scales of the
    /// upem without ppem and of twice the upem with ppem 12, each at the
    /// default location and at each axis's minimum and maximum.
    pub fn all(font: &Font<'_>) -> Vec<Case> {
        let upem = i32::from(font.units_per_em());
        let mut variations = vec![None];
        for axis in font.var_axes() {
            variations.push(Some((axis.tag, axis.min)));
            variations.push(Some((axis.tag, axis.max)));
        }
        [(upem, 0), (2 * upem, 12)]
            .into_iter()
            .flat_map(|(scale, ppem)| {
                variations.iter().map(move |&variation| Case {
                    scale,
                    ppem,
                    variation,
                })
            })
            .collect()
    }

    /// The location of the case.
    pub fn location<'d>(&self, font: &Font<'d>) -> Location<'d> {
        let variations: Vec<Variation> = self
            .variation
            .iter()
            .map(|&(tag, value)| Variation { tag, value })
            .collect();
        Location::new(font, None, &variations)
    }

    /// The scale of the case.
    pub fn hb_scale(&self, font: &Font<'_>) -> HbScale {
        HbScale::for_font(font, self.scale, self.scale)
    }
}

fn corner(value: u32) -> Corner {
    match value {
        0 => Corner::TopRight,
        1 => Corner::TopLeft,
        2 => Corner::BottomRight,
        _ => Corner::BottomLeft,
    }
}

fn direction(vertical: bool) -> Direction {
    if vertical {
        Direction::Vertical
    } else {
        Direction::Horizontal
    }
}

/// sofel's Rust queries as a [`MathSource`].
pub struct RustSource<'f, 'd, 'l, 's>(pub LayoutQueries<'f, 'd, 'l, 's>);

impl MathSource for RustSource<'_, '_, '_, '_> {
    fn constant(&self, constant: u32) -> i32 {
        self.0.math_constant(constant)
    }
    fn overlap(&self, vertical: bool) -> i32 {
        self.0.math_min_connector_overlap(direction(vertical))
    }
    fn italics_correction(&self, glyph: u32) -> i32 {
        self.0.math_italics_correction(GlyphId(glyph))
    }
    fn top_accent(&self, glyph: u32) -> i32 {
        self.0.math_top_accent_attachment(GlyphId(glyph))
    }
    fn kernings(&self, glyph: u32, c: u32) -> Vec<(i32, i32)> {
        self.0
            .math_kernings(GlyphId(glyph), corner(c))
            .iter()
            .map(|e| (e.max_correction_height, e.kern_value))
            .collect()
    }
    fn kerning(&self, glyph: u32, c: u32, height: i32) -> i32 {
        self.0.math_kerning(GlyphId(glyph), corner(c), height)
    }
    fn variants(&self, glyph: u32, vertical: bool) -> Vec<(u32, i32)> {
        self.0
            .math_variants(GlyphId(glyph), direction(vertical))
            .iter()
            .map(|v| (v.glyph.0, v.advance))
            .collect()
    }
    fn assembly(&self, glyph: u32, vertical: bool) -> (i32, Vec<Part>) {
        let a = self.0.math_assembly(GlyphId(glyph), direction(vertical));
        (
            a.italics_correction,
            a.parts
                .iter()
                .map(|p| {
                    (
                        p.glyph.0,
                        p.start_connector_length,
                        p.end_connector_length,
                        p.full_advance,
                        p.flags,
                    )
                })
                .collect(),
        )
    }
}

/// sofel's Rust lines of `case` for `font` and `glyphs` glyphs.
pub fn rust_lines(font: &Font<'_>, case: &Case, glyphs: u32) -> Vec<String> {
    let location = case.location(font);
    let instance = font.instance(&location);
    let query = instance.layout_queries(case.hb_scale(font), case.ppem, case.ppem);
    lines(&RustSource(query), glyphs)
}
