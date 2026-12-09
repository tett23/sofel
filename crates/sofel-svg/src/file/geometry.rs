//! The segments of each shape element in its own coordinates, in `f64`
//! (root ADR 0200).
use super::value::{Matrix, sqrt, take_number, trim_start};
use super::{Bounds, Point, Segment};
use alloc::vec::Vec;
use sofel_geom::sin_cos_f64;

fn finite(p: Point) -> bool {
    p.x.is_finite() && p.y.is_finite()
}

fn pt(x: f64, y: f64) -> Point {
    Point { x, y }
}

/// Maps a point by an SVG matrix: (a·x + c·y + e, b·x + d·y + f).
pub(crate) fn map(t: Matrix, p: Point) -> Point {
    let [a, b, c, d, e, f] = t;
    pt(a * p.x + c * p.y + e, b * p.x + d * p.y + f)
}

pub(crate) fn map_segment(t: Matrix, s: &Segment) -> Segment {
    match *s {
        Segment::Move(p) => Segment::Move(map(t, p)),
        Segment::Line(p) => Segment::Line(map(t, p)),
        Segment::Quad(a, b) => Segment::Quad(map(t, a), map(t, b)),
        Segment::Cubic(a, b, c) => Segment::Cubic(map(t, a), map(t, b), map(t, c)),
        Segment::Close => Segment::Close,
    }
}

/// An elliptical arc from `from` to `end` as cubic curves (SVG 1.1
/// implementation notes F.6.5 and F.6.6): each piece spans at most 90
/// degrees and uses the control factor 4/3·tan(θ/4); the last piece ends
/// at the written `end`. `None` for a point that is not finite.
#[allow(clippy::too_many_arguments)] // The parameters of the arc command.
fn arc(
    segments: &mut Vec<Segment>,
    from: Point,
    end: Point,
    rx: f64,
    ry: f64,
    degrees: f64,
    large: bool,
    sweep: bool,
) -> Option<()> {
    if from == end {
        return Some(());
    }
    let (mut rx, mut ry) = (rx.abs(), ry.abs());
    if rx == 0. || ry == 0. {
        segments.push(Segment::Line(end));
        return Some(());
    }
    let (sin, cos) = sin_cos_f64((degrees % 360.).to_radians());
    let (x0, y0) = (from.x, from.y);
    let (x1, y1) = (end.x, end.y);
    let (dx, dy) = ((x0 - x1) * 0.5, (y0 - y1) * 0.5);
    let (mut x, mut y) = ((cos * dx + sin * dy) / rx, (-sin * dx + cos * dy) / ry);
    let mut q = x * x + y * y;
    if q > 1. {
        // The radii are too small: scale them up uniformly.
        let scale = sqrt(q);
        rx *= scale;
        ry *= scale;
        x /= scale;
        y /= scale;
        q = 1.;
    }
    let sign = if sweep { 1. } else { -1. };
    let factor = (if large == sweep { -1. } else { 1. }) * sqrt((1. - q) / q);
    let (cx, cy) = (factor * y, -factor * x);
    let map = |u: f64, v: f64| {
        let (x, y) = (rx * (u + cx), ry * (v + cy));
        pt(
            (x0 + x1) * 0.5 + cos * x - sin * y,
            (y0 + y1) * 0.5 + sin * x + cos * y,
        )
    };
    let mut start = (x - cx, y - cy);
    let finish = (-x - cx, -y - cy);
    for _ in 0..4 {
        let (sx, sy) = start;
        let cross = sx * finish.1 - sy * finish.0;
        let dot = sx * finish.0 + sy * finish.1;
        // A tiny tolerance keeps quarter-turns on one segment after rotation.
        let last = cross * sign >= 0.0 && dot >= -1e-12;
        let (ex, ey) = if last {
            finish
        } else {
            (-sign * sy, sign * sx)
        };
        let one_plus_dot = 1. + (sx * ex + sy * ey).clamp(-1., 1.);
        let k = (4. / 3.) * (sx * ey - sy * ex) / (one_plus_dot + sqrt(2. * one_plus_dot));
        let b = map(sx - k * sy, sy + k * sx);
        let c = map(ex + k * ey, ey - k * ex);
        let p = if last { end } else { map(ex, ey) };
        if !finite(b) || !finite(c) || !finite(p) {
            return None;
        }
        segments.push(Segment::Cubic(b, c, p));
        if last {
            return Some(());
        }
        start = (ex, ey);
    }
    None
}

fn reflected(previous: Option<Point>, current: Point) -> Point {
    previous.map_or(current, |a| {
        pt(current.x + (current.x - a.x), current.y + (current.y - a.y))
    })
}

fn path_separator(s: &str) -> &str {
    let s = trim_start(s);
    s.strip_prefix(',').map_or(s, trim_start)
}

/// The segments of a `d` attribute; `None` for a value outside the path
/// grammar or a point that is not finite. An empty `d` has no segments.
pub(crate) fn path(mut input: &str) -> Option<Vec<Segment>> {
    let mut segments = Vec::new();
    let mut current = pt(0., 0.);
    let mut start = current;
    let (mut quad, mut cubic): (Option<Point>, Option<Point>) = (None, None);
    let mut command = None;
    input = trim_start(input);
    while let Some(&first) = input.as_bytes().first() {
        if first.is_ascii_alphabetic() {
            command = Some(first);
            input = trim_start(input.get(1..)?);
        } else {
            input = path_separator(input);
        }
        let cmd = command?;
        let kind = cmd.to_ascii_uppercase();
        if segments.is_empty() && kind != b'M' {
            return None;
        }
        let origin = if cmd.is_ascii_lowercase() {
            current
        } else {
            pt(0., 0.)
        };
        let count = match kind {
            b'M' | b'L' | b'T' => 2,
            b'H' | b'V' => 1,
            b'Q' | b'S' => 4,
            b'C' => 6,
            b'A' => 7,
            b'Z' => 0,
            _ => return None,
        };
        let mut values = [0.; 7];
        for (index, value) in values.get_mut(..count)?.iter_mut().enumerate() {
            if index != 0 {
                input = path_separator(input);
            }
            *value = if kind == b'A' && matches!(index, 3 | 4) {
                let flag = match input.as_bytes().first()? {
                    b'0' => 0.,
                    b'1' => 1.,
                    _ => return None,
                };
                input = input.get(1..)?;
                flag
            } else {
                take_number(&mut input)?
            };
        }
        let [a, b, c, d, e, f, g] = values;
        let at = |x: f64, y: f64| pt(origin.x + x, origin.y + y);
        let (end, control_q, control_c) = match kind {
            b'A' => {
                let end = at(f, g);
                if !finite(end) {
                    return None;
                }
                arc(&mut segments, current, end, a, b, c, d != 0., e != 0.)?;
                (end, None, None)
            }
            b'M' => {
                let p = at(a, b);
                start = p;
                command = Some(if cmd == b'M' { b'L' } else { b'l' });
                segments.push(Segment::Move(p));
                (p, None, None)
            }
            b'L' => {
                let p = at(a, b);
                segments.push(Segment::Line(p));
                (p, None, None)
            }
            b'H' => {
                let p = pt(origin.x + a, current.y);
                segments.push(Segment::Line(p));
                (p, None, None)
            }
            b'V' => {
                let p = pt(current.x, origin.y + a);
                segments.push(Segment::Line(p));
                (p, None, None)
            }
            b'Q' | b'T' => {
                let control = if kind == b'Q' {
                    at(a, b)
                } else {
                    reflected(quad, current)
                };
                let p = if kind == b'Q' { at(c, d) } else { at(a, b) };
                segments.push(Segment::Quad(control, p));
                (p, Some(control), None)
            }
            b'C' | b'S' => {
                let (first, second, p) = if kind == b'C' {
                    (at(a, b), at(c, d), at(e, f))
                } else {
                    (reflected(cubic, current), at(a, b), at(c, d))
                };
                segments.push(Segment::Cubic(first, second, p));
                (p, None, Some(second))
            }
            _ => {
                command = None;
                segments.push(Segment::Close);
                (start, None, None)
            }
        };
        let controls_finite = segments.last().is_none_or(|s| match *s {
            Segment::Quad(a, _) => finite(a),
            Segment::Cubic(a, b, _) => finite(a) && finite(b),
            _ => true,
        });
        if !finite(end) || !controls_finite {
            return None;
        }
        quad = control_q;
        cubic = control_c;
        current = end;
        input = trim_start(input);
    }
    Some(segments)
}

/// The rectangle with the effective corner radii (SVG 1.1
/// `shapes.html#RectElement`).
pub(crate) fn rect(
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    rx: Option<f64>,
    ry: Option<f64>,
) -> Option<Vec<Segment>> {
    let (rx, ry) = match (rx, ry) {
        (None, None) => (0., 0.),
        (Some(r), None) | (None, Some(r)) => (r, r),
        (Some(rx), Some(ry)) => (rx, ry),
    };
    let (rx, ry) = (rx.min(w * 0.5), ry.min(h * 0.5));
    if rx == 0. || ry == 0. {
        return Some(alloc::vec![
            Segment::Move(pt(x, y)),
            Segment::Line(pt(x + w, y)),
            Segment::Line(pt(x + w, y + h)),
            Segment::Line(pt(x, y + h)),
            Segment::Close,
        ]);
    }
    let mut out = alloc::vec![Segment::Move(pt(x + rx, y))];
    // Clockwise in a y-down space: each edge, then its corner.
    let corners = [
        (pt(x + w - rx, y), pt(x + w, y + ry)),
        (pt(x + w, y + h - ry), pt(x + w - rx, y + h)),
        (pt(x + rx, y + h), pt(x, y + h - ry)),
        (pt(x, y + ry), pt(x + rx, y)),
    ];
    for (edge, corner) in corners {
        out.push(Segment::Line(edge));
        arc(&mut out, edge, corner, rx, ry, 0., false, true)?;
    }
    out.push(Segment::Close);
    Some(out)
}

/// A circle or an ellipse as four quarter arcs.
pub(crate) fn ellipse(cx: f64, cy: f64, rx: f64, ry: f64) -> Option<Vec<Segment>> {
    let start = pt(cx + rx, cy);
    let mut out = alloc::vec![Segment::Move(start)];
    let mut from = start;
    for to in [
        pt(cx, cy + ry),
        pt(cx - rx, cy),
        pt(cx, cy - ry),
        pt(cx + rx, cy),
    ] {
        arc(&mut out, from, to, rx, ry, 0., false, true)?;
        from = to;
    }
    out.push(Segment::Close);
    Some(out)
}

/// A polygon (closed) or a polyline from an even list of coordinates.
pub(crate) fn poly(values: &[f64], close: bool) -> Vec<Segment> {
    let mut out: Vec<Segment> = values
        .chunks_exact(2)
        .enumerate()
        .map(|(i, xy)| {
            let p = match *xy {
                [x, y] => pt(x, y),
                _ => pt(0., 0.),
            };
            if i == 0 {
                Segment::Move(p)
            } else {
                Segment::Line(p)
            }
        })
        .collect();
    if close {
        out.push(Segment::Close);
    }
    out
}

#[derive(Default)]
struct Extent(Option<Bounds>);

impl Extent {
    fn point(&mut self, p: Point) {
        self.0 = Some(self.0.map_or(Bounds { min: p, max: p }, |b| Bounds {
            min: pt(b.min.x.min(p.x), b.min.y.min(p.y)),
            max: pt(b.max.x.max(p.x), b.max.y.max(p.y)),
        }));
    }

    /// The end points and the extrema of a cubic curve.
    fn cubic(&mut self, a: Point, b: Point, c: Point, d: Point) {
        self.point(a);
        self.point(d);
        let eval = |v0: f64, v1: f64, v2: f64, v3: f64, t: f64| {
            let u = 1. - t;
            u * u * u * v0 + 3. * u * u * t * v1 + 3. * u * t * t * v2 + t * t * t * v3
        };
        let roots = |v0: f64, v1: f64, v2: f64, v3: f64| {
            let q = v3 - 3. * v2 + 3. * v1 - v0;
            let l = 2. * (v2 - 2. * v1 + v0);
            let k = v1 - v0;
            let disc = l * l - 4. * q * k;
            if disc < 0. {
                [f64::NAN, f64::NAN]
            } else if q == 0. {
                [-k / l, f64::NAN]
            } else {
                // The product of the roots is k/q; avoid subtracting near-equals.
                let z = -0.5 * (l + sqrt(disc).copysign(l));
                [z / q, k / z]
            }
        };
        for t in roots(a.x, b.x, c.x, d.x)
            .into_iter()
            .chain(roots(a.y, b.y, c.y, d.y))
        {
            if t > 0. && t < 1. {
                self.point(pt(
                    eval(a.x, b.x, c.x, d.x, t),
                    eval(a.y, b.y, c.y, d.y, t),
                ));
            }
        }
    }

    /// The end points and the extrema of a quadratic curve.
    fn quad(&mut self, a: Point, b: Point, c: Point) {
        self.point(a);
        self.point(c);
        let eval = |v0: f64, v1: f64, v2: f64, t: f64| {
            let u = 1. - t;
            u * u * v0 + 2. * u * t * v1 + t * t * v2
        };
        for (v0, v1, v2) in [(a.x, b.x, c.x), (a.y, b.y, c.y)] {
            let t = (v0 - v1) / (v0 - 2. * v1 + v2);
            if t > 0. && t < 1. {
                self.point(pt(eval(a.x, b.x, c.x, t), eval(a.y, b.y, c.y, t)));
            }
        }
    }
}

/// The box of the segments, with the extrema of the curves; `None`
/// without points.
pub(crate) fn bounds(segments: &[Segment]) -> Option<Bounds> {
    let mut extent = Extent::default();
    let mut current = pt(0., 0.);
    let mut start = current;
    for s in segments {
        current = match *s {
            Segment::Move(p) => {
                extent.point(p);
                start = p;
                p
            }
            Segment::Line(p) => {
                extent.point(current);
                extent.point(p);
                p
            }
            Segment::Quad(b, p) => {
                extent.quad(current, b, p);
                p
            }
            Segment::Cubic(b, c, p) => {
                extent.cubic(current, b, c, p);
                p
            }
            Segment::Close => start,
        };
    }
    extent.0
}
