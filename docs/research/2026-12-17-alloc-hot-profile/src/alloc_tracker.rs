use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::collections::HashMap;
use std::os::raw::{c_char, c_int, c_void};
use std::process::Command;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU8, Ordering};

const MODE_OFF: u8 = 0;
const MODE_COUNT: u8 = 1;
const MODE_STACK: u8 = 2;

const MAX_FRAMES: usize = 24;
const SKIP_FRAMES: usize = 2;

static ALLOC_MODE: AtomicU8 = AtomicU8::new(MODE_OFF);

thread_local! {
    static IN_HOOK: Cell<bool> = const { Cell::new(false) };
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

#[derive(Clone, Copy, Debug, Default)]
pub struct AllocStats {
    pub alloc_calls: u64,
    pub alloc_zeroed_calls: u64,
    pub realloc_calls: u64,
    pub dealloc_calls: u64,
    pub alloc_bytes: u64,
    pub realloc_new_bytes: u64,
    pub realloc_growth_bytes: u64,
    pub total_requested_bytes: u64,
    pub live_bytes: i64,
    pub peak_live_bytes: i64,
}

impl AllocStats {
    pub fn total_alloc_events(&self) -> u64 {
        self.alloc_calls + self.alloc_zeroed_calls + self.realloc_calls
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct StackStat {
    pub calls: u64,
    pub bytes: u64,
    pub max_bytes: usize,
}

#[derive(Default)]
struct State {
    stats: AllocStats,
    stacks: HashMap<[usize; MAX_FRAMES], StackStat>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);

fn record_event(kind: u8, old_size: usize, new_size: usize, capture_stack: bool) {
    IN_HOOK.with(|flag| {
        if flag.get() {
            return;
        }
        flag.set(true);

        let mut stack = [0usize; MAX_FRAMES];
        if capture_stack && kind != 3 {
            let mut raw = [std::ptr::null_mut::<c_void>(); MAX_FRAMES + SKIP_FRAMES];
            let n = unsafe { backtrace(raw.as_mut_ptr(), (MAX_FRAMES + SKIP_FRAMES) as c_int) };
            let take = (n.max(0) as usize)
                .saturating_sub(SKIP_FRAMES)
                .min(MAX_FRAMES);
            for i in 0..take {
                stack[i] = raw[i + SKIP_FRAMES] as usize;
            }
        }

        if let Ok(mut guard) = STATE.lock() {
            let st = guard.get_or_insert_with(State::default);
            match kind {
                0 => {
                    st.stats.alloc_calls += 1;
                    st.stats.alloc_bytes += new_size as u64;
                    st.stats.total_requested_bytes += new_size as u64;
                    st.stats.live_bytes += new_size as i64;
                    if st.stats.live_bytes > st.stats.peak_live_bytes {
                        st.stats.peak_live_bytes = st.stats.live_bytes;
                    }
                }
                1 => {
                    st.stats.alloc_zeroed_calls += 1;
                    st.stats.alloc_bytes += new_size as u64;
                    st.stats.total_requested_bytes += new_size as u64;
                    st.stats.live_bytes += new_size as i64;
                    if st.stats.live_bytes > st.stats.peak_live_bytes {
                        st.stats.peak_live_bytes = st.stats.live_bytes;
                    }
                }
                2 => {
                    st.stats.realloc_calls += 1;
                    st.stats.realloc_new_bytes += new_size as u64;
                    st.stats.realloc_growth_bytes += new_size.saturating_sub(old_size) as u64;
                    st.stats.total_requested_bytes += new_size as u64;
                    st.stats.live_bytes += new_size as i64 - old_size as i64;
                    if st.stats.live_bytes > st.stats.peak_live_bytes {
                        st.stats.peak_live_bytes = st.stats.live_bytes;
                    }
                }
                _ => {
                    st.stats.dealloc_calls += 1;
                    st.stats.live_bytes -= old_size as i64;
                }
            }

            if capture_stack && kind != 3 {
                let entry = st.stacks.entry(stack).or_default();
                entry.calls += 1;
                entry.bytes += new_size as u64;
                if new_size > entry.max_bytes {
                    entry.max_bytes = new_size;
                }
            }
        }

        flag.set(false);
    });
}

pub struct TracingAlloc;

unsafe impl GlobalAlloc for TracingAlloc {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let mode = ALLOC_MODE.load(Ordering::Relaxed);
        if mode != MODE_OFF {
            record_event(0, 0, layout.size(), mode == MODE_STACK);
        }
        unsafe { System.alloc(layout) }
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let mode = ALLOC_MODE.load(Ordering::Relaxed);
        if mode != MODE_OFF {
            record_event(1, 0, layout.size(), mode == MODE_STACK);
        }
        unsafe { System.alloc_zeroed(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        let mode = ALLOC_MODE.load(Ordering::Relaxed);
        if mode != MODE_OFF {
            record_event(3, layout.size(), 0, false);
        }
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        let mode = ALLOC_MODE.load(Ordering::Relaxed);
        if mode != MODE_OFF {
            record_event(2, layout.size(), new_size, mode == MODE_STACK);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

pub fn measure_counts<R>(f: impl FnOnce() -> R) -> (R, AllocStats) {
    if let Ok(mut guard) = STATE.lock() {
        *guard = Some(State::default());
    }
    ALLOC_MODE.store(MODE_COUNT, Ordering::SeqCst);
    let res = f();
    ALLOC_MODE.store(MODE_OFF, Ordering::SeqCst);
    let stats = STATE
        .lock()
        .ok()
        .and_then(|mut g| g.take())
        .map(|s| s.stats)
        .unwrap_or_default();
    (res, stats)
}

pub fn measure_stacks<R>(f: impl FnOnce() -> R) -> (R, AllocStats, Vec<(Vec<usize>, StackStat)>) {
    // Warm up backtrace unwinder before turning on tracking.
    let mut warm = [std::ptr::null_mut::<c_void>(); 4];
    unsafe { backtrace(warm.as_mut_ptr(), 4) };
    if let Ok(mut guard) = STATE.lock() {
        let mut st = State::default();
        st.stacks.reserve(4096);
        *guard = Some(st);
    }
    ALLOC_MODE.store(MODE_STACK, Ordering::SeqCst);
    let res = f();
    ALLOC_MODE.store(MODE_OFF, Ordering::SeqCst);
    let (stats, mut stacks) = STATE
        .lock()
        .ok()
        .and_then(|mut g| g.take())
        .map(|s| {
            let v = s
                .stacks
                .into_iter()
                .map(|(k, v)| (k.iter().copied().take_while(|&a| a != 0).collect(), v))
                .collect::<Vec<_>>();
            (s.stats, v)
        })
        .unwrap_or_default();
    stacks.sort_by(|a, b| b.1.bytes.cmp(&a.1.bytes).then(b.1.calls.cmp(&a.1.calls)));
    (res, stats, stacks)
}

pub fn load_base() -> usize {
    let mut info = DlInfo {
        dli_fname: std::ptr::null(),
        dli_fbase: std::ptr::null_mut(),
        dli_sname: std::ptr::null(),
        dli_saddr: std::ptr::null_mut(),
    };
    let fn_addr = load_base as *const c_void;
    unsafe { dladdr(fn_addr, &mut info) };
    info.dli_fbase as usize
}

pub fn resolve_addresses(addrs: &[usize]) -> HashMap<usize, String> {
    let mut out = HashMap::new();
    if addrs.is_empty() {
        return out;
    }
    let Ok(exe) = std::env::current_exe() else {
        return out;
    };
    let base = format!("{:#x}", load_base());
    let mut unique: Vec<usize> = addrs.to_vec();
    unique.sort_unstable();
    unique.dedup();
    for chunk in unique.chunks(256) {
        let mut cmd = Command::new("xcrun");
        cmd.arg("atos").arg("-o").arg(&exe).arg("-l").arg(&base);
        for &a in chunk {
            cmd.arg(format!("{a:#x}"));
        }
        if let Ok(res) = cmd.output()
            && res.status.success()
        {
            let stdout = String::from_utf8_lossy(&res.stdout);
            for (addr, line) in chunk.iter().zip(stdout.lines()) {
                out.insert(*addr, line.trim().to_string());
            }
        }
    }
    out
}
