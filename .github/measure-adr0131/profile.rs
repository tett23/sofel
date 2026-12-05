extern crate std;

use core::cell::Cell;
use std::{thread_local, time::Instant};

thread_local! {
    static COUNTS: [Cell<u64>; 8] = const { [const { Cell::new(0) }; 8] };
    static NANOS: [Cell<u64>; 8] = const { [const { Cell::new(0) }; 8] };
}

pub struct Probe {
    start: Instant,
    key: usize,
}

pub fn enter(kind: usize, format: u16) -> Option<Probe> {
    if !(1..=4).contains(&format) {
        return None;
    }
    let key = kind * 4 + usize::from(format - 1);
    COUNTS.with(|counts| {
        let old = counts[key].get();
        counts[key].set(old + 1);
        (old % 1024 == 0).then(|| Probe { start: Instant::now(), key })
    })
}

impl Drop for Probe {
    fn drop(&mut self) {
        let elapsed = u64::try_from(self.start.elapsed().as_nanos()).unwrap_or(u64::MAX);
        NANOS.with(|times| times[self.key].set(times[self.key].get() + elapsed));
    }
}

pub fn report() {
    COUNTS.with(|counts| NANOS.with(|times| {
        for (key, (count, ns)) in counts.iter().zip(times).enumerate() {
            let count = count.get();
            let samples = count.div_ceil(1024);
            std::eprintln!("ADR0131: {} format={} count={count} samples={samples} sampled_elapsed_ns={}",
                if key < 4 { "Coverage" } else { "ClassDef" }, key % 4 + 1, ns.get());
        }
    }));
}
