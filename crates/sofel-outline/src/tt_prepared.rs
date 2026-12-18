//! Ownership of immutable native size preparations (root ADR 0144).

use alloc::{boxed::Box, sync::Arc};
use core::fmt;
use core::marker::PhantomData;
use core::ptr;
use core::sync::atomic::{AtomicPtr, Ordering};

use super::{HintTarget, OutlineError, tt_hint};

type NativeSizeKey = (u16, HintTarget, u8);
pub(super) type NativePreparation = Result<(Arc<tt_hint::Interpreter>, usize), OutlineError>;

#[derive(Clone)]
struct NativeSize {
    key: NativeSizeKey,
    preparation: NativePreparation,
}

impl fmt::Debug for NativeSize {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NativeSize")
            .field("key", &self.key)
            .finish_non_exhaustive()
    }
}

/// Retains the first two distinct configurations used by an outline view.
#[derive(Debug)]
pub(super) struct NativeSizeCache([NativeSizeSlot; 2]);

impl NativeSizeCache {
    pub(super) const fn new() -> Self {
        Self([NativeSizeSlot::new(), NativeSizeSlot::new()])
    }

    pub(super) fn get_or_prepare(
        &self,
        key: NativeSizeKey,
        prepare: impl Fn() -> NativePreparation,
    ) -> NativePreparation {
        for slot in &self.0 {
            let size = slot.get_or_init(|| NativeSize {
                key,
                preparation: prepare(),
            });
            if size.key == key {
                return size.preparation.clone();
            }
        }
        prepare()
    }
}

impl Clone for NativeSizeCache {
    fn clone(&self) -> Self {
        let [first, second] = &self.0;
        // Seeing a populated second slot implies the first is already
        // published. Read in that order to keep that invariant in the clone.
        let second = second.clone();
        Self([first.clone(), second])
    }
}

/// Owns the published value and never replaces it until exclusive drop.
pub(super) struct OnceBoxSlot<T> {
    value: AtomicPtr<T>,
    // Match the owned value's auto traits, since AtomicPtr alone does not.
    owns: PhantomData<Box<T>>,
}

type NativeSizeSlot = OnceBoxSlot<NativeSize>;
pub(super) type PreparedLocationSlot<'data> = OnceBoxSlot<sofel_font::var::Location<'data>>;
pub(super) type CffAccelSlot<'data> = OnceBoxSlot<Arc<sofel_font::CffAccel<'data>>>;

impl<T> OnceBoxSlot<T> {
    pub(super) const fn new() -> Self {
        Self {
            value: AtomicPtr::new(ptr::null_mut()),
            owns: PhantomData,
        }
    }

    fn get(&self) -> Option<&T> {
        let value = self.value.load(Ordering::Acquire);
        // SAFETY: A non-null pointer came from a fully initialized Box and
        // is only freed with exclusive access after this borrow ends.
        unsafe { value.as_ref() }
    }

    pub(super) fn get_or_init(&self, init: impl FnOnce() -> T) -> &T {
        self.get().unwrap_or_else(|| self.publish(init()))
    }

    #[cold]
    fn publish(&self, candidate: T) -> &T {
        let candidate = Box::into_raw(Box::new(candidate));
        let published = match self.value.compare_exchange(
            ptr::null_mut(),
            candidate,
            Ordering::AcqRel,
            Ordering::Acquire,
        ) {
            Ok(_) => candidate,
            Err(published) => {
                // SAFETY: This was our Box and the failed CAS never
                // transferred ownership to the slot.
                drop(unsafe { Box::from_raw(candidate) });
                published
            }
        };
        // SAFETY: A successful CAS installed our initialized Box. A failed
        // CAS observed the other initialized Box with Acquire. Either stays
        // allocated until the slot is dropped, beyond this borrow.
        unsafe { &*published }
    }
}

impl<T: Clone> Clone for OnceBoxSlot<T> {
    fn clone(&self) -> Self {
        let value = self.get().map_or(ptr::null_mut(), |value| {
            Box::into_raw(Box::new(value.clone()))
        });
        Self {
            value: AtomicPtr::new(value),
            owns: PhantomData,
        }
    }
}

impl<T: fmt::Debug> fmt::Debug for OnceBoxSlot<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("OnceBoxSlot").field(&self.get()).finish()
    }
}

impl<T> Drop for OnceBoxSlot<T> {
    fn drop(&mut self) {
        let value = *self.value.get_mut();
        if !value.is_null() {
            // SAFETY: Exclusive access ends all borrows of this slot, and
            // a non-null pointer was transferred from exactly one Box.
            drop(unsafe { Box::from_raw(value) });
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use core::ptr;
    #[cfg(not(target_os = "wasi"))]
    use std::sync::Barrier;
    #[cfg(not(target_os = "wasi"))]
    use std::thread;

    use super::{Arc, HintTarget, NativeSize, NativeSizeSlot, tt_hint};
    use crate::Font;

    fn prepare(ppem: u16) -> (Arc<tt_hint::Interpreter>, usize) {
        // A TrueType sfnt with only a version 0.5 maxp table.
        let data = [
            0, 1, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0, b'm', b'a', b'x', b'p', 0, 0, 0, 0, 0, 0, 0, 28,
            0, 0, 0, 6, 0, 0, 0x50, 0, 0, 0,
        ];
        let font = Font::for_shaping(&data, 0).unwrap();
        let (vm, limit) = tt_hint::Interpreter::native(
            font.default_instance(),
            ppem,
            HintTarget::Normal,
            40,
            false,
        )
        .unwrap();
        (Arc::new(vm), limit)
    }

    #[test]
    fn adr0144_i2_two_keys_are_reused_and_a_third_is_not_cached() {
        use crate::tt_prepared::NativeSizeCache;

        let cache = NativeSizeCache::new();
        let keys = [
            (12, HintTarget::Normal, 40),
            (12, HintTarget::Light, 40),
            (12, HintTarget::Light, 35),
        ];
        let values = keys.map(|(ppem, _, _)| prepare(ppem));
        let calls = keys.map(|_| core::cell::Cell::new(0usize));

        for index in [0, 1, 0, 1, 2, 0, 2, 1] {
            let key = keys.get(index).copied().unwrap();
            let (expected, limit) = values.get(index).unwrap();
            let calls = calls.get(index).unwrap();
            let (vm, actual_limit) = cache
                .get_or_prepare(key, || {
                    calls.set(calls.get().wrapping_add(1));
                    Ok((Arc::clone(expected), *limit))
                })
                .unwrap();
            assert!(Arc::ptr_eq(&vm, expected));
            assert_eq!(actual_limit, *limit);
        }

        assert_eq!(calls.map(|calls| calls.get()), [1, 1, 2]);
    }

    #[test]
    fn adr0144_i3_publishes_once_and_drops_each_candidate() {
        let slot = NativeSizeSlot::new();
        let (first, first_limit) = prepare(12);
        let (second, second_limit) = prepare(16);
        let contenders = [(12, &first, first_limit), (16, &second, second_limit)];
        let candidate = |(ppem, vm, limit): (u16, &Arc<tt_hint::Interpreter>, usize)| NativeSize {
            key: (ppem, HintTarget::Normal, 40),
            preparation: Ok((Arc::clone(vm), limit)),
        };

        // wasm32-wasip1 has no threads, so the candidates are published in turn there.
        #[cfg(not(target_os = "wasi"))]
        let [left, right] = {
            let ready = Barrier::new(2);
            thread::scope(|scope| {
                let workers = contenders.map(|contender| {
                    let slot = &slot;
                    let ready = &ready;
                    scope.spawn(move || {
                        let candidate = candidate(contender);
                        ready.wait();
                        slot.publish(candidate)
                    })
                });
                workers.map(|worker| worker.join().unwrap())
            })
        };
        #[cfg(target_os = "wasi")]
        let [left, right] = contenders.map(|contender| slot.publish(candidate(contender)));

        assert!(ptr::eq(left, right));
        let (winner, loser) = if left.key.0 == 12 {
            (&first, &second)
        } else {
            (&second, &first)
        };
        assert_eq!(Arc::strong_count(winner), 2);
        assert_eq!(Arc::strong_count(loser), 1);
        drop(slot);
        assert_eq!(Arc::strong_count(&first), 1);
        assert_eq!(Arc::strong_count(&second), 1);
    }
}
