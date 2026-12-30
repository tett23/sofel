//! HarfBuzz 15.1.0's object serializer (`src/hb-serialize.hh`).
//!
//! A table is built as a graph of objects joined by offsets. Objects are
//! built on a stack: [`Serializer::push`] starts a child, and
//! [`Serializer::pop_pack`] finishes it and returns its index, which the
//! parent then links to with [`Serializer::add_link`]. Finished objects
//! with the same bytes and links are merged. [`Serializer::end`] packs
//! the root; [`Packed::resolve`] lays the objects out (the last packed
//! first) and writes the offsets.

use alloc::vec::Vec;

/// An object's index among the packed objects; 0 is the null object.
pub type ObjIdx = u32;

/// What an offset is measured from (`hb_serialize_context_t::whence_t`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum Whence {
    /// From the start of the object holding the offset.
    #[default]
    Head,
    /// From the end of the object holding the offset.
    Tail,
    /// From the start of the serialized table.
    Absolute,
}

/// A link from an object to a child (`object_t::link_t`).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub struct Link {
    /// The offset's width in bytes: 2, 3 or 4; 0 for a virtual link, which
    /// only orders objects.
    pub width: u8,
    /// Whether the offset is signed (widths 2 and 4).
    pub signed: bool,
    /// What the offset is measured from.
    pub whence: Whence,
    /// Subtracted from the offset.
    pub bias: u32,
    /// Where the offset is in the parent object.
    pub position: u32,
    /// The child.
    pub objidx: ObjIdx,
}

/// A packed object: its bytes and its links.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct Object {
    /// The object's bytes, with its offsets still zero.
    pub bytes: Vec<u8>,
    /// The links that write offsets.
    pub real_links: Vec<Link>,
    /// The links that only order objects: the child is laid out after the
    /// parent.
    pub virtual_links: Vec<Link>,
}

/// The serializer's error bits (`hb_serialize_error_t`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Errors(pub u8);

impl Errors {
    /// No error.
    pub const NONE: Errors = Errors(0);
    /// Any other error.
    pub const OTHER: Errors = Errors(1);
    /// An offset does not fit in its field.
    pub const OFFSET_OVERFLOW: Errors = Errors(2);
    /// Out of room (never raised: the buffer grows).
    pub const OUT_OF_ROOM: Errors = Errors(4);
    /// An integer does not fit in its field.
    pub const INT_OVERFLOW: Errors = Errors(8);
    /// An array's length does not fit in its field.
    pub const ARRAY_OVERFLOW: Errors = Errors(16);

    /// Whether any bit of `e` is set.
    pub fn has(self, e: Errors) -> bool {
        self.0 & e.0 != 0
    }
}

/// A saved state of the serializer (`snapshot_t`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Snapshot {
    depth: usize,
    len: usize,
    real_links: usize,
    virtual_links: usize,
    packed: usize,
    errors: Errors,
}

/// An object under construction: where its bytes and links start in the
/// serializer's work buffers (they end where the next frame starts).
#[derive(Clone, Copy, Debug)]
struct Frame {
    bytes: usize,
    real_links: usize,
    virtual_links: usize,
    packed_at_push: usize,
}

/// A packed object: its ranges in the serializer's packed buffers.
#[derive(Clone, Copy, Debug)]
struct PackedRef {
    start: usize,
    end: usize,
    links_start: usize,
    links_end: usize,
    hash: u64,
    /// The number of objects packed before it, saturating.
    serial: u32,
    shared: bool,
}

fn hash_object(bytes: &[u8], links: &[Link]) -> u64 {
    let mix = |h: u64, v: u64| (h.rotate_left(5) ^ v).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let mut h = mix(links.len() as u64, bytes.len() as u64);
    let mut bytes = bytes;
    if bytes.len() >= 64 {
        // Long objects in four lanes, which do not wait for each other.
        let mut lanes = [h, 1, 2, 3];
        let (blocks, rest) = bytes.as_chunks::<32>();
        for block in blocks {
            for (lane, &c) in lanes.iter_mut().zip(block.as_chunks::<8>().0) {
                *lane = mix(*lane, u64::from_le_bytes(c));
            }
        }
        h = lanes.iter().fold(0, |h, &lane| mix(h, lane ^ (lane >> 32)));
        bytes = rest;
    }
    let (chunks, tail) = bytes.as_chunks::<8>();
    for &c in chunks {
        h = mix(h, u64::from_le_bytes(c));
    }
    if !tail.is_empty() {
        let v = tail.iter().fold(0u64, |v, &b| (v << 8) | u64::from(b));
        h = mix(h, v);
    }
    for l in links {
        let w = match l.whence {
            Whence::Head => 0u64,
            Whence::Tail => 1u64,
            Whence::Absolute => 2u64,
        };
        let packed =
            u64::from(l.width) | (u64::from(l.signed) << 8) | (w << 9) | (u64::from(l.bias) << 16);
        h = mix(h, packed);
        h = mix(h, (u64::from(l.position) << 32) | u64::from(l.objidx));
    }
    h ^ (h >> 32)
}

/// The serializer (`hb_serialize_context_t`). It starts with the root
/// object pushed.
///
/// The objects on the stack share one byte buffer (a child's bytes follow
/// its parent's until the child is finished), and so do the packed
/// objects, so that starting and finishing an object allocates nothing
/// once the buffers have grown.
#[derive(Clone, Debug)]
pub struct Serializer {
    stack: Vec<Frame>,
    work: Vec<u8>,
    work_links: Vec<Link>,
    work_virtual: Vec<Link>,
    /// The packed objects; index 0 is the null object.
    packed: Vec<PackedRef>,
    packed_bytes: Vec<u8>,
    packed_links: Vec<Link>,
    /// The virtual links of the packed objects, in the order added.
    packed_virtual: Vec<(ObjIdx, Link)>,
    /// The upper half of the hash and the object ([`slot_value`]); 0 for
    /// an empty slot.
    hash_slots: Vec<u64>,
    hash_len: usize,
    /// The number of objects ever packed, saturating.
    packs: u32,
    /// The bytes that the table is expected to have.
    estimate: usize,
    starts_scratch: Vec<usize>,
    errors: Errors,
    peak: usize,
}

impl Default for Serializer {
    fn default() -> Self {
        Serializer::new()
    }
}

/// What the hash table holds for an object. The hash is there to pass over
/// other objects without reading them.
fn slot_value(hash: u64, idx: ObjIdx) -> u64 {
    (hash & !0xFFFF_FFFF) | u64::from(idx)
}

const ROOT_FRAME: Frame = Frame {
    bytes: 0,
    real_links: 0,
    virtual_links: 0,
    packed_at_push: 1,
};

const NULL_OBJECT: PackedRef = PackedRef {
    start: 0,
    end: 0,
    links_start: 0,
    links_end: 0,
    hash: 0,
    serial: 0,
    shared: false,
};

/// The objects of a finished serialization.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Packed {
    /// Only the root, which was not packed (`end_serialize` packs only
    /// when there are other objects).
    Root(Vec<u8>),
    /// The packed objects; index 0 is the null object and the last is the
    /// root.
    Graph(Vec<Object>),
}

impl Serializer {
    /// A serializer with the root object pushed (`start_serialize`).
    pub fn new() -> Serializer {
        let mut stack = Vec::with_capacity(16);
        stack.push(ROOT_FRAME);
        let mut packed = Vec::with_capacity(64);
        packed.push(NULL_OBJECT);
        Serializer {
            stack,
            work: Vec::new(),
            work_links: Vec::new(),
            work_virtual: Vec::new(),
            packed,
            packed_bytes: Vec::new(),
            packed_links: Vec::new(),
            packed_virtual: Vec::new(),
            hash_slots: Vec::new(),
            hash_len: 0,
            packs: 0,
            estimate: 0,
            starts_scratch: Vec::new(),
            errors: Errors::NONE,
            peak: 0,
        }
    }

    /// Resets the serializer for a new table while preserving internal
    /// workspace capacities and reserving at least `estimated_bytes` on
    /// the root object buffer.
    pub fn reset_with_estimate(&mut self, estimated_bytes: usize) {
        self.errors = Errors::NONE;
        self.peak = 0;
        if self.hash_len != 0 {
            self.hash_slots.fill(0);
            self.hash_len = 0;
        }
        self.packed.clear();
        self.packed.push(NULL_OBJECT);
        self.packed_bytes.clear();
        self.packed_links.clear();
        self.packed_virtual.clear();
        self.stack.clear();
        self.stack.push(ROOT_FRAME);
        self.work.clear();
        self.work_links.clear();
        self.work_virtual.clear();
        self.work.reserve(estimated_bytes);
        self.estimate = estimated_bytes;
    }

    /// The first slot to probe for a hash.
    fn slot_of(&self, h: u64) -> usize {
        let mask = self.hash_slots.len().wrapping_sub(1);
        usize::try_from(h & (mask as u64)).unwrap_or(0)
    }

    fn rebuild_hash_table(&mut self) {
        self.hash_slots.fill(0);
        self.hash_len = 0;
        if self.hash_slots.is_empty() {
            return;
        }
        let mask = self.hash_slots.len().wrapping_sub(1);
        for (idx, o) in self.packed.iter().enumerate().skip(1) {
            if !o.shared {
                continue;
            }
            let mut pos = usize::try_from(o.hash & (mask as u64)).unwrap_or(0);
            while let Some(slot) = self.hash_slots.get_mut(pos) {
                if *slot == 0 {
                    *slot = slot_value(o.hash, u32::try_from(idx).unwrap_or(u32::MAX));
                    self.hash_len = self.hash_len.saturating_add(1);
                    break;
                }
                pos = pos.wrapping_add(1) & mask;
            }
        }
    }

    fn ensure_hash_capacity(&mut self) {
        if self.hash_slots.is_empty() {
            self.hash_slots.resize(256, 0);
            return;
        }
        if self.hash_len.saturating_mul(2) >= self.hash_slots.len() {
            let new_len = self.hash_slots.len().saturating_mul(4);
            self.hash_slots.resize(new_len, 0);
            self.rebuild_hash_table();
        }
    }

    /// The error bits.
    pub fn errors(&self) -> Errors {
        self.errors
    }

    /// Whether an error happened.
    #[inline]
    pub fn in_error(&self) -> bool {
        self.errors != Errors::NONE
    }

    /// Whether the only errors are overflows, after which the stack is
    /// still kept (`only_overflow`).
    pub fn only_overflow(&self) -> bool {
        self.errors == Errors::OFFSET_OVERFLOW
            || self.errors == Errors::INT_OVERFLOW
            || self.errors == Errors::ARRAY_OVERFLOW
    }

    /// Sets error bits (`err`); returns whether there is no error.
    pub fn err(&mut self, e: Errors) -> bool {
        self.errors = Errors(self.errors.0 | e.0);
        !self.in_error()
    }

    /// `check_success`: false and sets `e` when `ok` is false; false when
    /// already in error.
    pub fn check_success(&mut self, ok: bool, e: Errors) -> bool {
        !self.in_error() && (ok || self.err(e))
    }

    fn stopped(&self) -> bool {
        self.in_error() && !self.only_overflow()
    }

    /// Where the current object's bytes start; the end of the buffer when
    /// the stack is empty.
    #[inline]
    fn base(&self) -> usize {
        self.stack.last().map_or(self.work.len(), |f| f.bytes)
    }

    /// The current object's bytes.
    #[inline]
    pub fn current(&self) -> &[u8] {
        self.work.get(self.base()..).unwrap_or(&[])
    }

    /// The current object's length (`length`).
    #[inline]
    pub fn len(&self) -> usize {
        self.work.len().saturating_sub(self.base())
    }

    /// Whether the current object is empty.
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// A number that no other object packed at `idx` had or will have, for
    /// remembering objects across [`Self::revert`]: `None` when there is
    /// no such object, or the numbers have run out.
    #[inline]
    pub fn object_serial(&self, idx: ObjIdx) -> Option<u32> {
        self.packed
            .get(idx as usize)
            .filter(|o| o.shared && o.serial != u32::MAX)
            .map(|o| o.serial)
    }

    /// The total length of the packed objects (the tail of HarfBuzz's
    /// buffer: `end - tail`).
    pub fn packed_len(&self) -> usize {
        self.packed_bytes.len()
    }

    /// The number of objects on the stack.
    pub fn depth(&self) -> usize {
        self.stack.len()
    }

    /// The bytes held now: the objects on the stack and the packed ones.
    fn held(&self) -> usize {
        self.work.len().saturating_add(self.packed_bytes.len())
    }

    /// The most bytes the serializer held at once: the objects on the
    /// stack and the packed objects, at their highest. This is the room
    /// HarfBuzz's buffer needs (`head - start` plus `end - tail`), which
    /// runs out when it is smaller (`HB_SERIALIZE_ERROR_OUT_OF_ROOM`).
    pub fn peak_len(&self) -> usize {
        self.peak.max(self.held())
    }

    /// Counts `bytes` that a table's writer put elsewhere, which HarfBuzz's
    /// writer would have held, in [`peak_len`](Self::peak_len).
    pub fn note_held(&mut self, bytes: usize) {
        self.peak = self.peak.max(self.held().saturating_add(bytes));
    }

    /// Records the bytes held now in [`peak_len`](Self::peak_len). Called
    /// before every operation that drops bytes: the bytes held grow
    /// between two such operations, so their highest is at the end.
    fn note_room(&mut self) {
        self.peak = self.peak.max(self.held());
    }

    /// Whether bytes can be appended: no error, and an object is open.
    #[inline]
    fn writable(&self) -> bool {
        !self.in_error() && !self.stack.is_empty()
    }

    /// Appends bytes to the current object and returns where they start.
    /// Nothing happens in error.
    #[inline]
    pub fn extend(&mut self, bytes: &[u8]) -> usize {
        let at = self.len();
        if self.writable() {
            self.work.extend_from_slice(bytes);
        }
        at
    }

    /// Appends `n` zeros (`allocate_size`) and returns where they start.
    #[inline]
    pub fn zeros(&mut self, n: usize) -> usize {
        let at = self.len();
        if self.writable() {
            let len = self.work.len().saturating_add(n);
            self.work.resize(len, 0);
        }
        at
    }

    /// Appends the first bytes of a buffer of `most` bytes that `f`
    /// fills; `f` returns how many. It is not called after an error.
    pub fn extend_with(&mut self, most: usize, f: impl FnOnce(&mut [u8]) -> usize) {
        if !self.writable() {
            return;
        }
        let start = self.work.len();
        self.work.resize(start.saturating_add(most), 0);
        let used = f(self.work.get_mut(start..).unwrap_or(&mut []));
        self.work.truncate(start.saturating_add(used));
    }

    /// Appends `n` zeros and returns them to be written; the empty slice
    /// in error.
    #[inline]
    pub fn alloc(&mut self, n: usize) -> &mut [u8] {
        if !self.writable() {
            return &mut [];
        }
        let start = self.work.len();
        self.work.resize(start.saturating_add(n), 0);
        self.work.get_mut(start..).unwrap_or(&mut [])
    }

    /// Appends the big-endian 16-bit values of `it`.
    #[inline]
    pub fn u16s(&mut self, it: impl IntoIterator<Item = u16>) {
        if self.writable() {
            self.work.extend(it.into_iter().flat_map(u16::to_be_bytes));
        }
    }

    /// Appends a `u8`.
    #[inline]
    pub fn u8(&mut self, v: u8) -> usize {
        self.extend(&[v])
    }
    /// Appends a big-endian `u16`.
    #[inline]
    pub fn u16(&mut self, v: u16) -> usize {
        self.extend(&v.to_be_bytes())
    }
    /// Appends a big-endian `i16`.
    #[inline]
    pub fn i16(&mut self, v: i16) -> usize {
        self.extend(&v.to_be_bytes())
    }
    /// Appends a big-endian 24-bit value.
    #[inline]
    pub fn u24(&mut self, v: u32) -> usize {
        let b = v.to_be_bytes();
        self.extend(b.get(1..).unwrap_or(&[]))
    }
    /// Appends a big-endian `u32`.
    #[inline]
    pub fn u32(&mut self, v: u32) -> usize {
        self.extend(&v.to_be_bytes())
    }

    /// Pads the current object with zeros to a multiple of `alignment`
    /// (`align`).
    pub fn align(&mut self, alignment: usize) {
        let r = self.len().checked_rem(alignment).unwrap_or(0);
        if r != 0 {
            self.zeros(alignment.saturating_sub(r));
        }
    }

    /// Overwrites bytes of the current object at `at`.
    #[inline]
    pub fn write_at(&mut self, at: usize, bytes: &[u8]) {
        if !self.writable() {
            return;
        }
        let at = self.base().saturating_add(at);
        if let Some(s) = self.work.get_mut(at..at.saturating_add(bytes.len())) {
            s.copy_from_slice(bytes);
        }
    }

    /// Overwrites a big-endian `u16` of the current object.
    #[inline]
    pub fn set_u16(&mut self, at: usize, v: u16) {
        self.write_at(at, &v.to_be_bytes());
    }

    /// Overwrites a big-endian `u32` of the current object.
    #[inline]
    pub fn set_u32(&mut self, at: usize, v: u32) {
        self.write_at(at, &v.to_be_bytes());
    }

    /// Overwrites a big-endian 24-bit value of the current object.
    pub fn set_u24(&mut self, at: usize, v: u32) {
        let b = v.to_be_bytes();
        self.write_at(at, b.get(1..).unwrap_or(&[]));
    }

    /// `check_assign` of a `u16` field: writes `v` truncated and sets `e`
    /// when it does not fit. Returns whether it fit.
    pub fn check_assign_u16(&mut self, at: usize, v: u64, e: Errors) -> bool {
        self.set_u16(at, (v & 0xFFFF) as u16);
        if v > 0xFFFF {
            return self.err(e);
        }
        true
    }

    /// `check_assign` of a 24-bit field.
    pub fn check_assign_u24(&mut self, at: usize, v: u64, e: Errors) -> bool {
        self.set_u24(at, (v & 0xFF_FFFF) as u32);
        if v > 0xFF_FFFF {
            return self.err(e);
        }
        true
    }

    /// `check_assign` of a `u32` field.
    pub fn check_assign_u32(&mut self, at: usize, v: u64, e: Errors) -> bool {
        self.set_u32(at, (v & 0xFFFF_FFFF) as u32);
        if v > 0xFFFF_FFFF {
            return self.err(e);
        }
        true
    }

    /// Starts a child object (`push`).
    pub fn push(&mut self) {
        if self.stopped() {
            return;
        }
        if self.packed_bytes.capacity() == 0 {
            // The first objects do not grow the lists one step at a time.
            self.packed_bytes.reserve(1 << 12);
            self.packed_links.reserve(1 << 6);
            self.work_links.reserve(1 << 5);
        }
        self.stack.push(Frame {
            bytes: self.work.len(),
            real_links: self.work_links.len(),
            virtual_links: self.work_virtual.len(),
            packed_at_push: self.packed.len(),
        });
    }

    /// Drops the bytes and links of `f` and of what follows it.
    fn drop_work(&mut self, f: Frame) {
        self.note_room();
        self.work.truncate(f.bytes);
        self.work_links.truncate(f.real_links);
        self.work_virtual.truncate(f.virtual_links);
    }

    /// Drops the current object and every object packed since it was
    /// pushed (`pop_discard`).
    pub fn pop_discard(&mut self) {
        if self.stack.len() <= 1 || self.stopped() {
            return;
        }
        if let Some(f) = self.stack.pop() {
            self.drop_work(f);
            self.truncate_packed(f.packed_at_push);
        }
    }

    /// Finishes the current object and returns its index, or 0 when it is
    /// empty (`pop_pack`). With `share`, an already packed object with the
    /// same bytes and links is returned instead, and the virtual links are
    /// added to it.
    pub fn pop_pack(&mut self, share: bool) -> ObjIdx {
        if self.stack.is_empty() || self.stopped() {
            return 0;
        }
        let Some(frame) = self.stack.pop() else {
            return 0;
        };
        if self.work.len() <= frame.bytes {
            self.drop_work(frame);
            return 0;
        }
        let mut hash = 0u64;
        let mut slot_at = 0usize;
        if share {
            self.ensure_hash_capacity();
            let bytes = self.work.get(frame.bytes..).unwrap_or(&[]);
            let links = self.work_links.get(frame.real_links..).unwrap_or(&[]);
            hash = hash_object(bytes, links);
            let mask = self.hash_slots.len().wrapping_sub(1);
            slot_at = self.slot_of(hash);
            loop {
                let value = self.hash_slots.get(slot_at).copied().unwrap_or(0);
                if value == 0 {
                    break;
                }
                if (value ^ hash) >> 32 != 0 {
                    slot_at = slot_at.wrapping_add(1) & mask;
                    continue;
                }
                let slot = u32::try_from(value & 0xFFFF_FFFF).unwrap_or(0);
                if self.packed.get(slot as usize).is_some_and(|o| {
                    o.hash == hash
                        && self.packed_bytes.get(o.start..o.end) == Some(bytes)
                        && self.packed_links.get(o.links_start..o.links_end) == Some(links)
                }) {
                    self.pack_virtual(slot, frame.virtual_links);
                    self.drop_work(frame);
                    return slot;
                }
                slot_at = slot_at.wrapping_add(1) & mask;
            }
        }
        let idx = u32::try_from(self.packed.len()).unwrap_or(u32::MAX);
        let (start, links_start) = (self.packed_bytes.len(), self.packed_links.len());
        self.note_room();
        if frame.bytes == 0 && self.packed_bytes.is_empty() && self.work.len() > 1 << 16 {
            // A first, long object changes places instead of being copied.
            core::mem::swap(&mut self.packed_bytes, &mut self.work);
        } else {
            let bytes = self.work.get(frame.bytes..).unwrap_or(&[]);
            let room = self.packed_bytes.capacity().saturating_sub(start);
            if bytes.len() > room {
                // A table that outgrows the first buffer likely needs most
                // of the estimate: growing to it at once copies less than
                // doubling.
                let more = self.estimate.saturating_sub(start).min(1 << 22);
                self.packed_bytes.reserve(more.max(bytes.len()));
                self.packed_links
                    .reserve((more >> 5).max(self.packed_links.len()));
                self.packed.reserve((more >> 5).max(self.packed.len()));
            }
            self.packed_bytes.extend_from_slice(bytes);
        }
        self.packed_links
            .extend_from_slice(self.work_links.get(frame.real_links..).unwrap_or(&[]));
        self.pack_virtual(idx, frame.virtual_links);
        self.work.truncate(frame.bytes);
        self.work_links.truncate(frame.real_links);
        self.work_virtual.truncate(frame.virtual_links);
        self.packed.push(PackedRef {
            start,
            end: self.packed_bytes.len(),
            links_start,
            links_end: self.packed_links.len(),
            hash,
            serial: self.packs,
            shared: share,
        });
        self.packs = self.packs.saturating_add(1);
        if share {
            if let Some(cell) = self.hash_slots.get_mut(slot_at) {
                *cell = slot_value(hash, idx);
            }
            self.hash_len = self.hash_len.saturating_add(1);
        }
        idx
    }

    /// Gives the packed object `idx` the virtual links on the stack from
    /// `from` on.
    fn pack_virtual(&mut self, idx: ObjIdx, from: usize) {
        self.packed_virtual.extend(
            self.work_virtual
                .get(from..)
                .unwrap_or(&[])
                .iter()
                .map(|&l| (idx, l)),
        );
    }

    fn truncate_packed(&mut self, len: usize) {
        let len = len.max(1);
        if self.packed.len() <= len {
            return;
        }
        self.note_room();
        let mask = self.hash_slots.len().wrapping_sub(1);
        while self.packed.len() > len {
            let idx = u32::try_from(self.packed.len().saturating_sub(1)).unwrap_or(u32::MAX);
            let Some(o) = self.packed.pop() else { break };
            self.packed_bytes.truncate(o.start);
            self.packed_links.truncate(o.links_start);
            if o.shared {
                // The last object added is the last of its probe chain, so
                // that emptying its slot breaks no other chain.
                let mut pos = self.slot_of(o.hash);
                while let Some(slot) = self.hash_slots.get_mut(pos) {
                    if *slot == slot_value(o.hash, idx) {
                        *slot = 0;
                        self.hash_len = self.hash_len.saturating_sub(1);
                        break;
                    }
                    if *slot == 0 {
                        break;
                    }
                    pos = pos.wrapping_add(1) & mask;
                }
            }
        }
        if !self.packed_virtual.is_empty() {
            self.packed_virtual.retain(|&(o, _)| (o as usize) < len);
        }
    }

    /// Saves the state (`snapshot`).
    pub fn snapshot(&self) -> Snapshot {
        let top = self.stack.last();
        Snapshot {
            depth: self.stack.len(),
            len: self.len(),
            real_links: top.map_or(0, |f| self.work_links.len().saturating_sub(f.real_links)),
            virtual_links: top.map_or(0, |f| {
                self.work_virtual.len().saturating_sub(f.virtual_links)
            }),
            packed: self.packed.len(),
            errors: self.errors,
        }
    }

    /// Goes back to a saved state (`revert`): the current object's bytes
    /// and links after it, and the objects packed after it, are dropped,
    /// and the errors are those of the snapshot.
    pub fn revert(&mut self, s: Snapshot) {
        if self.stopped() {
            return;
        }
        if let Some(&next) = self.stack.get(s.depth.max(1)) {
            self.stack.truncate(s.depth.max(1));
            self.drop_work(next);
        }
        if let Some(&f) = self.stack.last() {
            self.drop_work(Frame {
                bytes: f.bytes.saturating_add(s.len),
                real_links: f.real_links.saturating_add(s.real_links),
                virtual_links: f.virtual_links.saturating_add(s.virtual_links),
                packed_at_push: f.packed_at_push,
            });
        }
        self.errors = s.errors;
        self.truncate_packed(s.packed);
    }

    /// Adds a link from the field at `position` of the current object to
    /// `objidx` (`add_link`). `width` is 2, 3 or 4 bytes. Nothing happens
    /// for the null object.
    pub fn add_link(
        &mut self,
        position: usize,
        width: u8,
        signed: bool,
        objidx: ObjIdx,
        whence: Whence,
        bias: u32,
    ) {
        if self.in_error() || objidx == 0 {
            return;
        }
        let link = Link {
            width,
            signed,
            whence,
            bias,
            position: u32::try_from(position).unwrap_or(u32::MAX),
            objidx,
        };
        if !self.stack.is_empty() {
            self.work_links.push(link);
        }
    }

    /// [`add_link`](Self::add_link) for an unsigned 16-bit offset from the
    /// object's start, the most common form.
    pub fn link16(&mut self, position: usize, objidx: ObjIdx) {
        self.add_link(position, 2, false, objidx, Whence::Head, 0);
    }

    /// An unsigned 24-bit offset from the object's start.
    pub fn link24(&mut self, position: usize, objidx: ObjIdx) {
        self.add_link(position, 3, false, objidx, Whence::Head, 0);
    }

    /// An unsigned 32-bit offset from the object's start.
    pub fn link32(&mut self, position: usize, objidx: ObjIdx) {
        self.add_link(position, 4, false, objidx, Whence::Head, 0);
    }

    /// Adds a virtual link from the current object to `objidx`
    /// (`add_virtual_link`).
    pub fn add_virtual_link(&mut self, objidx: ObjIdx) {
        if self.in_error() || objidx == 0 {
            return;
        }
        if !self.stack.is_empty() {
            self.work_virtual.push(Link {
                objidx,
                ..Link::default()
            });
        }
    }

    /// The links of the current object.
    fn top_links(&self) -> &[Link] {
        self.stack
            .last()
            .and_then(|f| self.work_links.get(f.real_links..))
            .unwrap_or(&[])
    }

    /// The child of the current object's last link (`last_added_child_index`).
    pub fn last_added_child_index(&self) -> Option<ObjIdx> {
        self.top_links().last().map(|l| l.objidx)
    }

    /// Keeps `objidx` after the current object's other children
    /// (`repack_last`): adds a virtual link to it from each.
    pub fn repack_last(&mut self, objidx: ObjIdx) {
        if self.in_error() || objidx == 0 {
            return;
        }
        let from = self.stack.last().map_or(0, |f| f.real_links);
        for l in self.work_links.get(from..).unwrap_or(&[]) {
            if l.objidx != objidx && (l.objidx as usize) < self.packed.len() {
                self.packed_virtual.push((
                    l.objidx,
                    Link {
                        objidx,
                        ..Link::default()
                    },
                ));
            }
        }
    }

    /// The packed object `objidx`.
    pub fn object(&self, objidx: ObjIdx) -> Option<Object> {
        let o = self.packed.get(objidx as usize)?;
        Some(Object {
            bytes: self.packed_bytes.get(o.start..o.end)?.to_vec(),
            real_links: self.packed_links.get(o.links_start..o.links_end)?.to_vec(),
            virtual_links: self
                .packed_virtual
                .iter()
                .filter(|&&(i, _)| i == objidx)
                .map(|&(_, l)| l)
                .collect(),
        })
    }

    /// The bytes of the packed objects.
    pub(crate) fn packed_bytes(&self) -> &[u8] {
        &self.packed_bytes
    }

    /// Where each packed object is in [`Self::packed_bytes`]; 0 is the
    /// null object.
    pub(crate) fn packed_ranges(&self) -> impl Iterator<Item = (usize, usize)> + '_ {
        self.packed.iter().map(|o| (o.start, o.end))
    }

    /// The links of a packed object that write offsets.
    pub(crate) fn packed_links(&self, idx: usize) -> &[Link] {
        self.packed
            .get(idx)
            .and_then(|o| self.packed_links.get(o.links_start..o.links_end))
            .unwrap_or(&[])
    }

    /// The links that only order objects, with their parents.
    pub(crate) fn packed_virtual(&self) -> &[(ObjIdx, Link)] {
        &self.packed_virtual
    }

    /// The packed objects, index 0 being the null object.
    pub(crate) fn packed_objects(&self) -> Vec<Object> {
        let mut out: Vec<Object> = self
            .packed
            .iter()
            .map(|o| Object {
                bytes: self
                    .packed_bytes
                    .get(o.start..o.end)
                    .unwrap_or(&[])
                    .to_vec(),
                real_links: self
                    .packed_links
                    .get(o.links_start..o.links_end)
                    .unwrap_or(&[])
                    .to_vec(),
                virtual_links: Vec::new(),
            })
            .collect();
        for &(i, l) in &self.packed_virtual {
            if let Some(o) = out.get_mut(i as usize) {
                o.virtual_links.push(l);
            }
        }
        out
    }

    /// Finishes the serialization (`end_serialize`). The root is packed
    /// (not shared) when there are other objects.
    ///
    /// # Errors
    ///
    /// The error bits when serialization failed; an offset overflow
    /// before the links are resolved is reported as [`Errors::OTHER`].
    pub fn end(mut self) -> Result<Packed, Errors> {
        self.end_checks()?;
        if self.packed.len() <= 1 {
            self.truncate_stack_to_root();
            return Ok(Packed::Root(self.work));
        }
        self.truncate_stack_to_root();
        self.pop_pack(false);
        Ok(Packed::Graph(self.packed_objects()))
    }

    fn end_checks(&mut self) -> Result<(), Errors> {
        if self.in_error() {
            if self.errors.has(Errors::OFFSET_OVERFLOW) {
                self.err(Errors::OTHER);
            }
            return Err(self.errors);
        }
        Ok(())
    }

    fn truncate_stack_to_root(&mut self) {
        if let Some(&next) = self.stack.get(1) {
            self.stack.truncate(1);
            self.drop_work(next);
        }
    }

    /// Resolves the current serialization directly into `out` without
    /// consuming `self`.
    pub(crate) fn resolve_into(&mut self, out: &mut Vec<u8>) -> Result<(), Errors> {
        self.end_checks()?;
        self.truncate_stack_to_root();
        if self.packed.len() <= 1 {
            out.extend_from_slice(&self.work);
            return Ok(());
        }
        self.pop_pack(false);
        let (packed, bytes, links) = (&self.packed, &self.packed_bytes, &self.packed_links);
        resolve_in_order_into(
            packed.len(),
            |i| {
                packed.get(i).map_or((&[], &[]), |o| {
                    (
                        bytes.get(o.start..o.end).unwrap_or(&[]),
                        links.get(o.links_start..o.links_end).unwrap_or(&[]),
                    )
                })
            },
            &mut self.starts_scratch,
            out,
        )
    }
}

impl Packed {
    /// The objects, index 0 being the null object (an empty list for
    /// [`Packed::Root`]).
    pub fn objects(&self) -> &[Object] {
        match self {
            Packed::Root(_) => &[],
            Packed::Graph(o) => o,
        }
    }

    /// Lays the objects out, the last packed first, and writes the offsets
    /// (`resolve_links` and `copy_bytes`).
    ///
    /// # Errors
    ///
    /// [`Errors::OFFSET_OVERFLOW`] when an offset does not fit; the caller
    /// then repacks the graph.
    pub fn resolve(&self) -> Result<Vec<u8>, Errors> {
        match self {
            Packed::Root(b) => Ok(b.clone()),
            Packed::Graph(objs) => resolve_in_order(objs),
        }
    }
}

/// Lays `objs` (index 0 the null object) out from the last to the first
/// and writes the offsets of their real links.
fn resolve_in_order(objs: &[Object]) -> Result<Vec<u8>, Errors> {
    let mut starts = Vec::new();
    let mut out = Vec::new();
    resolve_in_order_into(
        objs.len(),
        |i| {
            objs.get(i).map_or((&[], &[]), |o| {
                (o.bytes.as_slice(), o.real_links.as_slice())
            })
        },
        &mut starts,
        &mut out,
    )?;
    Ok(out)
}

/// Lays the `count` objects of `get` (their bytes and real links; index 0
/// the null object) out into `out` reusing `starts`.
fn resolve_in_order_into<'a>(
    count: usize,
    get: impl Fn(usize) -> (&'a [u8], &'a [Link]),
    starts: &mut Vec<usize>,
    out: &mut Vec<u8>,
) -> Result<(), Errors> {
    let base = out.len();
    starts.clear();
    starts.resize(count, 0);
    let total: usize = (0..count).map(|i| get(i).0.len()).sum();
    out.reserve(total);
    for i in (1..count).rev() {
        if let Some(s) = starts.get_mut(i) {
            *s = out.len().saturating_sub(base);
        }
        out.extend_from_slice(get(i).0);
    }
    let mut overflow = false;
    let out_slice = out.get_mut(base..).unwrap_or(&mut []);
    for i in 1..count {
        let (bytes, links) = get(i);
        let head = starts.get(i).copied().unwrap_or(0);
        let tail = head.saturating_add(bytes.len());
        for l in links {
            let Some(child) = starts
                .get(l.objidx as usize)
                .copied()
                .filter(|_| l.objidx != 0)
            else {
                return Err(Errors::OTHER);
            };
            let base_off = match l.whence {
                Whence::Head => head,
                Whence::Tail => tail,
                Whence::Absolute => 0,
            };
            let to32 = |v: usize| u32::try_from(v).unwrap_or(u32::MAX);
            let offset = to32(child)
                .wrapping_sub(to32(base_off))
                .wrapping_sub(l.bias);
            let at = head.saturating_add(l.position as usize);
            overflow |= !write_offset(out_slice, at, l.width, l.signed, offset);
        }
    }
    if overflow {
        Err(Errors::OFFSET_OVERFLOW)
    } else {
        Ok(())
    }
}

/// Writes `offset` into a field; false when it does not fit (the field
/// then holds the truncated value, as HarfBuzz's `check_assign`).
pub(crate) fn write_offset(
    out: &mut [u8],
    at: usize,
    width: u8,
    signed: bool,
    offset: u32,
) -> bool {
    let w = usize::from(width);
    let b = offset.to_be_bytes();
    let fits = match (width, signed) {
        (2, false) => offset <= 0xFFFF,
        (3, false) => offset <= 0xFF_FFFF,
        (4, false) => true,
        (2, true) => offset <= 0x7FFF,
        (4, true) => offset <= 0x7FFF_FFFF,
        _ => return width == 0,
    };
    if let (Some(dst), Some(src)) = (
        out.get_mut(at..at.saturating_add(w)),
        b.get(4usize.saturating_sub(w)..),
    ) {
        dst.copy_from_slice(src);
    }
    fits
}
