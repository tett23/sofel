//! Shaping plans (ADR 0020, シェーピングの計画): what to do for a font,
//! segment properties and features, decided once (`hb_shape_plan_t`,
//! `hb_ot_shape_plan_t`, `hb_ot_shape_planner_t`), and the shapers that
//! plug into the steps (`hb_ot_shaper_t`).
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-ot-shape.cc`,
//! `src/hb-ot-shaper.hh` and `src/hb-ot-shaper-default.cc`, and
//! HarfRust 0.15.0 `src/plan.rs` and `src/planner.rs`, MIT; see
//! THIRD_PARTY_NOTICES.md.

use alloc::vec::Vec;
use core::cell::OnceCell;

use sofel_font::read::Tag;
use sofel_font::read::gdef::Gdef;
use sofel_font::read::gpos::PosSubtable;
use sofel_font::read::gsub::SubstSubtable;
use sofel_font::read::item_variation::ItemVariationStore;
use sofel_font::read::layout::LayoutTable;
use sofel_font::var::{HbF64, Instance, Location, StoreKind};
use sofel_font::{Font, ShapingTables};
use sofel_unicode::Script;

use crate::buffer::{Buffer, Mask};
use crate::direction::Direction;
use crate::feature::Feature;
use crate::font::ShapeFont;
use crate::layout::map::{Map, MapBuilder, flags};
use crate::layout::{GPOS, GSUB, Layout};
use crate::normalize::NormalizeContext;
use crate::props::ResolvedProperties;
use crate::tag::ot_tags_from_script_and_language_inline;

/// The script-specific shaper a plan uses (`hb_ot_shaper_categorize`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Shaper {
    /// `_hb_ot_shaper_default`.
    Default,
    /// AAT morx replaces the script-specific shaper.
    Dumber,
    /// `_hb_ot_shaper_arabic` (Arabic and Syriac, horizontal).
    Arabic,
    /// `_hb_ot_shaper_hangul`.
    Hangul,
    /// `_hb_ot_shaper_hebrew`.
    Hebrew,
    /// `_hb_ot_shaper_indic`.
    Indic,
    /// `_hb_ot_shaper_khmer`.
    Khmer,
    /// `_hb_ot_shaper_myanmar`.
    Myanmar,
    /// `_hb_ot_shaper_myanmar_zawgyi` (the `Qaag` script).
    MyanmarZawgyi,
    /// `_hb_ot_shaper_thai` (Thai and Lao).
    Thai,
    /// `_hb_ot_shaper_use`, the Universal Shaping Engine.
    Use,
}

/// The normalization a shaper asks for
/// (`hb_ot_shape_normalization_mode_t`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum NormalizationMode {
    None,
    Decomposed,
    ComposedDiacritics,
    ComposedDiacriticsNoShortCircuit,
    Auto,
}

/// When mark advances are zeroed
/// (`hb_ot_shape_zero_width_marks_type_t`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ZeroWidthMarks {
    None,
    ByGdefEarly,
    ByGdefLate,
}

/// Data a shaper keeps in the plan (`plan->data`, ADR 0024).
#[derive(Clone, Debug, Default)]
pub(crate) enum ShaperData {
    #[default]
    None,
    /// `hangul_shape_plan_t`.
    Hangul(crate::shapers::hangul::HangulPlan),
    /// `arabic_shape_plan_t`.
    Arabic(crate::shapers::arabic::ArabicPlan),
    /// `indic_shape_plan_t`.
    Indic(crate::shapers::indic::IndicPlan),
    /// `khmer_shape_plan_t`.
    Khmer(crate::shapers::khmer::KhmerPlan),
    /// `use_shape_plan_t`.
    Use(crate::shapers::use_::UsePlan),
}

/// A hook that runs on the buffer.
pub(crate) type BufferHook = fn(&ShapePlan<'_>, &mut Buffer, &ShapeFont<'_, '_, '_, '_, '_>);
/// A hook that may query glyph metrics, which fill the font's scratch.
pub(crate) type MetricsHook = fn(&ShapePlan<'_>, &mut Buffer, &mut ShapeFont<'_, '_, '_, '_, '_>);

/// A shaper's decomposition (`decompose`).
pub(crate) type DecomposeFn =
    fn(&NormalizeContext<'_, '_, '_, '_, '_, '_>, u32) -> Option<(u32, u32)>;
/// A shaper's composition (`compose`).
pub(crate) type ComposeFn = fn(&NormalizeContext<'_, '_, '_, '_, '_, '_>, u32, u32) -> Option<u32>;

/// The hooks and settings of a shaper (`hb_ot_shaper_t`), at the places
/// HarfBuzz calls them.
pub(crate) struct ShaperFuncs {
    pub(crate) collect_features: Option<fn(&mut Planner<'_, '_>)>,
    pub(crate) override_features: Option<fn(&mut Planner<'_, '_>)>,
    pub(crate) data_create: Option<fn(&ShapePlan<'_>, &Font<'_>) -> ShaperData>,
    pub(crate) preprocess_text: Option<MetricsHook>,
    pub(crate) postprocess_glyphs: Option<MetricsHook>,
    pub(crate) decompose: Option<DecomposeFn>,
    pub(crate) compose: Option<ComposeFn>,
    pub(crate) setup_masks: Option<BufferHook>,
    pub(crate) reorder_marks: Option<fn(&ShapePlan<'_>, &mut Buffer, usize, usize)>,
    pub(crate) gpos_tag: Option<Tag>,
    pub(crate) normalization_preference: NormalizationMode,
    pub(crate) zero_width_marks: ZeroWidthMarks,
    pub(crate) fallback_position: bool,
}

/// `_hb_ot_shaper_default`.
pub(crate) static DEFAULT_SHAPER: ShaperFuncs = ShaperFuncs {
    collect_features: None,
    override_features: None,
    data_create: None,
    preprocess_text: None,
    postprocess_glyphs: None,
    decompose: None,
    compose: None,
    setup_masks: None,
    reorder_marks: None,
    gpos_tag: None,
    normalization_preference: NormalizationMode::Auto,
    zero_width_marks: ZeroWidthMarks::ByGdefLate,
    fallback_position: true,
};

static DUMBER_SHAPER: ShaperFuncs = ShaperFuncs {
    zero_width_marks: ZeroWidthMarks::None,
    fallback_position: false,
    ..DEFAULT_SHAPER
};

impl Shaper {
    /// The hooks of the shaper.
    pub(crate) fn funcs(self) -> &'static ShaperFuncs {
        use crate::shapers;
        match self {
            Shaper::Arabic => &shapers::arabic::ARABIC,
            Shaper::Hangul => &shapers::hangul::HANGUL,
            Shaper::Hebrew => &shapers::hebrew::HEBREW,
            Shaper::Indic => &shapers::indic::INDIC,
            Shaper::Khmer => &shapers::khmer::KHMER,
            Shaper::Myanmar => &shapers::myanmar::MYANMAR,
            Shaper::MyanmarZawgyi => &shapers::myanmar::MYANMAR_ZAWGYI,
            Shaper::Thai => &shapers::thai::THAI,
            Shaper::Use => &shapers::use_::USE,
            Shaper::Default => &DEFAULT_SHAPER,
            Shaper::Dumber => &DUMBER_SHAPER,
        }
    }

    /// `hb_ot_shaper_categorize`.
    pub(crate) fn categorize(
        script: Option<Script>,
        direction: Direction,
        gsub_script: Option<Tag>,
    ) -> Shaper {
        let Some(script) = script else {
            return Shaper::Default;
        };
        let gsub = gsub_script.map_or(0, Tag::to_u32);
        let dflt = Tag(*b"DFLT").to_u32();
        let latn = Tag(*b"latn").to_u32();
        let default_or = |s: Shaper| {
            if gsub == dflt || gsub == latn {
                Shaper::Default
            } else {
                s
            }
        };
        let script_u32 = u32::from_be_bytes(script.tag());
        const ARAB: u32 = u32::from_be_bytes(*b"Arab");
        const SYRC: u32 = u32::from_be_bytes(*b"Syrc");
        const THAI: u32 = u32::from_be_bytes(*b"Thai");
        const LAOO: u32 = u32::from_be_bytes(*b"Laoo");
        const HANG: u32 = u32::from_be_bytes(*b"Hang");
        const HEBR: u32 = u32::from_be_bytes(*b"Hebr");
        const BENG: u32 = u32::from_be_bytes(*b"Beng");
        const DEVA: u32 = u32::from_be_bytes(*b"Deva");
        const GUJR: u32 = u32::from_be_bytes(*b"Gujr");
        const GURU: u32 = u32::from_be_bytes(*b"Guru");
        const KNDA: u32 = u32::from_be_bytes(*b"Knda");
        const MLYM: u32 = u32::from_be_bytes(*b"Mlym");
        const ORYA: u32 = u32::from_be_bytes(*b"Orya");
        const TAML: u32 = u32::from_be_bytes(*b"Taml");
        const TELU: u32 = u32::from_be_bytes(*b"Telu");
        const KHMR: u32 = u32::from_be_bytes(*b"Khmr");
        const MYMR: u32 = u32::from_be_bytes(*b"Mymr");
        const QAAG: u32 = u32::from_be_bytes(*b"Qaag");
        const TIBT: u32 = u32::from_be_bytes(*b"Tibt");
        const MONG: u32 = u32::from_be_bytes(*b"Mong");
        const SINH: u32 = u32::from_be_bytes(*b"Sinh");
        const BUHD: u32 = u32::from_be_bytes(*b"Buhd");
        const HANO: u32 = u32::from_be_bytes(*b"Hano");
        const TGLG: u32 = u32::from_be_bytes(*b"Tglg");
        const TAGB: u32 = u32::from_be_bytes(*b"Tagb");
        const LIMB: u32 = u32::from_be_bytes(*b"Limb");
        const TALE: u32 = u32::from_be_bytes(*b"Tale");
        const BUGI: u32 = u32::from_be_bytes(*b"Bugi");
        const KHAR: u32 = u32::from_be_bytes(*b"Khar");
        const SYLO: u32 = u32::from_be_bytes(*b"Sylo");
        const TFNG: u32 = u32::from_be_bytes(*b"Tfng");
        const BALI: u32 = u32::from_be_bytes(*b"Bali");
        const NKOO: u32 = u32::from_be_bytes(*b"Nkoo");
        const PHAG: u32 = u32::from_be_bytes(*b"Phag");
        const CHAM: u32 = u32::from_be_bytes(*b"Cham");
        const KALI: u32 = u32::from_be_bytes(*b"Kali");
        const LEPC: u32 = u32::from_be_bytes(*b"Lepc");
        const RJNG: u32 = u32::from_be_bytes(*b"Rjng");
        const SAUR: u32 = u32::from_be_bytes(*b"Saur");
        const SUND: u32 = u32::from_be_bytes(*b"Sund");
        const EGYP: u32 = u32::from_be_bytes(*b"Egyp");
        const JAVA: u32 = u32::from_be_bytes(*b"Java");
        const KTHI: u32 = u32::from_be_bytes(*b"Kthi");
        const MTEI: u32 = u32::from_be_bytes(*b"Mtei");
        const LANA: u32 = u32::from_be_bytes(*b"Lana");
        const TAVT: u32 = u32::from_be_bytes(*b"Tavt");
        const BATK: u32 = u32::from_be_bytes(*b"Batk");
        const BRAH: u32 = u32::from_be_bytes(*b"Brah");
        const MAND: u32 = u32::from_be_bytes(*b"Mand");
        const CAKM: u32 = u32::from_be_bytes(*b"Cakm");
        const PLRD: u32 = u32::from_be_bytes(*b"Plrd");
        const SHRD: u32 = u32::from_be_bytes(*b"Shrd");
        const TAKR: u32 = u32::from_be_bytes(*b"Takr");
        const DUPL: u32 = u32::from_be_bytes(*b"Dupl");
        const GRAN: u32 = u32::from_be_bytes(*b"Gran");
        const KHOJ: u32 = u32::from_be_bytes(*b"Khoj");
        const SIND: u32 = u32::from_be_bytes(*b"Sind");
        const MAHJ: u32 = u32::from_be_bytes(*b"Mahj");
        const MANI: u32 = u32::from_be_bytes(*b"Mani");
        const MODI: u32 = u32::from_be_bytes(*b"Modi");
        const HMNG: u32 = u32::from_be_bytes(*b"Hmng");
        const PHLP: u32 = u32::from_be_bytes(*b"Phlp");
        const SIDD: u32 = u32::from_be_bytes(*b"Sidd");
        const TIRH: u32 = u32::from_be_bytes(*b"Tirh");
        const AHOM: u32 = u32::from_be_bytes(*b"Ahom");
        const MULT: u32 = u32::from_be_bytes(*b"Mult");
        const ADLM: u32 = u32::from_be_bytes(*b"Adlm");
        const BHKS: u32 = u32::from_be_bytes(*b"Bhks");
        const MARC: u32 = u32::from_be_bytes(*b"Marc");
        const NEWA: u32 = u32::from_be_bytes(*b"Newa");
        const GONM: u32 = u32::from_be_bytes(*b"Gonm");
        const SOYO: u32 = u32::from_be_bytes(*b"Soyo");
        const ZANB: u32 = u32::from_be_bytes(*b"Zanb");
        const DOGR: u32 = u32::from_be_bytes(*b"Dogr");
        const GONG: u32 = u32::from_be_bytes(*b"Gong");
        const ROHG: u32 = u32::from_be_bytes(*b"Rohg");
        const MAKA: u32 = u32::from_be_bytes(*b"Maka");
        const MEDF: u32 = u32::from_be_bytes(*b"Medf");
        const SOGO: u32 = u32::from_be_bytes(*b"Sogo");
        const SOGD: u32 = u32::from_be_bytes(*b"Sogd");
        const ELYM: u32 = u32::from_be_bytes(*b"Elym");
        const NAND: u32 = u32::from_be_bytes(*b"Nand");
        const HMNP: u32 = u32::from_be_bytes(*b"Hmnp");
        const WCHO: u32 = u32::from_be_bytes(*b"Wcho");
        const CHRS: u32 = u32::from_be_bytes(*b"Chrs");
        const DIAK: u32 = u32::from_be_bytes(*b"Diak");
        const KITS: u32 = u32::from_be_bytes(*b"Kits");
        const YEZI: u32 = u32::from_be_bytes(*b"Yezi");
        const CPMN: u32 = u32::from_be_bytes(*b"Cpmn");
        const OUGR: u32 = u32::from_be_bytes(*b"Ougr");
        const TNSA: u32 = u32::from_be_bytes(*b"Tnsa");
        const TOTO: u32 = u32::from_be_bytes(*b"Toto");
        const VITH: u32 = u32::from_be_bytes(*b"Vith");
        const KAWI: u32 = u32::from_be_bytes(*b"Kawi");
        const NAGM: u32 = u32::from_be_bytes(*b"Nagm");
        const GARA: u32 = u32::from_be_bytes(*b"Gara");
        const GUKH: u32 = u32::from_be_bytes(*b"Gukh");
        const KRAI: u32 = u32::from_be_bytes(*b"Krai");
        const ONAO: u32 = u32::from_be_bytes(*b"Onao");
        const SUNU: u32 = u32::from_be_bytes(*b"Sunu");
        const TODR: u32 = u32::from_be_bytes(*b"Todr");
        const TUTG: u32 = u32::from_be_bytes(*b"Tutg");
        const BERF: u32 = u32::from_be_bytes(*b"Berf");
        const SIDT: u32 = u32::from_be_bytes(*b"Sidt");
        const TAYO: u32 = u32::from_be_bytes(*b"Tayo");
        const TOLS: u32 = u32::from_be_bytes(*b"Tols");
        const JURC: u32 = u32::from_be_bytes(*b"Jurc");
        const PCUN: u32 = u32::from_be_bytes(*b"Pcun");
        const SEAL: u32 = u32::from_be_bytes(*b"Seal");
        match script_u32 {
            ARAB | SYRC => {
                if (gsub != dflt || script_u32 == ARAB) && direction.is_horizontal() {
                    Shaper::Arabic
                } else {
                    Shaper::Default
                }
            }
            THAI | LAOO => Shaper::Thai,
            HANG => Shaper::Hangul,
            HEBR => Shaper::Hebrew,
            BENG | DEVA | GUJR | GURU | KNDA | MLYM | ORYA | TAML | TELU => {
                if gsub & 0xFF == u32::from(b'3') && gsub != dflt && gsub != latn {
                    Shaper::Use
                } else {
                    default_or(Shaper::Indic)
                }
            }
            KHMR => Shaper::Khmer,
            MYMR => {
                if gsub == Tag(*b"mymr").to_u32() {
                    Shaper::Default
                } else {
                    default_or(Shaper::Myanmar)
                }
            }
            QAAG => Shaper::MyanmarZawgyi,
            TIBT | MONG | SINH | BUHD | HANO | TGLG | TAGB | LIMB | TALE | BUGI | KHAR | SYLO
            | TFNG | BALI | NKOO | PHAG | CHAM | KALI | LEPC | RJNG | SAUR | SUND | EGYP | JAVA
            | KTHI | MTEI | LANA | TAVT | BATK | BRAH | MAND | CAKM | PLRD | SHRD | TAKR | DUPL
            | GRAN | KHOJ | SIND | MAHJ | MANI | MODI | HMNG | PHLP | SIDD | TIRH | AHOM | MULT
            | ADLM | BHKS | MARC | NEWA | GONM | SOYO | ZANB | DOGR | GONG | ROHG | MAKA | MEDF
            | SOGO | SOGD | ELYM | NAND | HMNP | WCHO | CHRS | DIAK | KITS | YEZI | CPMN | OUGR
            | TNSA | TOTO | VITH | KAWI | NAGM | GARA | GUKH | KRAI | ONAO | SUNU | TODR | TUTG
            | BERF | SIDT | TAYO | TOLS | JURC | PCUN | SEAL => default_or(Shaper::Use),
            _ => Shaper::Default,
        }
    }
}

/// `hb_ot_shape_planner_t`: what a shaper's `collect_features` and
/// `override_features` see.
pub(crate) struct Planner<'l, 'a> {
    pub(crate) props: &'l ResolvedProperties,
    pub(crate) map: MapBuilder<'l, 'a>,
    pub(crate) shaper: Shaper,
}

/// The chosen scripts and language systems of `GSUB` and `GPOS` (index
/// 0 and 1): `hb_ot_layout_table_select_script` and
/// `hb_ot_layout_script_select_language` for a list of script and
/// language tags.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct LayoutSelection {
    /// Whether one of the script tags was found (not a fallback to
    /// `DFLT`, `dflt` or `latn`).
    pub found_script: [bool; 2],
    /// The ScriptRecord index; `None` when there is none.
    pub script_index: [Option<usize>; 2],
    /// The script tag chosen.
    pub chosen_script: [Option<Tag>; 2],
    /// The LangSysRecord index; `None` for the default language system.
    pub language_index: [Option<usize>; 2],
}

/// Selects the script and language system in `GSUB` and `GPOS` as a
/// plan does, for the given tags in preference order.
pub fn layout_selection(
    font: &Font<'_>,
    script_tags: &[Tag],
    language_tags: &[Tag],
) -> LayoutSelection {
    let layout = Layout::for_script_selection(font);
    let b = MapBuilder::new(&layout, script_tags, language_tags);
    LayoutSelection {
        found_script: b.found_script,
        script_index: b.script_index,
        chosen_script: b.chosen_script,
        language_index: b.language_index,
    }
}

/// FeatureVariations state for one layout table at an instance position.
#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct VariationSelection {
    /// First matching FeatureVariationRecord, if any.
    pub index: Option<u32>,
    /// Sorted distinct offsets of true, non-null lookup conditions.
    pub lookup_conditions: Vec<u32>,
}

fn layout_has_chain_classes(layout: &Layout<'_>) -> bool {
    let gsub_has = layout.gsub.lookups.iter().any(|slot| match slot {
        crate::layout::LookupSlot::Prepared(l) => l.subtables.iter().any(|s| {
            matches!(
                s.table,
                SubstSubtable::ChainContext(
                    sofel_font::read::layout::ChainedSequenceContext::Classes { .. }
                )
            )
        }),
        crate::layout::LookupSlot::Deferred => false,
    });
    let gpos_has = layout.gpos.lookups.iter().any(|slot| match slot {
        crate::layout::LookupSlot::Prepared(l) => l.subtables.iter().any(|s| {
            matches!(
                s.table,
                PosSubtable::ChainContext(
                    sofel_font::read::layout::ChainedSequenceContext::Classes { .. }
                )
            )
        }),
        crate::layout::LookupSlot::Deferred => false,
    });
    gsub_has || gpos_has
}

/// Compile-time/plan-time fast-path capabilities derived during `ShapePlan` construction (ADR 0256).
#[derive(Clone, Copy, Debug)]
pub(crate) struct FastShapeCaps {
    pub(crate) is_default_ltr: bool,
    pub(crate) needs_class_cache: bool,
    pub(crate) no_gsub_gpos: bool,
    pub(crate) no_aat_or_origin: bool,
    pub(crate) has_range_user_features: bool,
    pub(crate) short_warm_gsub: bool,
}

/// Reusable builder sharing `sanitize::assess` and parsed layout headers across
/// multiple [`ShapePlan`] constructions on the same [`Font`] (ADR 0256).
#[derive(Clone, Debug)]
pub struct ShapePlanBuilder<'a> {
    font: Font<'a>,
    tables: ShapingTables<'a>,
    layout: Layout<'a>,
}

impl<'a> ShapePlanBuilder<'a> {
    /// Parses `GDEF`, `GSUB`, and `GPOS` admission and list headers once for `font`.
    pub fn new(font: Font<'a>) -> Self {
        let font = font.with_shaping_tables();
        let tables = font.shaping_tables();
        let (layout, _) = Layout::for_planning_with_tables(&font, tables);
        Self {
            font,
            tables,
            layout,
        }
    }

    /// Returns the cached font (with embedded [`ShapingTables`]).
    pub fn font(&self) -> Font<'a> {
        self.font
    }

    /// Builds a [`ShapePlan`] at `location` for `props` and `features` without
    /// re-running `sanitize::assess` or re-parsing `GDEF`/`GSUB`/`GPOS` headers.
    pub fn build(
        &self,
        location: &Location<'_>,
        props: ResolvedProperties,
        features: &[Feature],
    ) -> ShapePlan<'a> {
        let instance = self.font.instance(location);
        ShapePlan::new_from_layout(
            instance,
            self.tables,
            self.layout.clone(),
            props,
            features,
            true,
        )
    }
}

/// A shaping plan: everything about how to shape with a font, segment
/// properties and features that does not depend on the text. Immutable,
/// and shareable between threads.
#[derive(Clone, Debug)]
#[allow(dead_code)] // Some items serve the shapers of ADR 0024.
pub struct ShapePlan<'a> {
    pub(crate) props: ResolvedProperties,
    pub(crate) user_features: Vec<Feature>,
    variations_index: [VariationSelection; 2],
    pub(crate) shaper: Shaper,
    pub(crate) map: Map,
    pub(crate) layout: Layout<'a>,
    pub(crate) data: ShaperData,
    pub(crate) fast_caps: FastShapeCaps,

    pub(crate) frac_mask: Mask,
    pub(crate) numr_mask: Mask,
    pub(crate) dnom_mask: Mask,
    pub(crate) has_frac: bool,
    pub(crate) rtlm_mask: Mask,
    pub(crate) has_vert: bool,
    pub(crate) kern_mask: Mask,
    pub(crate) requested_kerning: bool,
    pub(crate) fallback_glyph_classes: bool,
    pub(crate) morx: Option<Vec<crate::aat::Chain<'a>>>,
    pub(crate) kerx: Option<Vec<crate::aat::kerning::Subtable<'a>>>,
    pub(crate) legacy_kern: Option<Vec<crate::aat::kerning::Subtable<'a>>>,
    pub(crate) tracking: Option<sofel_font::read::trak::Trak<'a>>,
    pub(crate) apply_gpos: bool,
    pub(crate) apply_fallback_kern: bool,
    pub(crate) zero_marks: bool,
    pub(crate) has_gpos_mark: bool,
    pub(crate) adjust_mark_positioning_when_zeroing: bool,
    pub(crate) fallback_mark_positioning: bool,
    /// The chained context rule sets prepared by
    /// [`ShapePlan::with_prepared_chain_rules`] (root ADR 0127); `None`
    /// for a plan that did not ask.
    pub(crate) chain_rules: Option<crate::layout::chain_rules::PreparedChainRules<'a>>,
}

/// The features every plan starts with (`common_features`).
const COMMON_FEATURES: [([u8; 4], u32); 7] = [
    (*b"abvm", flags::GLOBAL),
    (*b"blwm", flags::GLOBAL),
    (*b"ccmp", flags::GLOBAL),
    (*b"locl", flags::GLOBAL),
    (*b"mark", flags::GLOBAL_MANUAL_JOINERS),
    (*b"mkmk", flags::GLOBAL_MANUAL_JOINERS),
    (*b"rlig", flags::GLOBAL),
];

/// The features of horizontal text (`horizontal_features`).
const HORIZONTAL_FEATURES: [([u8; 4], u32); 7] = [
    (*b"calt", flags::GLOBAL),
    (*b"clig", flags::GLOBAL),
    (*b"curs", flags::GLOBAL),
    (*b"dist", flags::GLOBAL),
    (*b"kern", flags::GLOBAL_HAS_FALLBACK),
    (*b"liga", flags::GLOBAL),
    (*b"rclt", flags::GLOBAL),
];

/// `hb_ot_shape_collect_features`.
fn collect_features(planner: &mut Planner<'_, '_>, user_features: &[Feature]) {
    let funcs = planner.shaper.funcs();
    let map = &mut planner.map;
    map.is_simple = true;
    if funcs.collect_features.is_none()
        && user_features.is_empty()
        && funcs.override_features.is_none()
    {
        let dir = planner.props.direction;
        let horiz = dir.is_horizontal();
        map.add_gsub_pause(None);
        map.enable_feature(Tag(*b"BUZZ"), flags::NONE, 1);
        map.enable_feature(Tag(*b"Buzz"), flags::NONE, 1);
        map.enable_feature(Tag(*b"HARF"), flags::NONE, 1);
        map.enable_feature(Tag(*b"Harf"), flags::NONE, 1);
        map.add_feature(Tag(*b"abvm"), flags::GLOBAL, 1);
        map.add_feature(Tag(*b"blwm"), flags::GLOBAL, 1);
        if horiz {
            map.add_feature(Tag(*b"calt"), flags::GLOBAL, 1);
        }
        map.add_feature(Tag(*b"ccmp"), flags::GLOBAL, 1);
        if horiz {
            map.add_feature(Tag(*b"clig"), flags::GLOBAL, 1);
            map.add_feature(Tag(*b"curs"), flags::GLOBAL, 1);
            map.add_feature(Tag(*b"dist"), flags::GLOBAL, 1);
        }
        map.add_feature(Tag(*b"dnom"), flags::NONE, 1);
        map.add_feature(Tag(*b"frac"), flags::NONE, 1);
        if horiz {
            map.add_feature(Tag(*b"kern"), flags::GLOBAL_HAS_FALLBACK, 1);
            map.add_feature(Tag(*b"liga"), flags::GLOBAL, 1);
        }
        map.add_feature(Tag(*b"locl"), flags::GLOBAL, 1);
        if dir == Direction::Ltr {
            map.enable_feature(Tag(*b"ltra"), flags::NONE, 1);
            map.enable_feature(Tag(*b"ltrm"), flags::NONE, 1);
        }
        map.add_feature(Tag(*b"mark"), flags::GLOBAL_MANUAL_JOINERS, 1);
        map.add_feature(Tag(*b"mkmk"), flags::GLOBAL_MANUAL_JOINERS, 1);
        map.add_feature(Tag(*b"numr"), flags::NONE, 1);
        map.enable_feature(Tag(*b"rand"), flags::RANDOM, crate::layout::map::MAX_VALUE);
        if horiz {
            map.add_feature(Tag(*b"rclt"), flags::GLOBAL, 1);
        }
        map.add_feature(Tag(*b"rlig"), flags::GLOBAL, 1);
        if dir == Direction::Rtl {
            map.enable_feature(Tag(*b"rtla"), flags::NONE, 1);
            map.add_feature(Tag(*b"rtlm"), flags::NONE, 1);
        }
        map.add_feature_at_stage(Tag(*b"rvrn"), flags::GLOBAL, 1, [0, 0]);
        if !horiz {
            map.enable_feature(Tag(*b"vert"), flags::GLOBAL_SEARCH, 1);
        }
        return;
    }
    map.enable_feature(Tag(*b"rvrn"), flags::NONE, 1);
    map.add_gsub_pause(None);
    match planner.props.direction {
        Direction::Ltr => {
            map.enable_feature(Tag(*b"ltra"), flags::NONE, 1);
            map.enable_feature(Tag(*b"ltrm"), flags::NONE, 1);
        }
        Direction::Rtl => {
            map.enable_feature(Tag(*b"rtla"), flags::NONE, 1);
            map.add_feature(Tag(*b"rtlm"), flags::NONE, 1);
        }
        Direction::Ttb | Direction::Btt => {}
    }
    map.add_feature(Tag(*b"frac"), flags::NONE, 1);
    map.add_feature(Tag(*b"numr"), flags::NONE, 1);
    map.add_feature(Tag(*b"dnom"), flags::NONE, 1);
    map.enable_feature(Tag(*b"rand"), flags::RANDOM, crate::layout::map::MAX_VALUE);
    map.enable_feature(Tag(*b"Harf"), flags::NONE, 1);
    map.enable_feature(Tag(*b"HARF"), flags::NONE, 1);
    if let Some(f) = funcs.collect_features {
        planner.map.is_simple = false;
        f(planner);
    }
    let map = &mut planner.map;
    map.enable_feature(Tag(*b"Buzz"), flags::NONE, 1);
    map.enable_feature(Tag(*b"BUZZ"), flags::NONE, 1);
    for (tag, f) in COMMON_FEATURES {
        map.add_feature(Tag(tag), f, 1);
    }
    if planner.props.direction.is_horizontal() {
        for (tag, f) in HORIZONTAL_FEATURES {
            map.add_feature(Tag(tag), f, 1);
        }
    } else {
        map.enable_feature(Tag(*b"vert"), flags::GLOBAL_SEARCH, 1);
    }
    if !user_features.is_empty() {
        map.is_simple = false;
    }
    for f in user_features {
        let flag = if f.is_global() {
            flags::GLOBAL
        } else {
            flags::NONE
        };
        map.add_feature(f.tag, flag, f.value);
    }
    if let Some(f) = funcs.override_features {
        f(planner);
    }
}

#[derive(Default)]
struct AatTables<'a> {
    morx: Option<&'a [u8]>,
    mort: Option<&'a [u8]>,
    ltag: Option<&'a [u8]>,
    feat: Option<&'a [u8]>,
    kerx: Option<&'a [u8]>,
    ankr: Option<&'a [u8]>,
    kern: Option<&'a [u8]>,
    trak: Option<&'a [u8]>,
    stat: Option<&'a [u8]>,
}

impl<'a> AatTables<'a> {
    /// Collects all AAT and `STAT` tables consulted by `ShapePlan::new` in one
    /// pass over the SFNT directory, preserving first-match semantics.
    fn collect(sfnt: &sofel_font::read::sfnt::Sfnt<'a>) -> Self {
        let mut t = Self::default();
        let mut seen = 0u16;
        let file = sfnt.file();
        for r in sfnt.records() {
            const MORX: u32 = u32::from_be_bytes(*b"morx");
            const MORT: u32 = u32::from_be_bytes(*b"mort");
            const LTAG: u32 = u32::from_be_bytes(*b"ltag");
            const FEAT: u32 = u32::from_be_bytes(*b"feat");
            const KERX: u32 = u32::from_be_bytes(*b"kerx");
            const ANKR: u32 = u32::from_be_bytes(*b"ankr");
            const KERN: u32 = u32::from_be_bytes(*b"kern");
            const TRAK: u32 = u32::from_be_bytes(*b"trak");
            const STAT: u32 = u32::from_be_bytes(*b"STAT");
            let (bit, slot) = match r.tag.to_u32() {
                MORX => (1 << 0, &mut t.morx),
                MORT => (1 << 1, &mut t.mort),
                LTAG => (1 << 2, &mut t.ltag),
                FEAT => (1 << 3, &mut t.feat),
                KERX => (1 << 4, &mut t.kerx),
                ANKR => (1 << 5, &mut t.ankr),
                KERN => (1 << 6, &mut t.kern),
                TRAK => (1 << 7, &mut t.trak),
                STAT => (1 << 8, &mut t.stat),
                _ => continue,
            };
            if seen & bit == 0 {
                seen |= bit;
                *slot = r.data(file);
            }
        }
        t
    }
}

impl<'a> ShapePlan<'a> {
    /// Plans shaping with `font` for `props` and `features` (ADR 0020):
    /// the `GSUB` and `GPOS` script and language system, the shaper,
    /// the features and their mask bits, the lookups of each stage, and
    /// how to position (`hb_ot_shape_plan_t::init0` and
    /// `hb_ot_shape_planner_t::compile`, including AAT substitution and positioning). The reachable lookups' subtables are read
    /// and their digests built here, once (ADR 0252).
    pub fn new(
        instance: Instance<'_, 'a, '_, '_>,
        props: ResolvedProperties,
        features: &[Feature],
    ) -> ShapePlan<'a> {
        Self::new_with_tables(instance, instance.font().shaping_tables(), props, features)
    }

    /// Plans shaping like [`ShapePlan::new`], reusing pre-assessed layout
    /// slices from [`ShapingTables`] without re-running `sanitize::assess`
    /// or re-evaluating `GDEF` (root ADR 0244).
    pub fn new_with_tables(
        instance: Instance<'_, 'a, '_, '_>,
        tables: ShapingTables<'a>,
        props: ResolvedProperties,
        features: &[Feature],
    ) -> ShapePlan<'a> {
        Self::new_inner(instance, tables, props, features, true)
    }

    #[cfg(test)]
    pub(crate) fn new_with_full_layout(
        instance: Instance<'_, 'a, '_, '_>,
        props: ResolvedProperties,
        features: &[Feature],
    ) -> ShapePlan<'a> {
        Self::new_inner(
            instance,
            instance.font().shaping_tables(),
            props,
            features,
            false,
        )
    }

    fn new_inner(
        instance: Instance<'_, 'a, '_, '_>,
        tables: ShapingTables<'a>,
        props: ResolvedProperties,
        features: &[Feature],
        selective: bool,
    ) -> ShapePlan<'a> {
        let font = instance.font();
        let layout = if selective {
            Layout::for_planning_with_tables(font, tables).0
        } else {
            let mut l = Layout::from_shaping_tables(font, tables);
            l.gdef.prepare_mark_index();
            l.gdef.prepare_glyph_class_index();
            l
        };
        Self::new_from_layout(instance, tables, layout, props, features, selective)
    }

    fn new_from_layout(
        instance: Instance<'_, 'a, '_, '_>,
        tables: ShapingTables<'a>,
        mut layout: Layout<'a>,
        props: ResolvedProperties,
        features: &[Feature],
        selective: bool,
    ) -> ShapePlan<'a> {
        let font = instance.font();
        let aat = AatTables::collect(&font.sfnt());
        let variations_index =
            if layout.gsub.variations.is_none() && layout.gpos.variations.is_none() {
                [VariationSelection::default(), VariationSelection::default()]
            } else {
                Self::variations_index_with_tables(
                    instance,
                    || tables.gdef(),
                    [layout.gsub.variations, layout.gpos.variations],
                )
            };
        let (script_tags, script_len, language_tags, lang_len) =
            ot_tags_from_script_and_language_inline(props.script, props.language.as_ref());
        let mut builder = MapBuilder::new(
            &layout,
            script_tags.get(..script_len).unwrap_or_default(),
            language_tags.get(..lang_len).unwrap_or_default(),
        );
        builder.variations_index = variations_index;
        let morx = if props.direction.is_horizontal() || !layout.gsub.has_data {
            [(aat.morx, false), (aat.mort, true)]
                .into_iter()
                .find_map(|(data, legacy)| {
                    let data = data?;
                    crate::aat::chains(
                        data,
                        font.num_glyphs(),
                        legacy,
                        aat.ltag.and_then(sofel_font::read::ltag::Ltag::new),
                        props.language.as_ref(),
                        &crate::aat::features::Selections::new(features, aat.feat),
                    )
                })
        } else {
            None
        };
        let shaper = Shaper::categorize(props.script, props.direction, builder.chosen_script[GSUB]);
        let script_funcs = shaper.funcs();
        let use_morx = morx.is_some();
        let shaper = if use_morx && shaper != Shaper::Default {
            Shaper::Dumber
        } else {
            shaper
        };
        let funcs = shaper.funcs();
        let mut planner = Planner {
            props: &props,
            map: builder,
            shaper,
        };
        collect_features(&mut planner, features);
        let (map, variations_index) = planner.map.compile();

        let frac_mask = map.one_mask(Tag(*b"frac"));
        let numr_mask = map.one_mask(Tag(*b"numr"));
        let dnom_mask = map.one_mask(Tag(*b"dnom"));
        let kern_tag = if props.direction.is_horizontal() {
            Tag(*b"kern")
        } else {
            Tag(*b"vkrn")
        };
        let kern_feat = map.feature(kern_tag);
        let kern_mask = kern_feat.map_or(0, |f| f.mask);
        let disable_gpos = funcs
            .gpos_tag
            .is_some_and(|t| Some(t) != map.chosen_script[GPOS]);
        let has_gpos = !disable_gpos && layout.gpos.has_data;
        let has_gsub = morx.is_none() && layout.gsub.has_data;
        let has_gpos_kern = has_gpos
            && kern_feat
                .and_then(|f| f.index.get(GPOS).copied().flatten())
                .is_some();
        let candidate = (!(has_gsub && has_gpos_kern))
            .then(|| {
                aat.kerx
                    .and_then(|t| crate::aat::kerning::read(t, aat.ankr, font.num_glyphs()))
            })
            .flatten();
        let apply_gpos = has_gpos && (candidate.is_none() || has_gsub);
        if !selective {
            if apply_gpos {
                layout.prepare_selected_gpos_indexes(&map.lookups[GPOS]);
            }
            layout.prepare_context_coverages(
                &map.lookups[GSUB],
                if apply_gpos { &map.lookups[GPOS] } else { &[] },
            );
        }
        let kerx = candidate.filter(|_| !apply_gpos || !has_gpos_kern);
        let has_kerx = kerx.is_some();
        let script_fallback_position = script_funcs.fallback_position;
        let legacy_kern =
            (script_fallback_position && !has_kerx && (!apply_gpos || !has_gpos_kern))
                .then(|| aat.kern.and_then(crate::aat::kerning::legacy))
                .flatten();
        let apply_fallback_kern =
            script_fallback_position && !apply_gpos && !has_kerx && legacy_kern.is_none();
        let adjust = !apply_gpos
            && !has_kerx
            && !legacy_kern
                .as_deref()
                .is_some_and(crate::aat::kerning::cross_stream);
        let has_legacy_machine = legacy_kern
            .as_deref()
            .is_some_and(crate::aat::kerning::has_machine);
        let tracking = aat
            .trak
            .filter(|_| {
                aat.stat
                    .is_some_and(|t| sofel_font::read::stat::Stat::new(t).is_ok())
            })
            .and_then(sofel_font::read::trak::Trak::new);
        let fallback_mark_positioning = adjust && script_fallback_position;
        let no_gsub_gpos = map.lookups[GSUB].is_empty()
            && map.stages[GSUB].iter().all(|s| s.pause.is_none())
            && (!apply_gpos
                || (map.lookups[GPOS].is_empty()
                    && map.stages[GPOS].iter().all(|s| s.pause.is_none())));
        let no_aat_or_origin = morx.is_none()
            && kerx.is_none()
            && legacy_kern.is_none()
            && tracking.is_none()
            && !apply_fallback_kern
            && !fallback_mark_positioning;
        let fast_caps = FastShapeCaps {
            is_default_ltr: shaper == Shaper::Default && props.direction == Direction::Ltr,
            needs_class_cache: !selective && layout_has_chain_classes(&layout),
            no_gsub_gpos,
            no_aat_or_origin,
            has_range_user_features: features.iter().any(|f| !f.is_global()),
            short_warm_gsub: !props.direction.is_vertical()
                && map.lookups[GSUB].len() <= 40
                && !matches!(
                    shaper,
                    Shaper::Indic | Shaper::Khmer | Shaper::Use | Shaper::Hebrew
                ),
        };
        let mut plan = ShapePlan {
            morx,
            kerx,
            legacy_kern,
            tracking,
            fallback_glyph_classes: !layout.gdef.has_glyph_classes(),
            props,
            user_features: features.to_vec(),
            variations_index,
            shaper,
            frac_mask,
            numr_mask,
            dnom_mask,
            has_frac: frac_mask != 0 || (numr_mask != 0 && dnom_mask != 0),
            rtlm_mask: map.one_mask(Tag(*b"rtlm")),
            has_vert: map.one_mask(Tag(*b"vert")) != 0,
            kern_mask,
            requested_kerning: kern_mask != 0,
            apply_gpos,
            apply_fallback_kern,
            zero_marks: !has_kerx
                && !has_legacy_machine
                && script_funcs.zero_width_marks != ZeroWidthMarks::None,
            has_gpos_mark: map.one_mask(Tag(*b"mark")) != 0,
            adjust_mark_positioning_when_zeroing: adjust && !use_morx,
            fallback_mark_positioning,
            map,
            layout,
            data: ShaperData::None,
            fast_caps,
            chain_rules: None,
        };
        if let Some(f) = funcs.data_create {
            plan.data = f(&plan, font);
        }
        plan
    }

    /// Eagerly builds GDEF indexes, reachable `LookupAccel` digests, GPOS
    /// `PairIndex`es, and `ContextCoverages` for callers that share a plan
    /// across threads without per-buffer warmup (ADR 0256).
    #[must_use]
    pub fn with_eager_lookups(mut self) -> Self {
        self.layout.gdef.prepare_mark_index();
        self.layout.gdef.prepare_glyph_class_index();
        let lists = self.layout.planning_lists();
        self.layout.prepare_selected_lookups(
            lists,
            &self.map.lookups[GSUB],
            self.apply_gpos.then_some(&self.map.lookups[GPOS][..]),
        );
        self.layout.prepare_context_coverages(
            &self.map.lookups[GSUB],
            if self.apply_gpos {
                &self.map.lookups[GPOS]
            } else {
                &[]
            },
        );
        self.fast_caps.needs_class_cache = layout_has_chain_classes(&self.layout);
        self
    }

    /// Prepares the rules of the chained context rule sets reachable from
    /// the plan's `GSUB` and `GPOS` lookups (including nested lookups
    /// reached via `SequenceLookupRecord`, ADR 0242) for a caller that
    /// shapes many runs with the plan (root ADR 0127): the readable
    /// rules of each set that selects them by glyph or class are kept as
    /// views over the font data, up to 65,536 rules and 8 MiB in all
    /// (root ADR 0123, ADR 0242). Shaping with the returned plan gives
    /// the same output as with `self`; a set that does not fit is
    /// evaluated while shaping without heap allocation. A plan already
    /// prepared is returned as it is.
    #[must_use]
    pub fn with_prepared_chain_rules(self) -> Self {
        if self.chain_rules.is_some() {
            return self;
        }
        let gpos: &[_] = if self.apply_gpos {
            &self.map.lookups[GPOS]
        } else {
            &[]
        };
        let chain_rules = crate::layout::chain_rules::PreparedChainRules::new(
            &self.layout,
            [&self.map.lookups[GSUB], gpos],
            crate::layout::chain_rules::MAX_PREPARED_CHAIN_RULES,
        );
        ShapePlan {
            chain_rules: Some(chain_rules),
            ..self
        }
    }

    /// The shaper HarfBuzz would pick (`hb_ot_shaper_categorize`).
    pub fn shaper(&self) -> Shaper {
        self.shaper
    }

    /// What the plan was made from, for the caller to compare when it
    /// keeps plans: the segment properties and the features.
    pub fn key(&self) -> (ResolvedProperties, Vec<Feature>, [VariationSelection; 2]) {
        (
            self.props.clone(),
            self.user_features.clone(),
            self.variations_index.clone(),
        )
    }

    /// The GSUB and GPOS FeatureVariations record indices for an instance.
    pub fn variations_index_for(instance: Instance<'_, '_, '_, '_>) -> [VariationSelection; 2] {
        let font = instance.font();
        let variations = [Tag(*b"GSUB"), Tag(*b"GPOS")].map(|tag| {
            font.table(tag)
                .and_then(|data| LayoutTable::new(data).ok())
                .and_then(|table| table.feature_variations().ok().flatten())
        });
        Self::variations_index_with_tables(
            instance,
            || font.shaping_table(Tag(*b"GDEF")),
            variations,
        )
    }

    fn variations_index_with_tables<'b>(
        instance: Instance<'_, 'b, '_, '_>,
        gdef_table: impl Fn() -> Option<&'b [u8]>,
        variations: [Option<sofel_font::read::feature_variations::FeatureVariations<'b>>; 2],
    ) -> [VariationSelection; 2] {
        let location = instance.location();
        let gdef_store: OnceCell<Option<ItemVariationStore<'b>>> = OnceCell::new();
        let delta = |outer, inner| {
            if !location.hb_nonzero() {
                0.0
            } else {
                let store = gdef_store.get_or_init(|| {
                    gdef_table().and_then(|d| Gdef::new(d).ok()?.variation_store().ok().flatten())
                });
                store
                    .as_ref()
                    .and_then(|s| {
                        instance
                            .item_delta_with_store::<HbF64>(StoreKind::Gdef, s, outer, inner)
                            .ok()
                    })
                    .unwrap_or(0.0)
            }
        };
        variations.map(|fv| {
            let Some(variations) = fv else {
                return VariationSelection::default();
            };
            VariationSelection {
                index: crate::layout::variations::find_index(
                    variations,
                    location.coords_normalized(),
                    delta,
                ),
                lookup_conditions: if variations.lookup_record_count() == 0 {
                    Vec::new()
                } else {
                    crate::layout::variations::collect_lookup_conditions(
                        variations,
                        location.coords_normalized(),
                        &delta,
                    )
                },
            }
        })
    }

    /// The hooks of the plan's shaper.
    pub(crate) fn funcs(&self) -> &'static ShaperFuncs {
        self.shaper.funcs()
    }

    /// The `GSUB` (0) and `GPOS` (1) script tags chosen.
    pub fn chosen_scripts(&self) -> [Option<Tag>; 2] {
        self.map.chosen_script
    }

    /// The features in the map, by tag, with their mask, shift and
    /// whether a lookup was found for them (for tests and dumps).
    pub fn feature_masks(&self) -> Vec<(Tag, u32, u32, bool)> {
        self.map
            .features
            .iter()
            .map(|f| (f.tag, f.mask, f.shift, !f.needs_fallback))
            .collect()
    }

    /// The lookups of `GSUB` (table 0) or `GPOS` (table 1) per stage, in
    /// application order: `(lookup index, mask)` lists.
    pub fn stage_lookups(&self, table: usize) -> Vec<Vec<(u16, u32)>> {
        let (Some(stages), Some(lookups)) =
            (self.map.stages.get(table), self.map.lookups.get(table))
        else {
            return Vec::new();
        };
        let mut start = 0usize;
        stages
            .iter()
            .map(|s| {
                let v = lookups
                    .get(start..s.last_lookup)
                    .unwrap_or_default()
                    .iter()
                    .map(|l| (l.index, l.mask))
                    .collect();
                start = s.last_lookup;
                v
            })
            .collect()
    }

    /// The global mask: the bits every character starts with.
    pub fn global_mask(&self) -> u32 {
        self.map.global_mask
    }
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]
mod adr0252_tests {
    extern crate std;

    use alloc::vec;
    use alloc::vec::Vec;
    use sofel_font::Font;
    use sofel_font::read::Tag;
    use sofel_unicode::Script;

    use super::{Direction, Feature, Layout, ResolvedProperties, ShapePlan, Shaper};
    use crate::{Scale, UnicodeBuffer, shape};

    fn assert_shape_parity(
        font: &Font<'_>,
        props: ResolvedProperties,
        features: &[Feature],
        text: &str,
    ) {
        let selective = ShapePlan::new(font.default_instance(), props.clone(), features);
        let full = ShapePlan::new_with_full_layout(font.default_instance(), props, features);
        for prepared in [false, true] {
            let (s_plan, f_plan) = if prepared {
                (
                    selective.clone().with_prepared_chain_rules(),
                    full.clone().with_prepared_chain_rules(),
                )
            } else {
                (selective.clone(), full.clone())
            };
            let run = |plan: &ShapePlan<'_>| {
                let mut buf = UnicodeBuffer::new();
                buf.push_utf8(text.as_bytes(), 0, None);
                let out = shape(font.default_instance(), &Scale::unscaled(font), plan, buf);
                (out.glyph_infos().to_vec(), out.glyph_positions().to_vec())
            };
            assert_eq!(
                run(&s_plan),
                run(&f_plan),
                "prepared={prepared} text={text:?}"
            );
        }
    }

    #[test]
    fn adr0252_i4_i5_corpus_selective_plans_match_full_layout_and_skip_unused_lookups() {
        let root = std::env::var_os("SOFEL_TESTDATA").map_or_else(
            || std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"),
            std::path::PathBuf::from,
        );
        let cases: [(&str, Direction, &[u8; 4], &str); 6] = [
            (
                "harfbuzz/perf/fonts/Gulzar-Regular.ttf",
                Direction::Rtl,
                b"Arab",
                "بسم الله الرحمن الرحيم",
            ),
            (
                "harfbuzz/test/subset/data/fonts/SourceSerifVariable-Roman.ttf",
                Direction::Ltr,
                b"Latn",
                "office first",
            ),
            (
                "harfbuzz/perf/fonts/NotoSansDuployan-Regular.otf",
                Direction::Ltr,
                b"Dupl",
                "\u{1BC00}\u{1BC20}\u{1BC41}",
            ),
            (
                "harfbuzz/perf/fonts/Amiri-Regular.ttf",
                Direction::Rtl,
                b"Arab",
                "سلام عليكم",
            ),
            (
                "harfbuzz/test/subset/data/fonts/NotoSansDevanagari-Regular.ttf",
                Direction::Ltr,
                b"Deva",
                "क्षत्रिय",
            ),
            (
                "harfbuzz/test/subset/data/fonts/NotoSerifMyanmar-Regular.otf",
                Direction::Ltr,
                b"Mymr",
                "မြန်မာ",
            ),
        ];
        let mut checked = 0usize;
        for (rel, dir, script, text) in cases {
            let path = root.join(rel);
            let Ok(bytes) = std::fs::read(&path) else {
                assert!(
                    std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
                    "missing {}; run scripts/fetch-testdata.sh",
                    path.display()
                );
                continue;
            };
            checked += 1;
            let font = Font::new(&bytes, 0).unwrap();
            let props = ResolvedProperties {
                direction: dir,
                script: Script::from_iso15924(script),
                language: None,
            };
            let selective = ShapePlan::new(font.default_instance(), props.clone(), &[]);
            assert_shape_parity(&font, props.clone(), &[], text);
            assert_shape_parity(
                &font,
                props,
                &[
                    Feature::new(Tag(*b"liga"), 0),
                    Feature::new(Tag(*b"kern"), 0),
                ],
                text,
            );
            // Verify lazy plan leaves all lookups deferred, and eager selective construction leaves
            // at least some unused lookups unbuilt on multi-script / multi-feature fonts.
            let built_lazy = (0..selective.layout.gsub.lookup_count())
                .filter(|&i| selective.layout.gsub.lookup(i).is_some())
                .count()
                + (0..selective.layout.gpos.lookup_count())
                    .filter(|&i| selective.layout.gpos.lookup(i).is_some())
                    .count();
            assert_eq!(
                built_lazy, 0,
                "{rel}: expected lazy plan to defer all lookups"
            );
            let eager = selective.with_eager_lookups();
            let unbuilt_gsub = (0..eager.layout.gsub.lookup_count())
                .filter(|&i| eager.layout.gsub.lookup(i).is_none())
                .count();
            let unbuilt_gpos = (0..eager.layout.gpos.lookup_count())
                .filter(|&i| eager.layout.gpos.lookup(i).is_none())
                .count();
            assert!(
                unbuilt_gsub + unbuilt_gpos > 0,
                "{rel}: expected selective plan to leave unused lookups unbuilt"
            );
        }
        if root.exists() {
            assert!(
                checked > 0,
                "expected corpus fonts under {}",
                root.display()
            );
        }
    }

    #[test]
    fn adr0252_i4_i5_unselected_lookups_stay_none_in_plan_and_match_full() {
        // Minimal multi-script sfnt with GSUB lookups:
        // 0 (latn liga -> ChainedContext calling 2), 1 (arab ccmp -> SingleSubst),
        // 2 (nested -> SingleSubst), 3 (unreachable self-cyclic ChainedContext -> 3).
        fn u16be(v: u16) -> [u8; 2] {
            v.to_be_bytes()
        }
        fn single_subst(from: u16, to: u16) -> Vec<u8> {
            let mut b = Vec::new();
            b.extend(u16be(2)); // format 2
            b.extend(u16be(8)); // coverage offset
            b.extend(u16be(1)); // count
            b.extend(u16be(to));
            b.extend(u16be(1)); // cov format 1
            b.extend(u16be(1));
            b.extend(u16be(from));
            b
        }
        fn chain_f1(cov_g: u16, input_g: u16, rec_lookup: u16) -> Vec<u8> {
            let mut b = Vec::new();
            b.extend(u16be(1)); // format 1
            b.extend(u16be(8)); // coverage offset
            b.extend(u16be(1)); // set count
            b.extend(u16be(14)); // set offset
            // coverage at 8 (6 bytes)
            b.extend(u16be(1));
            b.extend(u16be(1));
            b.extend(u16be(cov_g));
            // set at 14: count 1, rule offset 4
            b.extend(u16be(1));
            b.extend(u16be(4));
            // rule: bt=0, inp_count=2, inp[1]=input_g, la=0, rec_count=1, (0, rec_lookup)
            b.extend(u16be(0));
            b.extend(u16be(2));
            b.extend(u16be(input_g));
            b.extend(u16be(0));
            b.extend(u16be(1));
            b.extend(u16be(0));
            b.extend(u16be(rec_lookup));
            b
        }
        let lookup_tables = [
            (6u16, chain_f1(1, 2, 2)),
            (1u16, single_subst(1, 9)),
            (1u16, single_subst(1, 5)),
            (6u16, chain_f1(1, 2, 3)),
        ];
        // ScriptList: arab (feature 1), latn (feature 0)
        let mut sl = Vec::new();
        sl.extend(u16be(2));
        sl.extend(b"arab");
        sl.extend(u16be(14));
        sl.extend(b"latn");
        sl.extend(u16be(26));
        // arab script at 14 (12 bytes): feature 0 (ccmp -> lookup 1)
        sl.extend([0, 4, 0, 0, 0, 0, 0xFF, 0xFF, 0, 1, 0, 0]);
        // latn script at 26 (12 bytes): feature 1 (liga -> lookup 0)
        sl.extend([0, 4, 0, 0, 0, 0, 0xFF, 0xFF, 0, 1, 0, 1]);
        // FeatureList: feature 0 = ccmp (lookup 1 at off 14), feature 1 = liga (lookup 0 at off 20)
        let mut fl = Vec::new();
        fl.extend(u16be(2));
        fl.extend(b"ccmp");
        fl.extend(u16be(14));
        fl.extend(b"liga");
        fl.extend(u16be(20));
        // feature 0 (ccmp) -> lookup 1
        fl.extend(u16be(0));
        fl.extend(u16be(1));
        fl.extend(u16be(1));
        // feature 1 (liga) -> lookup 0
        fl.extend(u16be(0));
        fl.extend(u16be(1));
        fl.extend(u16be(0));
        // LookupList
        let mut ll = Vec::new();
        ll.extend(u16be(lookup_tables.len() as u16));
        let mut lbody = Vec::new();
        let lhdr = 2 + 2 * lookup_tables.len();
        for (ty, sub) in &lookup_tables {
            ll.extend(u16be((lhdr + lbody.len()) as u16));
            lbody.extend(u16be(*ty));
            lbody.extend(u16be(0));
            lbody.extend(u16be(1));
            lbody.extend(u16be(8));
            lbody.extend(sub);
        }
        ll.extend(lbody);
        let s_off = 10u16;
        let f_off = s_off + sl.len() as u16;
        let l_off = f_off + fl.len() as u16;
        let mut gsub = vec![0, 1, 0, 0];
        gsub.extend(u16be(s_off));
        gsub.extend(u16be(f_off));
        gsub.extend(u16be(l_off));
        gsub.extend(sl);
        gsub.extend(fl);
        gsub.extend(ll);

        // Minimal sfnt with cmap (0x61->1, 0x62->2), GSUB, head, hhea, hmtx, maxp.
        let mut cmap = vec![0, 0, 0, 1, 0, 3, 0, 10, 0, 0, 0, 12];
        cmap.extend([0, 12, 0, 0]);
        cmap.extend(40u32.to_be_bytes()); // length
        cmap.extend(0u32.to_be_bytes());
        cmap.extend(2u32.to_be_bytes()); // 2 groups
        cmap.extend([0x61u32, 0x61, 1].into_iter().flat_map(u32::to_be_bytes));
        cmap.extend([0x62u32, 0x62, 2].into_iter().flat_map(u32::to_be_bytes));
        let mut head = vec![0u8; 54];
        head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
        head[18..20].copy_from_slice(&1000u16.to_be_bytes());
        let mut hhea = vec![0u8; 36];
        hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
        hhea[34..36].copy_from_slice(&1u16.to_be_bytes());
        let hmtx = vec![1, 0xF4, 0, 0];
        let maxp = vec![0, 0, 0x50, 0, 0, 10];
        let tables: [(&[u8; 4], &[u8]); 6] = [
            (b"GSUB", &gsub),
            (b"cmap", &cmap),
            (b"head", &head),
            (b"hhea", &hhea),
            (b"hmtx", &hmtx),
            (b"maxp", &maxp),
        ];
        let mut sfnt = Vec::new();
        sfnt.extend(0x0001_0000u32.to_be_bytes());
        sfnt.extend(u16be(tables.len() as u16));
        sfnt.extend([0, 64, 0, 2, 0, 32]);
        let mut body = Vec::new();
        let dir_end = 12 + 16 * tables.len();
        for (tag, data) in tables {
            sfnt.extend(tag);
            sfnt.extend(0u32.to_be_bytes());
            sfnt.extend(((dir_end + body.len()) as u32).to_be_bytes());
            sfnt.extend((data.len() as u32).to_be_bytes());
            body.extend_from_slice(data);
            while !body.len().is_multiple_of(4) {
                body.push(0);
            }
        }
        sfnt.extend(body);

        let font = Font::new(&sfnt, 0).unwrap();
        let props = ResolvedProperties {
            direction: Direction::Ltr,
            script: Script::from_iso15924(b"Latn"),
            language: None,
        };
        let selective = ShapePlan::new(font.default_instance(), props.clone(), &[]);
        assert!(selective.layout.gsub.lookup(0).is_none());
        assert!(selective.layout.gsub.lookup(1).is_none());
        assert!(selective.layout.gsub.lookup(2).is_none());
        assert!(selective.layout.gsub.lookup(3).is_none());
        let eager = selective.clone().with_eager_lookups();
        assert!(eager.layout.gsub.lookup(0).is_some());
        assert!(eager.layout.gsub.lookup(1).is_none());
        assert!(eager.layout.gsub.lookup(2).is_some());
        assert!(eager.layout.gsub.lookup(3).is_none());
        assert_shape_parity(&font, props, &[], "ab");
    }

    #[test]
    fn adr0256_i7_deferred_lookup_accel_and_builder_assess_once() {
        let root = std::env::var_os("SOFEL_TESTDATA").map_or_else(
            || std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata"),
            std::path::PathBuf::from,
        );
        let path = root.join("harfbuzz/perf/fonts/NotoSansDuployan-Regular.otf");
        let bytes = match std::fs::read(&path) {
            Ok(bytes) => bytes,
            Err(err) => {
                assert!(
                    std::env::var_os("SOFEL_REQUIRE_TESTDATA").is_none(),
                    "missing {}: {err}; run scripts/fetch-testdata.sh",
                    path.display()
                );
                return;
            }
        };
        let font = Font::new(&bytes, 0).unwrap();
        let cached_font = font.with_shaping_tables();
        assert_eq!(cached_font.shaping_tables(), font.shaping_tables());

        let props = ResolvedProperties {
            direction: Direction::Ltr,
            script: Script::from_iso15924(b"Dupl"),
            language: None,
        };
        let plan = ShapePlan::new(cached_font.default_instance(), props.clone(), &[]);
        assert!(plan.layout.gsub.lookups.is_empty());
        assert!(plan.layout.gpos.lookups.is_empty());
        assert!(!plan.layout.gdef.has_eager_indexes());

        let eager = plan.clone().with_eager_lookups();
        assert!(eager.layout.gdef.has_eager_indexes());
        assert!(
            (0..eager.layout.gsub.lookup_count()).any(|i| eager.layout.gsub.lookup(i).is_some())
        );

        let builder = super::ShapePlanBuilder::new(cached_font);
        let p1 = builder.build(sofel_font::var::Location::default_ref(), props.clone(), &[]);
        let p2 = builder.build(
            sofel_font::var::Location::default_ref(),
            ResolvedProperties {
                direction: Direction::Ltr,
                script: Script::from_iso15924(b"Latn"),
                language: None,
            },
            &[],
        );
        assert!(p1.layout.gsub.lookups.is_empty());
        assert!(p2.layout.gsub.lookups.is_empty());
    }

    #[test]
    fn adr0496_i1_shaper_categorize_and_aat_collect_u32_parity() {
        let arab = Script::from_iso15924(b"Arab");
        let syrc = Script::from_iso15924(b"Syrc");
        let deva = Script::from_iso15924(b"Deva");
        let mymr = Script::from_iso15924(b"Mymr");
        let hebr = Script::from_iso15924(b"Hebr");
        let khmr = Script::from_iso15924(b"Khmr");
        let bali = Script::from_iso15924(b"Bali");
        let latn = Script::from_iso15924(b"Latn");

        assert_eq!(
            Shaper::categorize(arab, Direction::Rtl, Some(Tag(*b"DFLT"))),
            Shaper::Arabic
        );
        assert_eq!(
            Shaper::categorize(syrc, Direction::Rtl, Some(Tag(*b"DFLT"))),
            Shaper::Default
        );
        assert_eq!(
            Shaper::categorize(syrc, Direction::Rtl, Some(Tag(*b"syrc"))),
            Shaper::Arabic
        );
        assert_eq!(
            Shaper::categorize(arab, Direction::Ttb, Some(Tag(*b"arab"))),
            Shaper::Default
        );
        assert_eq!(
            Shaper::categorize(deva, Direction::Ltr, Some(Tag(*b"dev2"))),
            Shaper::Indic
        );
        assert_eq!(
            Shaper::categorize(deva, Direction::Ltr, Some(Tag(*b"dev3"))),
            Shaper::Use
        );
        assert_eq!(
            Shaper::categorize(mymr, Direction::Ltr, Some(Tag(*b"mymr"))),
            Shaper::Default
        );
        assert_eq!(
            Shaper::categorize(mymr, Direction::Ltr, Some(Tag(*b"mym2"))),
            Shaper::Myanmar
        );
        assert_eq!(
            Shaper::categorize(hebr, Direction::Rtl, Some(Tag(*b"hebr"))),
            Shaper::Hebrew
        );
        assert_eq!(
            Shaper::categorize(khmr, Direction::Ltr, Some(Tag(*b"khmr"))),
            Shaper::Khmer
        );
        assert_eq!(
            Shaper::categorize(bali, Direction::Ltr, Some(Tag(*b"bali"))),
            Shaper::Use
        );
        assert_eq!(
            Shaper::categorize(latn, Direction::Ltr, Some(Tag(*b"latn"))),
            Shaper::Default
        );

        // AatTables::collect with duplicate `morx` (first wins) and unsorted tags.
        let mut raw = Vec::new();
        let entries: &[(&[u8; 4], &[u8])] = &[
            (b"trak", b"TRAK"),
            (b"morx", b"MORX"),
            (b"head", &[0; 54]),
            (b"morx", b"DUP!"),
            (b"STAT", b"STAT"),
        ];
        raw.extend_from_slice(&0x0001_0000u32.to_be_bytes());
        raw.extend_from_slice(&(entries.len() as u16).to_be_bytes());
        raw.extend_from_slice(&[0u8; 6]);
        let mut cur = 12 + entries.len() * 16;
        for &(tag, data) in entries {
            raw.extend_from_slice(tag);
            raw.extend_from_slice(&0u32.to_be_bytes());
            raw.extend_from_slice(&(cur as u32).to_be_bytes());
            raw.extend_from_slice(&(data.len() as u32).to_be_bytes());
            cur += (data.len() + 3) & !3;
        }
        for &(_, data) in entries {
            raw.extend_from_slice(data);
            while raw.len() & 3 != 0 {
                raw.push(0);
            }
        }
        let sfnt_res = sofel_font::read::sfnt::Sfnt::new(&raw);
        assert!(sfnt_res.is_ok());
        if let Ok(sfnt) = sfnt_res {
            let aat = super::AatTables::collect(&sfnt);
            assert_eq!(aat.morx, Some(&b"MORX"[..]));
            assert_eq!(aat.trak, Some(&b"TRAK"[..]));
            assert_eq!(aat.stat, Some(&b"STAT"[..]));
            assert_eq!(aat.mort, None);
        }
    }

    #[test]
    fn adr0496_i2_simple_collect_features_presorted_matches_full_compile() {
        fn build_ot_table(features: &[&[u8; 4]], req_feature: u16) -> Vec<u8> {
            // ScriptList: DFLT -> default LangSys (req_feature, all features).
            let mut lang_sys = Vec::new();
            lang_sys.extend_from_slice(&0u16.to_be_bytes()); // lookupOrder
            lang_sys.extend_from_slice(&req_feature.to_be_bytes());
            lang_sys.extend_from_slice(&(features.len() as u16).to_be_bytes());
            for i in 0..features.len() {
                lang_sys.extend_from_slice(&(i as u16).to_be_bytes());
            }
            let mut script_tbl = vec![0, 4, 0, 0]; // defaultLangSys = 4, langSysCount = 0
            script_tbl.extend_from_slice(&lang_sys);
            let mut script_list = vec![0, 1];
            script_list.extend_from_slice(b"DFLT");
            script_list.extend_from_slice(&8u16.to_be_bytes());
            script_list.extend_from_slice(&script_tbl);

            // FeatureList: each feature points to its matching lookup index.
            let f_hdr = 2 + features.len() * 6;
            let mut f_body = Vec::new();
            let mut feature_list = Vec::new();
            feature_list.extend_from_slice(&(features.len() as u16).to_be_bytes());
            for (i, tag) in features.iter().enumerate() {
                let off = f_hdr + f_body.len();
                feature_list.extend_from_slice(*tag);
                feature_list.extend_from_slice(&(off as u16).to_be_bytes());
                f_body.extend_from_slice(&0u16.to_be_bytes()); // featureParams
                f_body.extend_from_slice(&1u16.to_be_bytes()); // lookupCount = 1
                f_body.extend_from_slice(&(i as u16).to_be_bytes());
            }
            feature_list.extend_from_slice(&f_body);

            // LookupList: empty type-1 lookups (count = features.len()).
            let l_hdr = 2 + features.len() * 2;
            let mut l_body = Vec::new();
            let mut lookup_list = Vec::new();
            lookup_list.extend_from_slice(&(features.len() as u16).to_be_bytes());
            for _ in 0..features.len() {
                let off = l_hdr + l_body.len();
                lookup_list.extend_from_slice(&(off as u16).to_be_bytes());
                l_body.extend_from_slice(&[0, 1, 0, 0, 0, 0]);
            }
            lookup_list.extend_from_slice(&l_body);

            let s_off = 10u16;
            let f_off = s_off + script_list.len() as u16;
            let l_off = f_off + feature_list.len() as u16;
            let mut out = vec![0, 1, 0, 0];
            out.extend_from_slice(&s_off.to_be_bytes());
            out.extend_from_slice(&f_off.to_be_bytes());
            out.extend_from_slice(&l_off.to_be_bytes());
            out.extend_from_slice(&script_list);
            out.extend_from_slice(&feature_list);
            out.extend_from_slice(&lookup_list);
            out
        }

        let gsub_raw = build_ot_table(&[b"aaaa", b"calt", b"liga", b"rtla", b"zzzz"], 1);
        let gpos_raw = build_ot_table(&[b"abvm", b"kern", b"mark", b"vert"], 0xFFFF);
        let empty_layout = Layout {
            font_serial: 1,
            gdef: crate::layout::Gdef::empty(),
            gsub: crate::layout::Table::for_planning(None).0,
            gpos: crate::layout::Table::for_planning(None).0,
            context_coverages: Default::default(),
        };
        let non_empty_layout = Layout {
            font_serial: 2,
            gdef: crate::layout::Gdef::empty(),
            gsub: crate::layout::Table::for_planning(Some(&gsub_raw)).0,
            gpos: crate::layout::Table::for_planning(Some(&gpos_raw)).0,
            context_coverages: Default::default(),
        };

        for (is_non_empty, layout) in [(false, &empty_layout), (true, &non_empty_layout)] {
            for script_bytes in [b"Latn", b"Hebr", b"Thai", b"Qaag"] {
                let script = Script::from_iso15924(script_bytes);
                for dir in [
                    Direction::Ltr,
                    Direction::Rtl,
                    Direction::Ttb,
                    Direction::Btt,
                ] {
                    let shaper = Shaper::categorize(script, dir, None);
                    let props = ResolvedProperties {
                        direction: dir,
                        script,
                        language: None,
                    };
                    let mut fast = super::Planner {
                        props: &props,
                        map: crate::layout::map::MapBuilder::new(layout, &[], &[]),
                        shaper,
                    };
                    super::collect_features(&mut fast, &[]);
                    assert!(fast.map.is_simple);
                    let (fast_map, _) = fast.map.compile();

                    let mut slow = super::Planner {
                        props: &props,
                        map: crate::layout::map::MapBuilder::new(layout, &[], &[]),
                        shaper,
                    };
                    super::collect_features(&mut slow, &[]);
                    slow.map.is_simple = false;
                    let (slow_map, _) = slow.map.compile();

                    if is_non_empty {
                        assert!(!fast_map.features.is_empty());
                    }
                    assert_eq!(fast_map.global_mask, slow_map.global_mask);
                    assert_eq!(fast_map.features.len(), slow_map.features.len());
                    for (a, b) in fast_map.features.iter().zip(slow_map.features.iter()) {
                        assert_eq!(a.tag, b.tag);
                        assert_eq!(a.index, b.index);
                        assert_eq!(a.stage, b.stage);
                        assert_eq!(a.shift, b.shift);
                        assert_eq!(a.mask, b.mask);
                        assert_eq!(a.one_mask, b.one_mask);
                        assert_eq!(a.needs_fallback, b.needs_fallback);
                        assert_eq!(a.auto_zwnj, b.auto_zwnj);
                        assert_eq!(a.auto_zwj, b.auto_zwj);
                        assert_eq!(a.random, b.random);
                        assert_eq!(a.per_syllable, b.per_syllable);
                    }
                }
            }
        }
    }
}
