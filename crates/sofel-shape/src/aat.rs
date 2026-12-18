//! Extended AAT metamorphosis chains and state-driven rearrangement.
pub(crate) mod features;
pub(crate) mod kerning;
use sofel_font::read::{aat_lookup::AatLookup, be};

// HarfBuzz HB_AAT_MAX_SUBTABLES bounds each complete table.
const MAX_SUBTABLES: u32 = 1024;

/// A chain subtable and its application flags.
#[derive(Clone, Debug)]
pub struct Subtable<'a> {
    /// Coverage direction flags.
    pub coverage: u32,
    /// Chain flags required for this subtable.
    pub flags: u32,
    /// Operation on the glyph buffer.
    pub action: Action<'a>,
}
/// The default flags and ordered operations in a morx chain.
#[derive(Debug, Clone)]
pub struct Chain<'a> {
    /// Initially enabled feature flags.
    pub(super) ranges: features::Ranges,
    /// Subtables in application order.
    pub substitutions: alloc::vec::Vec<Subtable<'a>>,
}
/// Reads extended morx or legacy mort substitution chains.
pub fn chains<'a>(
    data: &'a [u8],
    glyphs: u32,
    legacy: bool,
    tags: Option<sofel_font::read::ltag::Ltag<'_>>,
    language: Option<&crate::Language>,
    selections: &features::Selections,
) -> Option<alloc::vec::Vec<Chain<'a>>> {
    let version = be::u16_at(data, 0)?;
    if version == 0 {
        return None;
    }
    let count = be::u32_at(data, 4)?;
    let mut rest = data.get(8..)?;
    let mut chains = alloc::vec::Vec::new();
    let mut remaining_subtables = MAX_SUBTABLES;
    let mut map_budget = 1usize << 24;
    for _ in 0..count {
        let (chain, tail) = rest.split_at_checked(be::u32_at(rest, 4)? as usize)?;
        let flags = be::u32_at(chain, 0)?;
        let (header, n, tables) = if legacy {
            (
                12usize,
                usize::from(be::u16_at(chain, 8)?),
                u32::from(be::u16_at(chain, 10)?),
            )
        } else {
            (16, be::u32_at(chain, 8)? as usize, be::u32_at(chain, 12)?)
        };
        remaining_subtables = remaining_subtables.checked_sub(tables)?;
        let features = be::chunks_at::<12>(chain, header, n)?;
        let ranges =
            features::compile(flags, features, tags, language, selections, &mut map_budget);
        let mut body = chain.get(header.checked_add(n.checked_mul(12)?)?..)?;
        let mut substitutions = alloc::vec::Vec::new();
        for _ in 0..tables {
            let (length, coverage, flags_at) = if legacy {
                let c = u32::from(be::u16_at(body, 2)?);
                (
                    usize::from(be::u16_at(body, 0)?),
                    ((c & 0xff00) << 16) | (c & 255),
                    4usize,
                )
            } else {
                (be::u32_at(body, 0)? as usize, be::u32_at(body, 4)?, 8usize)
            };
            let (st, tail) = body.split_at_checked(length)?;
            body = tail;
            let payload = st.get(flags_at.checked_add(4)?..)?;
            let kind = coverage & 255;
            let action = match kind {
                0 | 1 | 2 | 5 if legacy => Action::Machine(StateTable::mort(payload, kind)?),
                0 | 1 | 2 | 5 => Action::Machine(StateTable::new(payload, glyphs, kind)?),
                4 => Action::Replace(AatLookup::new(payload, glyphs)?),
                _ => continue,
            };
            substitutions.push(Subtable {
                coverage,
                flags: be::u32_at(st, flags_at)?,
                action,
            });
        }
        if version >= 3 {
            sofel_font::read::kerx::check_glyph_coverage(body, tables, glyphs).ok()?;
        }
        chains.push(Chain {
            ranges,
            substitutions,
        });
        rest = tail;
    }
    Some(chains)
}

#[derive(Clone, Debug)]
pub enum Action<'a> {
    Replace(AatLookup<'a>),
    Machine(StateTable<'a>),
}

#[derive(Clone, Debug)]
pub struct StateTable<'a> {
    classes: StateClasses<'a>,
    num_classes: usize,
    states: &'a [u8],
    entries: &'a [u8],
    kind: MachineKind<'a>,
}

#[derive(Clone, Debug)]
enum StateClasses<'a> {
    Extended(AatLookup<'a>),
    Legacy {
        first_glyph: u16,
        classes: &'a [u8],
        state_origin: u16,
    },
}

#[derive(Clone, Debug)]
enum MachineKind<'a> {
    Rearrange,
    Kerning,
    Contextual(alloc::vec::Vec<AatLookup<'a>>),
    LegacyContext(&'a [u8], usize),
    Insert(&'a [u8]),
    Ligature(Ligature<'a>),
}

#[derive(Clone, Copy)]
struct Entry {
    next: u16,
    flags: u16,
    substitutions: [u16; 2],
}

const CLASS_CACHE_SLOTS: usize = 256;

/// Direct-mapped per-drive cache from 16-bit glyph ID to AAT class.
struct ClassCache([u32; CLASS_CACHE_SLOTS]);

impl ClassCache {
    fn new() -> Self {
        Self([u32::MAX; CLASS_CACHE_SLOTS])
    }

    #[inline]
    fn get(&self, glyph: u32) -> Option<usize> {
        let [b3, b2, hi, lo] = glyph.to_be_bytes();
        if b3 != 0 || b2 != 0 {
            return None;
        }
        let entry = *self.0.get(usize::from(lo))?;
        if (entry >> 16) != u32::from(hi) {
            return None;
        }
        let [_, _, c1, c0] = entry.to_be_bytes();
        Some(usize::from(u16::from_be_bytes([c1, c0])))
    }

    #[inline]
    fn set(&mut self, glyph: u32, class: usize) {
        let [b3, b2, hi, lo] = glyph.to_be_bytes();
        if b3 != 0 || b2 != 0 {
            return;
        }
        let Ok(class) = u16::try_from(class) else {
            return;
        };
        if let Some(slot) = self.0.get_mut(usize::from(lo)) {
            *slot = (u32::from(hi) << 16) | u32::from(class);
        }
    }
}

impl<'a> StateTable<'a> {
    fn new(data: &'a [u8], glyphs: u32, kind: u32) -> Option<Self> {
        let offset = |at| data.get(be::u32_at(data, at)? as usize..);
        let kind = match kind {
            0 => MachineKind::Rearrange,
            1 => MachineKind::Contextual(alloc::vec::Vec::new()),
            2 => MachineKind::Ligature(Ligature {
                legacy_bases: None,
                actions: offset(16)?,
                components: offset(20)?,
                glyphs: offset(24)?,
            }),
            5 => MachineKind::Insert(offset(16)?),
            _ => return None,
        };
        Self::from_kind(data, glyphs, kind)
    }
    fn from_kind(data: &'a [u8], glyphs: u32, kind: MachineKind<'a>) -> Option<Self> {
        let num_classes = be::u32_at(data, 0)? as usize;
        if num_classes < 4 {
            return None;
        }
        let offset = |at| data.get(be::u32_at(data, at)? as usize..);
        let mut table = Self {
            classes: StateClasses::Extended(AatLookup::new(offset(4)?, glyphs)?),
            num_classes,
            states: offset(8)?,
            entries: offset(12)?,
            kind,
        };
        // Start at the text entry state and check each reachable row.
        let mut states = 1;
        let mut lookup_count = 0;
        let mut state = 0;
        while state < states {
            for class in 0..num_classes {
                let entry = table.entry(state, class)?;
                let next = entry.next;
                for index in entry.substitutions.into_iter().filter(|i| *i != 0xffff) {
                    lookup_count = lookup_count.max(usize::from(index).saturating_add(1));
                }
                states = states.max(usize::from(next).saturating_add(1));
            }
            state = state.saturating_add(1);
        }
        if let MachineKind::Contextual(lookups) = &mut table.kind {
            let list = offset(16)?;
            let offsets = be::chunks_at::<4>(list, 0, lookup_count)?;
            for raw in offsets {
                lookups.push(AatLookup::new(
                    list.get(u32::from_be_bytes(*raw) as usize..)?,
                    glyphs,
                )?);
            }
        }
        Some(table)
    }
    fn mort(data: &'a [u8], kind: u32) -> Option<Self> {
        let offset = |at| be::u16_at(data, at).map(usize::from);
        let kind = match kind {
            0 => MachineKind::Rearrange,
            1 => {
                let base = offset(8)?;
                MachineKind::LegacyContext(data.get(base..)?, base)
            }
            2 => {
                let bases = [offset(8)?, offset(10)?, offset(12)?];
                MachineKind::Ligature(Ligature {
                    actions: data.get(bases[0]..)?,
                    components: data.get(bases[1]..)?,
                    glyphs: data.get(bases[2]..)?,
                    legacy_bases: Some(bases),
                })
            }
            5 => MachineKind::Insert(data.get(offset(8)?..)?),
            _ => return None,
        };
        Self::legacy(data, kind)
    }
    fn legacy(data: &'a [u8], kind: MachineKind<'a>) -> Option<Self> {
        let num_classes = usize::from(be::u16_at(data, 0)?);
        if num_classes < 4 {
            return None;
        }
        let class = data.get(usize::from(be::u16_at(data, 2)?)..)?;
        let state_origin = be::u16_at(data, 4)?;
        let table = Self {
            classes: StateClasses::Legacy {
                first_glyph: be::u16_at(class, 0)?,
                classes: be::slice_at(class, 4, usize::from(be::u16_at(class, 2)?))?,
                state_origin,
            },
            num_classes,
            states: data,
            entries: data.get(usize::from(be::u16_at(data, 6)?)..)?,
            kind,
        };
        let mut seen = alloc::collections::BTreeSet::new();
        let mut pending = alloc::vec![state_origin];
        seen.insert(state_origin);
        while let Some(state) = pending.pop() {
            for c in 0..num_classes {
                let next = table.entry(usize::from(state), c)?.next;
                if seen.insert(next) {
                    pending.push(next);
                }
            }
        }
        Some(table)
    }
    fn entry(&self, state: usize, class: usize) -> Option<Entry> {
        if let StateClasses::Legacy { state_origin, .. } = self.classes {
            // Unlike morx row indices, kern entries point to byte offsets.
            // Rows can precede the start row; the quotient rounds toward zero.
            let cell = state.checked_add(class)?;
            let stride = match self.kind {
                MachineKind::LegacyContext(..) | MachineKind::Insert(_) => 8,
                _ => 4,
            };
            let row = usize::from(be::u8_at(self.states, cell)?).checked_mul(stride)?;
            let origin = i32::from(state_origin);
            let raw = i32::from(be::u16_at(self.entries, row)?);
            let width = i32::try_from(self.num_classes).ok()?;
            let delta = raw
                .checked_sub(origin)?
                .checked_div(width)?
                .checked_mul(width)?;
            let next = u16::try_from(origin.checked_add(delta)?).ok()?;
            let flags = be::u16_at(self.entries, row.checked_add(2)?)?;
            let offset = flags & 0x3fff;
            return Some(Entry {
                next,
                flags,
                substitutions: if stride == 8 {
                    [
                        be::u16_at(self.entries, row.checked_add(4)?)?,
                        be::u16_at(self.entries, row.checked_add(6)?)?,
                    ]
                } else {
                    [if offset == 0 { 0xffff } else { offset }, 0xffff]
                },
            });
        }
        let cell = state
            .checked_mul(self.num_classes)?
            .checked_add(class)?
            .checked_mul(2)?;
        let stride = match self.kind {
            MachineKind::Rearrange => 4,
            MachineKind::Kerning | MachineKind::Ligature(_) => 6,
            _ => 8,
        };
        let offset = usize::from(be::u16_at(self.states, cell)?).checked_mul(stride)?;
        let row = self.entries.get(offset..offset.checked_add(stride)?)?;
        Some(Entry {
            next: be::u16_at(row, 0)?,
            flags: be::u16_at(row, 2)?,
            substitutions: if stride == 8 {
                [be::u16_at(row, 4)?, be::u16_at(row, 6)?]
            } else if stride == 6 {
                [be::u16_at(row, 4)?, 0xffff]
            } else {
                [0xffff; 2]
            },
        })
    }
    fn actionable(&self, entry: Entry) -> bool {
        match self.kind {
            MachineKind::Kerning => entry.substitutions[0] != 0xffff,
            MachineKind::Ligature(ref t) => t.actionable(entry),
            MachineKind::LegacyContext(..) => entry.substitutions != [0; 2],
            MachineKind::Rearrange => entry.flags & 15 != 0,
            MachineKind::Contextual(_) => entry.substitutions != [0xffff; 2],
            MachineKind::Insert(_) => {
                entry.flags & 0x3ff != 0 && entry.substitutions != [0xffff; 2]
            }
        }
    }
    fn covered_class(&self, glyph: u32) -> Option<usize> {
        match &self.classes {
            StateClasses::Extended(lookup) => lookup.get(glyph).map(usize::from),
            StateClasses::Legacy {
                first_glyph,
                classes,
                ..
            } => glyph
                .checked_sub(u32::from(*first_glyph))
                .and_then(|i| classes.get(i as usize))
                .copied()
                .map(usize::from),
        }
    }
    fn class(&self, glyph: Option<u32>) -> usize {
        glyph.map_or(0, |codepoint| {
            if codepoint == 0xffff {
                2
            } else {
                self.covered_class(codepoint)
                    .filter(|&c| c < self.num_classes)
                    .unwrap_or(1)
            }
        })
    }
    fn cached_class(&self, glyph: Option<u32>, cache: &mut ClassCache) -> usize {
        let Some(codepoint) = glyph else {
            return 0;
        };
        if let Some(class) = cache.get(codepoint) {
            return class;
        }
        let class = self.class(Some(codepoint));
        cache.set(codepoint, class);
        class
    }
    fn can_start(&self, glyph: u32) -> bool {
        // HarfBuzz collects all covered glyphs when the class filter exceeds
        // its 512-bit page; otherwise it filters by the start-state entry.
        if self.num_classes > 512 {
            return self.covered_class(glyph).is_some();
        }
        let class = if glyph == 0xffff {
            Some(2)
        } else {
            self.covered_class(glyph)
        };
        class
            .filter(|&c| c < self.num_classes)
            .and_then(|c| self.entry(usize::from(self.start_state()), c))
            .is_some_and(|e| {
                e.next != self.start_state() || e.flags & 0x8000 != 0 || self.actionable(e)
            })
    }
    fn start_state(&self) -> u16 {
        match self.classes {
            StateClasses::Extended(_) => 0,
            StateClasses::Legacy { state_origin, .. } => state_origin,
        }
    }
    fn safe_boundary(&self, state: usize, class: usize, entry: Entry) -> bool {
        !self.actionable(entry)
            && (state == usize::from(self.start_state())
                || (entry.flags & 0x4000 != 0 && entry.next == self.start_state())
                || self
                    .entry(usize::from(self.start_state()), class)
                    .is_some_and(|e| {
                        e.next == entry.next
                            && !self.actionable(e)
                            && (e.flags ^ entry.flags) & 0x4000 == 0
                    }))
            && self.entry(state, 0).is_some_and(|e| !self.actionable(e))
    }
    pub fn drive(
        &self,
        buffer: &mut crate::buffer::Buffer,
        replace: &mut impl FnMut(&mut crate::buffer::SoaColumns, usize, u16),
        enabled: impl Fn(u32) -> bool,
    ) {
        let mut state = usize::from(self.start_state());
        if !buffer
            .soa
            .codepoints
            .get(..buffer.len)
            .unwrap_or_default()
            .iter()
            .any(|&cp| self.can_start(cp))
        {
            return;
        }
        let separate = matches!(self.kind, MachineKind::Insert(_) | MachineKind::Ligature(_));
        let mut stack = Components::default();
        if separate {
            buffer.clear_output();
        } else {
            buffer.idx = 0;
        }
        let mut first = 0;
        let mut marked = false;
        let mut last = 0;
        let mut cluster = 0;
        let mut class_cache = ClassCache::new();
        let mut reused_class = None;
        while buffer.successful {
            let (idx, len) = (buffer.idx, buffer.len);
            if idx < len {
                cluster = buffer.soa.cluster_at(idx);
            }
            if !enabled(cluster) {
                reused_class = None;
                if idx == len {
                    break;
                }
                state = usize::from(self.start_state());
                if !buffer.next_glyph() {
                    break;
                }
                continue;
            }
            let cp = if idx < len {
                Some(buffer.soa.codepoint_at(idx))
            } else {
                None
            };
            let class = reused_class
                .take()
                .unwrap_or_else(|| self.cached_class(cp, &mut class_cache));
            let Some(entry) = self.entry(state, class) else {
                break;
            };
            let Entry {
                next,
                flags,
                substitutions,
            } = entry;
            let dont_advance = flags & 0x4000 != 0;
            let back = buffer.backtrack_len();
            let unsafe_to_break = back > 0 && idx < len && !self.safe_boundary(state, class, entry);
            if unsafe_to_break {
                buffer
                    .unsafe_to_break_from_outbuffer(back.saturating_sub(1), idx.saturating_add(1));
            }
            let mut mutated_current = false;
            if let MachineKind::Ligature(table) = &self.kind {
                if !table.transition(buffer, entry, &mut stack, replace) {
                    break;
                }
            } else if let MachineKind::Insert(data) = self.kind {
                let mark_loc = buffer.out_len;
                if !insert(buffer, data, first, entry, true, replace) {
                    break;
                }
                if flags & 0x8000 != 0 {
                    first = mark_loc;
                }
                if !insert(buffer, data, first, entry, false, replace) {
                    break;
                }
            } else if matches!(
                self.kind,
                MachineKind::Contextual(_) | MachineKind::LegacyContext(..)
            ) {
                if idx < len || marked {
                    for (index, slot, is_mark) in [
                        (substitutions[0], first, true),
                        (substitutions[1], idx.min(len.saturating_sub(1)), false),
                    ] {
                        let glyph = buffer
                            .soa
                            .codepoints
                            .get(..len)
                            .unwrap_or_default()
                            .get(slot)
                            .and_then(|&cp| match &self.kind {
                                MachineKind::Contextual(lookups) => {
                                    lookups.get(usize::from(index))?.get(cp)
                                }
                                MachineKind::LegacyContext(data, base) if index != 0 => {
                                    let signed = i32::from(i16::from_be_bytes(index.to_be_bytes()));
                                    let glyph = cp.checked_add_signed(signed)? as usize;
                                    let at = glyph.checked_mul(2)?.checked_sub(*base)?;
                                    be::u16_at(data, at).filter(|value| *value != 0)
                                }
                                _ => None,
                            });
                        if let Some(glyph) = glyph {
                            if is_mark {
                                buffer.unsafe_to_break(first, idx.saturating_add(1).min(len));
                            }
                            if slot < buffer.soa.len() {
                                replace(&mut buffer.soa, slot, glyph);
                                mutated_current |= slot == idx;
                            }
                        }
                    }
                    if flags & 0x8000 != 0 {
                        marked = true;
                        first = idx;
                    }
                }
            } else {
                if flags & 0x8000 != 0 {
                    first = idx;
                }
                if flags & 0x2000 != 0 {
                    last = idx.saturating_add(1).min(len);
                }
                let verb = usize::from(flags & 15);
                if verb != 0 && first < last {
                    apply_verb(buffer, first, last, idx.saturating_add(1).min(len), verb);
                    mutated_current = (first..last).contains(&idx);
                }
            }
            if buffer.idx == buffer.len {
                break;
            }
            let next_state = usize::from(next);
            let short_circuit = matches!(self.kind, MachineKind::Rearrange)
                && dont_advance
                && idx < len
                && next_state == state
                && usize::from(flags & 15) == 0;
            state = next_state;
            if dont_advance {
                if short_circuit && buffer.max_ops > 0 {
                    if unsafe_to_break
                        && !buffer.have_output
                        && buffer.max_ops.checked_rem(3) != Some(0)
                    {
                        buffer.successful = false;
                    }
                    buffer.max_ops = -1;
                } else {
                    buffer.max_ops = buffer.max_ops.saturating_sub(1);
                }
            }
            if (!dont_advance || buffer.max_ops < 0) && !buffer.next_glyph() {
                break;
            }
            if !separate && dont_advance && buffer.max_ops >= 0 && idx < len && !mutated_current {
                reused_class = Some(class);
            }
        }
        if separate {
            buffer.sync();
        }
    }
}

fn apply_verb(
    buffer: &mut crate::buffer::Buffer,
    first: usize,
    last: usize,
    current_end: usize,
    verb: usize,
) {
    // Each nibble is the count moved to the other end; 3 moves two in reverse.
    const VERBS: [u8; 16] = [
        0, 0x10, 1, 0x11, 0x20, 0x30, 2, 3, 0x12, 0x13, 0x21, 0x31, 0x22, 0x32, 0x23, 0x33,
    ];
    let Some(&sides) = VERBS.get(verb) else {
        return;
    };
    let left = usize::from((sides >> 4).min(2));
    let right = usize::from((sides & 15).min(2));
    let length = last.saturating_sub(first);
    if length > 64 || length < left.saturating_add(right) {
        return;
    }
    buffer.merge_clusters(first, current_end);
    buffer.merge_clusters(first, last);
    if last > buffer.len || first >= last {
        return;
    }
    buffer.soa.rotate_left(first, last, left);
    buffer.soa.rotate_right(
        first,
        length.saturating_sub(left).saturating_add(first),
        right,
    );
    if sides >> 4 == 3 {
        buffer.soa.reverse_range(last.saturating_sub(left), last);
    }
    if sides & 15 == 3 {
        buffer.soa.reverse_range(first, first.saturating_add(right));
    }
}

fn insert(
    buffer: &mut crate::buffer::Buffer,
    data: &[u8],
    mark: usize,
    entry: Entry,
    marked: bool,
    replace: &mut impl FnMut(&mut crate::buffer::SoaColumns, usize, u16),
) -> bool {
    let [current_index, marked_index] = entry.substitutions;
    let (index, count, before) = if marked {
        (marked_index, entry.flags & 31, entry.flags & 0x0400 != 0)
    } else {
        (
            current_index,
            (entry.flags >> 5) & 31,
            entry.flags & 0x0800 != 0,
        )
    };
    if index == 0xffff {
        return true;
    }
    buffer.charge(usize::from(count));
    if buffer.max_ops <= 0 {
        return true;
    }
    let end = buffer.out_len;
    if marked && !buffer.move_to(mark) {
        return false;
    }
    let copy = buffer.idx < buffer.len && !before;
    if copy && !buffer.copy_glyph() {
        return false;
    }
    let glyphs = be::chunks_at::<2>(
        data,
        usize::from(index).saturating_mul(2),
        usize::from(count),
    )
    .unwrap_or_default();
    for raw in glyphs {
        let glyph = u16::from_be_bytes(*raw);
        // Replacement properties go on the output item, which inherits the current cluster.
        let info = if buffer.idx < buffer.len {
            buffer.cur_info(0)
        } else {
            buffer.prev_info()
        };
        if !buffer.output_info(info) {
            return false;
        }
        let out_idx = buffer.out_len.wrapping_sub(1);
        replace(buffer.out_soa_mut(), out_idx, glyph);
    }
    if copy {
        buffer.skip_glyph();
    }
    let resume = if !marked && entry.flags & 0x4000 != 0 {
        end
    } else {
        end.saturating_add(glyphs.len())
    };
    if !buffer.move_to(resume) {
        return false;
    }
    if marked {
        buffer.unsafe_to_break_from_outbuffer(mark, buffer.idx.saturating_add(1).min(buffer.len));
    }
    true
}

#[derive(Clone, Debug)]
struct Ligature<'a> {
    legacy_bases: Option<[usize; 3]>,
    actions: &'a [u8],
    components: &'a [u8],
    glyphs: &'a [u8],
}

struct Components {
    positions: [usize; 64],
    len: usize,
}
impl Default for Components {
    fn default() -> Self {
        Self {
            positions: [0; 64],
            len: 0,
        }
    }
}
impl Components {
    fn slot(&self, index: usize) -> usize {
        self.positions.get(index % 64).copied().unwrap_or(0)
    }
    fn push(&mut self, position: usize) {
        if self.len > 0 && self.slot(self.len.saturating_sub(1)) == position {
            return;
        }
        if let Some(slot) = self.positions.get_mut(self.len % 64) {
            *slot = position;
        }
        self.len = self.len.saturating_add(1);
    }
}
impl Ligature<'_> {
    fn actionable(&self, entry: Entry) -> bool {
        if self.legacy_bases.is_some() {
            entry.flags & 0x3fff != 0
        } else {
            entry.flags & 0x2000 != 0
        }
    }
    fn transition(
        &self,
        buffer: &mut crate::buffer::Buffer,
        entry: Entry,
        stack: &mut Components,
        replace: &mut impl FnMut(&mut crate::buffer::SoaColumns, usize, u16),
    ) -> bool {
        let end = buffer.out_len;
        if entry.flags & 0x8000 != 0 {
            stack.push(end);
        }
        if !self.actionable(entry) || stack.len == 0 || buffer.idx >= buffer.len {
            return true;
        }
        let mut cursor = stack.len;
        let mut ligature = 0usize;
        let mut action_at = if let Some([base, _, _]) = self.legacy_bases {
            let Some(offset) = usize::from(entry.flags & 0x3fff).checked_sub(base) else {
                return true;
            };
            offset & !3
        } else {
            usize::from(entry.substitutions[0]).saturating_mul(4)
        };
        loop {
            if cursor == 0 {
                stack.len = 0;
                break;
            }
            cursor = cursor.saturating_sub(1);
            if !buffer.move_to(stack.slot(cursor)) {
                return false;
            }
            let Some(action) = be::u32_at(self.actions, action_at) else {
                break;
            };
            let mut delta = action & 0x3fff_ffff;
            if delta & 0x2000_0000 != 0 {
                delta |= 0xc000_0000;
            }
            let component = buffer.soa.codepoint_at(buffer.idx).wrapping_add(delta) as usize;
            let component_base = self.legacy_bases.map_or(0, |b| b[1]);
            let Some(index) = component
                .checked_mul(2)
                .and_then(|v| v.checked_sub(component_base))
                .and_then(|at| be::u16_at(self.components, at & !1))
            else {
                break;
            };
            ligature = ligature.saturating_add(usize::from(index));
            if action & 0xc000_0000 != 0 {
                if let Some([_, _, base]) = self.legacy_bases {
                    let Some(relative) = ligature.checked_sub(base) else {
                        break;
                    };
                    ligature = relative / 2;
                }
                let Some(glyph) = be::u16_at(self.glyphs, ligature.saturating_mul(2)) else {
                    break;
                };
                let idx = buffer.idx;
                replace(&mut buffer.soa, idx, glyph);
                if !buffer.replace_glyph(u32::from(glyph)) {
                    return false;
                }
                let lig_end = stack.slot(stack.len.saturating_sub(1)).saturating_add(1);
                while stack.len.saturating_sub(1) > cursor {
                    stack.len = stack.len.saturating_sub(1);
                    if !buffer.move_to(stack.slot(stack.len)) || !buffer.replace_glyph(0xffff) {
                        return false;
                    }
                }
                if !buffer.move_to(lig_end) {
                    return false;
                }
                buffer.merge_out_clusters(stack.slot(cursor), buffer.out_len);
            }
            if action & 0x8000_0000 != 0 {
                break;
            }
            action_at = action_at.saturating_add(4);
        }
        buffer.move_to(end)
    }
}

#[cfg(test)]
mod chain_tests {
    use super::chains;

    #[test]
    fn adr0060_i2_subtable_limit_spans_chains_and_applies_to_legacy_kern() {
        for count in [1024u16, 1025] {
            let mut morx = alloc::vec![0, 2, 0, 0, 0, 0, 0, 2];
            for n in [512, u32::from(count) - 512] {
                for word in [1, 16 + 12 * n, 0, n] {
                    morx.extend(word.to_be_bytes());
                }
                for _ in 0..n {
                    for word in [12u32, 3, 1] {
                        morx.extend(word.to_be_bytes());
                    }
                }
            }
            let mut kern = alloc::vec![0, 0];
            kern.extend(count.to_be_bytes());
            for _ in 0..count {
                kern.extend([0, 0, 0, 14, 0, 1]);
                kern.extend([0; 8]);
            }
            assert_eq!(
                chains(&morx, 1, false, None, None, &Default::default()).is_some(),
                count == 1024
            );
            assert_eq!(super::kerning::legacy(&kern).is_some(), count == 1024);
        }
    }

    #[test]
    fn adr0060_i2_morx_v3_checks_glyph_coverage_bounds() {
        for (offset, bytes, valid) in [
            (4u32, 2u8, true),
            (4, 1, false),
            (0, 0, true),
            (u32::MAX, 0, true),
            (5, 2, false),
        ] {
            let words = [
                0x00030000u32,
                1,
                1,
                40 + u32::from(bytes),
                0,
                1,
                20,
                4,
                1,
                0x00080001,
                0x00010002,
                offset,
            ];
            let mut data: alloc::vec::Vec<u8> =
                words.into_iter().flat_map(u32::to_be_bytes).collect();
            data.resize(data.len() + usize::from(bytes), 0);
            let parsed = chains(&data, 9, false, None, None, &Default::default());
            assert_eq!(parsed.is_some(), valid, "offset {offset}, bytes {bytes}");
            if let Some(chains) = parsed {
                assert_eq!(chains.first().map(|c| c.substitutions.len()), Some(1));
            }
        }
    }

    #[test]
    fn adr0060_i2_unknown_type_skips_only_its_bounded_subtable() {
        // morx header, chain header, reserved type 3, then a format 8 lookup.
        let words: [u32; 14] = [
            0x00020000, 1, 1, 48, 0, 2, 12, 3, 1, 20, 4, 1, 0x00080001, 0x00010002,
        ];
        let mut data: alloc::vec::Vec<u8> = words.into_iter().flat_map(u32::to_be_bytes).collect();
        let count = chains(
            &data,
            3,
            false,
            None,
            None,
            &super::features::Selections::default(),
        )
        .and_then(|c| c.first().map(|c| c.substitutions.len()));
        assert_eq!(count, Some(1));
        data.pop();
        assert!(
            chains(
                &data,
                3,
                false,
                None,
                None,
                &super::features::Selections::default()
            )
            .is_none()
        );
    }

    #[test]
    fn adr0239_i1_class_cache_distinguishes_aliased_and_wide_glyphs() {
        let mut cache = super::ClassCache::new();
        assert_eq!(cache.get(1), None);
        cache.set(1, 4);
        assert_eq!(cache.get(1), Some(4));
        assert_eq!(cache.get(257), None);
        cache.set(257, 5);
        assert_eq!(cache.get(257), Some(5));
        assert_eq!(cache.get(1), None);
        cache.set(0xffff, 2);
        assert_eq!(cache.get(0xffff), Some(2));
        cache.set(0x1_0000, 9);
        assert_eq!(cache.get(0x1_0000), None);
    }

    #[test]
    fn adr0239_i1_rearrangement_short_circuit_preserves_successful_and_max_ops() {
        use super::{MachineKind, StateTable};
        use crate::buffer::Buffer;

        // 6 classes, 3 states:
        // s0 on class 4 (glyph 1): advance -> s1.
        // s1 on class 5 (glyph 2): DontAdvance, next = s1, verb = 0 (safe_boundary == false because s1 EOT is actionable).
        // s1 on class 4 (glyph 1): advance -> s2 (safe_boundary == true? wait: s1 EOT is actionable so safe=false at idx=2 too).
        // Let's test s0->s1 on glyph 1, s1 self-loop on glyph 2, s1->s0 on glyph 3.
        let mut payload = alloc::vec::Vec::new();
        // header: num_classes=6, class_off=16, state_off=28, entry_off=64
        for word in [6u32, 16, 28, 64] {
            payload.extend(word.to_be_bytes());
        }
        // class lookup format 8: first=1, count=3, [4, 5, 4] -> 12 bytes (16..28)
        for hw in [8u16, 1, 3, 4, 5, 4] {
            payload.extend(hw.to_be_bytes());
        }
        // states (3 * 6 * 2 = 36 bytes, 28..64):
        #[rustfmt::skip]
        let states: [u16; 18] = [
            // 0(EOT), 1, 2, 3, 4(g1,g3), 5(g2)
            0, 0, 0, 0, 1, 0, // s0
            2, 0, 0, 0, 0, 3, // s1: EOT is entry 2 (actionable), class 5 is entry 3 (DontAdvance -> s1)
            0, 0, 0, 0, 0, 0, // s2
        ];
        for hw in states {
            payload.extend(hw.to_be_bytes());
        }
        // entries (4 * 4 = 16 bytes, 64..80):
        for (next, flags) in [
            (0u16, 0x0000u16), // 0: no-op -> s0
            (1u16, 0x0000u16), // 1: advance -> s1
            (0u16, 0x0001u16), // 2: actionable EOT
            (1u16, 0x4000u16), // 3: DontAdvance, next = s1, verb = 0
        ] {
            payload.extend(next.to_be_bytes());
            payload.extend(flags.to_be_bytes());
        }
        let table = StateTable::from_kind(&payload, 4, MachineKind::Rearrange);
        assert!(table.is_some());
        let Some(table) = table else {
            return;
        };

        for initial_max_ops in -2..=14 {
            let mut buf = Buffer::new();
            buf.add(1, 0);
            buf.add(2, 1);
            buf.add(1, 2);
            buf.max_ops = initial_max_ops;
            table.drive(&mut buf, &mut |_, _, _| {}, |_| true);

            // Model unoptimized behavior for [glyph 1 (idx 0, s0->s1), glyph 2 (idx 1, s1->s1 loop), glyph 1 (idx 2, s1->s0)].
            let mut m = initial_max_ops;
            let mut ok = true;
            // idx = 0: s0, safe=true, advance -> s1
            // idx = 1: s1, back=1, safe=false -> utb charges 2, then dont_advance charges 1 until m < 0
            loop {
                m = m.saturating_sub(2);
                if m < 0 {
                    ok = false;
                }
                m = m.saturating_sub(1);
                if m < 0 || !ok {
                    break;
                }
            }
            if ok {
                // idx = 2: s1, back=2, safe=false -> utb charges 2
                m = m.saturating_sub(2);
                if m < 0 {
                    ok = false;
                }
            }
            assert_eq!(buf.successful, ok, "initial_max_ops={initial_max_ops}");
            assert_eq!(buf.max_ops < 0, m < 0, "initial_max_ops={initial_max_ops}");
            assert_ne!(
                buf.soa
                    .masks
                    .get(..buf.len)
                    .unwrap_or_default()
                    .get(1)
                    .map_or(0, |&m| m & crate::GlyphFlags::UNSAFE_TO_BREAK.0),
                0,
                "initial_max_ops={initial_max_ops}"
            );
        }
    }
}
