use std::fs;
use std::path::{Path, PathBuf};
use std::time::Instant;

use sofel_font::Font;
use sofel_shape::{Direction, GlyphBuffer, ResolvedProperties, SegmentProperties, UnicodeBuffer};
use sofel_unicode::{GeneralCategory, general_category};

#[derive(Clone, Copy, Debug)]
pub struct TimingConfig {
    pub min_batch_ns: u64,
    pub warmup: usize,
    pub samples: usize,
}

impl Default for TimingConfig {
    fn default() -> Self {
        Self {
            min_batch_ns: 15_000_000,
            warmup: 3,
            samples: 15,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct TimingStats {
    pub median_ns: f64,
    pub mad_ns: f64,
    pub batch_iters: u64,
    pub samples: usize,
}

pub fn median(xs: &[f64]) -> f64 {
    let mut v = xs.to_vec();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    if n == 0 {
        return 0.0;
    }
    if n % 2 == 1 {
        v[n / 2]
    } else {
        (v[n / 2 - 1] + v[n / 2]) / 2.0
    }
}

pub fn mad(xs: &[f64]) -> f64 {
    let m = median(xs);
    let d: Vec<f64> = xs.iter().map(|x| (x - m).abs()).collect();
    median(&d)
}

fn run_batch(body: &mut dyn FnMut() -> u64, n: u64) -> u64 {
    let start = Instant::now();
    for _ in 0..n {
        std::hint::black_box(body());
    }
    u64::try_from(start.elapsed().as_nanos()).unwrap_or(u64::MAX)
}

fn batch_size(body: &mut dyn FnMut() -> u64, min_ns: u64) -> u64 {
    let mut n = 1u64;
    loop {
        if run_batch(body, n) >= min_ns || n >= (1 << 24) {
            return n;
        }
        n *= 2;
    }
}

pub fn measure_timing(body: &mut dyn FnMut() -> u64, config: TimingConfig) -> TimingStats {
    let n = batch_size(body, config.min_batch_ns);
    for _ in 0..config.warmup {
        run_batch(body, n);
    }
    let times: Vec<f64> = (0..config.samples)
        .map(|_| run_batch(body, n) as f64 / n as f64)
        .collect();
    TimingStats {
        median_ns: median(&times),
        mad_ns: mad(&times),
        batch_iters: n,
        samples: config.samples,
    }
}

pub fn default_testdata() -> PathBuf {
    if let Ok(p) = std::env::var("SOFEL_TESTDATA") {
        return PathBuf::from(p);
    }
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    for anc in manifest.ancestors() {
        let cand = anc.join("target/testdata");
        if cand.exists() {
            return cand;
        }
        let cand2 = anc.join("testdata");
        if cand2.exists() {
            return cand2;
        }
    }
    manifest.join("../../../target/testdata")
}

pub fn read_td(td: &Path, rel: &str) -> Vec<u8> {
    let p = td.join(rel);
    fs::read(&p).unwrap_or_else(|e| panic!("failed to read {}: {e}", p.display()))
}

pub fn leak_td(td: &Path, rel: &str) -> &'static [u8] {
    Box::leak(read_td(td, rel).into_boxed_slice())
}

pub fn patch_layout_lookups_empty(bytes: &[u8], tags_to_zero: &[[u8; 4]]) -> Vec<u8> {
    let font = Font::new(bytes, 0).expect("valid sfnt");
    let mut out = bytes.to_vec();
    for rec in font.sfnt().records() {
        if tags_to_zero.contains(&rec.tag.0) {
            let start = rec.offset as usize;
            let len = rec.length as usize;
            if start + len <= out.len()
                && let Ok(lt) = sofel_font::read::layout::LayoutTable::new(&out[start..start + len])
            {
                let off = lt.lookup_list_offset() as usize;
                let abs = start + off;
                if abs + 2 <= start + len {
                    out[abs] = 0;
                    out[abs + 1] = 0;
                }
            }
        }
    }
    out
}

pub fn lines_of(text: &[u8]) -> Vec<(usize, usize)> {
    let mut out = Vec::new();
    let mut start = 0;
    while let Some(n) = text[start..].iter().position(|&c| c == b'\n') {
        out.push((start, n));
        start += n + 1;
    }
    out
}

pub fn properties(b: &UnicodeBuffer, direction: Option<Direction>) -> ResolvedProperties {
    let mut p = SegmentProperties::default().guess(b, None);
    if let Some(d) = direction {
        p.direction = d;
    }
    p
}

pub fn shape_checksum(g: &GlyphBuffer) -> u64 {
    let mut h = 0u64;
    let mut add = |v: u64| h = h.wrapping_mul(31).wrapping_add(v);
    for (i, p) in g.glyph_infos().iter().zip(g.glyph_positions()) {
        add(u64::from(i.glyph));
        add(u64::from(i.cluster));
        add(u64::from(i.flags.0));
        for v in [p.x_advance, p.y_advance, p.x_offset, p.y_offset] {
            add(i64::from(v) as u64);
        }
    }
    h
}

pub fn is_renderable_cp(cp: u32) -> bool {
    !matches!(
        general_category(cp),
        GeneralCategory::Unassigned
            | GeneralCategory::PrivateUse
            | GeneralCategory::Surrogate
            | GeneralCategory::Control
    )
}
