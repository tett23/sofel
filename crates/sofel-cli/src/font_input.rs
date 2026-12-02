//! Decode file wrappers before sfnt face selection (ADR 0065, ADR 0107).
use sofel_read::{Diagnostic, Kind, validate};

// FreeType exposes at most a signed 31-bit stream for gzip input
// (ftgzip.c). Callers of the individual decoders can set a smaller limit.
const MAX_FONT_BYTES: usize = 0x7fff_ffff;

fn diagnostic(offset: usize, reason: &'static str) -> Diagnostic {
    let kind = Kind::InvalidFontContainer { reason };
    Diagnostic {
        table: validate::DIRECTORY,
        offset: u32::try_from(offset).unwrap_or(u32::MAX),
        severity: kind.severity(),
        kind,
    }
}

/// Unwraps the outer container with `sofel-container` (ADR 0107), at the
/// size limit FreeType allows, and reports failures as diagnostics.
pub(crate) fn unpack(data: Vec<u8>) -> Result<Vec<u8>, Diagnostic> {
    sofel_container::unwrap(&data, MAX_FONT_BYTES).map_err(|e| diagnostic(e.offset, e.reason))
}

#[cfg(test)]
#[path = "../../sofel-container/tests/support/inputs.rs"]
#[allow(
    dead_code,
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    clippy::unwrap_used
)]
mod adr0107_inputs;

#[cfg(test)]
mod tests {
    use super::*;
    // bzip2 -1 encodes this 100,016-byte sequence in two blocks.
    const TWO_BLOCKS: &[u8] = &[
        66, 90, 104, 49, 49, 65, 89, 38, 83, 89, 244, 63, 36, 43, 0, 12, 52, 64, 0, 127, 255, 176,
        0, 184, 10, 96, 0, 154, 20, 192, 1, 52, 10, 85, 0, 0, 124, 37, 5, 230, 49, 40, 44, 162, 80,
        89, 196, 160, 180, 137, 65, 107, 18, 130, 218, 37, 5, 188, 74, 11, 136, 148, 23, 49, 40,
        46, 162, 80, 93, 196, 160, 188, 137, 65, 118, 37, 5, 232, 148, 23, 194, 80, 95, 152, 160,
        172, 147, 41, 172, 147, 45, 173, 118, 0, 0, 6, 160, 0, 63, 255, 208, 0, 16, 85, 34, 105,
        147, 38, 2, 152, 0, 38, 156, 73, 55, 138, 61, 85, 103, 203, 176, 253, 150, 116, 220, 114,
        58, 46, 228, 138, 112, 161, 33, 156, 74, 37, 118,
    ];

    #[test]
    fn adr0065_i1_bzip2_decodes_multiple_blocks() {
        let expected: Vec<_> = (0u8..16).cycle().take(100_016).collect();
        assert_eq!(unpack(TWO_BLOCKS.to_vec()), Ok(expected));
    }

    #[test]
    fn adr0065_i2_bzip2_rejects_truncation_and_checksum_damage() {
        for end in [3, 4, 12, TWO_BLOCKS.len() - 1] {
            assert!(unpack(TWO_BLOCKS.iter().take(end).copied().collect()).is_err());
        }
        let mut broken = TWO_BLOCKS.to_vec();
        if let Some(crc) = broken.get_mut(10) {
            *crc ^= 1;
        }
        assert!(unpack(broken).is_err());
    }

    #[test]
    fn adr0065_i1_unix_compress_expands_dictionary_references() {
        let encoded = vec![0x1f, 0x9d, 0x90, 0x41, 0x84, 0x04, 0x1c, 0x08];
        assert_eq!(unpack(encoded).as_deref(), Ok(b"ABABABA".as_slice()));
    }

    use super::adr0107_inputs as inputs;

    /// Root ADR 0107 I4: the reference the replacement must reproduce,
    /// written by `unpack` with `SOFEL_UPDATE_FIXTURE=1` before it was
    /// replaced by `sofel-container`.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn adr0107_i4_unpack_reference_matches_fixture() {
        let repo = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let fixture = repo.join("crates/sofel-container/tests/data/adr0107-i4-expected.txt");
        let actual = inputs::i4_inputs(&repo)
            .into_iter()
            .map(|(name, bytes)| {
                let result = unpack(bytes).map_err(|d| match d.kind {
                    Kind::InvalidFontContainer { reason } => {
                        (usize::try_from(d.offset).unwrap(), reason)
                    }
                    _ => unreachable!("unpack reports container errors only"),
                });
                inputs::line(&name, result)
            })
            .collect::<Vec<_>>()
            .join("\n")
            + "\n";
        if std::env::var_os("SOFEL_UPDATE_FIXTURE").is_some() {
            std::fs::write(&fixture, &actual).unwrap();
        }
        assert_eq!(std::fs::read_to_string(&fixture).unwrap(), actual);
    }
}
