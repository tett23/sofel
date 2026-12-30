// Extract both sort/merge blocks from the sources before compiling this check.
#[derive(Copy, Clone, Debug, PartialEq, Eq)]
struct FeatureInfo {
    tag: u32,
    seq: usize,
    max_value: u32,
    default_value: u32,
    flags: u8,
    stage: [usize; 2],
}
mod flags {
    pub const GLOBAL: u8 = 1;
    pub const HAS_FALLBACK: u8 = 2;
}
fn control(mut feature_infos: Vec<FeatureInfo>, is_simple: bool) -> Vec<FeatureInfo> {
        if !is_simple {
            feature_infos
                .sort_by(|a, b| a.tag.cmp(&b.tag).then(a.seq.cmp(&b.seq)));
        }
        let mut merged: Vec<FeatureInfo> = Vec::with_capacity(feature_infos.len());
        for f in &feature_infos {
            match merged.last_mut() {
                Some(j) if j.tag == f.tag => {
                    if f.flags & flags::GLOBAL != 0 {
                        j.flags |= flags::GLOBAL;
                        j.max_value = f.max_value;
                        j.default_value = f.default_value;
                    } else {
                        j.flags &= !flags::GLOBAL;
                        j.max_value = j.max_value.max(f.max_value);
                    }
                    j.flags |= f.flags & flags::HAS_FALLBACK;
                    j.stage[0] = j.stage[0].min(f.stage[0]);
                    j.stage[1] = j.stage[1].min(f.stage[1]);
                }
                _ => merged.push(*f),
            }
        }

    merged
}
fn trial(mut feature_infos: Vec<FeatureInfo>, is_simple: bool) -> Vec<FeatureInfo> {
        if !is_simple {
            feature_infos
                .sort_unstable_by(|a, b| a.tag.cmp(&b.tag).then(a.seq.cmp(&b.seq)));
        }
        feature_infos.dedup_by(|later, earlier| {
            if earlier.tag != later.tag {
                return false;
            }
            if later.flags & flags::GLOBAL != 0 {
                earlier.flags |= flags::GLOBAL;
                earlier.max_value = later.max_value;
                earlier.default_value = later.default_value;
            } else {
                earlier.flags &= !flags::GLOBAL;
                earlier.max_value = earlier.max_value.max(later.max_value);
            }
            earlier.flags |= later.flags & flags::HAS_FALLBACK;
            earlier.stage[0] = earlier.stage[0].min(later.stage[0]);
            earlier.stage[1] = earlier.stage[1].min(later.stage[1]);
            true
        });

    feature_infos
}

fn main() {
    let mut state = 1u64;
    let mut next = || {
        state = state.wrapping_mul(6364136223846793005).wrapping_add(1);
        (state >> 32) as u32
    };
    for i in 0..100_000 {
        let count = (next() % 129) as usize;
        let infos: Vec<_> = (0..count)
            .map(|seq| FeatureInfo {
                tag: next() % 16,
                seq,
                max_value: next() % 8,
                default_value: next() % 8,
                flags: next() as u8,
                stage: [(next() % 12) as usize, (next() % 12) as usize],
            })
            .collect();
        for simple in [false, true] {
            assert_eq!(control(infos.clone(), simple), trial(infos.clone(), simple), "{i} {simple}");
        }
    }
    println!("200000 comparisons passed including non-adjacent tags and mixed global/range order");
}
