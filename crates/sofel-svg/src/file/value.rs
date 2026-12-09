//! Attribute values of `sofel_svg::file` in `f64`: numbers, lengths,
//! number lists, transforms and colors (root ADR 0200).
use crate::transform::number_len;
use sofel_geom::{sin_cos_f64, tan_f64};

/// An SVG matrix `[a, b, c, d, e, f]`.
pub(crate) type Matrix = [f64; 6];

pub(crate) const IDENTITY: Matrix = [1.0, 0.0, 0.0, 1.0, 0.0, 0.0];

/// XML white space.
pub(crate) fn trim_start(s: &str) -> &str {
    s.trim_start_matches([' ', '\t', '\r', '\n'])
}

pub(crate) fn trim(s: &str) -> &str {
    s.trim_matches([' ', '\t', '\r', '\n'])
}

/// `comma-wsp?`: white space with at most one comma.
fn separator(s: &str) -> &str {
    let s = trim_start(s);
    s.strip_prefix(',').map_or(s, trim_start)
}

/// Reads one finite number from the start of `input` and advances it.
pub(crate) fn take_number(input: &mut &str) -> Option<f64> {
    let len = number_len(input)?;
    let (text, rest) = input.split_at_checked(len)?;
    let value = text.parse::<f64>().ok().filter(|v| v.is_finite())?;
    *input = rest;
    Some(value)
}

/// A whole value that is one unitless number.
pub(crate) fn number(value: &str) -> Option<f64> {
    let mut rest = trim(value);
    let n = take_number(&mut rest)?;
    rest.is_empty().then_some(n)
}

/// A number or a percentage, as written.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Coordinate {
    Number(f64),
    Percent(f64),
}

pub(crate) fn coordinate(value: &str) -> Option<Coordinate> {
    let mut rest = trim(value);
    let n = take_number(&mut rest)?;
    match rest {
        "" => Some(Coordinate::Number(n)),
        "%" => Some(Coordinate::Percent(n)),
        _ => None,
    }
}

/// Numbers separated by white space or one comma.
pub(crate) fn number_list(value: &str) -> Option<alloc::vec::Vec<f64>> {
    let mut rest = trim(value);
    let mut out = alloc::vec::Vec::new();
    while !rest.is_empty() {
        out.push(take_number(&mut rest)?);
        let next = separator(rest);
        // A trailing comma is not part of the list grammar.
        if next.is_empty() && !trim_start(rest).is_empty() {
            return None;
        }
        if next.len() == rest.len() && !next.is_empty() {
            // Two numbers need a separator unless a sign or a dot starts
            // the next one.
            if !next.starts_with(['-', '+', '.']) {
                return None;
            }
        }
        rest = next;
    }
    Some(out)
}

pub(crate) fn compose(parent: Matrix, local: Matrix) -> Matrix {
    let [a, b, c, d, e, f] = parent;
    let [g, h, i, j, k, l] = local;
    [
        a * g + c * h,
        b * g + d * h,
        a * i + c * j,
        b * i + d * j,
        a * k + c * l + e,
        b * k + d * l + f,
    ]
}

pub(crate) fn translate(x: f64, y: f64) -> Matrix {
    [1.0, 0.0, 0.0, 1.0, x, y]
}

fn rotate(degrees: f64, x: f64, y: f64) -> Matrix {
    let angle = degrees % 360.0;
    let (sin, cos) = match angle {
        0.0 => (0.0, 1.0),
        90.0 | -270.0 => (1.0, 0.0),
        180.0 | -180.0 => (0.0, -1.0),
        270.0 | -90.0 => (-1.0, 0.0),
        _ => sin_cos_f64(angle.to_radians()),
    };
    [
        cos,
        sin,
        -sin,
        cos,
        x - cos * x + sin * y,
        y - sin * x - cos * y,
    ]
}

fn operation(name: &str, args: &str) -> Option<Matrix> {
    let mut values = [0.0; 6];
    let mut filled = 0usize;
    let mut args = trim_start(args);
    while !args.is_empty() {
        *values.get_mut(filled)? = take_number(&mut args)?;
        filled = filled.checked_add(1)?;
        let next = separator(args);
        if next.is_empty() && trim_start(args).starts_with(',') {
            return None;
        }
        args = next;
    }
    match (name, values.get(..filled)?) {
        ("matrix", &[a, b, c, d, e, f]) => Some([a, b, c, d, e, f]),
        ("translate", &[x]) => Some(translate(x, 0.0)),
        ("translate", &[x, y]) => Some(translate(x, y)),
        ("scale", &[x]) => Some([x, 0., 0., x, 0., 0.]),
        ("scale", &[x, y]) => Some([x, 0., 0., y, 0., 0.]),
        ("rotate", &[a]) => Some(rotate(a, 0., 0.)),
        ("rotate", &[a, x, y]) => Some(rotate(a, x, y)),
        ("skewX", &[a]) => Some([1., 0., tan_f64((a % 180.).to_radians()), 1., 0., 0.]),
        ("skewY", &[a]) => Some([1., tan_f64((a % 180.).to_radians()), 0., 1., 0., 0.]),
        _ => None,
    }
}

/// A transform list; `None` for a value outside the grammar or a
/// matrix that is not finite.
pub(crate) fn transform(value: &str) -> Option<Matrix> {
    let mut text = trim(value);
    let mut result = IDENTITY;
    while !text.is_empty() {
        let (name, args) = text.split_once('(')?;
        let (args, rest) = args.split_once(')')?;
        result = compose(result, operation(name.trim_end(), args)?);
        if !result.iter().all(|v| v.is_finite()) {
            return None;
        }
        text = separator(rest);
    }
    Some(result)
}

/// `v` in 0..=255, rounded half away from zero.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)] // 0 ≤ v ≤ 255.
fn round_channel(v: f64) -> u8 {
    let whole = v as u8;
    if v - f64::from(whole) >= 0.5 {
        whole.saturating_add(1)
    } else {
        whole
    }
}

fn rgb_function(inner: &str) -> Option<[u8; 3]> {
    let parts: alloc::vec::Vec<&str> = inner.split(',').map(trim).collect();
    let &[r, g, b] = parts.as_slice() else {
        return None;
    };
    let percent = |p: &str| {
        let n = number(p.strip_suffix('%')?)?;
        (0.0..=100.0)
            .contains(&n)
            .then(|| round_channel(n * 255.0 / 100.0))
    };
    let integer = |p: &str| {
        let digits = p.strip_prefix('+').unwrap_or(p);
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse::<u8>().ok()
    };
    if [r, g, b].iter().all(|p| p.ends_with('%')) {
        Some([percent(r)?, percent(g)?, percent(b)?])
    } else {
        Some([integer(r)?, integer(g)?, integer(b)?])
    }
}

fn hex(digits: &str) -> Option<[u8; 3]> {
    let value = |d: &str| u8::from_str_radix(d, 16).ok();
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    match digits.len() {
        // Each digit of #rgb is repeated.
        3 => {
            let [r, g, b] = [digits.get(0..1)?, digits.get(1..2)?, digits.get(2..3)?];
            Some([value(r)?, value(g)?, value(b)?].map(|d| d.saturating_mul(17)))
        }
        6 => Some([
            value(digits.get(0..2)?)?,
            value(digits.get(2..4)?)?,
            value(digits.get(4..6)?)?,
        ]),
        _ => None,
    }
}

/// An SVG 1.1 `<color>`.
pub(crate) fn color(value: &str) -> Option<[u8; 3]> {
    let value = trim(value);
    if let Some(digits) = value.strip_prefix('#') {
        return hex(digits);
    }
    if let Some(inner) = value.strip_prefix("rgb(") {
        return rgb_function(inner.strip_suffix(')')?);
    }
    COLOR_KEYWORDS
        .binary_search_by(|(name, _)| (*name).cmp(value))
        .ok()
        .and_then(|i| COLOR_KEYWORDS.get(i))
        .map(|&(_, rgb)| rgb)
}

/// The 147 color keywords of SVG 1.1 (`types.html#ColorKeywords`),
/// sorted by name.
const COLOR_KEYWORDS: [(&str, [u8; 3]); 147] = [
    ("aliceblue", [240, 248, 255]),
    ("antiquewhite", [250, 235, 215]),
    ("aqua", [0, 255, 255]),
    ("aquamarine", [127, 255, 212]),
    ("azure", [240, 255, 255]),
    ("beige", [245, 245, 220]),
    ("bisque", [255, 228, 196]),
    ("black", [0, 0, 0]),
    ("blanchedalmond", [255, 235, 205]),
    ("blue", [0, 0, 255]),
    ("blueviolet", [138, 43, 226]),
    ("brown", [165, 42, 42]),
    ("burlywood", [222, 184, 135]),
    ("cadetblue", [95, 158, 160]),
    ("chartreuse", [127, 255, 0]),
    ("chocolate", [210, 105, 30]),
    ("coral", [255, 127, 80]),
    ("cornflowerblue", [100, 149, 237]),
    ("cornsilk", [255, 248, 220]),
    ("crimson", [220, 20, 60]),
    ("cyan", [0, 255, 255]),
    ("darkblue", [0, 0, 139]),
    ("darkcyan", [0, 139, 139]),
    ("darkgoldenrod", [184, 134, 11]),
    ("darkgray", [169, 169, 169]),
    ("darkgreen", [0, 100, 0]),
    ("darkgrey", [169, 169, 169]),
    ("darkkhaki", [189, 183, 107]),
    ("darkmagenta", [139, 0, 139]),
    ("darkolivegreen", [85, 107, 47]),
    ("darkorange", [255, 140, 0]),
    ("darkorchid", [153, 50, 204]),
    ("darkred", [139, 0, 0]),
    ("darksalmon", [233, 150, 122]),
    ("darkseagreen", [143, 188, 143]),
    ("darkslateblue", [72, 61, 139]),
    ("darkslategray", [47, 79, 79]),
    ("darkslategrey", [47, 79, 79]),
    ("darkturquoise", [0, 206, 209]),
    ("darkviolet", [148, 0, 211]),
    ("deeppink", [255, 20, 147]),
    ("deepskyblue", [0, 191, 255]),
    ("dimgray", [105, 105, 105]),
    ("dimgrey", [105, 105, 105]),
    ("dodgerblue", [30, 144, 255]),
    ("firebrick", [178, 34, 34]),
    ("floralwhite", [255, 250, 240]),
    ("forestgreen", [34, 139, 34]),
    ("fuchsia", [255, 0, 255]),
    ("gainsboro", [220, 220, 220]),
    ("ghostwhite", [248, 248, 255]),
    ("gold", [255, 215, 0]),
    ("goldenrod", [218, 165, 32]),
    ("gray", [128, 128, 128]),
    ("green", [0, 128, 0]),
    ("greenyellow", [173, 255, 47]),
    ("grey", [128, 128, 128]),
    ("honeydew", [240, 255, 240]),
    ("hotpink", [255, 105, 180]),
    ("indianred", [205, 92, 92]),
    ("indigo", [75, 0, 130]),
    ("ivory", [255, 255, 240]),
    ("khaki", [240, 230, 140]),
    ("lavender", [230, 230, 250]),
    ("lavenderblush", [255, 240, 245]),
    ("lawngreen", [124, 252, 0]),
    ("lemonchiffon", [255, 250, 205]),
    ("lightblue", [173, 216, 230]),
    ("lightcoral", [240, 128, 128]),
    ("lightcyan", [224, 255, 255]),
    ("lightgoldenrodyellow", [250, 250, 210]),
    ("lightgray", [211, 211, 211]),
    ("lightgreen", [144, 238, 144]),
    ("lightgrey", [211, 211, 211]),
    ("lightpink", [255, 182, 193]),
    ("lightsalmon", [255, 160, 122]),
    ("lightseagreen", [32, 178, 170]),
    ("lightskyblue", [135, 206, 250]),
    ("lightslategray", [119, 136, 153]),
    ("lightslategrey", [119, 136, 153]),
    ("lightsteelblue", [176, 196, 222]),
    ("lightyellow", [255, 255, 224]),
    ("lime", [0, 255, 0]),
    ("limegreen", [50, 205, 50]),
    ("linen", [250, 240, 230]),
    ("magenta", [255, 0, 255]),
    ("maroon", [128, 0, 0]),
    ("mediumaquamarine", [102, 205, 170]),
    ("mediumblue", [0, 0, 205]),
    ("mediumorchid", [186, 85, 211]),
    ("mediumpurple", [147, 112, 219]),
    ("mediumseagreen", [60, 179, 113]),
    ("mediumslateblue", [123, 104, 238]),
    ("mediumspringgreen", [0, 250, 154]),
    ("mediumturquoise", [72, 209, 204]),
    ("mediumvioletred", [199, 21, 133]),
    ("midnightblue", [25, 25, 112]),
    ("mintcream", [245, 255, 250]),
    ("mistyrose", [255, 228, 225]),
    ("moccasin", [255, 228, 181]),
    ("navajowhite", [255, 222, 173]),
    ("navy", [0, 0, 128]),
    ("oldlace", [253, 245, 230]),
    ("olive", [128, 128, 0]),
    ("olivedrab", [107, 142, 35]),
    ("orange", [255, 165, 0]),
    ("orangered", [255, 69, 0]),
    ("orchid", [218, 112, 214]),
    ("palegoldenrod", [238, 232, 170]),
    ("palegreen", [152, 251, 152]),
    ("paleturquoise", [175, 238, 238]),
    ("palevioletred", [219, 112, 147]),
    ("papayawhip", [255, 239, 213]),
    ("peachpuff", [255, 218, 185]),
    ("peru", [205, 133, 63]),
    ("pink", [255, 192, 203]),
    ("plum", [221, 160, 221]),
    ("powderblue", [176, 224, 230]),
    ("purple", [128, 0, 128]),
    ("red", [255, 0, 0]),
    ("rosybrown", [188, 143, 143]),
    ("royalblue", [65, 105, 225]),
    ("saddlebrown", [139, 69, 19]),
    ("salmon", [250, 128, 114]),
    ("sandybrown", [244, 164, 96]),
    ("seagreen", [46, 139, 87]),
    ("seashell", [255, 245, 238]),
    ("sienna", [160, 82, 45]),
    ("silver", [192, 192, 192]),
    ("skyblue", [135, 206, 235]),
    ("slateblue", [106, 90, 205]),
    ("slategray", [112, 128, 144]),
    ("slategrey", [112, 128, 144]),
    ("snow", [255, 250, 250]),
    ("springgreen", [0, 255, 127]),
    ("steelblue", [70, 130, 180]),
    ("tan", [210, 180, 140]),
    ("teal", [0, 128, 128]),
    ("thistle", [216, 191, 216]),
    ("tomato", [255, 99, 71]),
    ("turquoise", [64, 224, 208]),
    ("violet", [238, 130, 238]),
    ("wheat", [245, 222, 179]),
    ("white", [255, 255, 255]),
    ("whitesmoke", [245, 245, 245]),
    ("yellow", [255, 255, 0]),
    ("yellowgreen", [154, 205, 50]),
];

/// The correctly rounded square root of a nonnegative `v`, from integer
/// arithmetic so that every target gives the same bits.
#[allow(clippy::cast_precision_loss, clippy::arithmetic_side_effects)] // Exact integer steps; the one conversion rounds to nearest.
pub(crate) fn sqrt(v: f64) -> f64 {
    if v.is_nan() || v < 0.0 {
        return f64::NAN;
    }
    if v == 0.0 || v.is_infinite() {
        return v;
    }
    let bits = v.to_bits();
    let field = bits >> 52;
    let fraction = bits & ((1 << 52) - 1);
    // v = m · 2^e with m an integer.
    let (m, e) = if field == 0 {
        // Normalize a subnormal so that m has 53 bits.
        let shift = fraction.leading_zeros() - 11;
        (fraction << shift, -1074 - i32::try_from(shift).unwrap_or(0))
    } else {
        (
            fraction | (1 << 52),
            i32::try_from(field).unwrap_or(0) - 1075,
        )
    };
    // Make e even, then scale m so that its square root has 62 or more
    // bits: sqrt(m · 2^(2k)) · 2^((e - 2k) / 2), with m · 2^(2k) < 2^127.
    let (m, e) = if e % 2 == 0 { (m, e) } else { (m << 1, e - 1) };
    let k = 36;
    let wide = u128::from(m) << (2 * k);
    let root = wide.isqrt();
    let sticky = u128::from(wide != root * root);
    // The sticky bit below the root keeps the one rounding correct.
    let scaled = ((root << 1) | sticky) as f64;
    let exponent = e / 2 - k - 1;
    // 2^-1076 ≤ v, so the power is at least 2^-576 and stays normal.
    let power = f64::from_bits(u64::try_from(exponent + 1023).unwrap_or(0) << 52);
    scaled * power
}

#[cfg(test)]
mod tests {
    extern crate std;
    use super::*;

    #[test]
    fn adr0200_i7_keywords_are_sorted() {
        assert!(
            COLOR_KEYWORDS
                .windows(2)
                .all(|w| matches!(w, [a, b] if a.0 < b.0))
        );
    }

    #[test]
    fn adr0200_i7_sqrt_is_correctly_rounded() {
        for v in [
            0.25,
            2.0,
            1250.0,
            1e-300,
            f64::from_bits(1),
            f64::MAX,
            3.0,
            0.1,
            123_456.789,
        ] {
            assert_eq!(sqrt(v).to_bits(), v.sqrt().to_bits(), "{v:e}");
        }
    }
}
