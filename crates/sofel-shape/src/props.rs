//! Segment properties (ADR 0020, 区間の性質): the direction, script and
//! language of a run of text, as given and as guessed
//! (`hb_segment_properties_t`, `hb_buffer_guess_segment_properties`).
//!
//! Ported from HarfBuzz 15.1.0 `src/hb-buffer.cc` and `src/hb-common.cc`
//! (`hb_script_get_horizontal_direction`), MIT; see
//! THIRD_PARTY_NOTICES.md.

use sofel_unicode::Script;

use crate::buffer::UnicodeBuffer;
use crate::direction::Direction;
use crate::language::Language;

/// The properties of a run of text as the caller knows them; `None`
/// fields are guessed by [`SegmentProperties::guess`].
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub struct SegmentProperties {
    /// The direction.
    pub direction: Option<Direction>,
    /// The script.
    pub script: Option<Script>,
    /// The language.
    pub language: Option<Language>,
}

/// The properties a plan is made for: a direction always, a script and
/// a language when known.
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub struct ResolvedProperties {
    /// The direction.
    pub direction: Direction,
    /// The script; `None` is HarfBuzz's `HB_SCRIPT_INVALID`.
    pub script: Option<Script>,
    /// The language; `None` is HarfBuzz's `HB_LANGUAGE_INVALID`.
    pub language: Option<Language>,
}

#[inline(always)]
fn guess_script_cp(cp: u32) -> Script {
    const LATN: Script = Script::from_raw_tag(*b"Latn");
    const HANI: Script = Script::from_raw_tag(*b"Hani");
    const HIRA: Script = Script::from_raw_tag(*b"Hira");
    const KANA: Script = Script::from_raw_tag(*b"Kana");
    const HANG: Script = Script::from_raw_tag(*b"Hang");
    if cp < 0x80 {
        if (cp | 0x20).wrapping_sub(u32::from(b'a')) < 26 {
            LATN
        } else {
            Script::COMMON
        }
    } else if cp < 0x3040 {
        sofel_unicode::script(cp)
    } else if (0x4E00..=0x9FFF).contains(&cp) {
        HANI
    } else if (0x3041..=0x3096).contains(&cp) {
        HIRA
    } else if (0x30A1..=0x30FA).contains(&cp) {
        KANA
    } else if (0xAC00..=0xD7A3).contains(&cp) {
        HANG
    } else {
        sofel_unicode::script(cp)
    }
}

impl SegmentProperties {
    /// Fills in what is missing as `hb_buffer_guess_segment_properties`
    /// does, without reading the process locale: the script from the
    /// first character whose script is not Common, Inherited or
    /// Unknown; the direction from the script
    /// ([`script_horizontal_direction`], left to right when that gives
    /// none); the language from `default_language` (HarfBuzz reads the
    /// locale, `hb_language_get_default`; ADR 0020 leaves that to the
    /// caller). Fields already set are kept.
    pub fn guess(
        self,
        buffer: &UnicodeBuffer,
        default_language: Option<Language>,
    ) -> ResolvedProperties {
        let script = self.script.or_else(|| {
            let cps = buffer
                .buf
                .soa
                .codepoints
                .get(..buffer.buf.len)
                .unwrap_or_default();
            cps.iter()
                .map(|&cp| guess_script_cp(cp))
                .find(|&s| s != Script::COMMON && s != Script::INHERITED && s != Script::UNKNOWN)
        });
        let direction = self
            .direction
            .unwrap_or_else(|| script_horizontal_direction(script).unwrap_or(Direction::Ltr));
        ResolvedProperties {
            direction,
            script,
            language: self.language.or(default_language),
        }
    }
}

#[inline(always)]
const fn tag_u32(bytes: &[u8; 4]) -> u32 {
    u32::from_be_bytes(*bytes)
}

/// The direction of a script set horizontally
/// (`hb_script_get_horizontal_direction`): right to left for the
/// right-to-left scripts, `None` for Old Hungarian, Old Italic, Runic and
/// Tifinagh, which are written both ways, and left to right for every
/// other script, unknown ones and `None` (`HB_SCRIPT_INVALID`) included.
#[inline]
pub fn script_horizontal_direction(script: Option<Script>) -> Option<Direction> {
    const LATN: u32 = tag_u32(b"Latn");
    const ZYYY: u32 = tag_u32(b"Zyyy");
    const ZINH: u32 = tag_u32(b"Zinh");
    const HANI: u32 = tag_u32(b"Hani");
    const HIRA: u32 = tag_u32(b"Hira");
    const KANA: u32 = tag_u32(b"Kana");
    const HANG: u32 = tag_u32(b"Hang");
    const DEVA: u32 = tag_u32(b"Deva");
    const CYRL: u32 = tag_u32(b"Cyrl");
    const GREK: u32 = tag_u32(b"Grek");

    const ARAB: u32 = tag_u32(b"Arab");
    const HEBR: u32 = tag_u32(b"Hebr");
    const SYRC: u32 = tag_u32(b"Syrc");
    const THAA: u32 = tag_u32(b"Thaa");
    const CPRT: u32 = tag_u32(b"Cprt");
    const KHAR: u32 = tag_u32(b"Khar");
    const PHNX: u32 = tag_u32(b"Phnx");
    const NKOO: u32 = tag_u32(b"Nkoo");
    const LYDI: u32 = tag_u32(b"Lydi");
    const AVST: u32 = tag_u32(b"Avst");
    const ARMI: u32 = tag_u32(b"Armi");
    const PHLI: u32 = tag_u32(b"Phli");
    const PRTI: u32 = tag_u32(b"Prti");
    const SARB: u32 = tag_u32(b"Sarb");
    const ORKH: u32 = tag_u32(b"Orkh");
    const SAMR: u32 = tag_u32(b"Samr");
    const MAND: u32 = tag_u32(b"Mand");
    const MERC: u32 = tag_u32(b"Merc");
    const MERO: u32 = tag_u32(b"Mero");
    const MANI: u32 = tag_u32(b"Mani");
    const MEND: u32 = tag_u32(b"Mend");
    const NBAT: u32 = tag_u32(b"Nbat");
    const NARB: u32 = tag_u32(b"Narb");
    const PALM: u32 = tag_u32(b"Palm");
    const PHLP: u32 = tag_u32(b"Phlp");
    const HATR: u32 = tag_u32(b"Hatr");
    const ADLM: u32 = tag_u32(b"Adlm");
    const ROHG: u32 = tag_u32(b"Rohg");
    const SOGO: u32 = tag_u32(b"Sogo");
    const SOGD: u32 = tag_u32(b"Sogd");
    const ELYM: u32 = tag_u32(b"Elym");
    const CHRS: u32 = tag_u32(b"Chrs");
    const YEZI: u32 = tag_u32(b"Yezi");
    const OUGR: u32 = tag_u32(b"Ougr");
    const GARA: u32 = tag_u32(b"Gara");
    const SIDT: u32 = tag_u32(b"Sidt");

    const HUNG: u32 = tag_u32(b"Hung");
    const ITAL: u32 = tag_u32(b"Ital");
    const RUNR: u32 = tag_u32(b"Runr");
    const TFNG: u32 = tag_u32(b"Tfng");

    let Some(script) = script else {
        return Some(Direction::Ltr);
    };
    let tag = tag_u32(&script.tag());
    if matches!(
        tag,
        LATN | ZYYY | ZINH | HANI | HIRA | KANA | HANG | DEVA | CYRL | GREK
    ) {
        return Some(Direction::Ltr);
    }
    match tag {
        ARAB | HEBR | SYRC | THAA | CPRT | KHAR | PHNX | NKOO | LYDI | AVST | ARMI | PHLI
        | PRTI | SARB | ORKH | SAMR | MAND | MERC | MERO | MANI | MEND | NBAT | NARB | PALM
        | PHLP | HATR | ADLM | ROHG | SOGO | SOGD | ELYM | CHRS | YEZI | OUGR | GARA | SIDT => {
            Some(Direction::Rtl)
        }
        HUNG | ITAL | RUNR | TFNG => None,
        _ => Some(Direction::Ltr),
    }
}

#[cfg(test)]
mod tests {
    use super::guess_script_cp;
    use sofel_unicode::{GeneralCategory, Script};

    #[test]
    fn adr0458_i2_fast_script_and_category_ranges_match_ucd() {
        for cp in 0x00..=0x7Fu32 {
            assert_eq!(guess_script_cp(cp), sofel_unicode::script(cp), "cp={cp:#x}");
        }
        for (range, expected_script) in [
            (0x3041..=0x3096, Script::from_raw_tag(*b"Hira")),
            (0x30A1..=0x30FA, Script::from_raw_tag(*b"Kana")),
            (0x4E00..=0x9FFF, Script::from_raw_tag(*b"Hani")),
            (0xAC00..=0xD7A3, Script::from_raw_tag(*b"Hang")),
        ] {
            for cp in range {
                assert_eq!(
                    sofel_unicode::script(cp),
                    expected_script,
                    "script cp={cp:#x}"
                );
                assert_eq!(
                    sofel_unicode::general_category(cp),
                    GeneralCategory::OtherLetter,
                    "gc cp={cp:#x}"
                );
                assert!(!crate::unicode::is_default_ignorable(cp), "di cp={cp:#x}");
            }
        }
    }
}
