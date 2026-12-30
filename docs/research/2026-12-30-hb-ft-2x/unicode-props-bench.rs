mod paired;

use sofel_unicode as unicode;
use std::{env, ffi::c_void, fs, path::Path};

unsafe extern "C" {
    fn hb_unicode_funcs_get_default() -> *mut c_void;
    fn hb_unicode_general_category(functions: *mut c_void, codepoint: u32) -> i32;
    fn hb_unicode_combining_class(functions: *mut c_void, codepoint: u32) -> i32;
    fn hb_unicode_script(functions: *mut c_void, codepoint: u32) -> u32;
    fn hb_unicode_mirroring(functions: *mut c_void, codepoint: u32) -> u32;
}

fn sum_text(input: &[u32], property: impl Fn(u32) -> u64) -> u64 {
    input.iter().copied().map(property).sum()
}

fn compare(input: &[u32], item: &str, sofel: impl Fn(u32) -> u64, reference: impl Fn(u32) -> u64) {
    let mut left = || sum_text(input, &sofel);
    let mut right = || sum_text(input, &reference);
    assert_eq!(left(), right(), "{item}");
    if paired::enabled() {
        paired::run("perf/texts", item, &mut left, None, Some(&mut right));
    }
}

fn read_input(directory: &Path) -> Vec<u32> {
    let mut files: Vec<_> = fs::read_dir(directory)
        .expect("read perf/texts")
        .map(|entry| entry.expect("directory entry").path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "txt"))
        .collect();
    files.sort();
    files
        .iter()
        .flat_map(|path| {
            fs::read_to_string(path)
                .expect("read UTF-8 benchmark text")
                .chars()
                .map(u32::from)
                .collect::<Vec<_>>()
        })
        .collect()
}

fn main() {
    let mut arguments = env::args_os().skip(1);
    let text_root = arguments.next().expect("HarfBuzz perf/texts directory");
    let filter = arguments.next();
    let wanted = |name: &str| filter.as_ref().is_none_or(|value| value == name);
    let input = read_input(Path::new(&text_root));
    // SAFETY: HarfBuzz returns a static, immutable function table.
    let hb = unsafe { hb_unicode_funcs_get_default() };
    let category = |c| u64::from(unicode::general_category(c) as u8);
    let combining = |c| u64::from(unicode::combining_class(c));
    let script = |c| u64::from(u32::from_be_bytes(unicode::script(c).tag()));
    let mirroring = |c| u64::from(unicode::mirroring(c));
    // SAFETY: Each call uses the initialized immutable table and accepts any u32.
    let hb_category = |c| unsafe { hb_unicode_general_category(hb, c) as u64 };
    let hb_combining = |c| unsafe { hb_unicode_combining_class(hb, c) as u64 };
    let hb_script = |c| unsafe { u64::from(hb_unicode_script(hb, c)) };
    let hb_mirroring = |c| unsafe { u64::from(hb_unicode_mirroring(hb, c)) };
    if wanted("combined") {
        compare(
            &input,
            "combined",
            |c| category(c) + combining(c) + script(c) + mirroring(c),
            |c| hb_category(c) + hb_combining(c) + hb_script(c) + hb_mirroring(c),
        );
    }
    if wanted("category") {
        compare(&input, "category", category, hb_category);
    }
    if wanted("combining") {
        compare(&input, "combining", combining, hb_combining);
    }
    if wanted("script") {
        compare(&input, "script", script, hb_script);
    }
    if wanted("mirroring") {
        compare(&input, "mirroring", mirroring, hb_mirroring);
    }
    eprintln!(
        "compared selected properties over {} codepoints",
        input.len()
    );
}
