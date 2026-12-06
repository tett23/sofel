use std::{
    ffi::{c_int, c_long, c_void},
    hint::black_box,
    time::Instant,
};

use sofel_bench as _;
use sofel_font::{Font, read::GlyphId};
use sofel_outline::{HintTarget, Outlines, Scratch};

unsafe extern "C" {
    fn bft_open(data: *const u8, len: c_long, index: c_long) -> *mut c_void;
    fn bft_close(face: *mut c_void);
    fn bft_set_pixel_sizes(face: *mut c_void, ppem: u32) -> c_int;
    fn bft_probe_native_hint(face: *mut c_void, gid: u32) -> c_long;
}

struct Ft<'a>(*mut c_void, std::marker::PhantomData<&'a [u8]>);

impl<'a> Ft<'a> {
    fn new(data: &'a [u8]) -> Self {
        // The face keeps this memory borrowed until Drop.
        let face = unsafe { bft_open(data.as_ptr(), data.len().try_into().unwrap(), 0) };
        assert!(!face.is_null());
        Self(face, std::marker::PhantomData)
    }

    fn size(&self, ppem: u16) {
        assert_eq!(unsafe { bft_set_pixel_sizes(self.0, u32::from(ppem)) }, 0);
    }

    fn glyph(&self, glyph: u32) -> i64 {
        unsafe { bft_probe_native_hint(self.0, glyph) as i64 }
    }
}

impl Drop for Ft<'_> {
    fn drop(&mut self) {
        unsafe { bft_close(self.0) }
    }
}

fn sum_glyph(view: &Outlines<'_, '_, '_>, glyph: u32, ppem: u16, scratch: &mut Scratch) -> i64 {
    match view.load_truetype_v40(GlyphId(glyph), ppem, HintTarget::Normal, scratch) {
        Ok((_, advance)) => scratch.points().iter().fold(i64::from(advance), |sum, p| {
            sum.wrapping_add(i64::from(p.x) + i64::from(p.y))
        }),
        Err(_) => -1,
    }
}

fn fingerprint(view: &Outlines<'_, '_, '_>, glyphs: u32, alternating: bool) -> u64 {
    let mut scratch = Scratch::default();
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    let mut add = |v: i64| {
        for byte in v.to_le_bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
        }
    };
    for glyph in 0..glyphs {
        let ppem = 16 + u16::from(alternating && glyph % 2 != 0);
        add(i64::from(glyph));
        add(i64::from(ppem));
        match view.load_truetype_v40(GlyphId(glyph), ppem, HintTarget::Normal, &mut scratch) {
            Ok((info, advance)) => {
                add(1);
                add(i64::from(advance));
                add(i64::from(info.cbox.x_min));
                add(i64::from(info.cbox.y_min));
                add(i64::from(info.cbox.x_max));
                add(i64::from(info.cbox.y_max));
                add(i64::from(info.overlap));
                add(scratch.points().len() as i64);
                for p in scratch.points() {
                    add(i64::from(p.x));
                    add(i64::from(p.y));
                }
                for tag in scratch.point_tags() {
                    add(i64::from(*tag));
                }
                add(scratch.contour_ends().len() as i64);
                for &end in scratch.contour_ends() {
                    add(end as i64);
                }
            }
            Err(e) => {
                add(0);
                for byte in format!("{e:?}").bytes() {
                    add(i64::from(byte));
                }
            }
        }
    }
    hash
}

fn sample(work: &mut impl FnMut() -> i64) -> u128 {
    let mut times = [0; 7];
    for elapsed in &mut times {
        let start = Instant::now();
        black_box(work());
        *elapsed = start.elapsed().as_nanos();
    }
    times.sort_unstable();
    times[3]
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let data = std::fs::read(&args[1]).unwrap();
    let mode = args[2].as_str();
    let font = Font::new(&data, 0).unwrap();
    let instance = font.default_instance();
    let view = Outlines::new(instance);
    let reference = Ft::new(&data);
    let n = font.num_glyphs();
    let mut scratch = Scratch::default();
    let alternating = mode == "alternating";
    reference.size(16);
    let mut ours = || match mode {
        "first" => (0..256).fold(0i64, |sum, _| {
            let fresh = Outlines::new(instance);
            sum.wrapping_add(sum_glyph(&fresh, 36, 16, &mut scratch))
        }),
        "fixed" | "alternating" => (0..n).fold(0i64, |sum, g| {
            let size = 16 + u16::from(alternating && g % 2 != 0);
            sum.wrapping_add(sum_glyph(&view, g, size, &mut scratch))
        }),
        _ => panic!("unknown workload {mode}"),
    };
    let mut theirs = || match mode {
        "first" => (0..256).fold(0i64, |sum, _| {
            let fresh = Ft::new(&data);
            fresh.size(16);
            sum.wrapping_add(fresh.glyph(36))
        }),
        "fixed" | "alternating" => (0..n).fold(0i64, |sum, g| {
            if alternating {
                reference.size(16 + u16::from(g % 2 != 0));
            }
            sum.wrapping_add(reference.glyph(g))
        }),
        _ => panic!("unknown workload {mode}"),
    };
    black_box(ours());
    black_box(theirs());
    let ours_ns = sample(&mut ours);
    let ft_ns = sample(&mut theirs);
    println!(
        "{mode}\t{n}\t{ours_ns}\t{ft_ns}\t{:016x}",
        fingerprint(&view, n, alternating)
    );
}
