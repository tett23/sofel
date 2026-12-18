#![allow(
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation,
    clippy::arithmetic_side_effects
)]

//! Tests of the prepared chained context rule sets (root ADR 0123 and
//! root ADR 0127), on hand-assembled `GSUB` tables.

use alloc::vec;
use alloc::vec::Vec;

use sofel_font::Font;
use sofel_font::read::gsub::SubstSubtable;
use sofel_font::read::layout::{ChainRule, ChainedSequenceContext};

use super::chain_rules::{MAX_PREPARED_CHAIN_RULES, PREPARE_RUNS, PreparedChainRules};
use super::{GPOS, GSUB};
use crate::{
    BufferFlags, Direction, GlyphBuffer, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};

fn u16be(v: u16) -> [u8; 2] {
    v.to_be_bytes()
}

/// A chained rule of 16-bit glyphs: backtrack, the input after its first
/// glyph, lookahead and `(sequence index, lookup index)` records.
fn rule(backtrack: &[u16], input: &[u16], lookahead: &[u16], records: &[(u16, u16)]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(u16be(backtrack.len() as u16));
    backtrack.iter().for_each(|&g| b.extend(u16be(g)));
    b.extend(u16be(input.len() as u16 + 1));
    input.iter().for_each(|&g| b.extend(u16be(g)));
    b.extend(u16be(lookahead.len() as u16));
    lookahead.iter().for_each(|&g| b.extend(u16be(g)));
    b.extend(u16be(records.len() as u16));
    for &(s, l) in records {
        b.extend(u16be(s));
        b.extend(u16be(l));
    }
    b
}

/// A rule record of a set: a rule or a null offset. (An offset past the
/// end of its set makes the sanitizer reject the whole table, so a plan
/// never meets one.)
enum Record {
    Rule(Vec<u8>),
    Null,
}

/// A rule set from its records.
fn set(records: &[Record]) -> Vec<u8> {
    let header = 2 + 2 * records.len();
    let mut body = Vec::new();
    let mut offsets = Vec::new();
    for r in records {
        offsets.push(match r {
            Record::Rule(bytes) => {
                let at = header + body.len();
                body.extend_from_slice(bytes);
                at as u16
            }
            Record::Null => 0,
        });
    }
    let mut b = Vec::new();
    b.extend(u16be(records.len() as u16));
    offsets.iter().for_each(|&o| b.extend(u16be(o)));
    b.extend(body);
    b
}

/// A ChainedSequenceContextFormat1 subtable: the coverage glyphs and
/// one set per coverage index (`None` for a null offset).
fn chain_glyphs(coverage: &[u16], sets: &[Option<Vec<u8>>]) -> Vec<u8> {
    let header = 6 + 2 * sets.len();
    let mut body = Vec::new();
    body.extend(u16be(1));
    body.extend(u16be(coverage.len() as u16));
    coverage.iter().for_each(|&g| body.extend(u16be(g)));
    let mut offsets = Vec::new();
    for s in sets {
        offsets.push(match s {
            Some(bytes) => {
                let at = header + body.len();
                body.extend_from_slice(bytes);
                at as u16
            }
            None => 0,
        });
    }
    let mut b = Vec::new();
    b.extend(u16be(1));
    b.extend(u16be(header as u16));
    b.extend(u16be(sets.len() as u16));
    offsets.iter().for_each(|&o| b.extend(u16be(o)));
    b.extend(body);
    b
}

/// A `GSUB` 1.0 table: script `DFLT` whose default language system has
/// one feature `calt` of the lookups `selected`, and the lookups as
/// `(type, subtables)`.
fn gsub(selected: &[u16], lookups: &[(u16, Vec<Vec<u8>>)]) -> Vec<u8> {
    // ScriptList: DFLT -> Script -> default LangSys with feature 0.
    let mut script_list = Vec::new();
    script_list.extend(u16be(1));
    script_list.extend(b"DFLT");
    script_list.extend(u16be(8));
    script_list.extend(u16be(4)); // default LangSys
    script_list.extend(u16be(0));
    script_list.extend([0, 0, 0xFF, 0xFF, 0, 1, 0, 0]);
    // FeatureList: calt -> selected lookups.
    let mut feature_list = Vec::new();
    feature_list.extend(u16be(1));
    feature_list.extend(b"calt");
    feature_list.extend(u16be(8));
    feature_list.extend(u16be(0));
    feature_list.extend(u16be(selected.len() as u16));
    selected.iter().for_each(|&l| feature_list.extend(u16be(l)));
    // LookupList.
    let mut lookup_list = Vec::new();
    lookup_list.extend(u16be(lookups.len() as u16));
    let mut body = Vec::new();
    let header = 2 + 2 * lookups.len();
    for (ty, subtables) in lookups {
        let lheader = 6 + 2 * subtables.len();
        let mut l = Vec::new();
        l.extend(u16be(*ty));
        l.extend(u16be(0));
        l.extend(u16be(subtables.len() as u16));
        let mut sbody = Vec::new();
        for s in subtables {
            l.extend(u16be((lheader + sbody.len()) as u16));
            sbody.extend_from_slice(s);
        }
        l.extend(sbody);
        lookup_list.extend(u16be((header + body.len()) as u16));
        body.extend(l);
    }
    lookup_list.extend(body);
    let s_off = 10;
    let f_off = s_off + script_list.len();
    let l_off = f_off + feature_list.len();
    let mut out = vec![0, 1, 0, 0];
    out.extend(u16be(s_off as u16));
    out.extend(u16be(f_off as u16));
    out.extend(u16be(l_off as u16));
    out.extend(script_list);
    out.extend(feature_list);
    out.extend(lookup_list);
    out
}

/// An sfnt holding just `GSUB`.
fn sfnt(gsub: &[u8]) -> Vec<u8> {
    let mut out = vec![0, 1, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0];
    out.extend(b"GSUB");
    out.extend([0, 0, 0, 0, 0, 0, 0, 28]);
    out.extend((gsub.len() as u32).to_be_bytes());
    out.extend_from_slice(gsub);
    out
}

fn props() -> ResolvedProperties {
    ResolvedProperties {
        direction: Direction::Ltr,
        script: None,
        language: None,
    }
}

/// What a rule matches and applies.
type Projected = (Vec<u32>, Vec<u32>, Vec<u32>, Vec<(u16, u16)>);

fn project(r: &ChainRule<'_>) -> Projected {
    (
        r.backtrack.iter().collect(),
        r.input.iter().collect(),
        r.lookahead.iter().collect(),
        r.lookups
            .iter()
            .map(|l| (l.sequence_index, l.lookup_index))
            .collect(),
    )
}

/// The current reading of set `set` of subtable `subtable` of lookup
/// `lookup`: its readable rules and record count; `None` for a set that
/// cannot be read.
fn current(
    plan: &ShapePlan<'_>,
    lookup: usize,
    subtable: usize,
    set: usize,
) -> Option<(Vec<Projected>, usize)> {
    let raw = plan.layout.gsub.raw_lookup(lookup)?;
    let sub = sofel_font::read::gsub::subtable(&raw, subtable).ok()?;
    let SubstSubtable::ChainContext(ChainedSequenceContext::Glyphs { rule_sets, .. }) = &sub else {
        return None;
    };
    let set = rule_sets.get(set).ok().flatten()?;
    let rules = (0..set.len())
        .filter_map(|i| set.get(i).ok().flatten())
        .map(|r| project(&r))
        .collect();
    Some((rules, set.len()))
}

fn project_compiled(
    view: &super::chain_rules::CompiledSetView<'_>,
    r: &super::chain_rules::FlatChainRule,
) -> Projected {
    (
        view.slice_u16(r.backtrack_start, r.backtrack_len)
            .iter()
            .copied()
            .map(u32::from)
            .collect(),
        view.slice_u16(r.input_start, r.input_len)
            .iter()
            .copied()
            .map(u32::from)
            .collect(),
        view.slice_u16(r.lookahead_start, r.lookahead_len)
            .iter()
            .copied()
            .map(u32::from)
            .collect(),
        (0..usize::from(r.lookups_len))
            .filter_map(|i| view.rule_lookup_at(r, i))
            .collect(),
    )
}

fn prepared(
    plan: &ShapePlan<'_>,
    lookup: usize,
    subtable: usize,
    set: usize,
) -> Option<(Vec<Projected>, usize)> {
    let view = plan
        .chain_rules
        .as_ref()?
        .get_compiled(GSUB, lookup, subtable, set)?;
    let rules = view
        .rules
        .iter()
        .map(|r| project_compiled(&view, r))
        .collect();
    Some((rules, view.set.records as usize))
}

fn r(input: &[u16], lookup: u16) -> Record {
    Record::Rule(rule(&[], input, &[], &[(0, lookup)]))
}

/// Lookup 0 (selected): a subtable of the boundary sets, and a second
/// subtable whose set 0 holds other rules. Lookup 1 (selected) has one
/// set; lookup 2 (only nested) is not selected.
fn boundary_gsub(variant: u16) -> Vec<u8> {
    let single = vec![0, 1, 0, 6, 0, 0, 0, 1, 0, 0];
    let sets = vec![
        // 0: missing.
        None,
        // 1: empty.
        Some(set(&[])),
        // 2: two null records between two rules.
        Some(set(&[r(&[2], 3), Record::Null, Record::Null, r(&[3], 3)])),
        // 3: four rules.
        Some(set(&[r(&[1], 3), r(&[2], 3), r(&[3], 3), r(&[4], 3)])),
        // 4: five rules.
        Some(set(&[
            r(&[1], 3),
            r(&[2], 3),
            r(&[3], 3),
            r(&[4], 3),
            r(&[5 + variant], 3),
        ])),
        // 5: five records, one of them null.
        Some(set(&[
            r(&[1], 3),
            r(&[2], 3),
            Record::Null,
            r(&[4], 3),
            r(&[5], 3),
        ])),
    ];
    let other = chain_glyphs(&[1], &[Some(set(&[r(&[9, 9], 3)]))]);
    gsub(
        &[0, 1],
        &[
            (6, vec![chain_glyphs(&[1, 2, 3, 4, 5, 6], &sets), other]),
            (6, vec![chain_glyphs(&[1], &[Some(set(&[r(&[7], 2)]))])]),
            (6, vec![chain_glyphs(&[1], &[Some(set(&[r(&[8], 3)]))])]),
            (1, vec![single]),
        ],
    )
}

#[test]
fn adr0127_i1_only_the_explicit_request_prepares_once() {
    fn assert_send_sync<T: Send + Sync>() {}
    assert_send_sync::<ShapePlan<'static>>();

    let data = sfnt(&boundary_gsub(0));
    let font = Font::for_shaping(&data, 0).expect("font");
    PREPARE_RUNS.set(0);
    let plan = ShapePlan::new(font.default_instance(), props(), &[]);
    assert_eq!(PREPARE_RUNS.get(), 0);
    assert!(plan.chain_rules.is_none());

    let once = plan.with_prepared_chain_rules();
    assert_eq!(PREPARE_RUNS.get(), 1);
    let count = once
        .chain_rules
        .as_ref()
        .map(PreparedChainRules::rule_count);
    let sets = once.chain_rules.as_ref().map(PreparedChainRules::set_count);
    // Sets 1..=5 of the first subtable (0 + 2 + 4 + 5 + 4 rules), set 0
    // of the second, set 0 of lookup 1, and set 0 of nested lookup 2.
    assert_eq!(count, Some(18));
    assert_eq!(sets, Some(8));

    let twice = once.with_prepared_chain_rules();
    assert_eq!(PREPARE_RUNS.get(), 1);
    assert_eq!(
        twice
            .chain_rules
            .as_ref()
            .map(PreparedChainRules::rule_count),
        count
    );
    assert_eq!(
        twice
            .chain_rules
            .as_ref()
            .map(PreparedChainRules::set_count),
        sets
    );
}

#[test]
fn adr0123_i1_i3_prepared_sets_match_the_current_reading() {
    let faces: Vec<Vec<u8>> = (0..2).map(|v| sfnt(&boundary_gsub(v))).collect();
    let mut fives = Vec::new();
    for data in &faces {
        let font = Font::for_shaping(data, 0).expect("font");
        let plan =
            ShapePlan::new(font.default_instance(), props(), &[]).with_prepared_chain_rules();
        for set in 0..6 {
            assert_eq!(
                prepared(&plan, 0, 0, set),
                current(&plan, 0, 0, set),
                "{set}"
            );
        }
        assert_eq!(prepared(&plan, 0, 0, 0), None);
        assert_eq!(prepared(&plan, 0, 0, 1).map(|p| p.1), Some(0));
        assert_eq!(
            prepared(&plan, 0, 0, 2).map(|(rules, n)| (rules.len(), n)),
            Some((2, 4))
        );
        assert_eq!(
            prepared(&plan, 0, 0, 5).map(|(rules, n)| (rules.len(), n)),
            Some((4, 5))
        );
        assert_eq!(prepared(&plan, 0, 0, 6), None);
        // The same set index in another subtable and another lookup.
        assert_eq!(prepared(&plan, 0, 1, 0), current(&plan, 0, 1, 0));
        assert_eq!(prepared(&plan, 1, 0, 0), current(&plan, 1, 0, 0));
        assert_ne!(prepared(&plan, 0, 1, 0), prepared(&plan, 0, 0, 0));
        assert_ne!(prepared(&plan, 1, 0, 0), prepared(&plan, 0, 1, 0));
        // A lookup reached through nesting is also prepared (ADR 0242).
        assert!(current(&plan, 2, 0, 0).is_some());
        assert_eq!(prepared(&plan, 2, 0, 0), current(&plan, 2, 0, 0));
        fives.push(prepared(&plan, 0, 0, 4));
    }
    // Each face's plan holds that face's rules.
    assert_ne!(fives[0], fives[1]);
}

#[test]
fn adr0123_i1_i3_a_set_past_the_limit_is_left_whole() {
    assert_eq!(MAX_PREPARED_CHAIN_RULES, 65_536);
    let data = sfnt(&boundary_gsub(0));
    let font = Font::for_shaping(&data, 0).expect("font");
    let plan = ShapePlan::new(font.default_instance(), props(), &[]);
    let lookups = [&plan.map.lookups[0][..], &plan.map.lookups[1][..]];
    // Sets 1 to 3 of the first subtable hold 0 + 2 + 4 rules: a limit of
    // 6 keeps them exactly; set 4 (5 rules) and the later ones do not
    // fit, and set 0 of the second subtable (1 rule) does not either.
    let limited = PreparedChainRules::new(&plan.layout, lookups, 6);
    assert_eq!(limited.rule_count(), 6);
    for set in 1..=3 {
        assert_eq!(
            limited.get_compiled(GSUB, 0, 0, set).map(|v| (
                v.rules
                    .iter()
                    .map(|r| project_compiled(&v, r))
                    .collect::<Vec<_>>(),
                v.set.records as usize
            )),
            current(&plan, 0, 0, set),
        );
    }
    for (lookup, subtable, set) in [(0, 0, 4), (0, 0, 5), (0, 1, 0), (1, 0, 0), (2, 0, 0)] {
        assert!(limited.get_compiled(GSUB, lookup, subtable, set).is_none());
    }
    // With 12, sets 1 to 4 take 11 rules; set 5 (4 rules) is left whole
    // to the current reading, and the 1-rule set after it still fits.
    let limited = PreparedChainRules::new(&plan.layout, lookups, 12);
    assert!(limited.get_compiled(GSUB, 0, 0, 4).is_some());
    assert!(limited.get_compiled(GSUB, 0, 0, 5).is_none());
    assert!(limited.get_compiled(GSUB, 0, 1, 0).is_some());
    assert!(limited.get_compiled(GSUB, 1, 0, 0).is_none());
    assert!(limited.get_compiled(GSUB, 2, 0, 0).is_none());
    assert_eq!(limited.rule_count(), 12);
    let full = plan.with_prepared_chain_rules();
    assert!(
        full.chain_rules
            .as_ref()
            .is_some_and(|p| p.rule_count() <= MAX_PREPARED_CHAIN_RULES)
    );
}

fn coverage(glyphs: &[u16]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(u16be(1));
    b.extend(u16be(glyphs.len() as u16));
    glyphs.iter().for_each(|&g| b.extend(u16be(g)));
    b
}

fn class_def(ranges: &[(u16, u16, u16)]) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(u16be(2));
    b.extend(u16be(ranges.len() as u16));
    for &(first, last, class) in ranges {
        b.extend(u16be(first));
        b.extend(u16be(last));
        b.extend(u16be(class));
    }
    b
}

fn chain_classes(glyphs: &[u16], classes: &[u8], sets: &[Option<Vec<u8>>]) -> Vec<u8> {
    let header = 12 + 2 * sets.len();
    let cov = coverage(glyphs);
    let mut body = Vec::new();
    let cov_off = header;
    body.extend_from_slice(&cov);
    let cls_off = header + body.len();
    body.extend_from_slice(classes);
    let mut offsets = Vec::new();
    for s in sets {
        offsets.push(match s {
            Some(bytes) => {
                let at = header + body.len();
                body.extend_from_slice(bytes);
                at as u16
            }
            None => 0,
        });
    }
    let mut b = Vec::new();
    b.extend(u16be(2));
    b.extend(u16be(cov_off as u16));
    for _ in 0..3 {
        b.extend(u16be(cls_off as u16));
    }
    b.extend(u16be(sets.len() as u16));
    offsets.iter().for_each(|&o| b.extend(u16be(o)));
    b.extend(body);
    b
}

fn context_coverages(glyph_lists: &[&[u16]], records: &[(u16, u16)]) -> Vec<u8> {
    let header = 6 + 2 * glyph_lists.len() + 4 * records.len();
    let mut body = Vec::new();
    let mut offsets = Vec::new();
    for list in glyph_lists {
        offsets.push((header + body.len()) as u16);
        body.extend_from_slice(&coverage(list));
    }
    let mut b = Vec::new();
    b.extend(u16be(3));
    b.extend(u16be(glyph_lists.len() as u16));
    b.extend(u16be(records.len() as u16));
    offsets.iter().for_each(|&o| b.extend(u16be(o)));
    for &(seq, lkp) in records {
        b.extend(u16be(seq));
        b.extend(u16be(lkp));
    }
    b.extend(body);
    b
}

fn single_subst(pairs: &[(u16, u16)]) -> Vec<u8> {
    let cov: Vec<u16> = pairs.iter().map(|p| p.0).collect();
    let header = 6 + 2 * pairs.len();
    let mut b = Vec::new();
    b.extend(u16be(2));
    b.extend(u16be(header as u16));
    b.extend(u16be(pairs.len() as u16));
    pairs.iter().for_each(|p| b.extend(u16be(p.1)));
    b.extend_from_slice(&coverage(&cov));
    b
}

fn single_pos(glyphs: &[u16], dx: i16, ax: i16) -> Vec<u8> {
    let mut b = Vec::new();
    b.extend(u16be(1));
    b.extend(u16be(10));
    b.extend(u16be(0x0005));
    b.extend(dx.to_be_bytes());
    b.extend(ax.to_be_bytes());
    b.extend_from_slice(&coverage(glyphs));
    b
}

fn layout_with_feature(
    feature_tag: &[u8; 4],
    selected: &[u16],
    lookups: &[(u16, Vec<Vec<u8>>)],
) -> Vec<u8> {
    let mut out = gsub(selected, lookups);
    let feat_off = u16::from_be_bytes([out[6], out[7]]) as usize;
    out[feat_off + 2..feat_off + 6].copy_from_slice(feature_tag);
    out
}

fn minimal_sfnt(tables: &[(&[u8; 4], Vec<u8>)]) -> Vec<u8> {
    let num_glyphs: u16 = 16;
    let mut cmap = Vec::new();
    cmap.extend([0, 0, 0, 1]);
    cmap.extend([0, 3, 0, 10]);
    cmap.extend(12u32.to_be_bytes());
    cmap.extend(12u16.to_be_bytes());
    cmap.extend(0u16.to_be_bytes());
    cmap.extend(28u32.to_be_bytes());
    cmap.extend(0u32.to_be_bytes());
    cmap.extend(1u32.to_be_bytes());
    cmap.extend(u32::from(b'a').to_be_bytes());
    cmap.extend(u32::from(b'f').to_be_bytes());
    cmap.extend(1u32.to_be_bytes());

    let mut head = vec![0u8; 54];
    head[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    head[12..16].copy_from_slice(&0x5F0F_3CF5u32.to_be_bytes());
    head[18..20].copy_from_slice(&1000u16.to_be_bytes());

    let mut hhea = vec![0u8; 36];
    hhea[0..4].copy_from_slice(&0x0001_0000u32.to_be_bytes());
    hhea[34..36].copy_from_slice(&num_glyphs.to_be_bytes());

    let mut hmtx = Vec::new();
    for g in 0..num_glyphs {
        hmtx.extend((500 + g * 10).to_be_bytes());
        hmtx.extend(0i16.to_be_bytes());
    }

    let mut maxp = Vec::new();
    maxp.extend(0x0000_5000u32.to_be_bytes());
    maxp.extend(num_glyphs.to_be_bytes());

    let mut all: Vec<(&[u8; 4], Vec<u8>)> = vec![
        (b"cmap", cmap),
        (b"head", head),
        (b"hhea", hhea),
        (b"hmtx", hmtx),
        (b"maxp", maxp),
    ];
    all.extend(tables.iter().map(|(tag, bytes)| (*tag, bytes.clone())));
    all.sort_by_key(|(tag, _)| *tag);

    let n = all.len();
    let header = 12 + 16 * n;
    let mut out = Vec::new();
    out.extend(0x0001_0000u32.to_be_bytes());
    out.extend((n as u16).to_be_bytes());
    out.extend([0u8; 6]);
    let mut body = Vec::new();
    for (tag, bytes) in &all {
        out.extend_from_slice(*tag);
        out.extend(0u32.to_be_bytes());
        out.extend(((header + body.len()) as u32).to_be_bytes());
        out.extend((bytes.len() as u32).to_be_bytes());
        body.extend_from_slice(bytes);
        while body.len() % 4 != 0 {
            body.push(0);
        }
    }
    out.extend(body);
    out
}

fn shape_with_plan(font: &Font<'_>, plan: &ShapePlan<'_>, text: &str) -> GlyphBuffer {
    let mut buf = UnicodeBuffer::new();
    buf.push_utf8(text.as_bytes(), 0, None);
    buf.set_flags(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
    shape(font.default_instance(), &Scale::unscaled(font), plan, buf)
}

fn latn_props() -> ResolvedProperties {
    ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    }
}

#[test]
fn adr0242_i1_nested_chain_rule_lookup_matches_unprepared() {
    let classes = class_def(&[(1, 1, 1), (2, 2, 2)]);
    let gsub_table = layout_with_feature(
        b"calt",
        &[0],
        &[
            (5, vec![context_coverages(&[&[1], &[2]], &[(0, 1)])]),
            (
                6,
                vec![chain_glyphs(
                    &[1],
                    &[Some(set(&[Record::Rule(rule(&[], &[2], &[], &[(0, 2)]))]))],
                )],
            ),
            (
                6,
                vec![chain_classes(
                    &[1],
                    &classes,
                    &[
                        None,
                        Some(set(&[Record::Rule(rule(&[], &[], &[2], &[(0, 3)]))])),
                    ],
                )],
            ),
            (1, vec![single_subst(&[(1, 7), (2, 8)])]),
            (
                6,
                vec![chain_glyphs(
                    &[3],
                    &[Some(set(&[Record::Rule(rule(&[], &[], &[], &[(0, 3)]))]))],
                )],
            ),
        ],
    );
    let gpos_table = layout_with_feature(
        b"kern",
        &[0],
        &[
            (7, vec![context_coverages(&[&[7], &[2]], &[(0, 1)])]),
            (
                8,
                vec![chain_glyphs(
                    &[7],
                    &[Some(set(&[Record::Rule(rule(&[], &[2], &[], &[(0, 2)]))]))],
                )],
            ),
            (1, vec![single_pos(&[7], 45, -15)]),
            (
                8,
                vec![chain_glyphs(
                    &[3],
                    &[Some(set(&[Record::Rule(rule(&[], &[], &[], &[(0, 2)]))]))],
                )],
            ),
        ],
    );
    let data = minimal_sfnt(&[(b"GSUB", gsub_table), (b"GPOS", gpos_table)]);
    let font = Font::for_shaping(&data, 0).expect("font");
    let plan = ShapePlan::new(font.default_instance(), latn_props(), &[]);
    let prepared_plan = plan.clone().with_prepared_chain_rules();
    let chain = prepared_plan.chain_rules.as_ref().expect("prepared");

    assert!(chain.get_compiled(GSUB, 1, 0, 0).is_some());
    assert!(chain.get_compiled(GSUB, 2, 0, 1).is_some());
    assert!(chain.get_compiled(GSUB, 4, 0, 0).is_none());
    assert!(chain.get_compiled(GPOS, 1, 0, 0).is_some());
    assert!(chain.get_compiled(GPOS, 3, 0, 0).is_none());

    for text in ["ab", "cab", "ac", ""] {
        let want = shape_with_plan(&font, &plan, text);
        let got = shape_with_plan(&font, &prepared_plan, text);
        assert_eq!(got.glyph_infos(), want.glyph_infos(), "{text}");
        assert_eq!(got.glyph_positions(), want.glyph_positions(), "{text}");
    }
    let fired = shape_with_plan(&font, &prepared_plan, "ab");
    assert_eq!(fired.glyph_infos()[0].glyph, 7);
    assert_eq!(fired.glyph_positions()[0].x_offset, 45);
}

#[test]
fn adr0242_i2_cyclic_nested_lookup_graph_terminates() {
    let classes = class_def(&[(1, 2, 1)]);
    let gsub_table = layout_with_feature(
        b"calt",
        &[0],
        &[
            (
                6,
                vec![chain_glyphs(
                    &[1],
                    &[Some(set(&[Record::Rule(rule(
                        &[],
                        &[2],
                        &[],
                        &[(1, 0), (0, 1)],
                    ))]))],
                )],
            ),
            (
                6,
                vec![chain_classes(
                    &[1],
                    &classes,
                    &[
                        None,
                        Some(set(&[Record::Rule(rule(
                            &[],
                            &[],
                            &[],
                            &[(0, 999), (0, 2)],
                        ))])),
                    ],
                )],
            ),
            (
                6,
                vec![chain_glyphs(
                    &[1],
                    &[Some(set(&[Record::Rule(rule(
                        &[],
                        &[],
                        &[],
                        &[(1, 1), (0, 3)],
                    ))]))],
                )],
            ),
            (1, vec![single_subst(&[(1, 7)])]),
        ],
    );
    let gpos_table = layout_with_feature(
        b"kern",
        &[0],
        &[
            (
                8,
                vec![chain_glyphs(
                    &[7],
                    &[Some(set(&[Record::Rule(rule(
                        &[],
                        &[],
                        &[],
                        &[(0, 0), (0, 1)],
                    ))]))],
                )],
            ),
            (
                8,
                vec![chain_glyphs(
                    &[7],
                    &[Some(set(&[Record::Rule(rule(
                        &[],
                        &[],
                        &[],
                        &[(0, 0), (0, 2)],
                    ))]))],
                )],
            ),
            (1, vec![single_pos(&[7], 15, 0)]),
        ],
    );

    let data = minimal_sfnt(&[(b"GSUB", gsub_table), (b"GPOS", gpos_table)]);
    let font = Font::for_shaping(&data, 0).expect("font");
    let plan = ShapePlan::new(font.default_instance(), latn_props(), &[]);
    let prepared_plan = plan.clone().with_prepared_chain_rules();
    let chain = prepared_plan.chain_rules.as_ref().expect("prepared");

    assert_eq!(chain.set_count(), 5);
    assert_eq!(chain.rule_count(), 5);
    assert!(chain.get_compiled(GSUB, 0, 0, 0).is_some());
    assert!(chain.get_compiled(GSUB, 1, 0, 1).is_some());
    assert!(chain.get_compiled(GSUB, 2, 0, 0).is_some());
    assert!(chain.get_compiled(GPOS, 0, 0, 0).is_some());
    assert!(chain.get_compiled(GPOS, 1, 0, 0).is_some());

    for text in ["ab", "a", "abc"] {
        let want = shape_with_plan(&font, &plan, text);
        let got = shape_with_plan(&font, &prepared_plan, text);
        assert_eq!(got.glyph_infos(), want.glyph_infos(), "{text}");
        assert_eq!(got.glyph_positions(), want.glyph_positions(), "{text}");
    }
}

#[test]
fn adr0256_i4_chain_rule_trie_preserves_record_order_with_backtrack() {
    extern crate std;
    // 5+ rules in one ChainRuleSet with overlapping prefixes and backtrack conditions:
    // Rule 0: backtrack=[9], input=[2], lookup -> 10 (fails unless preceded by glyph 9)
    // Rule 1: backtrack=[], input=[2, 3], lookup -> 11 (longer prefix, must NOT win if rule 0 matches, must win if rule 0's backtrack fails)
    // Rule 2: backtrack=[8], input=[2, 3], lookup -> 12
    // Rule 3: backtrack=[], input=[2], lookup -> 13 (shorter fallback after longer rule 1 fails on 3rd glyph)
    // Rule 4: backtrack=[], input=[4], lookup -> 14
    let rules_set = set(&[
        Record::Rule(rule(&[9], &[2], &[], &[(0, 1)])),
        Record::Rule(rule(&[], &[2, 3], &[], &[(0, 2)])),
        Record::Rule(rule(&[8], &[2, 3], &[], &[(0, 3)])),
        Record::Rule(rule(&[], &[2], &[], &[(0, 4)])),
        Record::Rule(rule(&[], &[4], &[], &[(0, 1)])),
    ]);
    let gsub_table = layout_with_feature(
        b"calt",
        &[0],
        &[
            (6, vec![chain_glyphs(&[1], &[Some(rules_set)])]),
            (1, vec![single_subst(&[(1, 10)])]),
            (1, vec![single_subst(&[(1, 11)])]),
            (1, vec![single_subst(&[(1, 12)])]),
            (1, vec![single_subst(&[(1, 13)])]),
        ],
    );
    let data = minimal_sfnt(&[(b"GSUB", gsub_table)]);
    let font = Font::for_shaping(&data, 0).expect("font");
    let eager_plan =
        ShapePlan::new(font.default_instance(), latn_props(), &[]).with_eager_lookups();
    let prepared_plan = eager_plan.clone().with_prepared_chain_rules();
    let chain = prepared_plan.chain_rules.as_ref().expect("prepared");
    assert!(chain.byte_size() <= super::chain_rules::MAX_PREPARED_CHAIN_BYTES);
    assert!(chain.trie_node_count() > 0);

    // Map codepoints so 'a'->1, 'b'->2, 'c'->3, 'd'->4, 'i'->9
    let shape_raw = |plan: &ShapePlan<'_>, glyphs: &[u32], flags: BufferFlags| {
        let mut buf = UnicodeBuffer::new();
        buf.set_flags(flags);
        for (idx, &cp) in glyphs.iter().enumerate() {
            // minimal_sfnt maps codepoint 0x61.. -> 1..
            buf.push(cp, idx as u32);
        }
        let g = shape(font.default_instance(), &Scale::unscaled(&font), plan, buf);
        (g.glyph_infos().to_vec(), g.glyph_positions().to_vec())
    };
    // 0x69='i'->9, 0x61='a'->1, 0x62='b'->2, 0x63='c'->3, 0x64='d'->4
    let inputs: [&[u32]; 4] = [
        &[0x69, 0x61, 0x62, 0x63], // backtrack 9 succeeds -> rule 0 wins (1 -> 10)
        &[0x61, 0x62, 0x63],       // backtrack 9 fails, [2, 3] matches -> rule 1 wins (1 -> 11)
        &[0x61, 0x62, 0x64],       // backtrack 9 fails, [2, 3] fails -> rule 3 wins (1 -> 13)
        &[0x61, 0x64],             // rule 4 wins (1 -> 10)
    ];
    for flags in [
        BufferFlags::DEFAULT,
        BufferFlags::DEFAULT.union(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT),
    ] {
        for inp in inputs {
            assert_eq!(
                shape_raw(&prepared_plan, inp, flags),
                shape_raw(&eager_plan, inp, flags),
                "inp={inp:?} flags={flags:?}"
            );
        }
    }

    // Also test Gulzar-Regular real corpus font if available.
    let path = std::env::var_os("SOFEL_TESTDATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| {
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/testdata")
        })
        .join("harfbuzz/perf/fonts/Gulzar-Regular.ttf");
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
    let gfont = Font::new(&bytes, 0).expect("parse Gulzar-Regular");
    let gprops = ResolvedProperties {
        direction: Direction::Rtl,
        script: Script::from_iso15924(b"Arab"),
        language: None,
    };
    let gplan = ShapePlan::new(gfont.default_instance(), gprops, &[]);
    let gprep = gplan
        .clone()
        .with_eager_lookups()
        .with_prepared_chain_rules();
    assert!(gprep.chain_rules.is_some());
    if let Some(gchain) = gprep.chain_rules.as_ref() {
        assert!(gchain.byte_size() <= super::chain_rules::MAX_PREPARED_CHAIN_BYTES);
    }
    let text = "بسم الله الرحمن الرحيم";
    assert_eq!(
        shape_with_plan(&gfont, &gprep, text).glyph_infos(),
        shape_with_plan(&gfont, &gplan, text).glyph_infos()
    );
}
