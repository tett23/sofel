use std::ffi::{CStr, CString, c_char, c_void};
use std::hint::black_box;
use std::time::Instant;

// Import the package library so its native benchmark libraries are linked.
use sofel_bench as _;
use sofel_font::{Font, var::Location};
use sofel_outline::HbExtents;
use sofel_shape::{
    BufferFlags, Direction, GlyphBuffer, Language, ResolvedProperties, Scale, ShapePlan,
    UnicodeBuffer,
};
use sofel_unicode::Script;

unsafe extern "C" {
    fn reference_version() -> *const c_char;
    fn reference_new(
        bytes: *const u8,
        len: u32,
        script: u32,
        language: *const c_char,
    ) -> *mut c_void;
    fn reference_free(shaper: *mut c_void);
    fn hb_buffer_create() -> *mut c_void;
    fn hb_buffer_destroy(buffer: *mut c_void);
    fn reference_shape(
        shaper: *mut c_void,
        buffer: *mut c_void,
        text: *const u8,
        len: i32,
        run_len: i32,
        concat_flags: i32,
    ) -> u32;
    fn reference_glyph(buffer: *mut c_void, index: u32, info: *mut u32, pos: *mut i32);
    fn thread_cpu_ns() -> u64;
}

struct Reference<'a>(
    *mut c_void,
    *mut c_void,
    bool,
    std::marker::PhantomData<&'a [u8]>,
);

impl<'a> Reference<'a> {
    fn new(bytes: &'a [u8], script: [u8; 4], language: &CStr, concat_flags: bool) -> Self {
        unsafe {
            Self(
                reference_new(
                    bytes.as_ptr(),
                    bytes.len().try_into().unwrap(),
                    u32::from_be_bytes(script),
                    language.as_ptr(),
                ),
                hb_buffer_create(),
                concat_flags,
                std::marker::PhantomData,
            )
        }
    }

    fn shape(&self, text: &[u8], run_len: usize) -> u32 {
        unsafe {
            reference_shape(
                self.0,
                self.1,
                text.as_ptr(),
                text.len().try_into().unwrap(),
                run_len.try_into().unwrap(),
                i32::from(self.2),
            )
        }
    }

    fn glyph(&self, index: usize) -> ([u32; 3], [i32; 4]) {
        let mut info = [0; 3];
        let mut pos = [0; 4];
        unsafe {
            reference_glyph(
                self.1,
                index.try_into().unwrap(),
                info.as_mut_ptr(),
                pos.as_mut_ptr(),
            )
        };
        (info, pos)
    }
}

impl Drop for Reference<'_> {
    fn drop(&mut self) {
        unsafe {
            hb_buffer_destroy(self.1);
            reference_free(self.0);
        }
    }
}

struct Sofel<'a> {
    font: Font<'a>,
    extents: HbExtents<'a, 'static, 'static>,
    scale: Scale,
    plan: ShapePlan<'a>,
    buffer: UnicodeBuffer,
    concat_flags: bool,
}

impl<'a> Sofel<'a> {
    fn new(bytes: &'a [u8], script: [u8; 4], language: &[u8], concat_flags: bool) -> Self {
        let font = Font::new(bytes, 0).unwrap();
        let instance = font.instance(Location::default_ref());
        let props = ResolvedProperties {
            direction: Direction::Ltr,
            script: Some(Script::from_raw_tag(script)),
            language: Language::new(language),
        };
        Self {
            font,
            extents: HbExtents::new(instance),
            scale: Scale::unscaled(&font),
            plan: ShapePlan::new(instance, props, &[]),
            buffer: UnicodeBuffer::new(),
            concat_flags,
        }
    }

    fn shape(&mut self, text: &[u8], run_len: usize) -> GlyphBuffer {
        if self.concat_flags {
            self.buffer.set_flags(BufferFlags::PRODUCE_UNSAFE_TO_CONCAT);
        }
        self.buffer.push_utf8(text, 0, Some(run_len));
        sofel_shape::shape_with_extents(
            self.font.instance(Location::default_ref()),
            &self.scale,
            &self.plan,
            std::mem::take(&mut self.buffer),
            &|glyph| self.extents.glyph_extents(glyph),
        )
    }

    fn recycle(&mut self, glyphs: GlyphBuffer) {
        self.buffer = glyphs.into_unicode();
    }
}

fn measure(phase: &str, implementation: &str, block: usize, repeat: usize, mut f: impl FnMut()) {
    let wall = Instant::now();
    let cpu = unsafe { thread_cpu_ns() };
    for _ in 0..repeat {
        f();
    }
    let cpu = unsafe { thread_cpu_ns() } - cpu;
    println!(
        "{phase}\t{implementation}\t{block}\t{repeat}\t{}\t{cpu}",
        wall.elapsed().as_nanos()
    );
}

fn main() {
    let args: Vec<_> = std::env::args().collect();
    let bytes = std::fs::read(&args[1]).unwrap();
    let text = std::fs::read_to_string(&args[2]).unwrap();
    let script = args[3].as_bytes().try_into().unwrap();
    let language = CString::new(args[4].as_str()).unwrap();
    let flags = args.get(5).is_some_and(|x| x == "concat");

    let mut offset = 0;
    let mut runs = Vec::new();
    for raw in text.split_inclusive('\n') {
        let line = raw.trim_end_matches(['\n', '\r']);
        if !line.is_empty() {
            runs.push((offset, line.len()));
        }
        offset += raw.len();
    }

    let mut sofel = Sofel::new(&bytes, script, language.as_bytes(), flags);
    let reference = Reference::new(&bytes, script, &language, flags);
    let mut total_glyphs = 0;
    let mut missing = 0;
    let mut checksum = 0xcbf2_9ce4_8422_2325_u64;
    let mut mismatched_runs = 0;
    let mut mismatched_glyphs = 0;
    let mut first = None;
    for &(offset, len) in &runs {
        let remaining = &text.as_bytes()[offset..];
        let glyphs = sofel.shape(remaining, len);
        let hb_count = reference.shape(remaining, len) as usize;
        let mut different = glyphs.len() != hb_count;
        total_glyphs += glyphs.len();
        for (index, (info, pos)) in glyphs
            .glyph_infos()
            .iter()
            .zip(glyphs.glyph_positions())
            .enumerate()
        {
            missing += usize::from(info.glyph == 0);
            for word in [
                info.glyph.to_le_bytes(),
                info.cluster.to_le_bytes(),
                info.flags.0.to_le_bytes(),
                pos.x_advance.to_le_bytes(),
                pos.y_advance.to_le_bytes(),
                pos.x_offset.to_le_bytes(),
                pos.y_offset.to_le_bytes(),
            ] {
                for byte in word {
                    checksum = (checksum ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3);
                }
            }

            if index < hb_count {
                let left = (
                    [info.glyph, info.cluster, info.flags.0],
                    [pos.x_advance, pos.y_advance, pos.x_offset, pos.y_offset],
                );
                let right = reference.glyph(index);
                if left != right {
                    first.get_or_insert((offset, index, left, right));
                    different = true;
                    mismatched_glyphs += 1;
                }
            }
        }
        mismatched_runs += usize::from(different);
        sofel.recycle(glyphs);
    }

    println!(
        "HB={} input_scalars={} bytes={} shaped_scalars={} shaped_runs={} glyphs={} missing={} mismatched_runs={} mismatched_glyphs={} first={:?}",
        unsafe { CStr::from_ptr(reference_version()).to_str().unwrap() },
        text.chars().count(),
        text.len(),
        runs.iter()
            .map(|&(start, len)| text[start..start + len].chars().count())
            .sum::<usize>(),
        runs.len(),
        total_glyphs,
        missing,
        mismatched_runs,
        mismatched_glyphs,
        first,
    );

    assert_eq!(mismatched_runs, 0, "HarfBuzz output mismatch");
    println!("sofel_fingerprint={checksum:016x}");

    let mut shape_sofel = || {
        for &(offset, len) in &runs {
            let glyphs = sofel.shape(black_box(&text.as_bytes()[offset..]), len);
            black_box((glyphs.glyph_infos(), glyphs.glyph_positions()));
            sofel.recycle(glyphs);
        }
    };
    let mut shape_hb = || {
        for &(offset, len) in &runs {
            black_box(reference.shape(black_box(&text.as_bytes()[offset..]), len));
        }
    };
    println!("phase\timplementation\tblock\trepeat\twall_ns\tthread_cpu_ns");
    for block in 0..10 {
        let repetitions = 20;
        if block % 2 == 0 {
            measure("steady", "sofel", block, repetitions, &mut shape_sofel);
            measure("steady", "hb", block, repetitions, &mut shape_hb);
        } else {
            measure("steady", "hb", block, repetitions, &mut shape_hb);
            measure("steady", "sofel", block, repetitions, &mut shape_sofel);
        }
    }
    let mut prep_sofel = || {
        let mut shaper = Sofel::new(black_box(&bytes), script, language.as_bytes(), flags);
        for &(offset, len) in &runs {
            let glyphs = shaper.shape(black_box(&text.as_bytes()[offset..]), len);
            black_box((glyphs.glyph_infos(), glyphs.glyph_positions()));
            shaper.recycle(glyphs);
        }
    };
    let mut prep_hb = || {
        let shaper = Reference::new(black_box(&bytes), script, &language, flags);
        for &(offset, len) in &runs {
            black_box(shaper.shape(black_box(&text.as_bytes()[offset..]), len));
        }
    };
    for block in 0..10 {
        let repetitions = 20;
        if block % 2 == 0 {
            measure("cold-full", "sofel", block, repetitions, &mut prep_sofel);
            measure("cold-full", "hb", block, repetitions, &mut prep_hb);
        } else {
            measure("cold-full", "hb", block, repetitions, &mut prep_hb);
            measure("cold-full", "sofel", block, repetitions, &mut prep_sofel);
        }
    }
}
