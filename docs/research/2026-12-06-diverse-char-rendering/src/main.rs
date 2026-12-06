mod ffi;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::env;
use std::fs;
use std::hint::black_box;
use std::io::Write;
use std::os::raw::{c_char, c_int, c_void};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use ffi::{FtFace, HbBuffer, HbFont, HbFtFont, HbRasterDraw, HbRasterPaint, LineCanvas, hb_render_string};
use sofel_color::{ColorFormat, ColorFormats, PaintOptions};
use sofel_font::{Font, HbScale};
use sofel_font::read::Tag;
use sofel_font::read::sfnt::FontFile;
use sofel_glyph_render as glyph;
use sofel_outline::{AutoHintCache, HintMode, HintProperties, HintTarget, Outlines, Scratch};
use sofel_raster::{BgraImage, Rasterizer};
use sofel_shape::{
    GlyphBuffer, Scale as ShapeScale, SegmentProperties, ShapePlan, UnicodeBuffer,
    shape_with_extents,
};
use sofel_unicode::{GeneralCategory, Script, general_category, script};

#[derive(Clone, Copy)]
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed)
    }

    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn gen_range(&mut self, upper: usize) -> usize {
        (self.next_u64() as usize) % upper
    }

    fn shuffle<T>(&mut self, slice: &mut [T]) {
        for i in (1..slice.len()).rev() {
            let j = self.gen_range(i + 1);
            slice.swap(i, j);
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
enum FontKind {
    GlyfStatic,
    GlyfVariable,
    CffStatic,
    Cff2Variable,
    BitmapOrSvgOnly,
}

impl FontKind {
    fn label(self) -> &'static str {
        match self {
            FontKind::GlyfStatic => "glyf_static",
            FontKind::GlyfVariable => "glyf_var",
            FontKind::CffStatic => "cff_static",
            FontKind::Cff2Variable => "cff2_var",
            FontKind::BitmapOrSvgOnly => "bitmap_or_svg_only",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
enum ColorKind {
    None,
    ColrV0,
    ColrV1,
    Cbdt,
    Sbix,
    Svg,
}

impl ColorKind {
    fn from_sofel(cf: Option<ColorFormat>) -> Self {
        match cf {
            None => ColorKind::None,
            Some(ColorFormat::ColrV0) => ColorKind::ColrV0,
            Some(ColorFormat::ColrV1) => ColorKind::ColrV1,
            Some(ColorFormat::Cbdt) => ColorKind::Cbdt,
            Some(ColorFormat::Sbix) => ColorKind::Sbix,
            Some(ColorFormat::Svg) => ColorKind::Svg,
        }
    }

    fn label(self) -> &'static str {
        match self {
            ColorKind::None => "none",
            ColorKind::ColrV0 => "colrv0",
            ColorKind::ColrV1 => "colrv1",
            ColorKind::Cbdt => "cbdt",
            ColorKind::Sbix => "sbix",
            ColorKind::Svg => "svg",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, PartialOrd, Ord)]
enum WorkloadMode {
    GrayUnhinted,
    HintedNative,
    HintedAuto,
    Color,
}

impl WorkloadMode {
    fn label(self) -> &'static str {
        match self {
            WorkloadMode::GrayUnhinted => "gray_unhinted",
            WorkloadMode::HintedNative => "hinted_native",
            WorkloadMode::HintedAuto => "hinted_auto",
            WorkloadMode::Color => "color",
        }
    }
}

#[allow(dead_code)]
struct LoadedFace {
    portable_path: String,
    abs_path: String,
    face_index: u32,
    blob: &'static [u8],
    font: Font<'static>,
    outlines: Outlines<'static, 'static, 'static>,
    has_outlines: bool,
    kind: FontKind,
    color_formats: ColorFormats,
}

#[derive(Clone, Copy)]
struct FaceCandidate {
    face_idx: usize,
    glyph_id: u32,
    color_kind: ColorKind,
}

#[derive(Clone, Copy)]
struct SampleItem {
    cp: u32,
    utf8: [u8; 4],
    utf8_len: u8,
    face_idx: usize,
    glyph_id: u32,
    script: Script,
    color_kind: ColorKind,
    mode: WorkloadMode,
}

#[derive(Clone)]
struct StringRun {
    face_idx: usize,
    script: Script,
    mode: WorkloadMode,
    color_kind: ColorKind,
    text: String,
    char_count: usize,
}

fn repo_root() -> PathBuf {
    if let Ok(p) = env::var("SOFEL_ROOT") {
        return PathBuf::from(p);
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .and_then(|p| p.parent())
        .and_then(|p| p.parent())
        .expect("repo root")
        .to_path_buf()
}

fn collect_font_files(roots: &[(String, &str)]) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for (dir_str, prefix) in roots {
        let dir = PathBuf::from(dir_str);
        if !dir.exists() {
            continue;
        }
        let mut dir_files = Vec::new();
        let mut stack = vec![dir.clone()];
        while let Some(cur) = stack.pop() {
            let Ok(entries) = fs::read_dir(&cur) else {
                continue;
            };
            for entry in entries.flatten() {
                let path = entry.path();
                if path.is_dir() {
                    stack.push(path);
                } else if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
                    let lower = ext.to_ascii_lowercase();
                    if matches!(lower.as_str(), "ttf" | "otf" | "ttc" | "otc") {
                        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
                        if name.contains("LastResort") {
                            continue;
                        }
                        let rel = path
                            .strip_prefix(&dir)
                            .map(|r| format!("{prefix}/{}", r.display()))
                            .unwrap_or_else(|_| path.display().to_string());
                        dir_files.push((path, rel));
                    }
                }
            }
        }
        dir_files.sort_by(|a, b| a.0.cmp(&b.0));
        files.extend(dir_files);
    }
    files
}

fn collect_explicit_hb_color_fonts(root: &Path) -> Vec<(PathBuf, String)> {
    let candidates = [
        "harfbuzz/test/api/fonts/chromacheck-colr.ttf",
        "harfbuzz/test/api/fonts/chromacheck-cbdt.ttf",
        "harfbuzz/test/api/fonts/chromacheck-sbix.ttf",
        "harfbuzz/test/api/fonts/chromacheck-svg.ttf",
        "harfbuzz/test/api/fonts/test_glyphs-glyf_colr_1.ttf",
        "harfbuzz/test/api/fonts/test_glyphs-glyf_colr_1_variable.ttf",
        "harfbuzz/test/subset/data/fonts/TwemojiMozilla.subset.ttf",
        "harfbuzz/test/subset/data/fonts/NotoColorEmoji.subset.ttf",
        "harfbuzz/test/fuzzing/fonts/noto_handwriting-glyf_colr_1.ttf",
        "harfbuzz/test/fuzzing/fonts/noto_handwriting-sbix.ttf",
    ];
    let mut out = Vec::new();
    let td = root.join("target").join("testdata");
    for rel in candidates {
        let p = td.join(rel);
        if p.exists() {
            out.push((p, format!("$TESTDATA/{rel}")));
        }
    }
    out
}

fn is_renderable_cp(cp: u32) -> bool {
    !matches!(
        general_category(cp),
        GeneralCategory::Unassigned
            | GeneralCategory::PrivateUse
            | GeneralCategory::Surrogate
            | GeneralCategory::Control
    )
}

fn classify_font(font: &Font<'_>, has_outlines: bool) -> FontKind {
    if !has_outlines {
        return FontKind::BitmapOrSvgOnly;
    }
    let is_var = font.table(Tag::new(b"fvar")).is_some();
    let is_otto = font.sfnt().version() == u32::from_be_bytes(*b"OTTO");
    let has_cff2 = font.table(Tag::new(b"CFF2")).is_some();
    if is_otto || has_cff2 {
        if is_var || has_cff2 {
            FontKind::Cff2Variable
        } else {
            FontKind::CffStatic
        }
    } else if is_var {
        FontKind::GlyfVariable
    } else {
        FontKind::GlyfStatic
    }
}

#[allow(dead_code)]
struct Corpus {
    faces: Vec<LoadedFace>,
    by_script: BTreeMap<[u8; 4], Vec<(u32, Vec<FaceCandidate>)>>,
    all_cps: Vec<(u32, Vec<FaceCandidate>)>,
    color_items_by_kind: BTreeMap<ColorKind, Vec<SampleItem>>,
    all_color_cps: Vec<(u32, FaceCandidate)>,
    outline_runs_by_script: BTreeMap<[u8; 4], Vec<(usize, Vec<u32>)>>,
    color_runs_by_face: Vec<(usize, ColorKind, [u8; 4], Vec<u32>)>,
    total_unique_cps: usize,
}

fn load_corpus() -> Corpus {
    let t0 = Instant::now();
    let root = repo_root();
    let home = env::var("HOME").unwrap_or_default();
    let valid_cps: Vec<u32> = (0..=0x10_FFFFu32).filter(|&cp| is_renderable_cp(cp)).collect();

    let mut dir_roots = vec![
        ("/System/Library/Fonts".to_string(), "$MACOS/SystemFonts"),
        (
            "/System/Library/AssetsV2".to_string(),
            "$MACOS/AssetsV2",
        ),
        ("/Library/Fonts".to_string(), "$MACOS/LibraryFonts"),
        (
            root.join("target/testdata/extra-fonts/fonts")
                .display()
                .to_string(),
            "$TESTDATA/extra-fonts/fonts",
        ),
        (
            root.join("target/testdata/gallery-fonts/fonts")
                .display()
                .to_string(),
            "$TESTDATA/gallery-fonts/fonts",
        ),
        (
            root.join("target/testdata/diverse-extra-fonts")
                .display()
                .to_string(),
            "$TESTDATA/diverse-extra-fonts",
        ),
    ];
    if !home.is_empty() {
        dir_roots.push((format!("{home}/Library/Fonts"), "$MACOS/UserFonts"));
    }

    let mut files = collect_font_files(&dir_roots);
    files.extend(collect_explicit_hb_color_fonts(&root));

    let color_mask = ColorFormats::COLR_V0
        | ColorFormats::COLR_V1
        | ColorFormats::SVG
        | ColorFormats::CBDT
        | ColorFormats::SBIX;

    let mut faces = Vec::new();
    let mut cp_map: HashMap<u32, Vec<FaceCandidate>> = HashMap::with_capacity(180_000);
    let mut color_items_by_kind: BTreeMap<ColorKind, Vec<SampleItem>> = BTreeMap::new();
    let mut best_color_per_cp: HashMap<u32, FaceCandidate> = HashMap::new();
    let mut skipped_unrenderable = 0usize;

    for (path, portable) in &files {
        let Ok(bytes) = fs::read(path) else { continue };
        let blob: &'static [u8] = Box::leak(bytes.into_boxed_slice());
        let n_faces = match FontFile::new(blob) {
            Ok(FontFile::Sfnt(_)) => 1,
            Ok(FontFile::Collection(c)) => c.num_fonts(),
            Ok(FontFile::Dfont(d)) => d.num_fonts(),
            Err(_) => continue,
        };
        for face_idx in 0..n_faces {
            let Ok(font) = Font::new(blob, face_idx) else {
                continue;
            };
            let has_outlines = font.has_outlines();
            let cf = sofel_color::color_formats(&font);
            let has_color = (cf.0 & color_mask) != 0;
            if !has_outlines && !has_color {
                skipped_unrenderable += 1;
                continue;
            }
            let fi = faces.len();
            let mut count = 0usize;
            for &cp in &valid_cps {
                if let Some(g) = font.nominal_glyph(cp) {
                    if g.0 != 0 {
                        let color_kind = if has_color {
                            ColorKind::from_sofel(sofel_color::glyph_color_format(&font, g.0))
                        } else {
                            ColorKind::None
                        };
                        if !has_outlines && color_kind == ColorKind::None {
                            continue;
                        }
                        count += 1;
                        let cand = FaceCandidate {
                            face_idx: fi,
                            glyph_id: g.0,
                            color_kind,
                        };
                        cp_map.entry(cp).or_default().push(cand);
                        if color_kind != ColorKind::None {
                            color_items_by_kind
                                .entry(color_kind)
                                .or_default()
                                .push(make_item(cp, fi, g.0, color_kind, WorkloadMode::Color));
                            best_color_per_cp.entry(cp).or_insert(cand);
                        }
                    }
                }
            }
            if count > 0 {
                let instance = font.default_instance();
                let outlines = Outlines::new(instance);
                let kind = classify_font(&font, has_outlines);
                faces.push(LoadedFace {
                    portable_path: portable.clone(),
                    abs_path: path.display().to_string(),
                    face_index: face_idx,
                    blob,
                    font,
                    outlines,
                    has_outlines,
                    kind,
                    color_formats: cf,
                });
            }
        }
    }

    let total_unique_cps = cp_map.len();
    let mut by_script: BTreeMap<[u8; 4], Vec<(u32, Vec<FaceCandidate>)>> = BTreeMap::new();
    let mut all_cps = Vec::with_capacity(total_unique_cps);
    for (cp, list) in cp_map {
        let sc = script(cp).tag();
        by_script.entry(sc).or_default().push((cp, list.clone()));
        all_cps.push((cp, list));
    }
    all_cps.sort_by_key(|(cp, _)| *cp);
    for v in by_script.values_mut() {
        v.sort_by_key(|(cp, _)| *cp);
    }

    let mut all_color_cps: Vec<(u32, FaceCandidate)> = best_color_per_cp.into_iter().collect();
    all_color_cps.sort_by_key(|(cp, _)| *cp);

    let mut out_sf: BTreeMap<([u8; 4], usize), Vec<u32>> = BTreeMap::new();
    let mut col_sf: BTreeMap<(usize, ColorKind, [u8; 4]), Vec<u32>> = BTreeMap::new();
    for (&sc, items) in &by_script {
        for (cp, cands) in items {
            for c in cands {
                if c.color_kind == ColorKind::None {
                    out_sf.entry((sc, c.face_idx)).or_default().push(*cp);
                } else {
                    col_sf.entry((c.face_idx, c.color_kind, sc)).or_default().push(*cp);
                }
            }
        }
    }
    let mut outline_runs_by_script: BTreeMap<[u8; 4], Vec<(usize, Vec<u32>)>> = BTreeMap::new();
    for ((sc, fi), cps) in out_sf {
        outline_runs_by_script.entry(sc).or_default().push((fi, cps));
    }
    let color_runs_by_face: Vec<(usize, ColorKind, [u8; 4], Vec<u32>)> = col_sf
        .into_iter()
        .map(|((fi, ck, sc), cps)| (fi, ck, sc, cps))
        .collect();

    eprintln!(
        "Corpus loaded in {:.2}s: {} files, {} faces ({} non-outline/non-color skipped), {} unique cps, {} scripts, {} unique color cps",
        t0.elapsed().as_secs_f64(),
        files.len(),
        faces.len(),
        skipped_unrenderable,
        total_unique_cps,
        by_script.len(),
        all_color_cps.len()
    );
    Corpus {
        faces,
        by_script,
        all_cps,
        color_items_by_kind,
        all_color_cps,
        outline_runs_by_script,
        color_runs_by_face,
        total_unique_cps,
    }
}

fn make_item(
    cp: u32,
    face_idx: usize,
    glyph_id: u32,
    color_kind: ColorKind,
    mode: WorkloadMode,
) -> SampleItem {
    let ch = char::from_u32(cp).unwrap_or('\u{FFFD}');
    let mut utf8 = [0u8; 4];
    let utf8_len = ch.encode_utf8(&mut utf8).len() as u8;
    SampleItem {
        cp,
        utf8,
        utf8_len,
        face_idx,
        glyph_id,
        script: script(cp),
        color_kind,
        mode,
    }
}

fn assign_outline_mode(rng: &mut Rng) -> WorkloadMode {
    match rng.gen_range(3) {
        0 => WorkloadMode::GrayUnhinted,
        1 => WorkloadMode::HintedNative,
        _ => WorkloadMode::HintedAuto,
    }
}

fn pick_candidate(list: &[FaceCandidate], rng: &mut Rng) -> (FaceCandidate, WorkloadMode) {
    let color_cands: Vec<FaceCandidate> = list
        .iter()
        .copied()
        .filter(|c| c.color_kind != ColorKind::None)
        .collect();
    if !color_cands.is_empty() && rng.gen_range(10) < 8 {
        let c = color_cands[rng.gen_range(color_cands.len())];
        return (c, WorkloadMode::Color);
    }
    let outline_cands: Vec<FaceCandidate> = list
        .iter()
        .copied()
        .filter(|c| c.color_kind == ColorKind::None)
        .collect();
    if !outline_cands.is_empty() {
        let c = outline_cands[rng.gen_range(outline_cands.len())];
        return (c, assign_outline_mode(rng));
    }
    let c = color_cands[rng.gen_range(color_cands.len())];
    (c, WorkloadMode::Color)
}

/// Stratified round-robin random sampling across all scripts, ensuring color glyphs
/// and hinted/unhinted outline modes are mixed cleanly while keeping all codepoints distinct.
fn sample_mixed_stratified(corpus: &Corpus, n: usize, seed: u64) -> Vec<SampleItem> {
    let mut rng = Rng::new(seed);
    let mut buckets: Vec<Vec<(u32, &Vec<FaceCandidate>)>> = corpus
        .by_script
        .values()
        .map(|items| {
            let mut v: Vec<_> = items.iter().map(|(cp, list)| (*cp, list)).collect();
            rng.shuffle(&mut v);
            v
        })
        .collect();
    rng.shuffle(&mut buckets);

    let mut out = Vec::with_capacity(n);
    let mut seen = HashSet::with_capacity(n);
    let mut cursors = vec![0usize; buckets.len()];

    while out.len() < n {
        let mut progressed = false;
        let mut order: Vec<usize> = (0..buckets.len())
            .filter(|&i| cursors[i] < buckets[i].len())
            .collect();
        if order.is_empty() {
            break;
        }
        rng.shuffle(&mut order);
        for bi in order {
            if out.len() >= n {
                break;
            }
            let idx = cursors[bi];
            let (cp, face_list) = &buckets[bi][idx];
            cursors[bi] += 1;
            if seen.insert(*cp) {
                let (cand, mode) = pick_candidate(face_list, &mut rng);
                out.push(make_item(*cp, cand.face_idx, cand.glyph_id, cand.color_kind, mode));
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }

    // Ensure color glyphs are visibly mixed across scales (N >= 10): target >= ~5% (min 1)
    let min_color = if n >= 10 { (n / 20).max(1).min(corpus.all_color_cps.len()) } else { 0 };
    let cur_color = out.iter().filter(|it| it.mode == WorkloadMode::Color).count();
    if cur_color < min_color {
        let needed = min_color - cur_color;
        let mut color_pool: Vec<(u32, FaceCandidate)> = corpus
            .all_color_cps
            .iter()
            .copied()
            .filter(|(cp, _)| !seen.contains(cp))
            .collect();
        rng.shuffle(&mut color_pool);
        let mut non_color_indices: Vec<usize> = out
            .iter()
            .enumerate()
            .filter(|(_, it)| it.mode != WorkloadMode::Color)
            .map(|(i, _)| i)
            .collect();
        rng.shuffle(&mut non_color_indices);
        for ((cp, cand), slot) in color_pool.into_iter().zip(non_color_indices.into_iter()).take(needed) {
            seen.remove(&out[slot].cp);
            seen.insert(cp);
            out[slot] = make_item(cp, cand.face_idx, cand.glyph_id, cand.color_kind, WorkloadMode::Color);
        }
    }

    // Ensure for N >= 10 that non-color items hit all 3 outline modes when enough slots exist
    if n >= 10 {
        let non_color: Vec<usize> = out
            .iter()
            .enumerate()
            .filter(|(_, it)| it.mode != WorkloadMode::Color)
            .map(|(i, _)| i)
            .collect();
        if non_color.len() >= 3 {
            let modes = [
                WorkloadMode::GrayUnhinted,
                WorkloadMode::HintedNative,
                WorkloadMode::HintedAuto,
            ];
            for (k, &m) in modes.iter().enumerate() {
                if !non_color.iter().any(|&idx| out[idx].mode == m) {
                    out[non_color[k]].mode = m;
                }
            }
        }
    }

    assert_eq!(out.len(), n);
    out
}

/// Pure outline stratified sampling (for strict unhinted/hinted/shaping 1:1 comparisons).
fn sample_outline_stratified(corpus: &Corpus, n: usize, seed: u64) -> Vec<SampleItem> {
    let mut rng = Rng::new(seed);
    let mut buckets: Vec<Vec<(u32, Vec<FaceCandidate>)>> = corpus
        .by_script
        .values()
        .filter_map(|items| {
            let mut v: Vec<(u32, Vec<FaceCandidate>)> = items
                .iter()
                .filter_map(|(cp, list)| {
                    let outlines: Vec<FaceCandidate> = list
                        .iter()
                        .copied()
                        .filter(|c| corpus.faces[c.face_idx].has_outlines)
                        .collect();
                    (!outlines.is_empty()).then_some((*cp, outlines))
                })
                .collect();
            if v.is_empty() {
                None
            } else {
                rng.shuffle(&mut v);
                Some(v)
            }
        })
        .collect();
    rng.shuffle(&mut buckets);

    let mut out = Vec::with_capacity(n);
    let mut seen = HashSet::with_capacity(n);
    let mut cursors = vec![0usize; buckets.len()];

    while out.len() < n {
        let mut progressed = false;
        let mut order: Vec<usize> = (0..buckets.len())
            .filter(|&i| cursors[i] < buckets[i].len())
            .collect();
        if order.is_empty() {
            break;
        }
        rng.shuffle(&mut order);
        for bi in order {
            if out.len() >= n {
                break;
            }
            let idx = cursors[bi];
            let (cp, face_list) = &buckets[bi][idx];
            cursors[bi] += 1;
            if seen.insert(*cp) {
                let c = face_list[rng.gen_range(face_list.len())];
                out.push(make_item(*cp, c.face_idx, c.glyph_id, c.color_kind, WorkloadMode::GrayUnhinted));
                progressed = true;
            }
        }
        if !progressed {
            break;
        }
    }
    assert_eq!(out.len(), n);
    out
}

fn dump_tsv(corpus: &Corpus, items: &[SampleItem], path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create testdata dir");
    }
    let f = fs::File::create(path).expect("create tsv");
    let mut w = std::io::BufWriter::new(f);
    writeln!(
        w,
        "codepoint\tchar\tscript\tworkload_mode\tcolor_format\tfont_kind\tfont_path\tface_index\tglyph_id"
    )
    .unwrap();
    for it in items {
        let lf = &corpus.faces[it.face_idx];
        let ch_escaped = match char::from_u32(it.cp) {
            Some('\t' | '\n' | '\r') | None => format!("U+{:04X}", it.cp),
            Some(c) => c.to_string(),
        };
        let sc_bytes = it.script.tag();
        let sc = std::str::from_utf8(&sc_bytes).unwrap_or("Zyyy");
        writeln!(
            w,
            "U+{:04X}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            it.cp,
            ch_escaped,
            sc,
            it.mode.label(),
            it.color_kind.label(),
            lf.kind.label(),
            lf.portable_path,
            lf.face_index,
            it.glyph_id
        )
        .unwrap();
    }
}

fn sample_string_runs(corpus: &Corpus, n: usize, seed: u64, mixed: bool) -> Vec<StringRun> {
    let mut rng = Rng::new(seed);
    let mut seen: HashSet<u32> = HashSet::with_capacity(n);
    let mut runs: Vec<StringRun> = Vec::new();
    let mut total_chars = 0usize;

    if mixed && n >= 10 {
        let target_color = (n / 20).max(1).min(corpus.all_color_cps.len());
        let mut color_pool: Vec<(usize, ColorKind, [u8; 4], Vec<u32>)> = corpus
            .color_runs_by_face
            .iter()
            .map(|(fi, ck, sc, cps)| {
                let mut v = cps.clone();
                rng.shuffle(&mut v);
                (*fi, *ck, *sc, v)
            })
            .collect();
        rng.shuffle(&mut color_pool);

        'color_outer: while total_chars < target_color {
            let mut progressed = false;
            for (fi, ck, sc, cps) in &mut color_pool {
                if total_chars >= target_color {
                    break 'color_outer;
                }
                let want = (8 + rng.gen_range(25)).min(target_color - total_chars);
                let mut text = String::new();
                let mut count = 0usize;
                let mut first_cp = 0u32;
                while count < want {
                    let Some(cp) = cps.pop() else { break };
                    if seen.insert(cp) {
                        if first_cp == 0 {
                            first_cp = cp;
                        }
                        if let Some(ch) = char::from_u32(cp) {
                            text.push(ch);
                            count += 1;
                        }
                    }
                }
                if count > 0 {
                    runs.push(StringRun {
                        face_idx: *fi,
                        script: script(first_cp),
                        mode: WorkloadMode::Color,
                        color_kind: *ck,
                        text,
                        char_count: count,
                    });
                    let _ = sc;
                    total_chars += count;
                    progressed = true;
                }
            }
            if !progressed {
                break;
            }
        }
    }

    let mut script_buckets: Vec<([u8; 4], Vec<(usize, Vec<u32>)>, usize)> = corpus
        .outline_runs_by_script
        .iter()
        .map(|(&sc, faces_cps)| {
            let mut list: Vec<(usize, Vec<u32>)> = faces_cps
                .iter()
                .map(|(fi, cps)| {
                    let mut v = cps.clone();
                    rng.shuffle(&mut v);
                    (*fi, v)
                })
                .collect();
            rng.shuffle(&mut list);
            (sc, list, 0usize)
        })
        .collect();
    rng.shuffle(&mut script_buckets);

    let mut mode_cursor = rng.gen_range(3);
    while total_chars < n {
        let mut progressed = false;
        let mut order: Vec<usize> = (0..script_buckets.len())
            .filter(|&i| !script_buckets[i].1.is_empty())
            .collect();
        if order.is_empty() {
            break;
        }
        rng.shuffle(&mut order);
        for si in order {
            if total_chars >= n {
                break;
            }
            let (_sc, face_list, face_cur) = &mut script_buckets[si];
            while !face_list.is_empty() {
                let idx = *face_cur % face_list.len();
                let fi = face_list[idx].0;
                let want = if n <= 10 && mixed {
                    ((n - total_chars + 2) / 3).max(1)
                } else {
                    (8 + rng.gen_range(25)).min(n - total_chars)
                };
                let mut text = String::new();
                let mut count = 0usize;
                let mut first_cp = 0u32;
                let cps_empty = {
                    let cps = &mut face_list[idx].1;
                    while count < want {
                        let Some(cp) = cps.pop() else { break };
                        if seen.insert(cp) {
                            if first_cp == 0 {
                                first_cp = cp;
                            }
                            if let Some(ch) = char::from_u32(cp) {
                                text.push(ch);
                                count += 1;
                            }
                        }
                    }
                    cps.is_empty()
                };
                if cps_empty {
                    face_list.swap_remove(idx);
                    if !face_list.is_empty() {
                        *face_cur %= face_list.len();
                    }
                } else {
                    *face_cur = (*face_cur + 1) % face_list.len();
                }
                if count > 0 {
                    let mode = if mixed {
                        let m = match mode_cursor % 3 {
                            0 => WorkloadMode::GrayUnhinted,
                            1 => WorkloadMode::HintedNative,
                            _ => WorkloadMode::HintedAuto,
                        };
                        mode_cursor += 1;
                        m
                    } else {
                        WorkloadMode::GrayUnhinted
                    };
                    runs.push(StringRun {
                        face_idx: fi,
                        script: script(first_cp),
                        mode,
                        color_kind: ColorKind::None,
                        text,
                        char_count: count,
                    });
                    total_chars += count;
                    progressed = true;
                    break;
                }
            }
        }
        if !progressed {
            break;
        }
    }

    rng.shuffle(&mut runs);
    assert_eq!(total_chars, n);
    runs
}

fn dump_string_tsv(corpus: &Corpus, runs: &[StringRun], path: &Path) {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("create testdata dir");
    }
    let f = fs::File::create(path).expect("create string tsv");
    let mut w = std::io::BufWriter::new(f);
    writeln!(
        w,
        "run_id\tchar_count\tscript\tworkload_mode\tcolor_format\tfont_kind\tfont_path\tface_index\tcodepoints\ttext"
    )
    .unwrap();
    for (idx, run) in runs.iter().enumerate() {
        let lf = &corpus.faces[run.face_idx];
        let sc_bytes = run.script.tag();
        let sc = std::str::from_utf8(&sc_bytes).unwrap_or("Zyyy");
        let cps: String = run
            .text
            .chars()
            .enumerate()
            .map(|(i, c)| {
                if i == 0 {
                    format!("U+{:04X}", c as u32)
                } else {
                    format!(" U+{:04X}", c as u32)
                }
            })
            .collect();
        let safe_text: String = run
            .text
            .chars()
            .map(|c| if c == '\t' || c == '\n' || c == '\r' { ' ' } else { c })
            .collect();
        writeln!(
            w,
            "{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
            idx,
            run.char_count,
            sc,
            run.mode.label(),
            run.color_kind.label(),
            lf.kind.label(),
            lf.portable_path,
            lf.face_index,
            cps,
            safe_text
        )
        .unwrap();
    }
}

struct RefCache {
    hb_ft_fonts: HashMap<usize, HbFtFont>,
    ft_faces: HashMap<usize, FtFace>,
    hb_fonts: HashMap<usize, HbFont>,
    autohint_caches: HashMap<usize, AutoHintCache>,
}

impl RefCache {
    fn new() -> Self {
        Self {
            hb_ft_fonts: HashMap::new(),
            ft_faces: HashMap::new(),
            hb_fonts: HashMap::new(),
            autohint_caches: HashMap::new(),
        }
    }

    fn prepare_face(&mut self, corpus: &Corpus, fi: usize, ppem: u16) {
        let lf = &corpus.faces[fi];
        if !self.ft_faces.contains_key(&fi) {
            if let Some(ft) = FtFace::open(lf.blob, lf.face_index) {
                ft.set_ppem(ppem);
                if let Some(hb_ft) = HbFtFont::from_ft(&ft) {
                    self.hb_ft_fonts.insert(fi, hb_ft);
                }
                self.ft_faces.insert(fi, ft);
            }
        } else if let Some(ft) = self.ft_faces.get(&fi) {
            ft.set_ppem(ppem);
            if let Some(hb_ft) = self.hb_ft_fonts.get(&fi) {
                hb_ft.changed();
            }
        }
        if !self.hb_fonts.contains_key(&fi) {
            if let Some(hb) = HbFont::open(lf.blob, lf.face_index) {
                hb.set_ppem(ppem);
                self.hb_fonts.insert(fi, hb);
            }
        } else if let Some(hb) = self.hb_fonts.get(&fi) {
            hb.set_ppem(ppem);
        }
        if lf.has_outlines && !self.autohint_caches.contains_key(&fi) {
            self.autohint_caches
                .insert(fi, AutoHintCache::new(&lf.outlines));
        }
    }

    fn prepare_for_items(&mut self, corpus: &Corpus, items: &[SampleItem], ppem: u16) {
        for it in items {
            self.prepare_face(corpus, it.face_idx, ppem);
        }
    }

    fn prepare_for_runs(&mut self, corpus: &Corpus, runs: &[StringRun], ppem: u16) {
        for r in runs {
            self.prepare_face(corpus, r.face_idx, ppem);
        }
    }
}

struct RunStats {
    elapsed_ns: u64,
    ok: usize,
    empty_or_fallback: usize,
    errors: usize,
    pixel_sum: u64,
    total_pixels: usize,
}

fn sofel_render_color_item(
    lf: &LoadedFace,
    gid: sofel_font::read::GlyphId,
    ppem: u16,
    scratch: &mut Scratch,
    raster: &mut Rasterizer,
    image: &mut BgraImage,
) -> Result<(bool, usize, u64), glyph::RenderError> {
    let options = PaintOptions {
        ppem,
        ..Default::default()
    };
    match glyph::render_color(&lf.outlines, gid, ppem, &options, scratch, raster, image)? {
        glyph::ColorGlyph::Color => {
            let px = usize::try_from(image.width).unwrap_or(0) * usize::try_from(image.rows).unwrap_or(0);
            let s: u64 = image.pixels.iter().map(|&b| u64::from(b)).sum();
            Ok((true, px, s))
        }
        glyph::ColorGlyph::Gray(bmp) => {
            let px = bmp.pixels.len();
            let s: u64 = bmp.pixels.iter().map(|&b| u64::from(b)).sum();
            Ok((false, px, s))
        }
    }
}

fn run_sofel_mixed(
    corpus: &Corpus,
    refs: &mut RefCache,
    items: &[SampleItem],
    ppem: u16,
) -> RunStats {
    refs.prepare_for_items(corpus, items, ppem);
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let mut image = BgraImage::default();
    let props = HintProperties::default();
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;

    let t0 = Instant::now();
    for it in items {
        let lf = &corpus.faces[it.face_idx];
        let Some(gid) = lf.font.nominal_glyph(it.cp) else {
            errors += 1;
            continue;
        };
        match it.mode {
            WorkloadMode::GrayUnhinted => match glyph::render(&lf.outlines, gid, ppem, &mut scratch, &mut raster) {
                Ok(bmp) => {
                    if bmp.width > 0 && bmp.rows > 0 {
                        ok += 1;
                        total_pixels += bmp.pixels.len();
                        pixel_sum = pixel_sum.wrapping_add(bmp.pixels.iter().map(|&p| u64::from(p)).sum::<u64>());
                    } else {
                        empty_or_fallback += 1;
                    }
                }
                Err(_) => errors += 1,
            },
            WorkloadMode::HintedNative => {
                let res = lf
                    .outlines
                    .load_with_hint_properties(gid, ppem, HintMode::NativeV40, HintTarget::Normal, &mut scratch, &props)
                    .map_err(glyph::RenderError::Outline)
                    .and_then(|(info, _)| glyph::render_loaded(info, ppem, &mut scratch, &mut raster));
                match res {
                    Ok(bmp) => {
                        if bmp.width > 0 && bmp.rows > 0 {
                            ok += 1;
                            total_pixels += bmp.pixels.len();
                            pixel_sum = pixel_sum.wrapping_add(bmp.pixels.iter().map(|&p| u64::from(p)).sum::<u64>());
                        } else {
                            empty_or_fallback += 1;
                        }
                    }
                    Err(_) => errors += 1,
                }
            }
            WorkloadMode::HintedAuto => {
                let cache = refs.autohint_caches.get_mut(&it.face_idx).unwrap();
                match glyph::render_auto_hinted(&lf.outlines, gid, ppem, cache, &props, &mut scratch, &mut raster) {
                    Ok(bmp) => {
                        if bmp.width > 0 && bmp.rows > 0 {
                            ok += 1;
                            total_pixels += bmp.pixels.len();
                            pixel_sum = pixel_sum.wrapping_add(bmp.pixels.iter().map(|&p| u64::from(p)).sum::<u64>());
                        } else {
                            empty_or_fallback += 1;
                        }
                    }
                    Err(_) => errors += 1,
                }
            }
            WorkloadMode::Color => match sofel_render_color_item(lf, gid, ppem, &mut scratch, &mut raster, &mut image) {
                Ok((is_color, px, s)) => {
                    if px > 0 && is_color {
                        ok += 1;
                    } else {
                        empty_or_fallback += 1;
                    }
                    total_pixels += px;
                    pixel_sum = pixel_sum.wrapping_add(s);
                }
                Err(_) => errors += 1,
            },
        }
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

fn run_sofel_single_mode(
    corpus: &Corpus,
    refs: &mut RefCache,
    items: &[SampleItem],
    ppem: u16,
    mode: WorkloadMode,
) -> RunStats {
    refs.prepare_for_items(corpus, items, ppem);
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let mut image = BgraImage::default();
    let props = HintProperties::default();
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;

    let t0 = Instant::now();
    for it in items {
        let lf = &corpus.faces[it.face_idx];
        let Some(gid) = lf.font.nominal_glyph(it.cp) else {
            errors += 1;
            continue;
        };
        match mode {
            WorkloadMode::GrayUnhinted => match glyph::render(&lf.outlines, gid, ppem, &mut scratch, &mut raster) {
                Ok(bmp) => {
                    if bmp.width > 0 && bmp.rows > 0 {
                        ok += 1;
                        total_pixels += bmp.pixels.len();
                        pixel_sum = pixel_sum.wrapping_add(bmp.pixels.iter().map(|&p| u64::from(p)).sum::<u64>());
                    } else {
                        empty_or_fallback += 1;
                    }
                }
                Err(_) => errors += 1,
            },
            WorkloadMode::HintedNative => {
                let res = lf
                    .outlines
                    .load_with_hint_properties(gid, ppem, HintMode::NativeV40, HintTarget::Normal, &mut scratch, &props)
                    .map_err(glyph::RenderError::Outline)
                    .and_then(|(info, _)| glyph::render_loaded(info, ppem, &mut scratch, &mut raster));
                match res {
                    Ok(bmp) => {
                        if bmp.width > 0 && bmp.rows > 0 {
                            ok += 1;
                            total_pixels += bmp.pixels.len();
                            pixel_sum = pixel_sum.wrapping_add(bmp.pixels.iter().map(|&p| u64::from(p)).sum::<u64>());
                        } else {
                            empty_or_fallback += 1;
                        }
                    }
                    Err(_) => errors += 1,
                }
            }
            WorkloadMode::HintedAuto => {
                let cache = refs.autohint_caches.get_mut(&it.face_idx).unwrap();
                match glyph::render_auto_hinted(&lf.outlines, gid, ppem, cache, &props, &mut scratch, &mut raster) {
                    Ok(bmp) => {
                        if bmp.width > 0 && bmp.rows > 0 {
                            ok += 1;
                            total_pixels += bmp.pixels.len();
                            pixel_sum = pixel_sum.wrapping_add(bmp.pixels.iter().map(|&p| u64::from(p)).sum::<u64>());
                        } else {
                            empty_or_fallback += 1;
                        }
                    }
                    Err(_) => errors += 1,
                }
            }
            WorkloadMode::Color => match sofel_render_color_item(lf, gid, ppem, &mut scratch, &mut raster, &mut image) {
                Ok((is_color, px, s)) => {
                    if px > 0 && is_color {
                        ok += 1;
                    } else {
                        empty_or_fallback += 1;
                    }
                    total_pixels += px;
                    pixel_sum = pixel_sum.wrapping_add(s);
                }
                Err(_) => errors += 1,
            },
        }
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

fn run_sofel_render_face_cached(corpus: &Corpus, items: &[SampleItem], ppem: u16) -> RunStats {
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;

    let t0 = Instant::now();
    for it in items {
        let lf = &corpus.faces[it.face_idx];
        let Some(gid) = lf.font.nominal_glyph(it.cp) else {
            errors += 1;
            continue;
        };
        match glyph::render_face(sofel_font::Face::Sfnt(&lf.font), gid, ppem, None, &mut scratch, &mut raster) {
            Ok(img) => {
                if img.width > 0 && img.rows > 0 {
                    ok += 1;
                    total_pixels += img.pixels.len();
                    pixel_sum = pixel_sum.wrapping_add(img.pixels.iter().map(|&p| u64::from(p)).sum::<u64>());
                } else {
                    empty_or_fallback += 1;
                }
            }
            Err(_) => errors += 1,
        }
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

fn run_sofel_shape(corpus: &Corpus, items: &[SampleItem], ppem: u16, cached: bool) -> RunStats {
    let mut plans: HashMap<(usize, [u8; 4]), ShapePlan<'static>> = HashMap::new();
    if cached {
        for it in items {
            let key = (it.face_idx, it.script.tag());
            plans.entry(key).or_insert_with(|| {
                let lf = &corpus.faces[it.face_idx];
                let mut ub = UnicodeBuffer::new();
                ub.push_utf8(&it.utf8[..usize::from(it.utf8_len)], 0, None);
                let props = SegmentProperties::default().guess(&ub, None);
                ShapePlan::new(lf.font.default_instance(), props, &[])
            });
        }
    }
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let mut ub = UnicodeBuffer::new();
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;
    let size = i32::from(ppem).saturating_mul(64);

    let t0 = Instant::now();
    for it in items {
        let lf = &corpus.faces[it.face_idx];
        ub.push_utf8(&it.utf8[..usize::from(it.utf8_len)], 0, None);
        ub.number_clusters();
        let props = SegmentProperties::default().guess(&ub, None);
        let instance = lf.font.default_instance();
        let scale = ShapeScale::new(
            HbScale::for_font(&lf.font, size, size),
            u32::from(ppem),
            u32::from(ppem),
        );
        let gb: GlyphBuffer = if cached {
            let plan = plans.get(&(it.face_idx, it.script.tag())).unwrap();
            shape_with_extents(instance, &scale, plan, ub, &|g| {
                instance.glyf_extents(g).or_else(|| lf.outlines.glyph_extents(g))
            })
        } else {
            let plan = ShapePlan::new(instance, props, &[]);
            shape_with_extents(instance, &scale, &plan, ub, &|g| {
                instance.glyf_extents(g).or_else(|| lf.outlines.glyph_extents(g))
            })
        };
        for info in gb.glyph_infos() {
            let gid = sofel_font::read::GlyphId(info.glyph);
            match glyph::render(&lf.outlines, gid, ppem, &mut scratch, &mut raster) {
                Ok(bmp) => {
                    if bmp.width > 0 && bmp.rows > 0 {
                        ok += 1;
                        total_pixels += bmp.pixels.len();
                        pixel_sum = pixel_sum.wrapping_add(bmp.pixels.iter().map(|&p| u64::from(p)).sum::<u64>());
                    } else {
                        empty_or_fallback += 1;
                    }
                }
                Err(_) => errors += 1,
            }
        }
        ub = gb.into_unicode();
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

fn run_ft_mixed(corpus: &Corpus, refs: &mut RefCache, items: &[SampleItem], ppem: u16) -> RunStats {
    refs.prepare_for_items(corpus, items, ppem);
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;

    let t0 = Instant::now();
    for it in items {
        let Some(ft) = refs.ft_faces.get(&it.face_idx) else {
            errors += 1;
            continue;
        };
        let gid = ft.char_index(it.cp);
        if gid == 0 {
            errors += 1;
            continue;
        }
        let ft_mode = match it.mode {
            WorkloadMode::GrayUnhinted => 0,
            WorkloadMode::HintedNative => 1,
            WorkloadMode::HintedAuto => 2,
            WorkloadMode::Color => 3,
        };
        match ft.render(gid, ft_mode) {
            Some((s, px)) => {
                if px > 0 {
                    ok += 1;
                    total_pixels += px as usize;
                    pixel_sum = pixel_sum.wrapping_add(s as u64);
                } else {
                    empty_or_fallback += 1;
                }
            }
            None => errors += 1,
        }
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

fn run_ft_single_mode(
    corpus: &Corpus,
    refs: &mut RefCache,
    items: &[SampleItem],
    ppem: u16,
    ft_mode: i32,
) -> RunStats {
    refs.prepare_for_items(corpus, items, ppem);
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;

    let t0 = Instant::now();
    for it in items {
        let Some(ft) = refs.ft_faces.get(&it.face_idx) else {
            errors += 1;
            continue;
        };
        let gid = ft.char_index(it.cp);
        if gid == 0 {
            errors += 1;
            continue;
        }
        match ft.render(gid, ft_mode) {
            Some((s, px)) => {
                if px > 0 {
                    ok += 1;
                    total_pixels += px as usize;
                    pixel_sum = pixel_sum.wrapping_add(s as u64);
                } else {
                    empty_or_fallback += 1;
                }
            }
            None => errors += 1,
        }
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

fn run_hb_mixed(corpus: &Corpus, refs: &mut RefCache, items: &[SampleItem], ppem: u16) -> RunStats {
    refs.prepare_for_items(corpus, items, ppem);
    let draw = HbRasterDraw::new();
    let paint = HbRasterPaint::new();
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;

    let t0 = Instant::now();
    for it in items {
        let Some(hb) = refs.hb_fonts.get(&it.face_idx) else {
            errors += 1;
            continue;
        };
        let gid = hb.nominal_glyph(it.cp);
        if gid == 0 {
            errors += 1;
            continue;
        }
        let res = if it.mode == WorkloadMode::Color {
            paint.render_color(hb, gid, ppem)
        } else {
            draw.render_unhinted(hb, gid, ppem)
        };
        match res {
            Some((s, px)) => {
                if px > 0 {
                    ok += 1;
                    total_pixels += px as usize;
                    pixel_sum = pixel_sum.wrapping_add(s as u64);
                } else {
                    empty_or_fallback += 1;
                }
            }
            None => errors += 1,
        }
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

fn run_hb_single_unhinted(
    corpus: &Corpus,
    refs: &mut RefCache,
    items: &[SampleItem],
    ppem: u16,
) -> RunStats {
    refs.prepare_for_items(corpus, items, ppem);
    let draw = HbRasterDraw::new();
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;

    let t0 = Instant::now();
    for it in items {
        let Some(hb) = refs.hb_fonts.get(&it.face_idx) else {
            errors += 1;
            continue;
        };
        let gid = hb.nominal_glyph(it.cp);
        if gid == 0 {
            errors += 1;
            continue;
        }
        match draw.render_unhinted(hb, gid, ppem) {
            Some((s, px)) => {
                if px > 0 {
                    ok += 1;
                    total_pixels += px as usize;
                    pixel_sum = pixel_sum.wrapping_add(s as u64);
                } else {
                    empty_or_fallback += 1;
                }
            }
            None => errors += 1,
        }
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

fn run_hb_shape_and_render(
    corpus: &Corpus,
    refs: &mut RefCache,
    items: &[SampleItem],
    ppem: u16,
) -> RunStats {
    refs.prepare_for_items(corpus, items, ppem);
    let draw = HbRasterDraw::new();
    let buf = HbBuffer::new();
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;

    let t0 = Instant::now();
    for it in items {
        let Some(hb) = refs.hb_fonts.get(&it.face_idx) else {
            errors += 1;
            continue;
        };
        let (s, px) = draw.shape_and_render(hb, &buf, &it.utf8[..usize::from(it.utf8_len)], ppem);
        if px > 0 {
            ok += 1;
            total_pixels += px as usize;
            pixel_sum = pixel_sum.wrapping_add(s as u64);
        } else if s >= 0 {
            empty_or_fallback += 1;
        } else {
            errors += 1;
        }
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

fn run_hb_color(corpus: &Corpus, refs: &mut RefCache, items: &[SampleItem], ppem: u16) -> RunStats {
    refs.prepare_for_items(corpus, items, ppem);
    let paint = HbRasterPaint::new();
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;

    let t0 = Instant::now();
    for it in items {
        let Some(hb) = refs.hb_fonts.get(&it.face_idx) else {
            errors += 1;
            continue;
        };
        let gid = hb.nominal_glyph(it.cp);
        if gid == 0 {
            errors += 1;
            continue;
        }
        match paint.render_color(hb, gid, ppem) {
            Some((s, px)) => {
                if px > 0 {
                    ok += 1;
                    total_pixels += px as usize;
                    pixel_sum = pixel_sum.wrapping_add(s as u64);
                } else {
                    empty_or_fallback += 1;
                }
            }
            None => errors += 1,
        }
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

struct SofelPlaced {
    left: i64,
    top: i64,
    width: usize,
    rows: usize,
    offset: usize,
    is_bgra: bool,
}

struct SofelLineCanvas {
    placed: Vec<SofelPlaced>,
    arena: Vec<u8>,
    canvas: Vec<u8>,
}

impl SofelLineCanvas {
    fn new() -> Self {
        Self {
            placed: Vec::with_capacity(64),
            arena: Vec::with_capacity(32 * 1024),
            canvas: Vec::with_capacity(64 * 1024),
        }
    }

    fn reset(&mut self) {
        self.placed.clear();
        self.arena.clear();
    }

    fn push(&mut self, left: i64, top: i64, width: u32, rows: u32, pixels: &[u8], is_bgra: bool) {
        let w = width as usize;
        let h = rows as usize;
        if w == 0 || h == 0 || pixels.is_empty() || w > 4096 || h > 4096 {
            return;
        }
        let off = self.arena.len();
        self.arena.extend_from_slice(pixels);
        self.placed.push(SofelPlaced {
            left,
            top,
            width: w,
            rows: h,
            offset: off,
            is_bgra,
        });
    }

    fn composite(&mut self, pen_x: i64, any_color: bool) -> (u64, usize) {
        let (mut x_min, mut x_max, mut y_min, mut y_max) = (0i64, 0i64, 0i64, 0i64);
        let mut has_ink = false;
        for it in &self.placed {
            let left = it.left;
            let right = left.saturating_add(it.width as i64);
            let top = it.top;
            let bottom = top.saturating_sub(it.rows as i64);
            if !has_ink {
                x_min = left;
                x_max = right;
                y_min = bottom;
                y_max = top;
                has_ink = true;
            } else {
                x_min = x_min.min(left);
                x_max = x_max.max(right);
                y_min = y_min.min(bottom);
                y_max = y_max.max(top);
            }
        }
        x_min = x_min.min(pen_x.div_euclid(64));
        x_max = x_max.max(pen_x.saturating_add(63).div_euclid(64));
        let cw_i = (x_max - x_min).max(1);
        let ch_i = if has_ink { (y_max - y_min).max(1) } else { 1 };
        if cw_i > 16384 || ch_i > 4096 || (cw_i as u64).saturating_mul(ch_i as u64) > (16 << 20) {
            let mut sum = 0u64;
            let mut px = 0usize;
            for it in &self.placed {
                let n = it.width * it.rows;
                let bytes = n * if it.is_bgra { 4 } else { 1 };
                px += n;
                sum = sum.wrapping_add(
                    self.arena[it.offset..it.offset + bytes]
                        .iter()
                        .map(|&b| u64::from(b))
                        .sum::<u64>(),
                );
            }
            return (sum, px);
        }
        let cw = cw_i as usize;
        let ch = ch_i as usize;
        let bpp = if any_color { 4 } else { 1 };
        let need = cw * ch * bpp;
        self.canvas.clear();
        self.canvas.resize(need, 0);
        for it in &self.placed {
            let sx = (it.left - x_min) as usize;
            let sy = (y_max - it.top) as usize;
            let src = &self.arena[it.offset..it.offset + it.width * it.rows * if it.is_bgra { 4 } else { 1 }];
            for y in 0..it.rows {
                let drow = ((sy + y) * cw + sx) * bpp;
                if !any_color {
                    let sr = &src[y * it.width..(y + 1) * it.width];
                    let dr = &mut self.canvas[drow..drow + it.width];
                    for (dst, &s) in dr.iter_mut().zip(sr) {
                        let d = u16::from(*dst);
                        let sv = u16::from(s);
                        let under = (d * (255 - sv) + 127) / 255;
                        *dst = (sv + under).min(255) as u8;
                    }
                } else if it.is_bgra {
                    let sr = &src[y * it.width * 4..(y + 1) * it.width * 4];
                    let dr = &mut self.canvas[drow..drow + it.width * 4];
                    for (dst, &s) in dr.iter_mut().zip(sr) {
                        *dst = dst.saturating_add(s);
                    }
                } else {
                    let sr = &src[y * it.width..(y + 1) * it.width];
                    let dr = &mut self.canvas[drow..drow + it.width * 4];
                    for (x, &s) in sr.iter().enumerate() {
                        dr[x * 4 + 3] = dr[x * 4 + 3].saturating_add(s);
                    }
                }
            }
        }
        let sum: u64 = self.canvas.iter().map(|&b| u64::from(b)).sum();
        (sum, cw * ch)
    }
}

fn round_26_6(value: i64) -> i64 {
    value.saturating_add(32).div_euclid(64)
}

fn run_sofel_string(
    corpus: &Corpus,
    refs: &mut RefCache,
    runs: &[StringRun],
    ppem: u16,
    cached_plan: bool,
) -> RunStats {
    refs.prepare_for_runs(corpus, runs, ppem);
    let mut plans: HashMap<(usize, [u8; 4]), ShapePlan<'static>> = HashMap::new();
    if cached_plan {
        for r in runs {
            let key = (r.face_idx, r.script.tag());
            plans.entry(key).or_insert_with(|| {
                let lf = &corpus.faces[r.face_idx];
                let mut ub = UnicodeBuffer::new();
                ub.push_utf8(r.text.as_bytes(), 0, None);
                let props = SegmentProperties::default().guess(&ub, None);
                ShapePlan::new(lf.font.default_instance(), props, &[])
            });
        }
    }
    let mut scratch = Scratch::default();
    let mut raster = Rasterizer::new();
    let mut image = BgraImage::default();
    let mut canvas = SofelLineCanvas::new();
    let mut ub = UnicodeBuffer::new();
    let hint_props = HintProperties::default();
    let options = PaintOptions {
        ppem,
        ..Default::default()
    };
    let size = i32::from(ppem).saturating_mul(64);
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;

    let t0 = Instant::now();
    for run in runs {
        let lf = &corpus.faces[run.face_idx];
        ub.push_utf8(run.text.as_bytes(), 0, None);
        ub.number_clusters();
        let props = SegmentProperties::default().guess(&ub, None);
        let instance = lf.font.default_instance();
        let scale = ShapeScale::new(
            HbScale::for_font(&lf.font, size, size),
            u32::from(ppem),
            u32::from(ppem),
        );
        let gb: GlyphBuffer = if cached_plan {
            let plan = plans.get(&(run.face_idx, run.script.tag())).unwrap();
            shape_with_extents(instance, &scale, plan, ub, &|g| {
                instance.glyf_extents(g).or_else(|| lf.outlines.glyph_extents(g))
            })
        } else {
            let plan = ShapePlan::new(instance, props, &[]);
            shape_with_extents(instance, &scale, &plan, ub, &|g| {
                instance.glyf_extents(g).or_else(|| lf.outlines.glyph_extents(g))
            })
        };

        canvas.reset();
        let mut pen_x = 0i64;
        let mut pen_y = 0i64;
        let mut any_color = false;

        for (info, pos) in gb.glyph_infos().iter().zip(gb.glyph_positions()) {
            let gid = sofel_font::read::GlyphId(info.glyph);
            let gx = round_26_6(pen_x.saturating_add(i64::from(pos.x_offset)));
            let gy = round_26_6(pen_y.saturating_add(i64::from(pos.y_offset)));
            match run.mode {
                WorkloadMode::GrayUnhinted => match glyph::render(&lf.outlines, gid, ppem, &mut scratch, &mut raster) {
                    Ok(bmp) => {
                        if bmp.width > 0 && bmp.rows > 0 {
                            ok += 1;
                            canvas.push(gx + i64::from(bmp.left), gy + i64::from(bmp.top), bmp.width, bmp.rows, bmp.pixels, false);
                        } else {
                            empty_or_fallback += 1;
                        }
                    }
                    Err(_) => errors += 1,
                },
                WorkloadMode::HintedNative => {
                    let res = lf
                        .outlines
                        .load_with_hint_properties(gid, ppem, HintMode::NativeV40, HintTarget::Normal, &mut scratch, &hint_props)
                        .map_err(glyph::RenderError::Outline)
                        .and_then(|(info, _)| glyph::render_loaded(info, ppem, &mut scratch, &mut raster));
                    match res {
                        Ok(bmp) => {
                            if bmp.width > 0 && bmp.rows > 0 {
                                ok += 1;
                                canvas.push(gx + i64::from(bmp.left), gy + i64::from(bmp.top), bmp.width, bmp.rows, bmp.pixels, false);
                            } else {
                                empty_or_fallback += 1;
                            }
                        }
                        Err(_) => errors += 1,
                    }
                }
                WorkloadMode::HintedAuto => {
                    let cache = refs.autohint_caches.get_mut(&run.face_idx).unwrap();
                    match glyph::render_auto_hinted(&lf.outlines, gid, ppem, cache, &hint_props, &mut scratch, &mut raster) {
                        Ok(bmp) => {
                            if bmp.width > 0 && bmp.rows > 0 {
                                ok += 1;
                                canvas.push(gx + i64::from(bmp.left), gy + i64::from(bmp.top), bmp.width, bmp.rows, bmp.pixels, false);
                            } else {
                                empty_or_fallback += 1;
                            }
                        }
                        Err(_) => errors += 1,
                    }
                }
                WorkloadMode::Color => match glyph::render_color(&lf.outlines, gid, ppem, &options, &mut scratch, &mut raster, &mut image) {
                    Ok(glyph::ColorGlyph::Color) => {
                        if image.width > 0 && image.rows > 0 {
                            ok += 1;
                            any_color = true;
                            canvas.push(gx + i64::from(image.left), gy + i64::from(image.top), image.width, image.rows, &image.pixels, true);
                        } else {
                            empty_or_fallback += 1;
                        }
                    }
                    Ok(glyph::ColorGlyph::Gray(bmp)) => {
                        if bmp.width > 0 && bmp.rows > 0 {
                            empty_or_fallback += 1;
                            canvas.push(gx + i64::from(bmp.left), gy + i64::from(bmp.top), bmp.width, bmp.rows, bmp.pixels, false);
                        } else {
                            empty_or_fallback += 1;
                        }
                    }
                    Err(_) => errors += 1,
                },
            }
            pen_x = pen_x.saturating_add(i64::from(pos.x_advance));
            pen_y = pen_y.saturating_add(i64::from(pos.y_advance));
        }
        let (s, px) = canvas.composite(pen_x, any_color);
        total_pixels += px;
        pixel_sum = pixel_sum.wrapping_add(s);
        ub = gb.into_unicode();
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

fn run_hb_ft_string(
    corpus: &Corpus,
    refs: &mut RefCache,
    runs: &[StringRun],
    ppem: u16,
    mixed: bool,
) -> RunStats {
    refs.prepare_for_runs(corpus, runs, ppem);
    let buf = HbBuffer::new();
    let canvas = LineCanvas::new();
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;

    let t0 = Instant::now();
    for run in runs {
        let Some(ft) = refs.ft_faces.get(&run.face_idx) else {
            errors += run.char_count;
            continue;
        };
        let Some(hb_ft) = refs.hb_ft_fonts.get(&run.face_idx) else {
            errors += run.char_count;
            continue;
        };
        let ft_mode = if !mixed {
            0
        } else {
            match run.mode {
                WorkloadMode::GrayUnhinted => 0,
                WorkloadMode::HintedNative => 1,
                WorkloadMode::HintedAuto => 2,
                WorkloadMode::Color => 3,
            }
        };
        let (s, px, o, fb, e) = hb_ft.render_string(ft, &buf, &canvas, run.text.as_bytes(), ft_mode);
        ok += o;
        empty_or_fallback += fb;
        errors += e;
        total_pixels += px as usize;
        pixel_sum = pixel_sum.wrapping_add(s);
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

fn run_hb_string(
    corpus: &Corpus,
    refs: &mut RefCache,
    runs: &[StringRun],
    ppem: u16,
) -> RunStats {
    refs.prepare_for_runs(corpus, runs, ppem);
    let buf = HbBuffer::new();
    let draw = HbRasterDraw::new();
    let paint = HbRasterPaint::new();
    let canvas = LineCanvas::new();
    let mut ok = 0usize;
    let mut empty_or_fallback = 0usize;
    let mut errors = 0usize;
    let mut pixel_sum = 0u64;
    let mut total_pixels = 0usize;

    let t0 = Instant::now();
    for run in runs {
        let Some(hb) = refs.hb_fonts.get(&run.face_idx) else {
            errors += run.char_count;
            continue;
        };
        let is_color = run.mode == WorkloadMode::Color;
        let (s, px, o, fb, e) =
            hb_render_string(hb, &buf, &draw, &paint, &canvas, run.text.as_bytes(), ppem, is_color);
        ok += o;
        empty_or_fallback += fb;
        errors += e;
        total_pixels += px as usize;
        pixel_sum = pixel_sum.wrapping_add(s);
    }
    let elapsed_ns = t0.elapsed().as_nanos() as u64;
    black_box(pixel_sum);
    RunStats {
        elapsed_ns,
        ok,
        empty_or_fallback,
        errors,
        pixel_sum,
        total_pixels,
    }
}

fn median_u64(vals: &mut [u64]) -> (u64, u64, u64) {
    vals.sort_unstable();
    let n = vals.len();
    let med = if n % 2 == 1 {
        vals[n / 2]
    } else {
        (vals[n / 2 - 1] + vals[n / 2]) / 2
    };
    (med, vals[0], vals[n - 1])
}

fn measure_batched<T, F>(n: usize, batches: &[Vec<T>], mut f: F) -> (Vec<u64>, RunStats)
where
    F: FnMut(&[T]) -> RunStats,
{
    let inner_reps = match n {
        1 => 200,
        10 => 40,
        100 => 10,
        1000 => 3,
        _ => 1,
    };
    let mut out = Vec::with_capacity(batches.len());
    let mut last = None;
    for b in batches {
        let _ = f(b);
        let mut total = 0u64;
        for _ in 0..inner_reps {
            let s = f(b);
            total += s.elapsed_ns;
            last = Some(s);
        }
        out.push(total / (inner_reps as u64));
    }
    (out, last.unwrap())
}

fn print_row(label: &str, n: usize, mut vals: Vec<u64>, extra: &str) -> f64 {
    let (med, min, max) = median_u64(&mut vals);
    let med_ms = (med as f64) / 1e6;
    let min_ms = (min as f64) / 1e6;
    let max_ms = (max as f64) / 1e6;
    let us_per_ch = (med as f64) / (n as f64) / 1e3;
    let throughput = (n as f64) / ((med as f64) / 1e9);
    println!(
        "{:<26} N={:<7} med={:>10.4} ms (min={:>9.4}, max={:>9.4}) | {:>8.3} us/ch | {:>10.1} ch/s | {}",
        label, n, med_ms, min_ms, max_ms, us_per_ch, throughput, extra
    );
    us_per_ch
}

fn run_bench(dump_dir: Option<&Path>) {
    let corpus = load_corpus();
    let mut refs = RefCache::new();
    let ppem = 32u16;

    let mut kind_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
    for f in &corpus.faces {
        *kind_counts.entry(f.kind.label()).or_insert(0) += 1;
    }
    println!("Face format distribution: {:?}", kind_counts);
    println!("Unique renderable cps: {}, unique color cps: {}", corpus.total_unique_cps, corpus.all_color_cps.len());
    let color_dist: BTreeMap<_, usize> = corpus
        .color_items_by_kind
        .iter()
        .map(|(k, v)| (k.label(), v.len()))
        .collect();
    println!("Color glyph entries by format: {:?}", color_dist);

    let ns = [1usize, 10, 100, 1000, 10000, 100000];
    println!("\n=== 1. Mixed Workload Scaling (ppem={ppem}, color + hinted + unhinted, distinct cps) ===");
    for &n in &ns {
        let num_seeds = match n {
            1 => 25,
            10 => 15,
            100 => 9,
            1000 => 5,
            _ => 3,
        };
        let batches: Vec<Vec<SampleItem>> = (0..num_seeds)
            .map(|i| {
                let seed = 0x50FE_2000_0000_0000u64
                    .wrapping_add((n as u64) * 1000)
                    .wrapping_add(i as u64);
                sample_mixed_stratified(&corpus, n, seed)
            })
            .collect();

        if let Some(dir) = dump_dir {
            dump_tsv(&corpus, &batches[0], &dir.join(format!("batch_{n}.tsv")));
        }

        let mut mode_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut color_counts: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut faces_seen = HashSet::new();
        let mut scripts_seen = HashSet::new();
        for it in &batches[0] {
            *mode_counts.entry(it.mode.label()).or_insert(0) += 1;
            if it.color_kind != ColorKind::None {
                *color_counts.entry(it.color_kind.label()).or_insert(0) += 1;
            }
            faces_seen.insert(it.face_idx);
            scripts_seen.insert(it.script.tag());
        }
        println!(
            "\n--- N = {} (batches={}, rep: faces={} scripts={} modes={:?} color={:?}) ---",
            n,
            num_seeds,
            faces_seen.len(),
            scripts_seen.len(),
            mode_counts,
            color_counts
        );

        let (v, s) = measure_batched(n, &batches, |b| run_sofel_mixed(&corpus, &mut refs, b, ppem));
        let u_sofel = print_row("sofel_mixed_cached", n, v, &format!("ok={} fb={} err={} px={}", s.ok, s.empty_or_fallback, s.errors, s.total_pixels));

        let (v, s) = measure_batched(n, &batches, |b| run_ft_mixed(&corpus, &mut refs, b, ppem));
        let u_ft = print_row("freetype_mixed", n, v, &format!("ok={} fb={} err={} px={}", s.ok, s.empty_or_fallback, s.errors, s.total_pixels));

        let (v, s) = measure_batched(n, &batches, |b| run_hb_mixed(&corpus, &mut refs, b, ppem));
        let u_hb = print_row("harfbuzz_mixed(unhint)", n, v, &format!("ok={} fb={} err={} px={}", s.ok, s.empty_or_fallback, s.errors, s.total_pixels));
        println!(
            "  ratio mixed: sofel/FreeType = {:.3}x, sofel/HarfBuzz(unhint) = {:.3}x",
            u_sofel / u_ft.max(1e-9),
            u_sofel / u_hb.max(1e-9)
        );

        let (v, _) = measure_batched(n, &batches, |b| run_sofel_render_face_cached(&corpus, b, ppem));
        print_row("sofel_render_face_cached", n, v, "");
    }

    println!("\n=== 2. Pure 1:1 Engine Comparison Across Scales (ppem={ppem}, outline-capable distinct cps) ===");
    for &n in &ns {
        let num_seeds = match n {
            1 => 25,
            10 => 15,
            100 => 9,
            1000 => 5,
            _ => 3,
        };
        let batches: Vec<Vec<SampleItem>> = (0..num_seeds)
            .map(|i| {
                let seed = 0x50FE_3000_0000_0000u64
                    .wrapping_add((n as u64) * 1000)
                    .wrapping_add(i as u64);
                sample_outline_stratified(&corpus, n, seed)
            })
            .collect();
        if let Some(dir) = dump_dir && n == 100_000 {
            dump_tsv(&corpus, &batches[0], &dir.join("outline_100000.tsv"));
        }

        println!("\n--- Outline N = {} ---", n);
        let (v, _) = measure_batched(n, &batches, |b| run_sofel_single_mode(&corpus, &mut refs, b, ppem, WorkloadMode::GrayUnhinted));
        let u_s_un = print_row("sofel_unhinted", n, v, "");
        let (v, _) = measure_batched(n, &batches, |b| run_ft_single_mode(&corpus, &mut refs, b, ppem, 0));
        let u_ft_un = print_row("freetype_unhinted", n, v, "");
        let (v, _) = measure_batched(n, &batches, |b| run_hb_single_unhinted(&corpus, &mut refs, b, ppem));
        let u_hb_un = print_row("harfbuzz_unhinted", n, v, "");
        println!(
            "  ratio unhinted: sofel/FreeType = {:.3}x, sofel/HarfBuzz = {:.3}x",
            u_s_un / u_ft_un.max(1e-9),
            u_s_un / u_hb_un.max(1e-9)
        );

        let (v, _) = measure_batched(n, &batches, |b| run_sofel_shape(&corpus, b, ppem, true));
        let u_s_sh = print_row("sofel_shape_cached_warm", n, v, "");
        if n <= 10_000 {
            let (v, _) = measure_batched(n, &batches, |b| run_sofel_shape(&corpus, b, ppem, false));
            print_row("sofel_shape_unplanned", n, v, "");
        } else {
            let s = run_sofel_shape(&corpus, &batches[0], ppem, false);
            print_row("sofel_shape_unplanned(1)", n, vec![s.elapsed_ns], "");
        }
        let (v, _) = measure_batched(n, &batches, |b| run_hb_shape_and_render(&corpus, &mut refs, b, ppem));
        let u_hb_sh = print_row("harfbuzz_shape_render", n, v, "");
        println!(
            "  ratio shape+render (warm): sofel/HarfBuzz = {:.3}x",
            u_s_sh / u_hb_sh.max(1e-9)
        );

        let (v, _) = measure_batched(n, &batches, |b| run_sofel_single_mode(&corpus, &mut refs, b, ppem, WorkloadMode::HintedNative));
        let u_s_hn = print_row("sofel_hint_native_v40", n, v, "");
        let (v, _) = measure_batched(n, &batches, |b| run_ft_single_mode(&corpus, &mut refs, b, ppem, 1));
        let u_ft_hn = print_row("freetype_hint_default", n, v, "");
        println!(
            "  ratio native hint: sofel/FreeType = {:.3}x",
            u_s_hn / u_ft_hn.max(1e-9)
        );

        let (v, _) = measure_batched(n, &batches, |b| run_sofel_single_mode(&corpus, &mut refs, b, ppem, WorkloadMode::HintedAuto));
        let u_s_ha = print_row("sofel_hint_auto", n, v, "");
        let (v, _) = measure_batched(n, &batches, |b| run_ft_single_mode(&corpus, &mut refs, b, ppem, 2));
        let u_ft_ha = print_row("freetype_hint_auto", n, v, "");
        println!(
            "  ratio auto hint: sofel/FreeType = {:.3}x",
            u_s_ha / u_ft_ha.max(1e-9)
        );
    }

    println!("\n=== 3. Color Glyph Comparison by Format (ppem={ppem}) ===");
    let mut all_color_dump = Vec::new();
    for (&ck, raw_items) in &corpus.color_items_by_kind {
        let mut items = raw_items.clone();
        let mut rng = Rng::new(0xC010_0000);
        rng.shuffle(&mut items);
        items.truncate(2000);
        if items.is_empty() {
            continue;
        }
        if dump_dir.is_some() {
            all_color_dump.extend(items.iter().copied());
        }
        let n = items.len();
        let batches = vec![items];
        println!("\n--- Color format: {} (n={}) ---", ck.label(), n);

        let (v, s) = measure_batched(n, &batches, |b| run_sofel_single_mode(&corpus, &mut refs, b, ppem, WorkloadMode::Color));
        let u_s = print_row(&format!("sofel_{}", ck.label()), n, v, &format!("ok={} fb={} err={}", s.ok, s.empty_or_fallback, s.errors));

        let (v, s) = measure_batched(n, &batches, |b| run_hb_color(&corpus, &mut refs, b, ppem));
        let u_hb = print_row(&format!("hb_{}", ck.label()), n, v, &format!("ok={} fb={} err={}", s.ok, s.empty_or_fallback, s.errors));

        let (v, s) = measure_batched(n, &batches, |b| run_ft_single_mode(&corpus, &mut refs, b, ppem, 3));
        let u_ft = print_row(&format!("ft_{}", ck.label()), n, v, &format!("ok={} fb={} err={}", s.ok, s.empty_or_fallback, s.errors));

        println!(
            "  ratio color {}: sofel/HarfBuzz = {:.3}x, sofel/FreeType = {:.3}x",
            ck.label(),
            u_s / u_hb.max(1e-9),
            u_s / u_ft.max(1e-9)
        );
    }
    if let Some(dir) = dump_dir {
        dump_tsv(&corpus, &all_color_dump, &dir.join("color_formats.tsv"));
    }

    println!("\n=== 4. String Run Comparison Across Scales (ppem={ppem}, outline multi-char runs, distinct cps) ===");
    for &n in &ns {
        let num_seeds = match n {
            1 => 25,
            10 => 15,
            100 => 9,
            1000 => 5,
            _ => 3,
        };
        let batches: Vec<Vec<StringRun>> = (0..num_seeds)
            .map(|i| {
                let seed = 0x50FE_4000_0000_0000u64
                    .wrapping_add((n as u64) * 1000)
                    .wrapping_add(i as u64);
                sample_string_runs(&corpus, n, seed, false)
            })
            .collect();
        if let Some(dir) = dump_dir && n == 100_000 {
            dump_string_tsv(&corpus, &batches[0], &dir.join("string_outline_100000.tsv"));
        }
        let rep = &batches[0];
        let faces_seen: HashSet<usize> = rep.iter().map(|r| r.face_idx).collect();
        let scripts_seen: HashSet<[u8; 4]> = rep.iter().map(|r| r.script.tag()).collect();
        println!(
            "\n--- String Outline N = {} (runs={}, faces={}, scripts={}) ---",
            n,
            rep.len(),
            faces_seen.len(),
            scripts_seen.len()
        );

        let (v, s) = measure_batched(n, &batches, |b| run_sofel_string(&corpus, &mut refs, b, ppem, true));
        let u_s_warm = print_row("sofel_string_unhint_warm", n, v, &format!("ok={} fb={} err={} px={}", s.ok, s.empty_or_fallback, s.errors, s.total_pixels));

        let u_s_unp = if n <= 10_000 {
            let (v, _) = measure_batched(n, &batches, |b| run_sofel_string(&corpus, &mut refs, b, ppem, false));
            print_row("sofel_string_unplanned", n, v, "")
        } else {
            let st = run_sofel_string(&corpus, &mut refs, &batches[0], ppem, false);
            print_row("sofel_string_unplanned(1)", n, vec![st.elapsed_ns], "")
        };

        let (v, s) = measure_batched(n, &batches, |b| run_hb_ft_string(&corpus, &mut refs, b, ppem, false));
        let u_hb_ft = print_row("hb_ft_string_unhinted", n, v, &format!("ok={} fb={} err={} px={}", s.ok, s.empty_or_fallback, s.errors, s.total_pixels));

        let (v, s) = measure_batched(n, &batches, |b| run_hb_string(&corpus, &mut refs, b, ppem));
        let u_hb = print_row("hb_string_unhinted", n, v, &format!("ok={} fb={} err={} px={}", s.ok, s.empty_or_fallback, s.errors, s.total_pixels));
        println!(
            "  ratio string outline: sofel(warm)/HB+FT = {:.3}x, sofel(warm)/HB = {:.3}x, sofel(unplan)/warm = {:.3}x",
            u_s_warm / u_hb_ft.max(1e-9),
            u_s_warm / u_hb.max(1e-9),
            u_s_unp / u_s_warm.max(1e-9)
        );
    }

    println!("\n=== 5. Mixed String Run Comparison Across Scales (ppem={ppem}, unhint + hints + color, distinct cps) ===");
    for &n in &ns {
        let num_seeds = match n {
            1 => 25,
            10 => 15,
            100 => 9,
            1000 => 5,
            _ => 3,
        };
        let batches: Vec<Vec<StringRun>> = (0..num_seeds)
            .map(|i| {
                let seed = 0x50FE_5000_0000_0000u64
                    .wrapping_add((n as u64) * 1000)
                    .wrapping_add(i as u64);
                sample_string_runs(&corpus, n, seed, true)
            })
            .collect();
        if let Some(dir) = dump_dir && n == 100_000 {
            dump_string_tsv(&corpus, &batches[0], &dir.join("string_mixed_100000.tsv"));
        }
        let rep = &batches[0];
        let mut mode_chars: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut color_chars: BTreeMap<&'static str, usize> = BTreeMap::new();
        let mut faces_seen = HashSet::new();
        let mut scripts_seen = HashSet::new();
        for r in rep {
            *mode_chars.entry(r.mode.label()).or_insert(0) += r.char_count;
            if r.color_kind != ColorKind::None {
                *color_chars.entry(r.color_kind.label()).or_insert(0) += r.char_count;
            }
            faces_seen.insert(r.face_idx);
            scripts_seen.insert(r.script.tag());
        }
        println!(
            "\n--- String Mixed N = {} (runs={}, faces={}, scripts={}, modes={:?}, color={:?}) ---",
            n,
            rep.len(),
            faces_seen.len(),
            scripts_seen.len(),
            mode_chars,
            color_chars
        );

        let (v, s) = measure_batched(n, &batches, |b| run_sofel_string(&corpus, &mut refs, b, ppem, true));
        let u_s_mix = print_row("sofel_string_mixed_warm", n, v, &format!("ok={} fb={} err={} px={}", s.ok, s.empty_or_fallback, s.errors, s.total_pixels));

        let (v, s) = measure_batched(n, &batches, |b| run_hb_ft_string(&corpus, &mut refs, b, ppem, true));
        let u_hb_ft_mix = print_row("hb_ft_string_mixed", n, v, &format!("ok={} fb={} err={} px={}", s.ok, s.empty_or_fallback, s.errors, s.total_pixels));

        let (v, s) = measure_batched(n, &batches, |b| run_hb_string(&corpus, &mut refs, b, ppem));
        let u_hb_mix = print_row("hb_string_mixed(unhint)", n, v, &format!("ok={} fb={} err={} px={}", s.ok, s.empty_or_fallback, s.errors, s.total_pixels));
        println!(
            "  ratio string mixed: sofel/HB+FT = {:.3}x, sofel/HB(unhint) = {:.3}x",
            u_s_mix / u_hb_ft_mix.max(1e-9),
            u_s_mix / u_hb_mix.max(1e-9)
        );
    }
}

fn run_micro() {
    use sofel_font::Cff;
    use sofel_outline::HbExtents;

    let corpus = load_corpus();
    let batch = sample_mixed_stratified(&corpus, 100_000, 0x50FE_2000_0000_0000 + 100_000 * 1000);
    let mut unique_faces: Vec<usize> = batch.iter().map(|i| i.face_idx).collect();
    unique_faces.sort_unstable();
    unique_faces.dedup();

    let t0 = Instant::now();
    let mut ah_acc = 0usize;
    for &fi in &unique_faces {
        let lf = &corpus.faces[fi];
        if lf.has_outlines {
            let ah = AutoHintCache::new(&lf.outlines);
            black_box(&ah);
            ah_acc += 1;
        }
    }
    let t_ah = t0.elapsed();
    black_box(ah_acc);

    let t0 = Instant::now();
    let mut cff_acc = 0u64;
    for it in &batch {
        let lf = &corpus.faces[it.face_idx];
        if let Ok(c) = Cff::new(&lf.font) {
            cff_acc = cff_acc.wrapping_add(u64::from(c.num_glyphs()));
        }
    }
    let t_cff = t0.elapsed();
    black_box(cff_acc);

    let t0 = Instant::now();
    let mut hb_acc = 0u64;
    for it in &batch {
        let lf = &corpus.faces[it.face_idx];
        let h = HbExtents::new(lf.font.default_instance());
        hb_acc = hb_acc.wrapping_add(u64::from(h.font().num_glyphs()));
    }
    let t_hb = t0.elapsed();
    black_box(hb_acc);

    println!("\n=== Micro Breakdown (mixed 100k batch) ===");
    println!(
        "AutoHintCache::new ({} faces): {:.3} ms ({:.3} us/face)",
        unique_faces.len(),
        t_ah.as_secs_f64() * 1000.0,
        t_ah.as_secs_f64() * 1e6 / (unique_faces.len().max(1) as f64)
    );
    println!(
        "Cff::new (100k items):         {:.3} ms ({:.3} us/ch)",
        t_cff.as_secs_f64() * 1000.0,
        t_cff.as_secs_f64() * 1e6 / 100_000.0
    );
    println!(
        "HbExtents::new (100k items):   {:.3} ms ({:.3} us/ch)",
        t_hb.as_secs_f64() * 1000.0,
        t_hb.as_secs_f64() * 1e6 / 100_000.0
    );
}

#[repr(C)]
struct DlInfo {
    dli_fname: *const c_char,
    dli_fbase: *mut c_void,
    dli_sname: *const c_char,
    dli_saddr: *mut c_void,
}

unsafe extern "C" {
    fn backtrace(array: *mut *mut c_void, size: c_int) -> c_int;
    fn dladdr(addr: *const c_void, info: *mut DlInfo) -> c_int;
}

static ALLOC_ACTIVE: AtomicBool = AtomicBool::new(false);
thread_local! {
    static IN_ALLOC_HOOK: Cell<bool> = const { Cell::new(false) };
}

#[derive(Default)]
struct AllocTable {
    total_count: u64,
    total_bytes: u64,
    stacks: HashMap<[usize; 12], (u64, u64, usize)>,
}

static ALLOC_TABLE: Mutex<Option<AllocTable>> = Mutex::new(None);

fn record_alloc_event(bytes: usize) {
    IN_ALLOC_HOOK.with(|flag| {
        if flag.get() {
            return;
        }
        flag.set(true);
        let mut raw = [std::ptr::null_mut::<c_void>(); 14];
        let n = unsafe { backtrace(raw.as_mut_ptr(), 14) };
        let mut key = [0usize; 12];
        let take = (n.max(0) as usize).saturating_sub(2).min(12);
        for i in 0..take {
            key[i] = raw[i + 2] as usize;
        }
        if let Ok(mut guard) = ALLOC_TABLE.lock() {
            let tbl = guard.get_or_insert_with(AllocTable::default);
            tbl.total_count += 1;
            tbl.total_bytes += bytes as u64;
            let entry = tbl.stacks.entry(key).or_insert((0, 0, 0));
            entry.0 += 1;
            entry.1 += bytes as u64;
            entry.2 = entry.2.max(bytes);
        }
        flag.set(false);
    });
}

struct TracingAlloc;

unsafe impl GlobalAlloc for TracingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            record_alloc_event(layout.size());
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            record_alloc_event(layout.size());
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if ALLOC_ACTIVE.load(Ordering::Relaxed) {
            record_alloc_event(new_size);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static GLOBAL_ALLOC: TracingAlloc = TracingAlloc;

fn run_profile(mode: &str, secs: u64, fixed_iters: Option<usize>, rust_alloc: bool) {
    let corpus = load_corpus();
    let mut refs = RefCache::new();
    let mixed = sample_mixed_stratified(&corpus, 100_000, 0x50FE_2000_0000_0000 + 100_000 * 1000);
    let outlines = sample_outline_stratified(&corpus, 100_000, 0x50FE_3000_0000_0000 + 100_000 * 1000);
    let str_outlines = sample_string_runs(&corpus, 100_000, 0x50FE_4000_0000_0000 + 100_000 * 1000, false);
    let str_mixed = sample_string_runs(&corpus, 100_000, 0x50FE_5000_0000_0000 + 100_000 * 1000, true);
    let mut all_color = Vec::new();
    for v in corpus.color_items_by_kind.values() {
        all_color.extend(v.iter().take(2000).copied());
    }
    refs.prepare_for_items(&corpus, &mixed, 32);
    refs.prepare_for_items(&corpus, &outlines, 32);
    refs.prepare_for_items(&corpus, &all_color, 32);
    refs.prepare_for_runs(&corpus, &str_outlines, 32);
    refs.prepare_for_runs(&corpus, &str_mixed, 32);

    // Warm once before signaling profiler
    let _ = run_sofel_mixed(&corpus, &mut refs, &mixed[..1000], 32);
    let _ = run_ft_mixed(&corpus, &mut refs, &mixed[..1000], 32);
    let _ = run_hb_mixed(&corpus, &mut refs, &mixed[..1000], 32);
    let _ = run_sofel_string(&corpus, &mut refs, &str_mixed[..20.min(str_mixed.len())], 32, true);
    let _ = run_hb_ft_string(&corpus, &mut refs, &str_mixed[..20.min(str_mixed.len())], 32, true);
    let _ = run_hb_string(&corpus, &mut refs, &str_mixed[..20.min(str_mixed.len())], 32);

    if rust_alloc {
        let mut warm_bt = [std::ptr::null_mut::<c_void>(); 4];
        unsafe { backtrace(warm_bt.as_mut_ptr(), 4) };
        if let Ok(mut guard) = ALLOC_TABLE.lock() {
            let mut tbl = AllocTable::default();
            tbl.stacks.reserve(4096);
            *guard = Some(tbl);
        }
        ALLOC_ACTIVE.store(true, Ordering::SeqCst);
    }

    eprintln!("PROFILE_READY pid={} mode={}", std::process::id(), mode);
    let deadline = Instant::now() + Duration::from_secs(secs);
    let mut iters = 0usize;
    loop {
        if let Some(limit) = fixed_iters {
            if iters >= limit {
                break;
            }
        } else if Instant::now() >= deadline {
            break;
        }
        match mode {
            "baseline_noop" => {}
            "sofel_mixed_cached" => { black_box(run_sofel_mixed(&corpus, &mut refs, &mixed, 32).pixel_sum); }
            "sofel_outline_cached" => { black_box(run_sofel_single_mode(&corpus, &mut refs, &outlines, 32, WorkloadMode::GrayUnhinted).pixel_sum); }
            "sofel_render_face_cached" => { black_box(run_sofel_render_face_cached(&corpus, &outlines, 32).pixel_sum); }
            "sofel_shape_unplanned" => { black_box(run_sofel_shape(&corpus, &outlines[..10_000], 32, false).pixel_sum); }
            "sofel_hint_native" => { black_box(run_sofel_single_mode(&corpus, &mut refs, &outlines[..20_000], 32, WorkloadMode::HintedNative).pixel_sum); }
            "sofel_hint_auto" => { black_box(run_sofel_single_mode(&corpus, &mut refs, &outlines[..20_000], 32, WorkloadMode::HintedAuto).pixel_sum); }
            "sofel_color" => { black_box(run_sofel_single_mode(&corpus, &mut refs, &all_color, 32, WorkloadMode::Color).pixel_sum); }
            "freetype_mixed" => { black_box(run_ft_mixed(&corpus, &mut refs, &mixed, 32).pixel_sum); }
            "harfbuzz_mixed" => { black_box(run_hb_mixed(&corpus, &mut refs, &mixed, 32).pixel_sum); }
            "sofel_string_unhinted" => { black_box(run_sofel_string(&corpus, &mut refs, &str_outlines, 32, true).pixel_sum); }
            "sofel_string_mixed" => { black_box(run_sofel_string(&corpus, &mut refs, &str_mixed, 32, true).pixel_sum); }
            "hb_ft_string_unhinted" => { black_box(run_hb_ft_string(&corpus, &mut refs, &str_outlines, 32, false).pixel_sum); }
            "hb_ft_string_mixed" => { black_box(run_hb_ft_string(&corpus, &mut refs, &str_mixed, 32, true).pixel_sum); }
            "hb_string_mixed" => { black_box(run_hb_string(&corpus, &mut refs, &str_mixed, 32).pixel_sum); }
            _ => panic!("unknown profile mode: {mode}"),
        }
        iters += 1;
    }

    if rust_alloc {
        ALLOC_ACTIVE.store(false, Ordering::SeqCst);
        let mut info = DlInfo {
            dli_fname: std::ptr::null(),
            dli_fbase: std::ptr::null_mut(),
            dli_sname: std::ptr::null(),
            dli_saddr: std::ptr::null_mut(),
        };
        let fn_addr = run_profile as *const c_void;
        unsafe { dladdr(fn_addr, &mut info) };
        println!("ALLOC_MODE\t{}\tLOAD_BASE\t{:#x}", mode, info.dli_fbase as usize);
        if let Ok(mut guard) = ALLOC_TABLE.lock() {
            if let Some(tbl) = guard.take() {
                println!(
                    "ALLOC_TOTAL\tcount={}\tbytes={}\tunique_stacks={}",
                    tbl.total_count,
                    tbl.total_bytes,
                    tbl.stacks.len()
                );
                let mut rows: Vec<_> = tbl.stacks.into_iter().collect();
                rows.sort_by(|a, b| b.1.1.cmp(&a.1.1).then(b.1.0.cmp(&a.1.0)));
                for (stack, (cnt, bytes, max_b)) in rows.into_iter().take(60) {
                    let addrs: Vec<String> = stack
                        .iter()
                        .copied()
                        .take_while(|&a| a != 0)
                        .map(|a| format!("{a:#x}"))
                        .collect();
                    println!(
                        "STACK\tcount={cnt}\tbytes={bytes}\tmax={max_b}\taddrs={}",
                        addrs.join(",")
                    );
                }
            }
        }
    }
    eprintln!("PROFILE_DONE mode={mode} iters={iters}");
}

fn main() {
    let args: Vec<String> = env::args().collect();
    if args.len() >= 2 && args[1] == "--micro" {
        run_micro();
    } else if args.len() >= 3 && args[1] == "--profile" {
        let mode = &args[2];
        let secs = args.get(3).and_then(|s| s.parse().ok()).unwrap_or(6);
        run_profile(mode, secs, None, false);
    } else if args.len() >= 3 && args[1] == "--trace-once" {
        let mode = &args[2];
        let iters = if mode == "baseline_noop" { 0 } else { 1 };
        run_profile(mode, 0, Some(iters), false);
    } else if args.len() >= 3 && args[1] == "--rust-alloc" {
        let mode = &args[2];
        run_profile(mode, 0, Some(1), true);
    } else {
        let dump_dir = args
            .windows(2)
            .find(|w| w[0] == "--dump-testdata")
            .map(|w| PathBuf::from(&w[1]));
        run_bench(dump_dir.as_deref());
    }
}
