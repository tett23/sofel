#[allow(dead_code)]
mod paired;

use sofel_font::Font;
use sofel_subset::{Flags, Input, Plan, Prepared, SetKind};
use std::{env, fs, hint::black_box};

fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x100_0000_01b3)
    })
}

fn main() {
    let mut args = env::args().skip(1);
    let font_path = args.next().expect("font path");
    let blob = fs::read(&font_path).expect("font bytes");
    let font = Font::new(&blob, 0).expect("font");
    let count: usize = args
        .next()
        .expect("character count")
        .parse()
        .expect("number");
    let retain = args.next().expect("retain or compact");
    let output = args.next().expect("output path");
    let flags = match retain.as_str() {
        "retain" => Flags::RETAIN_GIDS,
        "compact" => Flags::DEFAULT,
        _ => panic!("expected retain or compact"),
    };
    let chars: Vec<_> = (0..=0x10ffff)
        .filter(|&c| font.nominal_glyph(c).is_some())
        .take(count)
        .collect();
    let prepared = Prepared::new(&font);
    let subset = || {
        let input = Input::new()
            .map_set(SetKind::Unicodes, |set| {
                for &c in &chars {
                    set.add(c);
                }
            })
            .with_flags(flags);
        Plan::with_prepared(&font, &prepared, &input)
            .and_then(|plan| plan.execute(&font))
            .expect("subset bytes")
    };
    let bytes = subset();
    fs::write(output, &bytes).expect("write exact output for comparison");
    let name = font_path.rsplit('/').next().expect("font name");
    let item = format!("{} characters {retain}", chars.len());
    if paired::enabled() {
        paired::run(
            name,
            &format!("subset API {item}"),
            &mut || black_box(subset()).len() as u64,
            None,
            None,
        );
        paired::run(
            name,
            &format!("FNV only {item}"),
            &mut || fnv(black_box(&bytes)),
            None,
            None,
        );
    }
}
