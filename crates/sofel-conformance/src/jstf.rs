//! The JSTF queries against HarfBuzz's internal `OT::JSTF` (ADR 0114),
//! from `hb-dump --jstf`.
//!
//! For each face `hb-dump --jstf` writes `face <index>`, `jstf <length>
//! <major> <minor>` and, for a table of version 1.0 that HarfBuzz keeps,
//! the lines that [`sofel_lines`] writes from sofel's queries, then
//! `end`.

use sofel_font::Font;
use sofel_font::read::Tag;
use sofel_font::read::jstf::{JstfModKind, JstfSide};

/// The output of `hb-dump --jstf` for one face.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct HbJstf {
    /// The face index.
    pub index: u32,
    /// The length of the table HarfBuzz keeps (0 when it has none).
    pub length: u32,
    /// The version of the table bytes (0.0 without them).
    pub version: (u16, u16),
    /// The lines after `jstf`.
    pub lines: Vec<String>,
}

impl HbJstf {
    /// Whether HarfBuzz keeps a table of version 1.0, the tables sofel
    /// reads.
    pub fn has_version_1_0(&self) -> bool {
        self.length > 0 && self.version == (1, 0)
    }
}

/// Parses the output of `hb-dump --jstf`.
pub fn parse_jstf(text: &str) -> Result<Vec<HbJstf>, String> {
    let mut faces: Vec<HbJstf> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split(' ').collect();
        match words.as_slice() {
            ["face", i] => faces.push(HbJstf {
                index: i.parse().map_err(|_| format!("bad line: {line}"))?,
                ..HbJstf::default()
            }),
            ["end"] | [""] => {}
            _ => {
                let face = faces
                    .last_mut()
                    .ok_or_else(|| format!("line before any face: {line}"))?;
                if let ["jstf", length, major, minor] = words.as_slice() {
                    let n = |s: &str| s.parse().map_err(|_| format!("bad line: {line}"));
                    face.length = n(length)?;
                    face.version = (
                        major.parse().map_err(|_| format!("bad line: {line}"))?,
                        minor.parse().map_err(|_| format!("bad line: {line}"))?,
                    );
                } else {
                    face.lines.push(line.to_string());
                }
            }
        }
    }
    Ok(faces)
}

fn tag_text(tag: Tag) -> String {
    tag.0.iter().map(|&b| char::from(b)).collect()
}

fn list(values: &[u16]) -> String {
    if values.is_empty() {
        "-".to_string()
    } else {
        values
            .iter()
            .map(u16::to_string)
            .collect::<Vec<_>>()
            .join(",")
    }
}

/// sofel's values in the lines of `hb-dump --jstf` after `jstf`: empty
/// when [`Font::jstf`] is `None`.
pub fn sofel_lines(font: &Font<'_>) -> Vec<String> {
    let Some(jstf) = font.jstf() else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for script in jstf.scripts() {
        let s = tag_text(script);
        out.push(format!("script {s}"));
        let glyphs: String = jstf
            .extender_glyphs(script)
            .iter()
            .map(|g| format!(" {}", g.0))
            .collect();
        out.push(format!("extender {s}{glyphs}"));
        let languages = core::iter::once(None).chain(jstf.languages(script).map(Some));
        for language in languages {
            let l = language.map_or_else(|| "-".to_string(), tag_text);
            let count = jstf.priority_count(script, language);
            out.push(format!("language {s} {l} {count}"));
            for i in 0..count {
                let Some(priority) = jstf.priority(script, language, i) else {
                    continue;
                };
                let mut line = format!("priority {s} {l} {i}");
                for side in [JstfSide::Shrinkage, JstfSide::Extension] {
                    for kind in JstfModKind::ALL {
                        line.push(' ');
                        line.push_str(&list(&priority.lookups(side, kind)));
                    }
                    line.push_str(&format!(" {}", priority.max_lookup_count(side)));
                }
                out.push(line);
            }
        }
    }
    out
}
