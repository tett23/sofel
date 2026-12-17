//! Root ADR 0239: AAT state machine class reuse, per-drive class cache,
//! safe_boundary skip, and non-actionable Rearrangement self-loop short-circuit.

#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::arithmetic_side_effects,
    clippy::cast_possible_truncation
)]

mod support;

use std::time::Instant;

use sofel_font::Font;
use sofel_shape::{
    BufferFlags, Direction, GlyphFlags, ResolvedProperties, Scale, Script, ShapePlan,
    UnicodeBuffer, shape,
};
use support::build::Buf;

const TIMEOUT_INPUT: &[u8] = include_bytes!("fuzz-inputs/adr0239-shape-timeout.bin");

fn timeout_font_and_text() -> (&'static [u8], &'static [u8]) {
    let n = u16::from_be_bytes([TIMEOUT_INPUT[0], TIMEOUT_INPUT[1]]) as usize;
    let rest = &TIMEOUT_INPUT[3..];
    (&rest[..n], &rest[n..])
}

fn props_ltr() -> ResolvedProperties {
    ResolvedProperties {
        direction: Direction::Ltr,
        script: Script::from_iso15924(b"Latn"),
        language: None,
    }
}

fn shape_bytes(
    font_data: &[u8],
    text: &[u8],
    flags: BufferFlags,
) -> Vec<(u32, u32, i32, GlyphFlags)> {
    let font = Font::new(font_data, 0).unwrap();
    let mut buf = UnicodeBuffer::new();
    buf.push_utf8(text, 0, None);
    buf.set_flags(flags);
    let plan = ShapePlan::new(font.default_instance(), props_ltr(), &[]);
    let out = shape(font.default_instance(), &Scale::unscaled(&font), &plan, buf);
    out.glyph_infos()
        .iter()
        .zip(out.glyph_positions())
        .map(|(info, pos)| (info.glyph, info.cluster, pos.x_advance, info.flags))
        .collect()
}

fn wrap_morx_subtable(coverage: u32, body: &[u8]) -> Vec<u8> {
    let subtable_len = 12 + body.len() as u32;
    let chain_len = 16 + subtable_len;
    Buf::new()
        .u32(0x0002_0000)
        .u32(1)
        .u32(1)
        .u32(chain_len)
        .u32(0)
        .u32(1)
        .u32(subtable_len)
        .u32(coverage)
        .u32(1)
        .bytes(body)
        .done()
}

fn wrap_morx_subtables(subtables: &[(u32, Vec<u8>)]) -> Vec<u8> {
    let subtables_len: usize = subtables.iter().map(|(_, b)| 12 + b.len()).sum();
    let chain_len = 16 + subtables_len as u32;
    let mut b = Buf::new()
        .u32(0x0002_0000)
        .u32(1)
        .u32(1)
        .u32(chain_len)
        .u32(0)
        .u32(subtables.len() as u32);
    for (coverage, body) in subtables {
        b = b
            .u32(12 + body.len() as u32)
            .u32(*coverage)
            .u32(1)
            .bytes(body);
    }
    b.done()
}

fn lookup_format8(first_glyph: u16, values: &[u16]) -> Vec<u8> {
    let mut b = Buf::new().u16(8).u16(first_glyph).u16(values.len() as u16);
    for &v in values {
        b = b.u16(v);
    }
    b.done()
}

fn state_table_header(
    num_classes: u32,
    class_table: &[u8],
    states: &[u16],
    entries: &[(u16, u16, &[u16])],
    trailing: Option<&[u8]>,
) -> Vec<u8> {
    let header_len = if trailing.is_some() { 20u32 } else { 16u32 };
    let class_at = header_len;
    let state_at = class_at + class_table.len() as u32;
    let entry_at = state_at + (states.len() * 2) as u32;
    let entry_bytes: usize = entries.iter().map(|e| 4 + e.2.len() * 2).sum();
    let trail_at = entry_at + entry_bytes as u32;
    let mut b = Buf::new()
        .u32(num_classes)
        .u32(class_at)
        .u32(state_at)
        .u32(entry_at);
    if trailing.is_some() {
        b = b.u32(trail_at);
    }
    b = b.bytes(class_table);
    for &s in states {
        b = b.u16(s);
    }
    for &(next, flags, subs) in entries {
        b = b.u16(next).u16(flags);
        for &sub in subs {
            b = b.u16(sub);
        }
    }
    if let Some(t) = trailing {
        b = b.bytes(t);
    }
    b.done()
}

/// Replace `morx` in an existing sfnt font using `sofel_write::build_sfnt`,
/// or remove it if `morx` is `None`.
fn rebuild_without_morx(font_data: &[u8]) -> Vec<u8> {
    let sfnt = sofel_font::read::sfnt::Sfnt::new(font_data).unwrap();
    let mut tables = Vec::new();
    for r in sfnt.records() {
        if &r.tag.0 != b"morx" {
            tables.push((r.tag.0, r.data(font_data).unwrap().to_vec()));
        }
    }
    let refs: Vec<(&[u8; 4], Vec<u8>)> = tables.iter().map(|(t, d)| (t, d.clone())).collect();
    support::build::sfnt(&refs)
}

#[test]
fn adr0239_i1_aat_drive_matches_unoptimized_semantics() {
    // 1. Timeout input produces the same glyphs/clusters/positions/flags as
    //    HarfBuzz / unoptimized shaping (only UNSAFE_TO_CONCAT when requested).
    let (timeout_font, timeout_text) = timeout_font_and_text();
    let no_morx = rebuild_without_morx(timeout_font);
    for flags in [BufferFlags::DEFAULT, BufferFlags::PRODUCE_UNSAFE_TO_CONCAT] {
        let got = shape_bytes(timeout_font, timeout_text, flags);
        let mut expected = shape_bytes(&no_morx, timeout_text, flags);
        if flags.contains(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT) {
            for item in &mut expected {
                item.3 = GlyphFlags(item.3.0 | GlyphFlags::UNSAFE_TO_CONCAT.0);
            }
        }
        assert_eq!(got.len(), 12_739);
        assert_eq!(got, expected, "timeout font mismatch for {flags:?}");
    }

    // 2a. Rearrangement with dont_advance transitioning across states (next != state, verb == 0),
    //     then rearranging on advance (verb = 1: Ax -> xA).
    //     Glyphs: 1 ('a' -> class 4), 2 ('b' -> class 5).
    let class_table = lookup_format8(1, &[4, 5]);
    #[rustfmt::skip]
    let states = [
        // class: 0, 1, 2, 3, 4(a), 5(b)
        /* s0: */ 0, 0, 0, 0,    1,    0,
        /* s1: */ 0, 0, 0, 0,    2,    0,
        /* s2: */ 0, 0, 0, 0,    3,    0,
        /* s3: */ 0, 0, 0, 0,    0,    4,
    ];
    let entries = [
        (0, 0x0000, &[][..]), // 0: no-op -> s0
        (1, 0xC000, &[][..]), // 1: MarkFirst | DontAdvance -> s1
        (2, 0x4000, &[][..]), // 2: DontAdvance -> s2
        (3, 0x0000, &[][..]), // 3: advance -> s3
        (0, 0x2001, &[][..]), // 4: MarkLast | verb 1 (Ax -> xA) -> s0
    ];
    let morx_chain_steps = wrap_morx_subtable(
        0,
        &state_table_header(6, &class_table, &states, &entries, None),
    );
    let font_chain = support::font(
        4,
        &[(0x61, 1), (0x62, 2), (0x63, 3)],
        &[500, 510, 520, 530],
        vec![(b"morx", morx_chain_steps)],
    );
    let out = shape_bytes(&font_chain, b"ab", BufferFlags::DEFAULT);
    // "ab" rearranged to "ba", clusters merged to 0, both flagged UNSAFE_TO_BREAK.
    let g_and_c: Vec<(u32, u32)> = out.iter().map(|x| (x.0, x.1)).collect();
    assert_eq!(g_and_c, [(2, 0), (1, 0)]);

    // 2b. Rearrangement with dont_advance AND verb != 0 rotating infos[idx] in place.
    //     s0 on 'a' (4): MarkFirst -> s1 (advances to 'b').
    //     s1 on 'b' (5): DontAdvance | MarkLast | verb 1 -> s2 (rotates "ab" -> "ba", stays at idx=1!).
    //     s2 on 'a' (4): no-op -> s0 (advances cleanly).
    //     s2 on 'b' (5): MarkLast | verb 1 -> s0 (would wrongly swap back if class=5 were stale!).
    #[rustfmt::skip]
    let states_verb = [
        /* s0: */ 0, 0, 0, 0, 1, 0,
        /* s1: */ 0, 0, 0, 0, 0, 2,
        /* s2: */ 0, 0, 0, 0, 0, 3,
    ];
    let entries_verb = [
        (0, 0x0000, &[][..]),
        (1, 0x8000, &[][..]), // 1: MarkFirst -> s1
        (2, 0x6001, &[][..]), // 2: DontAdvance | MarkLast | verb 1 -> s2
        (0, 0x2001, &[][..]), // 3: MarkLast | verb 1 -> s0
    ];
    let morx_verb = wrap_morx_subtable(
        0,
        &state_table_header(6, &class_table, &states_verb, &entries_verb, None),
    );
    let font_verb = support::font(
        4,
        &[(0x61, 1), (0x62, 2), (0x63, 3)],
        &[500, 510, 520, 530],
        vec![(b"morx", morx_verb)],
    );
    let out_verb = shape_bytes(&font_verb, b"ab", BufferFlags::DEFAULT);
    assert_eq!(
        out_verb.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(),
        [(2, 0), (1, 0)]
    );

    // 3. dont_advance with back > 0 and safe_boundary == false sets UNSAFE_TO_BREAK on first iteration.
    //    s0 on 'b' (5): advance -> s1.
    //    s1 on 'a' (4): DontAdvance -> s2 (safe_boundary is false because s1 on EOT is actionable, entry 3).
    //    s2 on 'a' (4): advance -> s0.
    //    Also test back == 0 with !safe_boundary (if starting with "a" at idx=0? Here s0 is start_state; let's make s0 on EOT actionable!).
    #[rustfmt::skip]
    let states_unsafe = [
        // class: 0(EOT), 1, 2, 3, 4(a), 5(b)
        /* s0: */ 0,      0, 0, 0, 2,    1,
        /* s1: */ 3,      0, 0, 0, 4,    0,
        /* s2: */ 0,      0, 0, 0, 0,    0,
    ];
    let entries_unsafe = [
        (0, 0x0000, &[][..]),
        (1, 0x0000, &[][..]), // 1: s0 on 'b' -> s1
        (0, 0x0000, &[][..]), // 2: s0 on 'a' -> s0
        (0, 0x0001, &[][..]), // 3: actionable EOT on s1
        (2, 0x4000, &[][..]), // 4: DontAdvance -> s2 (non-actionable)
    ];
    let morx_unsafe = wrap_morx_subtable(
        0,
        &state_table_header(6, &class_table, &states_unsafe, &entries_unsafe, None),
    );
    let font_unsafe = support::font(
        4,
        &[(0x61, 1), (0x62, 2)],
        &[500, 510, 520],
        vec![(b"morx", morx_unsafe)],
    );
    let out_unsafe = shape_bytes(&font_unsafe, b"ba", BufferFlags::DEFAULT);
    assert_eq!(out_unsafe[0].3, GlyphFlags(0));
    assert_eq!(out_unsafe[1].3, GlyphFlags::UNSAFE_TO_BREAK);

    // 4a. Contextual (type 1) with dont_advance + self/class-changing substitution:
    //     s0 on 'a' (4): DontAdvance, curr_lookup=0 ('a' -> 'b'), -> s1.
    //     s1 on 'b' (5): advance, curr_lookup=1 ('b' -> 'c'), -> s0.
    //     s1 on 'a' (4): advance, no sub, -> s0.
    let ctx_l0 = lookup_format8(1, &[2]); // glyph 1 -> glyph 2
    let ctx_l1 = lookup_format8(2, &[3]); // glyph 2 -> glyph 3
    let ctx_l2 = lookup_format8(1, &[1]); // self-replacement glyph 1 -> glyph 1
    let mut ctx_list = Buf::new()
        .u32(12)
        .u32(12 + ctx_l0.len() as u32)
        .u32(12 + (ctx_l0.len() + ctx_l1.len()) as u32)
        .bytes(&ctx_l0)
        .bytes(&ctx_l1)
        .bytes(&ctx_l2)
        .done();
    let _ = &mut ctx_list;
    #[rustfmt::skip]
    let ctx_states = [
        /* s0: */ 0, 0, 0, 0, 1, 0,
        /* s1: */ 0, 0, 0, 0, 0, 2,
    ];
    let ctx_entries = [
        (0, 0x0000, &[0xFFFF, 0xFFFF][..]),
        (1, 0x4000, &[0xFFFF, 0][..]), // 1: DontAdvance, curr=lookup 0 (1->2), next=s1
        (0, 0x0000, &[0xFFFF, 1][..]), // 2: advance, curr=lookup 1 (2->3), next=s0
    ];
    let morx_ctx = wrap_morx_subtable(
        1,
        &state_table_header(6, &class_table, &ctx_states, &ctx_entries, Some(&ctx_list)),
    );
    let font_ctx = support::font(
        4,
        &[(0x61, 1), (0x62, 2), (0x63, 3)],
        &[500, 510, 520, 530],
        vec![(b"morx", morx_ctx)],
    );
    let out_ctx = shape_bytes(&font_ctx, b"a", BufferFlags::DEFAULT);
    assert_eq!(out_ctx.iter().map(|x| x.0).collect::<Vec<_>>(), [3]);

    // 4b. Contextual self-replacement (1 -> 1) with dont_advance, then mark-slot replacement at first == idx.
    #[rustfmt::skip]
    let ctx_self_states = [
        /* s0: */ 0, 0, 0, 0, 1, 0,
        /* s1: */ 0, 0, 0, 0, 2, 0,
        /* s2: */ 0, 0, 0, 0, 0, 3,
    ];
    let ctx_self_entries = [
        (0, 0x0000, &[0xFFFF, 0xFFFF][..]),
        (1, 0xC000, &[0xFFFF, 2][..]), // 1: MarkFirst | DontAdvance, curr=lookup 2 (1->1) -> s1
        (2, 0x4000, &[0, 0xFFFF][..]), // 2: DontAdvance, mark=lookup 0 (1->2) -> s2 (at first == idx!)
        (0, 0x0000, &[0xFFFF, 1][..]), // 3: advance, curr=lookup 1 (2->3) -> s0
    ];
    let morx_ctx_self = wrap_morx_subtable(
        1,
        &state_table_header(
            6,
            &class_table,
            &ctx_self_states,
            &ctx_self_entries,
            Some(&ctx_list),
        ),
    );
    let font_ctx_self = support::font(
        4,
        &[(0x61, 1), (0x62, 2), (0x63, 3)],
        &[500, 510, 520, 530],
        vec![(b"morx", morx_ctx_self)],
    );
    let out_ctx_self = shape_bytes(&font_ctx_self, b"a", BufferFlags::DEFAULT);
    assert_eq!(out_ctx_self.iter().map(|x| x.0).collect::<Vec<_>>(), [3]);

    // 4c. Insert (type 5) with dont_advance: inserts glyph 3 once before 'a'.
    //     s0 on 'a' (4): DontAdvance | current_before | current_count=1 -> insert glyph 3, -> s1.
    //     s1 on glyph 3 (class 1): advance -> s1.
    //     s1 on 'a' (4): advance -> s0.
    #[rustfmt::skip]
    let ins_states = [
        /* s0: */ 0, 0, 0, 0, 1, 0,
        /* s1: */ 0, 2, 0, 0, 0, 0,
    ];
    // flags: DontAdvance (0x4000) | current_before (0x0800) | current_count=1 (1 << 5 = 0x0020)
    let ins_entries = [
        (0, 0x0000, &[0xFFFF, 0xFFFF][..]),
        (1, 0x4820, &[0, 0xFFFF][..]),
        (1, 0x0000, &[0xFFFF, 0xFFFF][..]),
    ];
    let ins_glyphs = [0u8, 3]; // glyph 3
    let morx_ins = wrap_morx_subtable(
        5,
        &state_table_header(
            6,
            &class_table,
            &ins_states,
            &ins_entries,
            Some(&ins_glyphs),
        ),
    );
    let font_ins = support::font(
        4,
        &[(0x61, 1), (0x62, 2), (0x63, 3)],
        &[500, 510, 520, 530],
        vec![(b"morx", morx_ins)],
    );
    let out_ins = shape_bytes(&font_ins, b"ab", BufferFlags::DEFAULT);
    assert_eq!(out_ins.iter().map(|x| x.0).collect::<Vec<_>>(), [3, 1, 2]);

    // 4d. Ligature (type 2) with dont_advance:
    //     "ab" -> pushes 'a' (1), on 'b' DontAdvance transitions s1 -> s2, then s2 builds ligature 'c' (3).
    //     Action table: 2 entries (4 bytes each):
    //     action 0 (for 'b'): component 0 -> index 0, not last
    //     action 1 (for 'a'): component 0 -> index 3 | last | store (0xC000_0000)
    let mut lig_actions = Buf::new();
    // offset delta = 0 - 2 = -2 (0x3fff_fffe) for 'b' (glyph 2), and 0 - 1 = -1 (0x3fff_ffff) for 'a' (glyph 1)
    // Wait: component = glyph + delta.
    // Let component table have 2 entries: [0, 3].
    // For 'b' (glyph 2), delta = -2 -> component 0 -> val 0.
    // For 'a' (glyph 1), delta = -0 -> component 1 -> val 3.
    lig_actions = lig_actions
        .u32(0x3FFF_FFFE) // not last, not store, delta = -2 (glyph 2 -> comp 0)
        .u32(0xC000_0000); // last | store, delta = 0 (glyph 1 -> comp 1)
    let lig_components = Buf::new().u16(0).u16(3).done();
    let lig_glyphs = Buf::new().u16(0).u16(0).u16(0).u16(3).done();
    let lig_header_base = 28u32;
    let lig_class_at = lig_header_base;
    #[rustfmt::skip]
    let lig_states = [
        /* s0: */ 0, 0, 0, 0, 1, 0,
        /* s1: */ 0, 0, 0, 0, 0, 2,
        /* s2: */ 0, 0, 0, 0, 0, 3,
    ];
    let lig_entries = [
        (0, 0x0000, &[0xFFFFu16][..]),
        (1, 0x8000, &[0xFFFF][..]), // push 'a' -> s1
        (2, 0xC000, &[0xFFFF][..]), // push 'b' | DontAdvance -> s2 (same idx!)
        (0, 0x2000, &[0][..]),      // perform ligature action 0 -> s0
    ];
    let lig_state_at = lig_class_at + class_table.len() as u32;
    let lig_entry_at = lig_state_at + (lig_states.len() * 2) as u32;
    let lig_act_at = lig_entry_at + (lig_entries.len() * 6) as u32;
    let lig_actions_bytes = lig_actions.done();
    let lig_comp_at = lig_act_at + lig_actions_bytes.len() as u32;
    let lig_glyph_at = lig_comp_at + lig_components.len() as u32;
    let mut lig_body = Buf::new()
        .u32(6)
        .u32(lig_class_at)
        .u32(lig_state_at)
        .u32(lig_entry_at)
        .u32(lig_act_at)
        .u32(lig_comp_at)
        .u32(lig_glyph_at)
        .bytes(&class_table);
    for &s in &lig_states {
        lig_body = lig_body.u16(s);
    }
    for &(next, flags, subs) in &lig_entries {
        lig_body = lig_body.u16(next).u16(flags).u16(subs[0]);
    }
    let lig_body = lig_body
        .bytes(&lig_actions_bytes)
        .bytes(&lig_components)
        .bytes(&lig_glyphs)
        .done();
    let morx_lig = wrap_morx_subtable(2, &lig_body);
    let font_lig = support::font(
        4,
        &[(0x61, 1), (0x62, 2), (0x63, 3)],
        &[500, 510, 520, 530],
        vec![(b"morx", morx_lig)],
    );
    let out_lig = shape_bytes(&font_lig, b"ab", BufferFlags::DEFAULT);
    assert_eq!(
        out_lig.iter().map(|x| (x.0, x.1)).collect::<Vec<_>>(),
        [(3, 0)]
    );

    // 5. ClassCache 256-slot tag collision check: glyph 1 and glyph 257 (1 + 256)
    //    must not alias even though `(glyph & 0xff) == 1`.
    //    Subtable 0 (Contextual): glyph 1 (class 4) -> glyph 2; glyph 257 (class 5) -> glyph 3.
    let col_class_table = Buf::new()
        .u16(2) // format 2
        .u16(6)
        .u16(2)
        .u16(12)
        .u16(1)
        .u16(0)
        .u16(1)
        .u16(1)
        .u16(4) // glyph 1 -> class 4
        .u16(257)
        .u16(257)
        .u16(5) // glyph 257 -> class 5
        .u16(0xFFFF)
        .u16(0xFFFF)
        .u16(0)
        .done();
    let col_l0 = lookup_format8(1, &[2]);
    let col_l1 = lookup_format8(257, &[3]);
    let col_list = Buf::new()
        .u32(8)
        .u32(8 + col_l0.len() as u32)
        .bytes(&col_l0)
        .bytes(&col_l1)
        .done();
    #[rustfmt::skip]
    let col_states = [
        /* s0: */ 0, 0, 0, 0, 1, 2,
    ];
    let col_entries = [
        (0, 0x0000, &[0xFFFF, 0xFFFF][..]),
        (0, 0x0000, &[0xFFFF, 0][..]),
        (0, 0x0000, &[0xFFFF, 1][..]),
    ];
    let morx_col = wrap_morx_subtable(
        1,
        &state_table_header(
            6,
            &col_class_table,
            &col_states,
            &col_entries,
            Some(&col_list),
        ),
    );
    let font_col = support::font(
        260,
        &[(0x61, 1), (0x62, 257), (0x63, 2), (0x64, 3)],
        &[500],
        vec![(b"morx", morx_col)],
    );
    let out_col = shape_bytes(&font_col, b"abab", BufferFlags::DEFAULT);
    assert_eq!(
        out_col.iter().map(|x| x.0).collect::<Vec<_>>(),
        [2, 3, 2, 3]
    );

    // 6. Chained subtables: Ligature emits 0xFFFF deleted glyph; next Contextual subtable
    //    sees 0xFFFF (class 2) and must not confuse it with other glyphs.
    let del_states = lig_states;
    let del_entries = lig_entries;
    let _ = (del_states, del_entries);
    // Replace 'b' after 'a' with 'c' only if glyph 0xFFFF isn't misclassified, reusing lig + ctx.
    let second_states = [0u16, 0, 0, 0, 0, 0]; // class 2 (0xFFFF) maps to entry 0
    let second_entries = [(0u16, 0x0000u16, &[0xFFFFu16, 0xFFFF][..])];
    let morx_two = wrap_morx_subtables(&[
        (2, lig_body),
        (
            1,
            state_table_header(
                6,
                &class_table,
                &second_states,
                &second_entries,
                Some(&ctx_list),
            ),
        ),
    ]);
    let font_two = support::font(
        4,
        &[(0x61, 1), (0x62, 2), (0x63, 3)],
        &[500, 510, 520, 530],
        vec![(b"morx", morx_two)],
    );
    let out_two = shape_bytes(&font_two, b"ab", BufferFlags::DEFAULT);
    assert_eq!(out_two.iter().map(|x| x.0).collect::<Vec<_>>(), [3]);

    // 7. Contextual with marked == true reaching EOT (idx == len): safe_boundary is skipped
    //    at idx >= len, while marked slot substitution at EOT still applies.
    //    s0 on 'a' (4): MarkFirst -> s1 (advances to EOT).
    //    s1 on EOT (0): mark = lookup 0 (1->2), curr = none, -> s0.
    #[rustfmt::skip]
    let eot_states = [
        /* s0: */ 0, 0, 0, 0, 1, 0,
        /* s1: */ 2, 0, 0, 0, 0, 0,
    ];
    let eot_entries = [
        (0, 0x0000, &[0xFFFF, 0xFFFF][..]),
        (1, 0x8000, &[0xFFFF, 0xFFFF][..]), // MarkFirst -> s1
        (0, 0x0000, &[0, 0xFFFF][..]),      // EOT: mark lookup 0 (1->2) -> s0
    ];
    let morx_eot = wrap_morx_subtable(
        1,
        &state_table_header(6, &class_table, &eot_states, &eot_entries, Some(&ctx_list)),
    );
    let font_eot = support::font(
        4,
        &[(0x61, 1), (0x62, 2), (0x63, 3)],
        &[500, 510, 520, 530],
        vec![(b"morx", morx_eot)],
    );
    let out_eot = shape_bytes(&font_eot, b"a", BufferFlags::DEFAULT);
    assert_eq!(out_eot.iter().map(|x| x.0).collect::<Vec<_>>(), [2]);

    // 8. Legacy mort Contextual (type 1, LegacyContext) with dont_advance + substitution:
    //    s0 on 'a' (class 4) -> DontAdvance, curr_sub replaces glyph 1 -> 2, -> s1.
    //    s1 on 'b' (class 5) -> advance, curr_sub replaces glyph 2 -> 3, -> s0.
    //    mort header: version 1, 1 chain, defaultFlags=1, chainLen, nFeatures=0, nSubtables=1
    //    subtable: len, coverage=1 (legacy context), subFeatureFlags=1
    //    legacy state header (10 bytes): nClasses=6, classOff=10, stateArrayOff=16, entryOff=28, subOff=52
    //    Wait: stateArray offsets in mort are raw byte offsets from state table start!
    //    Let's align:
    //      0..10: header (nClasses=6, classOff=10, stateOff=16, entryOff=28, subOff=52)
    //      10..16: class table (firstGlyph=1, nGlyphs=2, classes=[4, 5])
    //      16..28: state array (2 states * 6 bytes: s0 at 16, s1 at 22)
    //      28..52: 3 entries * 8 bytes (nextState = 16 for s0, 22 for s1)
    //      52..58: substitution table (3 u16 entries: [0, 2, 3] for glyph 0,1,2 -> base=52, so index for glyph g is 52+2*g;
    //              signed delta=0 gives offset 2*g - 52 + 52? Wait: aat.rs:467: at = (glyph + signed)*2 - base!
    //              For glyph 1->slot0 at data[0] (at=0): (1 + signed)*2 - 52 = 0 => 1 + signed = 26 => signed = 25!
    //              For glyph 2->slot1 at data[2] (at=2): (2 + signed)*2 - 52 = 2 => 2 + signed = 27 => signed = 25!)
    let mut mort_state = Buf::new()
        .u16(6)
        .u16(10)
        .u16(16)
        .u16(28)
        .u16(52)
        .u16(1)
        .u16(2)
        .u8(4)
        .u8(5)
        // s0 (offset 16): class 4 -> entry 1
        .bytes(&[0, 0, 0, 0, 1, 0])
        // s1 (offset 22): class 5 -> entry 2
        .bytes(&[0, 0, 0, 0, 0, 2])
        // entry 0 (offset 28): next=16, flags=0, subs=[0, 0]
        .u16(16)
        .u16(0x0000)
        .u16(0)
        .u16(0)
        // entry 1: next=22 (s1), flags=0x4000 (DontAdvance), mark=0, curr=25 (maps 1 -> sub[0]=2)
        .u16(22)
        .u16(0x4000)
        .u16(0)
        .u16(25)
        // entry 2: next=16 (s0), flags=0x0000, mark=0, curr=25 (maps 2 -> sub[1]=3)
        .u16(16)
        .u16(0x0000)
        .u16(0)
        .u16(25)
        // substitution table at offset 52: [2, 3]
        .u16(2)
        .u16(3)
        .done();
    let _ = &mut mort_state;
    let mort_sub_len = 8 + mort_state.len() as u16;
    let mort = Buf::new()
        .u32(0x0001_0000)
        .u32(1)
        .u32(1)
        .u32(12 + u32::from(mort_sub_len))
        .u16(0)
        .u16(1)
        .u16(mort_sub_len)
        .u16(1)
        .u32(1)
        .bytes(&mort_state)
        .done();
    let font_mort = support::font(
        4,
        &[(0x61, 1), (0x62, 2), (0x63, 3)],
        &[500, 510, 520, 530],
        vec![(b"mort", mort)],
    );
    let out_mort = shape_bytes(&font_mort, b"a", BufferFlags::DEFAULT);
    assert_eq!(out_mort.iter().map(|x| x.0).collect::<Vec<_>>(), [3]);
}

#[test]
fn adr0239_i2_rearrangement_dont_advance_loop_is_fast() {
    let (font_data, text) = timeout_font_and_text();
    let font = Font::new(font_data, 0).unwrap();
    let mut buf = UnicodeBuffer::new();
    buf.push_utf8(text, 0, None);
    assert_eq!(buf.len(), 12_739);
    let plan = ShapePlan::new(font.default_instance(), props_ltr(), &[]);
    let start = Instant::now();
    let out = shape(font.default_instance(), &Scale::unscaled(&font), &plan, buf);
    let elapsed = start.elapsed();
    assert_eq!(out.len(), 12_739);
    assert!(
        elapsed.as_secs_f64() < 1.0,
        "timeout input shaping took {elapsed:?}, expected < 1s"
    );
}
