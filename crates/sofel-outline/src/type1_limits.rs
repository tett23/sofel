//! The limits of the Type 1 and CID charstring interpreters (sofel ADR 0176).
//! The token limit and the subroutine depth follow FreeType 2.15.0
//! `src/psaux/psintrp.c` (`cf2_interpT2CharString`) (FTL).

use alloc::collections::BTreeMap;
use alloc::rc::Rc;
use alloc::vec::Vec;

use crate::OutlineError;

/// The token limit of one load: FreeType's `instructionLimit`.
const INSTRUCTION_LIMIT: u64 = 20_000_000;

/// The deepest subroutine nesting, with the main charstring at 0:
/// FreeType's `T1_MAX_SUBRS_CALLS`.
pub(crate) const MAX_SUBR_DEPTH: usize = 16;

/// Whether cf2 skips `op` before counting it in its first pass.
fn is_outline(op: u8) -> bool {
    !matches!(op, 1 | 3 | 10 | 11 | 12 | 13 | 14 | 32..=255)
}

/// The tokens of one main charstring, counted as cf2 counts its two passes.
///
/// `first` counts the tokens of the first pass (all but the outline
/// operators) and `second` those of the second pass (all tokens). A
/// charstring that runs `seac` has no second pass.
#[derive(Default)]
pub(crate) struct Tokens {
    first: u64,
    second: u64,
    seac: bool,
}

impl Tokens {
    /// Count the token that starts with `op`.
    pub(crate) fn count(&mut self, op: u8) -> Result<(), OutlineError> {
        self.first = self.first.saturating_add(u64::from(!is_outline(op)));
        self.second = self.second.saturating_add(1);
        if self.first >= INSTRUCTION_LIMIT {
            return Err(OutlineError::InvalidCharString);
        }
        Ok(())
    }

    /// Record that the charstring ran `seac`, which ends cf2's first pass
    /// without a second one.
    pub(crate) fn seac(&mut self) {
        self.seac = true;
    }

    /// Check the weight of both passes at `endchar`.
    pub(crate) fn end(&self) -> Result<(), OutlineError> {
        if !self.seac && self.first.saturating_add(self.second) >= INSTRUCTION_LIMIT {
            return Err(OutlineError::InvalidCharString);
        }
        Ok(())
    }
}

#[cfg(test)]
std::thread_local! {
    pub(crate) static SUBR_DECRYPTS: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// The subroutines decrypted during one load, each decrypted at most once.
pub(crate) struct Subrs<'a> {
    decrypt: &'a dyn Fn(usize) -> Option<Vec<u8>>,
    programs: BTreeMap<usize, Rc<[u8]>>,
}

impl<'a> Subrs<'a> {
    pub(crate) fn new(decrypt: &'a dyn Fn(usize) -> Option<Vec<u8>>) -> Self {
        Self {
            decrypt,
            programs: BTreeMap::new(),
        }
    }

    /// The decrypted subroutine at `index`.
    pub(crate) fn get(&mut self, index: usize) -> Result<Rc<[u8]>, OutlineError> {
        if let Some(program) = self.programs.get(&index) {
            return Ok(Rc::clone(program));
        }
        #[cfg(test)]
        SUBR_DECRYPTS.with(|count| count.set(count.get().saturating_add(1)));
        let program: Rc<[u8]> = (self.decrypt)(index)
            .ok_or(OutlineError::InvalidCharString)?
            .into();
        self.programs.insert(index, Rc::clone(&program));
        Ok(program)
    }
}

#[cfg(test)]
#[path = "../../sofel-type1/tests/support/type1_limits.rs"]
#[allow(clippy::arithmetic_side_effects, clippy::cast_possible_truncation)]
mod fixture;

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::vec;
    use std::vec::Vec;

    use sofel_font::{CidFace, Type1Face, Type1Source};
    use sofel_geom::{Fixed, FnPen, div_fix};

    use super::{SUBR_DECRYPTS, fixture};
    use crate::{
        HintProperties, HintTarget, OutlineError, Scale, draw_cid, draw_cid_native, draw_type1,
        draw_type1_native, draw_type1_native_with_properties,
    };

    const ACUTE: [u8; 16] = [
        169, 248, 136, 13, 159, 247, 42, 21, 179, 139, 5, 119, 169, 5, 9, 14,
    ];

    fn scaled() -> Scale {
        let factor = Fixed(div_fix(1024, 1000));
        Scale::Scaled {
            x: factor,
            y: factor,
        }
    }

    fn type1(face: &Type1Face<'_>, glyph: usize) -> Result<(), OutlineError> {
        draw_type1(face, glyph, Scale::Unscaled, &mut FnPen(|_| {})).map(|_| ())
    }

    fn native(face: &Type1Face<'_>, glyph: usize) -> Result<(), OutlineError> {
        draw_type1_native(
            face,
            glyph,
            scaled(),
            HintTarget::Normal,
            &mut FnPen(|_| {}),
        )
        .map(|_| ())
    }

    fn cid(bytes: &[u8]) -> Result<(), OutlineError> {
        let face = CidFace::parse(bytes, bytes.len()).unwrap();
        let unhinted = draw_cid(&face, 0, Scale::Unscaled, &mut FnPen(|_| {})).map(|_| ());
        let hinted =
            draw_cid_native(&face, 0, scaled(), HintTarget::Normal, &mut FnPen(|_| {})).map(|_| ());
        assert_eq!(unhinted, hinted);
        unhinted
    }

    #[test]
    fn adr0176_i1_instruction_limit() {
        let glyphs = vec![
            ("A", fixture::glyph(9_999_999, 1)),
            ("acute", ACUTE.to_vec()),
            ("plain", fixture::glyph(10_000_000, 0)),
            ("outline_below", fixture::glyph(9_000_000, 1_999_999)),
            ("outline_at", fixture::glyph(9_000_000, 2_000_000)),
            ("seac_below", fixture::seac_glyph(19_999_999)),
            ("seac_at", fixture::seac_glyph(20_000_000)),
        ];
        let pfa = fixture::pfa(-1, &fixture::weight_subrs(), &glyphs);
        let source = Type1Source::parse_pfa(&pfa, pfa.len()).unwrap();
        let face = Type1Face::new(&source).unwrap();
        let err = Err(OutlineError::InvalidCharString);
        // Weight 19,999,999 and 20,000,000.
        assert_eq!(type1(&face, 1), Ok(()));
        assert_eq!(native(&face, 1), Ok(()));
        assert_eq!(type1(&face, 3), err);
        assert_eq!(native(&face, 3), err);
        // The outline operators bring the weight to the limit.
        assert_eq!(type1(&face, 4), Ok(()));
        assert_eq!(type1(&face, 5), err);
        // The weight before `seac`, with both components at 19,999,999.
        assert_eq!(type1(&face, 6), Ok(()));
        assert_eq!(type1(&face, 7), err);
        // A component at the limit.
        let glyphs = vec![
            ("A", fixture::glyph(9_999_999, 1)),
            ("acute", fixture::glyph(10_000_000, 0)),
            ("seac", fixture::seac_glyph(9)),
        ];
        let pfa = fixture::pfa(-1, &fixture::weight_subrs(), &glyphs);
        let source = Type1Source::parse_pfa(&pfa, pfa.len()).unwrap();
        let face = Type1Face::new(&source).unwrap();
        assert_eq!(type1(&face, 3), err);
        // CID-keyed.
        let subrs = fixture::weight_subrs();
        assert_eq!(
            cid(&fixture::cid(&subrs, &fixture::glyph(9_999_999, 1))),
            Ok(())
        );
        assert_eq!(
            cid(&fixture::cid(&subrs, &fixture::glyph(10_000_000, 0))),
            err
        );
    }

    #[test]
    fn adr0176_i2_subroutine_depth() {
        let err = Err(OutlineError::InvalidCharString);
        for (levels, want) in [(16, Ok(())), (17, err)] {
            let (subrs, main) = fixture::chain(levels);
            let pfa = fixture::pfa(-1, &subrs, &[("A", main.clone())]);
            let source = Type1Source::parse_pfa(&pfa, pfa.len()).unwrap();
            let face = Type1Face::new(&source).unwrap();
            assert_eq!(type1(&face, 1), want, "Type 1 depth {levels}");
            assert_eq!(native(&face, 1), want, "Type 1 depth {levels}");
            assert_eq!(
                cid(&fixture::cid(&subrs, &main)),
                want,
                "CID depth {levels}"
            );
        }
        // A `seac` component counts its depth from 0.
        for (levels, want) in [(16, Ok(())), (17, err)] {
            let (subrs, main) = fixture::chain(levels);
            let glyphs = vec![
                ("A", main),
                ("acute", ACUTE.to_vec()),
                ("seac", fixture::seac_glyph(9)),
            ];
            let pfa = fixture::pfa(-1, &subrs, &glyphs);
            let source = Type1Source::parse_pfa(&pfa, pfa.len()).unwrap();
            let face = Type1Face::new(&source).unwrap();
            assert_eq!(type1(&face, 3), want, "seac depth {levels}");
            assert_eq!(native(&face, 3), want, "seac depth {levels}");
        }
    }

    #[test]
    fn adr0176_i3_subroutine_decoded_once() {
        let mut caller = [139u8, 10].repeat(1000);
        caller.push(11);
        let subrs: Vec<Vec<u8>> = vec![vec![11], caller];
        let mut main = fixture::HSBW.to_vec();
        main.extend([140u8, 10].repeat(100));
        main.extend([239, 239, 21, 239, 139, 5, 139, 239, 5, 9, 14]);
        let pfa = fixture::pfa(4, &subrs, &[("A", main)]);
        let source = Type1Source::parse_pfa(&pfa, pfa.len()).unwrap();
        let face = Type1Face::new(&source).unwrap();
        let mut darkening = HintProperties::default();
        darkening.type1.no_stem_darkening = false;
        let loads: [&dyn Fn() -> Result<(), OutlineError>; 3] =
            [&|| type1(&face, 1), &|| native(&face, 1), &|| {
                draw_type1_native_with_properties(
                    &face,
                    1,
                    scaled(),
                    HintTarget::Normal,
                    &darkening,
                    &mut FnPen(|_| {}),
                )
                .map(|_| ())
            }];
        for (index, load) in loads.iter().enumerate() {
            SUBR_DECRYPTS.with(|count| count.set(0));
            assert_eq!(load(), Ok(()), "load {index}");
            // Subroutine 0 runs 100,000 times; each subroutine is decrypted once.
            SUBR_DECRYPTS.with(|count| assert_eq!(count.get(), 2, "load {index}"));
        }
    }
}
