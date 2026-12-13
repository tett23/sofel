use std::alloc::{GlobalAlloc, Layout, System};
use std::ffi::c_void;
use std::hint::black_box;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed};

use sofel_bench::harness::{Clock, SystemClock};
use sofel_font::{Font, read::Tag};
use sofel_outline::HbExtents;
use sofel_shape::{Direction, Language, ResolvedProperties, Scale, ShapePlan, UnicodeBuffer};
use sofel_unicode::Script;

struct Counting;
static TRACK: AtomicBool = AtomicBool::new(false);
static ALLOCS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        if TRACK.load(Relaxed) {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(layout.size(), Relaxed);
        }
        unsafe { System.alloc(layout) }
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        if TRACK.load(Relaxed) {
            ALLOCS.fetch_add(1, Relaxed);
            BYTES.fetch_add(new_size, Relaxed);
        }
        unsafe { System.realloc(ptr, layout, new_size) }
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }
}
#[global_allocator]
static ALLOCATOR: Counting = Counting;

unsafe extern "C" {
    fn bhb_open(data: *const u8, len: u32, index: u32) -> *mut c_void;
    fn bhb_close(font: *mut c_void);
    fn bhb_buffer_create() -> *mut c_void;
    fn bhb_buffer_destroy(buf: *mut c_void);
    fn hb_language_from_string(lang: *const i8, len: i32) -> *const c_void;
    fn profile_shape(
        font: *mut c_void,
        buf: *mut c_void,
        text: *const u8,
        len: i32,
        script: u32,
        lang: *const c_void,
        verify: i32,
    ) -> u64;
}
fn mix(hash: u64, field: u32) -> u64 {
    hash.wrapping_mul(0x100000001b3) ^ u64::from(field)
}

fn time(iterations: u32, mut call: impl FnMut()) -> u64 {
    for _ in 0..3 {
        call();
    }
    let mut clock = SystemClock::default();
    for _ in 0..iterations {
        call();
    }
    clock.now_ns() / u64::from(iterations)
}

fn main() {
    let args = std::env::args().collect::<Vec<_>>();
    let font_bytes = std::fs::read(&args[2]).unwrap();
    let empty = [
        0, 1, 0, 0, 0, 1, 0, 16, 0, 0, 0, 0, b'm', b'a', b'x', b'p', 0, 0, 0, 0, 0, 0, 0, 28, 0, 0,
        0, 6, 0, 0, 0x50, 0, 0, 0,
    ];
    let font = Font::for_shaping(
        if args[1] == "empty" {
            &empty
        } else {
            &font_bytes
        },
        0,
    )
    .unwrap();
    let script: [u8; 4] = args[4].as_bytes().try_into().unwrap();
    let lang = std::ffi::CString::new(args[5].as_str()).unwrap();
    let iterations = args[7].parse::<u32>().unwrap();
    if args[1] == "layout" || args[1] == "empty" {
        let scripts = [Tag(script.map(|b| b.to_ascii_lowercase())), Tag(*b"latn")];
        let langs = [Tag(if &script == b"Hani" {
            *b"JAN "
        } else {
            *b"ENG "
        })];
        let select = || {
            sofel_shape::layout_selection(black_box(&font), black_box(&scripts), black_box(&langs))
        };
        let first = select();
        let ns = time(iterations, || {
            black_box(select());
        });
        TRACK.store(true, Relaxed);
        black_box(select());
        TRACK.store(false, Relaxed);
        println!(
            "{ns}\t0\t{:?}\t{}\t{}\t0",
            first,
            ALLOCS.load(Relaxed),
            BYTES.load(Relaxed)
        );
        return;
    }
    let text = std::fs::read_to_string(&args[3]).unwrap();
    let runs = if args[6] == "single" {
        vec![text.as_str()]
    } else {
        text.lines()
            .filter(|line| !line.is_empty())
            .collect::<Vec<_>>()
    };
    let instance = font.default_instance();
    let props = ResolvedProperties {
        direction: Direction::Ltr,
        script: Some(Script::from_raw_tag(script)),
        language: Language::new(lang.as_bytes()),
    };
    if args[1] == "plan" {
        let make = || ShapePlan::new(instance, props.clone(), &[]);
        let plan = make();
        let digest = format!("{:?}{:?}", plan.stage_lookups(1), plan.feature_masks());
        let signature = digest.bytes().fold(0u64, |h, b| mix(h, u32::from(b)));
        let ns = time(iterations, || {
            black_box(make());
        });
        TRACK.store(true, Relaxed);
        let counted = make();
        TRACK.store(false, Relaxed);
        black_box(counted);
        println!(
            "{ns}\t0\t{signature:016x}\t{}\t{}\t0",
            ALLOCS.load(Relaxed),
            BYTES.load(Relaxed)
        );
        return;
    }
    let plan = ShapePlan::new(instance, props, &[]);
    let scale = Scale::unscaled(&font);
    let extents = HbExtents::new(instance);
    let mut buffer = UnicodeBuffer::new();
    let mut sofel = |verify: bool| {
        let mut digest = 0u64;
        for run in &runs {
            buffer.push_utf8(run.as_bytes(), 0, None);
            let result = sofel_shape::shape_with_extents(
                instance,
                &scale,
                &plan,
                std::mem::take(&mut buffer),
                &|gid| extents.glyph_extents(gid),
            );
            if verify {
                let mut each = 0;
                for (info, pos) in result.glyph_infos().iter().zip(result.glyph_positions()) {
                    for field in [
                        info.glyph,
                        info.cluster,
                        info.flags.0,
                        pos.x_advance as u32,
                        pos.y_advance as u32,
                        pos.x_offset as u32,
                        pos.y_offset as u32,
                    ] {
                        each = mix(each, field);
                    }
                }
                digest = digest
                    .wrapping_mul(0x100000001b3)
                    .wrapping_add(result.len() as u64)
                    .wrapping_add(each);
            } else {
                black_box(result.len());
            }
            buffer = result.into_unicode();
        }
        digest
    };
    let hb_font = unsafe { bhb_open(font_bytes.as_ptr(), font_bytes.len().try_into().unwrap(), 0) };
    let hb_buffer = unsafe { bhb_buffer_create() };
    let hb_language = unsafe { hb_language_from_string(lang.as_ptr().cast(), -1) };
    assert!(!hb_font.is_null() && !hb_buffer.is_null());
    let reference = |verify: bool| {
        let mut digest = 0u64;
        for run in &runs {
            let each = unsafe {
                profile_shape(
                    hb_font,
                    hb_buffer,
                    run.as_ptr(),
                    run.len() as i32,
                    u32::from_be_bytes(script),
                    hb_language,
                    i32::from(verify),
                )
            };
            if verify {
                // The C bridge includes the glyph count in the run digest.
                digest = digest.wrapping_mul(0x100000001b3).wrapping_add(each);
            } else {
                black_box(each);
            }
        }
        digest
    };
    if let Some(engine) = args.get(9) {
        match engine.as_str() {
            "sofel" => println!(
                "sofel_ns {}",
                time(iterations, || {
                    black_box(sofel(false));
                })
            ),
            "hb" => println!(
                "hb_ns {}",
                time(iterations, || {
                    black_box(reference(false));
                })
            ),
            _ => unreachable!(),
        }
        unsafe {
            bhb_buffer_destroy(hb_buffer);
            bhb_close(hb_font);
        }
        return;
    }
    let sofel_hash = sofel(true);
    let hb_hash = reference(true);
    let reverse = args[8] == "B";
    let mut measure_sofel = || {
        time(iterations, || {
            black_box(sofel(false));
        })
    };
    let measure_hb = || {
        time(iterations, || {
            black_box(reference(false));
        })
    };
    let (sofel_ns, hb_ns) = if reverse {
        let hb_ns = measure_hb();
        (measure_sofel(), hb_ns)
    } else {
        (measure_sofel(), measure_hb())
    };
    unsafe {
        bhb_buffer_destroy(hb_buffer);
        bhb_close(hb_font);
    }
    println!("{sofel_ns}\t{hb_ns}\t{sofel_hash:016x}\t0\t0\t{hb_hash:016x}");
}
