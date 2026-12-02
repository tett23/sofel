//! Inputs shared by the root ADR 0107 tests of `sofel-container` and of
//! `sofel-cli`'s former `unpack`: the reference fonts in every wrapper,
//! their truncations and corruptions, and the fuzzing seeds. It uses no
//! crate, so that every test that includes it can build the same inputs.

use std::path::Path;

/// The CRC-32 of gzip (reflected polynomial 0xEDB88320).
pub fn crc32(data: &[u8]) -> u32 {
    !data.iter().fold(!0u32, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |c, _| {
            if c & 1 == 1 {
                (c >> 1) ^ 0xedb8_8320
            } else {
                c >> 1
            }
        })
    })
}

/// A gzip member that stores `data` in uncompressed deflate blocks.
pub fn gzip_stored(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x1f, 0x8b, 8, 0, 0, 0, 0, 0, 0, 0xff];
    let mut chunks = data.chunks(0xffff).peekable();
    if chunks.peek().is_none() {
        out.extend_from_slice(&[1, 0, 0, 0xff, 0xff]);
    }
    while let Some(chunk) = chunks.next() {
        let len = u16::try_from(chunk.len()).unwrap();
        out.push(u8::from(chunks.peek().is_none()));
        out.extend_from_slice(&len.to_le_bytes());
        out.extend_from_slice(&(!len).to_le_bytes());
        out.extend_from_slice(chunk);
    }
    out.extend_from_slice(&crc32(data).to_le_bytes());
    out.extend_from_slice(&u32::try_from(data.len()).unwrap().to_le_bytes());
    out
}

/// The unwrapped reference fonts: a BDF and an sfnt.
pub fn reference_fonts(repo: &Path) -> Vec<(&'static str, Vec<u8>)> {
    let read = |path: &str| std::fs::read(repo.join(path)).unwrap();
    vec![
        (
            "mono.bdf",
            read("crates/sofel-bitmapfont/tests/data/mono.bdf"),
        ),
        (
            "stat.ttf",
            read("crates/sofel-subset/tests/data/adr0061-stat-all-hb15.ttf"),
        ),
    ]
}

/// Each reference font in each wrapper, with the font it unwraps to.
/// WOFF2 rebuilds the sfnt, so its bytes are not the original's (`None`).
pub fn wrapped_fonts(repo: &Path) -> Vec<(String, Vec<u8>, Option<Vec<u8>>)> {
    let fonts = reference_fonts(repo);
    let font = |name: &str| fonts.iter().find(|(n, _)| *n == name).unwrap().1.clone();
    let data = |name: &str| {
        std::fs::read(repo.join("crates/sofel-container/tests/data").join(name)).unwrap()
    };
    let stat = font("stat.ttf");
    // `sofel_woff::encode` of stat.ttf.
    let woff = data("stat.woff");
    let woff2 = data("stat.woff2");
    vec![
        (
            "mono.bdf.gz".into(),
            data("mono.bdf.gz"),
            Some(font("mono.bdf")),
        ),
        (
            "mono.bdf.Z".into(),
            data("mono.bdf.Z"),
            Some(font("mono.bdf")),
        ),
        (
            "mono.bdf.bz2".into(),
            data("mono.bdf.bz2"),
            Some(font("mono.bdf")),
        ),
        ("stat.ttf.Z".into(), data("stat.ttf.Z"), Some(stat.clone())),
        (
            "stat.ttf.stored.gz".into(),
            gzip_stored(&stat),
            Some(stat.clone()),
        ),
        ("stat.woff".into(), woff.clone(), Some(stat.clone())),
        ("stat.woff2".into(), woff2.clone(), None),
        ("stat.woff.stored.gz".into(), gzip_stored(&woff), Some(stat)),
        ("stat.woff2.stored.gz".into(), gzip_stored(&woff2), None),
    ]
}

/// Every input of the I4 comparison, by a stable name.
pub fn i4_inputs(repo: &Path) -> Vec<(String, Vec<u8>)> {
    let mut inputs: Vec<(String, Vec<u8>)> = [
        ("empty", &b""[..]),
        ("x1f", &[0x1f][..]),
        ("gzip-magic", &[0x1f, 0x8b][..]),
        ("lzw-magic", &[0x1f, 0x9d][..]),
        ("bzip2-magic", &b"BZh"[..]),
        ("woff-magic", &b"wOFF"[..]),
        ("woff2-magic", &b"wOF2"[..]),
    ]
    .into_iter()
    .map(|(name, bytes)| (name.to_string(), bytes.to_vec()))
    .collect();
    inputs.extend(
        reference_fonts(repo)
            .into_iter()
            .map(|(name, bytes)| (name.to_string(), bytes)),
    );
    for (name, wrapped, _) in wrapped_fonts(repo) {
        for end in 0..wrapped.len() {
            inputs.push((format!("{name}/prefix/{end}"), wrapped[..end].to_vec()));
        }
        for at in 0..wrapped.len() {
            let mut broken = wrapped.clone();
            broken[at] ^= 0xff;
            inputs.push((format!("{name}/flip/{at}"), broken));
        }
        inputs.push((name, wrapped));
    }
    // Valid compression around a broken WOFF or WOFF2.
    for name in ["stat.woff", "stat.woff2"] {
        let web = std::fs::read(repo.join("crates/sofel-container/tests/data").join(name)).unwrap();
        for end in [4, 12, web.len() / 2, web.len() - 1] {
            inputs.push((
                format!("{name}/prefix/{end}.stored.gz"),
                gzip_stored(&web[..end]),
            ));
        }
    }
    let mut seeds = Vec::new();
    for dir in std::fs::read_dir(repo.join("fuzz/corpus")).unwrap() {
        for file in std::fs::read_dir(dir.unwrap().path()).unwrap() {
            seeds.push(file.unwrap().path());
        }
    }
    seeds.sort();
    for path in seeds {
        let name = path.strip_prefix(repo).unwrap().display().to_string();
        inputs.push((name, std::fs::read(path).unwrap()));
    }
    inputs
}

/// 64-bit FNV-1a, to keep the expected outputs short.
pub fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash, &byte| {
        (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

/// One line of the expected file for an unwrap result.
pub fn line(name: &str, result: Result<Vec<u8>, (usize, &str)>) -> String {
    match result {
        Ok(bytes) => format!("{name}\tok\t{}\t{:016x}", bytes.len(), fnv1a(&bytes)),
        Err((offset, reason)) => format!("{name}\terr\t{offset}\t{reason}"),
    }
}
