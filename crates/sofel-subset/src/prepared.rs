//! Preprocessing ([`Prepared`]): what HarfBuzz's `hb_subset_preprocess`
//! attaches to a face (`hb_subset_accelerator_t`,
//! `src/hb-subset-accelerator.hh`), computed once and shared by the plans
//! made with [`Plan::with_prepared`](crate::Plan::with_prepared).

use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;

use sofel_font::Font;
use sofel_font::read::varc::Varc;
use sofel_font::read::{GlyphId, Tag};

use crate::bits::BitSet;
use crate::cmap_accel::{CmapAccel, CmapTable};
use crate::layout::Gsubgpos;
use crate::layout::prepared::PreparedLayout;
use crate::set::{INVALID, RangeSet};
use crate::tables::cff::{self, CffCache, SeacFinder};
use crate::tables::cmap;
use crate::tables::colr::{self, PreparedColr};
use crate::tables::glyf::{GlyfAccel, Kind as GlyfKind};

/// CSR (Compressed Sparse Row) 形式の有向グラフ。
/// `offsets.len() == node_count + 1`、`edges[offsets[u]..offsets[u + 1]]` が `u` の隣接頂点群。
#[derive(Clone, Debug, Default)]
pub(crate) struct CsrGraph {
    pub offsets: Vec<u32>,
    pub edges: Vec<u32>,
}

impl CsrGraph {
    pub fn is_empty(&self) -> bool {
        self.offsets.len() <= 1
    }

    /// Whether the nodes `first..=last`, all of the graph, have no edges.
    pub fn none_in(&self, first: u32, last: u32) -> bool {
        let at = |u: u32| self.offsets.get(u as usize);
        at(first).is_some() && at(first) == at(last.saturating_add(1))
    }

    pub fn neighbors(&self, u: u32) -> &[u32] {
        let u = u as usize;
        let (Some(&start), Some(&end)) =
            (self.offsets.get(u), self.offsets.get(u.saturating_add(1)))
        else {
            return &[];
        };
        self.edges.get(start as usize..end as usize).unwrap_or(&[])
    }

    pub fn from_degree_and_fill(
        node_count: usize,
        mut count_edges: impl FnMut(&mut [u32]),
        mut fill_edges: impl FnMut(&mut [u32], &mut [u32]),
    ) -> Self {
        if node_count == 0 {
            return Self {
                offsets: alloc::vec![0],
                edges: Vec::new(),
            };
        }
        let mut offsets = alloc::vec![0u32; node_count.saturating_add(1)];
        if let Some(deg_slice) = offsets.get_mut(1..) {
            count_edges(deg_slice);
        }
        let mut sum = 0u32;
        for o in &mut offsets {
            sum = sum.saturating_add(*o);
            *o = sum;
        }
        let total = sum as usize;
        if total == 0 {
            return Self::default();
        }
        let mut cursor = offsets.get(..node_count).unwrap_or(&[]).to_vec();
        let mut edges = alloc::vec![0u32; total];
        fill_edges(&mut cursor, &mut edges);
        Self { offsets, edges }
    }

    pub fn from_pairs(node_count: usize, pairs: &[(u32, u32)]) -> Self {
        if pairs.is_empty() {
            return Self::default();
        }
        Self::from_degree_and_fill(
            node_count,
            |deg| {
                for &(u, _) in pairs {
                    if let Some(d) = deg.get_mut(u as usize) {
                        *d = d.saturating_add(1);
                    }
                }
            },
            |cursor, edges| {
                for &(u, v) in pairs {
                    if let Some(pos) = cursor.get_mut(u as usize) {
                        if let Some(slot) = edges.get_mut(*pos as usize) {
                            *slot = v;
                        }
                        *pos = pos.saturating_add(1);
                    }
                }
            },
        )
    }
}

/// A font's preprocessed data (`hb_subset_preprocess`): immutable,
/// cheap to clone (the data is shared), and shareable between threads.
/// Use it only with the font it was made from; [`Plan::with_prepared`]
/// refuses a font whose glyph count or character-mapping and CFF table
/// lengths differ.
///
/// [`Plan::with_prepared`]: crate::Plan::with_prepared
#[derive(Clone)]
pub struct Prepared(Arc<Accel>);

/// The tables a [`Prepared`] value was made from, as far as it checks.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Key {
    num_glyphs: u32,
    cmap: Option<usize>,
    dmap: Option<usize>,
    cff: Option<usize>,
}

impl Key {
    pub(crate) fn of(font: &Font<'_>) -> Key {
        let len = |t: &[u8; 4]| font.table(Tag::new(t)).map(<[u8]>::len);
        Key {
            num_glyphs: font.num_glyphs(),
            cmap: len(b"cmap"),
            dmap: len(b"DMAP"),
            cff: len(b"CFF "),
        }
    }
}

/// The contents of `hb_subset_accelerator_t` and ADR 0257 CSR DAGs.
pub(crate) struct Accel {
    pub key: Key,
    pub bmp_to_gid: Vec<u32>,
    pub non_bmp_to_gid: Vec<(u32, u32)>,
    pub gid_unicodes: CsrGraph,
    pub extra_gid_unicodes: Vec<(u32, u32)>,
    pub unicodes: RangeSet,
    pub cmap_unicode_count: u64,
    pub has_dmap: bool,
    pub variation_selectors: RangeSet,
    pub uvs_non_default: Vec<(u32, u32, u32)>,
    pub has_seac: bool,
    pub seac_edges: CsrGraph,
    pub glyf_has_data: bool,
    pub glyf_table_len: usize,
    pub glyf_byte_lens: Vec<u32>,
    /// `Glyph::valid_trimmed_len` of each glyph, 0 for none.
    pub glyf_trimmed: Vec<u32>,
    pub glyf_edges: CsrGraph,
    pub varc_present: bool,
    pub varc_all_valid: bool,
    pub varc_has_components: BitSet,
    pub varc_edges: CsrGraph,
    pub colr: PreparedColr,
    pub cff: Option<CffCache>,
    pub cmap_sets: BTreeMap<u32, RangeSet>,
    pub layout_gsub: Option<PreparedLayout>,
    pub layout_gpos: Option<PreparedLayout>,
}

impl Accel {
    #[inline]
    pub fn gid_for_cp(&self, cp: u32) -> Option<u32> {
        if cp <= 0xFFFF {
            let g = self.bmp_to_gid.get(cp as usize).copied().unwrap_or(INVALID);
            (g != INVALID).then_some(g)
        } else {
            self.non_bmp_to_gid
                .binary_search_by_key(&cp, |&(c, _)| c)
                .ok()
                .and_then(|i| self.non_bmp_to_gid.get(i))
                .map(|&(_, g)| g)
        }
    }

    pub fn for_each_unicode_of_gid(&self, gid: u32, mut f: impl FnMut(u32)) {
        if !self.gid_unicodes.is_empty() {
            for &cp in self.gid_unicodes.neighbors(gid) {
                f(cp);
            }
        }
        if !self.extra_gid_unicodes.is_empty() {
            let start = self.extra_gid_unicodes.partition_point(|&(g, _)| g < gid);
            for &(g, cp) in self.extra_gid_unicodes.get(start..).unwrap_or(&[]) {
                if g != gid {
                    break;
                }
                f(cp);
            }
        }
    }
}

impl Prepared {
    /// Preprocesses `font` (`hb_subset_preprocess`).
    pub fn new(font: &Font<'_>) -> Prepared {
        let num_glyphs = font.num_glyphs();
        let cmap = CmapAccel::new(font);
        let has_dmap = cmap.dmap.has_data();
        let mut unicodes = RangeSet::new();
        let mut pairs: Vec<(u32, u32)> = Vec::new();
        cmap.collect_mapping_with(&mut unicodes, |cp, gid| pairs.push((cp, gid)));

        // Deduplicate preserving last (DMAP overrides base). Fast linear check when already strict ascending.
        let strict_sorted = !has_dmap
            && pairs
                .windows(2)
                .all(|w| w.first().map(|a| a.0) < w.get(1).map(|b| b.0));
        if !strict_sorted && pairs.len() > 1 {
            pairs.sort_by_key(|&(cp, _)| cp);
            let mut out = 0usize;
            for i in 0..pairs.len() {
                if let Some(&(cp, gid)) = pairs.get(i) {
                    let same_next = pairs
                        .get(i.saturating_add(1))
                        .is_some_and(|&(ncp, _)| ncp == cp);
                    if !same_next {
                        if let Some(slot) = pairs.get_mut(out) {
                            *slot = (cp, gid);
                        }
                        out = out.saturating_add(1);
                    }
                }
            }
            pairs.truncate(out);
        }

        let mut max_bmp: Option<u32> = None;
        let mut non_bmp_count = 0usize;
        for &(cp, _) in &pairs {
            if cp <= 0xFFFF {
                max_bmp = Some(max_bmp.map_or(cp, |m| m.max(cp)));
            } else {
                non_bmp_count = non_bmp_count.saturating_add(1);
            }
        }
        let mut bmp_to_gid = max_bmp.map_or_else(
            Vec::new,
            |m| alloc::vec![INVALID; (m as usize).saturating_add(1)],
        );
        let mut non_bmp_to_gid = Vec::with_capacity(non_bmp_count);
        for &(cp, gid) in &pairs {
            if cp <= 0xFFFF {
                if let Some(slot) = bmp_to_gid.get_mut(cp as usize) {
                    *slot = gid;
                }
            } else {
                non_bmp_to_gid.push((cp, gid));
            }
        }

        let mut extra_gid_unicodes: Vec<(u32, u32)> = Vec::new();
        let gid_unicodes = CsrGraph::from_degree_and_fill(
            num_glyphs as usize,
            |deg| {
                for &(cp, gid) in &pairs {
                    if let Some(d) = deg.get_mut(gid as usize) {
                        *d = d.saturating_add(1);
                    } else {
                        extra_gid_unicodes.push((gid, cp));
                    }
                }
            },
            |cursor, edges| {
                for &(cp, gid) in &pairs {
                    if let Some(pos) = cursor.get_mut(gid as usize) {
                        if let Some(slot) = edges.get_mut(*pos as usize) {
                            *slot = cp;
                        }
                        *pos = pos.saturating_add(1);
                    }
                }
            },
        );
        if !extra_gid_unicodes.is_empty() {
            extra_gid_unicodes.sort_unstable();
        }
        let cmap_unicode_count = unicodes.len();

        let mut variation_selectors = RangeSet::new();
        cmap.collect_variation_selectors(&mut variation_selectors);
        variation_selectors.iter().for_each(|s| unicodes.add(s));
        let mut uvs_non_default = Vec::new();
        if !has_dmap {
            cmap.base.collect_uvs_non_default(&mut uvs_non_default);
        }

        let mut seac_pairs: Vec<(u32, u32)> = Vec::new();
        let mut has_seac = false;
        if let Some(f) = SeacFinder::new(font) {
            for g in 0..num_glyphs {
                if let Some((b, a)) = f.components(g) {
                    has_seac = true;
                    seac_pairs.push((g, b));
                    seac_pairs.push((g, a));
                }
            }
        }
        let seac_edges = if has_seac {
            CsrGraph::from_pairs(num_glyphs as usize, &seac_pairs)
        } else {
            CsrGraph::default()
        };

        let glyf = GlyfAccel::new(font);
        let glyf_has_data = glyf.has_data();
        let glyf_table_len = glyf.table_len();
        let mut glyf_byte_lens = Vec::new();
        let mut glyf_trimmed = Vec::new();
        let mut glyf_edges = CsrGraph::default();
        if glyf_has_data {
            glyf_byte_lens = Vec::with_capacity(num_glyphs as usize);
            glyf_trimmed = Vec::with_capacity(num_glyphs as usize);
            glyf_edges = CsrGraph::from_degree_and_fill(
                num_glyphs as usize,
                |deg| {
                    for g in 0..num_glyphs {
                        let glyph = glyf.glyph(g, false);
                        glyf_byte_lens.push(u32::try_from(glyph.bytes.len()).unwrap_or(u32::MAX));
                        glyf_trimmed.push(
                            glyph
                                .valid_trimmed_len()
                                .and_then(|n| u32::try_from(n).ok())
                                .unwrap_or(0),
                        );
                        if glyph.kind == GlyfKind::Composite {
                            let cnt = glyph.components().count();
                            if let Some(d) = deg.get_mut(g as usize) {
                                *d = u32::try_from(cnt).unwrap_or(u32::MAX);
                            }
                        }
                    }
                },
                |cursor, edges| {
                    for g in 0..num_glyphs {
                        let glyph = glyf.glyph(g, false);
                        if glyph.kind == GlyfKind::Composite {
                            for c in glyph.components() {
                                if let Some(pos) = cursor.get_mut(g as usize) {
                                    if let Some(slot) = edges.get_mut(*pos as usize) {
                                        *slot = c.gid;
                                    }
                                    *pos = pos.saturating_add(1);
                                }
                            }
                        }
                    }
                },
            );
        }

        let mut varc_present = false;
        let mut varc_all_valid = true;
        let mut varc_has_components = BitSet::new();
        let mut varc_edges = CsrGraph::default();
        if let Some(data) = font.table(Tag::new(b"VARC"))
            && let Ok(varc) = Varc::new(data)
        {
            varc_present = true;
            let mut vpairs: Vec<(u32, u32)> = Vec::new();
            for g in 0..num_glyphs {
                if let Some(comps) = varc.components(GlyphId(g)) {
                    varc_has_components.add(g);
                    for comp in comps {
                        match comp {
                            Some(c) => vpairs.push((g, c.glyph.0)),
                            None => {
                                varc_all_valid = false;
                                break;
                            }
                        }
                    }
                    if !varc_all_valid {
                        break;
                    }
                }
            }
            if varc_all_valid && !vpairs.is_empty() {
                varc_edges = CsrGraph::from_pairs(num_glyphs as usize, &vpairs);
            }
        }

        let colr_data = font.table(Tag::new(b"COLR")).unwrap_or(&[]);
        let colr_prep = if colr_data.is_empty() {
            PreparedColr::default()
        } else {
            colr::prepare(colr_data, num_glyphs)
        };

        let cmap_sets = font
            .table(Tag::new(b"cmap"))
            .and_then(CmapTable::new)
            .map(|t| cmap::filled_cache(&t))
            .unwrap_or_default();

        let layout_gsub = font
            .table(Tag::new(b"GSUB"))
            .filter(|d| !d.is_empty())
            .and_then(|d| PreparedLayout::build(Gsubgpos::new(d, true)));
        let layout_gpos = font
            .table(Tag::new(b"GPOS"))
            .filter(|d| !d.is_empty())
            .and_then(|d| PreparedLayout::build(Gsubgpos::new(d, false)));

        Prepared(Arc::new(Accel {
            key: Key::of(font),
            bmp_to_gid,
            non_bmp_to_gid,
            gid_unicodes,
            extra_gid_unicodes,
            unicodes,
            cmap_unicode_count,
            has_dmap,
            variation_selectors,
            uvs_non_default,
            has_seac,
            seac_edges,
            glyf_has_data,
            glyf_table_len,
            glyf_byte_lens,
            glyf_trimmed,
            glyf_edges,
            varc_present,
            varc_all_valid,
            varc_has_components,
            varc_edges,
            colr: colr_prep,
            cff: cff::prepare(font),
            cmap_sets,
            layout_gsub,
            layout_gpos,
        }))
    }

    pub(crate) fn accel(&self) -> &Accel {
        &self.0
    }

    pub(crate) fn cff(&self) -> Option<&CffCache> {
        self.0.cff.as_ref()
    }
}

impl core::fmt::Debug for Prepared {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let a = &self.0;
        f.debug_struct("Prepared")
            .field("num_glyphs", &a.key.num_glyphs)
            .field("unicodes", &a.cmap_unicode_count)
            .field("has_seac", &a.has_seac)
            .field("cff", &a.cff.is_some())
            .finish()
    }
}
