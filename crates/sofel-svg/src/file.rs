//! General static SVG files read in `f64` (root ADR 0200, root ADR 0201).
//!
//! [`parse`] reads the elements, attributes and values of the tables of
//! ktav ADR 0045 and returns every filled shape in drawing order, with the
//! geometry mapped to the `viewBox` coordinates and the fill resolved.
//! Everything outside those tables is an [`Error`].
mod geometry;
mod value;

use crate::xml::{self, Fault, Node};
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use value::{Coordinate, IDENTITY, Matrix, compose, translate};

/// A document read by [`parse`].
#[derive(Clone, Debug, PartialEq)]
pub struct Document {
    /// The four numbers of the root's `viewBox`.
    pub view_box: ViewBox,
    /// The shapes in drawing order, with each `use` expanded in place.
    pub shapes: Vec<Shape>,
}

/// The root's `viewBox`.
#[derive(Clone, Debug, PartialEq)]
pub struct ViewBox {
    /// The left edge.
    pub min_x: f64,
    /// The top edge.
    pub min_y: f64,
    /// The width, greater than 0.
    pub width: f64,
    /// The height, greater than 0.
    pub height: f64,
}

/// A point in `f64`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    /// The x coordinate.
    pub x: f64,
    /// The y coordinate.
    pub y: f64,
}

/// One segment of a shape's outline, in absolute coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Segment {
    /// Starts a subpath.
    Move(Point),
    /// A line to the point.
    Line(Point),
    /// A quadratic curve: the control point and the end point.
    Quad(Point, Point),
    /// A cubic curve: two control points and the end point.
    Cubic(Point, Point, Point),
    /// Closes the subpath.
    Close,
}

/// The element a shape was written as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElementKind {
    /// `path`.
    Path,
    /// `rect`.
    Rect,
    /// `circle`.
    Circle,
    /// `ellipse`.
    Ellipse,
    /// `polygon`.
    Polygon,
    /// `polyline`.
    Polyline,
}

/// A box from its smallest to its largest coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct Bounds {
    /// The smallest x and y.
    pub min: Point,
    /// The largest x and y.
    pub max: Point,
}

/// One filled shape.
#[derive(Clone, Debug, PartialEq)]
pub struct Shape {
    /// The element of the shape.
    pub element: ElementKind,
    /// The outline mapped by `transform`, unrounded.
    pub segments: Vec<Segment>,
    /// From the coordinates written on the element to the `viewBox`
    /// coordinates, including the element's own `transform`.
    pub transform: [f64; 6],
    /// The box of the outline before `transform`, with curve extrema;
    /// `None` without points.
    pub bounds: Option<Bounds>,
    /// The fill, with inheritance resolved.
    pub fill: Paint,
    /// `fill-opacity`, in 0..=1.
    pub fill_opacity: f64,
    /// `fill-rule`.
    pub fill_rule: FillRule,
}

/// `fill-rule`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FillRule {
    /// `nonzero`.
    NonZero,
    /// `evenodd`.
    EvenOdd,
}

/// A fill.
#[derive(Clone, Debug, PartialEq)]
pub enum Paint {
    /// `none`.
    None,
    /// A color.
    Solid([u8; 3]),
    /// `currentColor`.
    CurrentColor,
    /// A copy of a `linearGradient`.
    Linear(LinearGradient),
    /// A copy of a `radialGradient`.
    Radial(RadialGradient),
}

/// `gradientUnits`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Units {
    /// Relative to the shape's [`Bounds`].
    ObjectBoundingBox,
    /// In the coordinates of the shape's `transform`.
    UserSpaceOnUse,
}

/// `spreadMethod`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spread {
    /// `pad`.
    Pad,
    /// `reflect`.
    Reflect,
    /// `repeat`.
    Repeat,
}

/// A `linearGradient`, with percentages resolved.
#[derive(Clone, Debug, PartialEq)]
pub struct LinearGradient {
    /// The start x.
    pub x1: f64,
    /// The start y.
    pub y1: f64,
    /// The end x.
    pub x2: f64,
    /// The end y.
    pub y2: f64,
    /// `gradientUnits`.
    pub units: Units,
    /// `gradientTransform`.
    pub transform: [f64; 6],
    /// `spreadMethod`.
    pub spread: Spread,
    /// The stops, in order.
    pub stops: Vec<GradientStop>,
}

/// A `radialGradient`, with percentages resolved and the focus as written.
#[derive(Clone, Debug, PartialEq)]
pub struct RadialGradient {
    /// The center x.
    pub cx: f64,
    /// The center y.
    pub cy: f64,
    /// The radius.
    pub r: f64,
    /// The focus x.
    pub fx: f64,
    /// The focus y.
    pub fy: f64,
    /// `gradientUnits`.
    pub units: Units,
    /// `gradientTransform`.
    pub transform: [f64; 6],
    /// `spreadMethod`.
    pub spread: Spread,
    /// The stops, in order.
    pub stops: Vec<GradientStop>,
}

/// `stop-color`.
#[derive(Clone, Debug, PartialEq)]
pub enum StopColor {
    /// A color.
    Rgb([u8; 3]),
    /// `currentColor`.
    CurrentColor,
}

/// One `stop`.
#[derive(Clone, Debug, PartialEq)]
pub struct GradientStop {
    /// The offset in 0..=1, never less than the previous stop's.
    pub offset: f64,
    /// `stop-color`.
    pub color: StopColor,
    /// `stop-opacity`, in 0..=1.
    pub opacity: f64,
}

/// Why a document was not read.
#[derive(Clone, Debug, PartialEq)]
pub struct Error {
    /// The kind of the error.
    pub kind: ErrorKind,
    /// The element's name as written, or empty for an error that belongs
    /// to no element.
    pub element: String,
    /// The attribute or `style` declaration, as written.
    pub attribute: Option<String>,
    /// The byte position of the element's `<`, or of the error.
    pub offset: usize,
}

/// The kinds of [`Error`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ErrorKind {
    /// Not UTF-8, an XML or namespace error, a root that is not `svg`, a
    /// declaration such as DOCTYPE, or a duplicate ID.
    Malformed,
    /// An element outside the accepted ones, or in the wrong place.
    UnsupportedElement,
    /// An attribute or declaration outside the accepted ones.
    UnsupportedAttribute,
    /// A value outside the accepted values.
    InvalidValue,
    /// A required attribute is missing.
    MissingAttribute,
    /// A reference whose target does not exist or cannot be referenced.
    MissingReference,
    /// `use` references lead back to the same element.
    CircularReference,
    /// The document exceeds a limit of nesting, elements or expansion.
    TooComplex,
}

const SVG_NS: &str = "http://www.w3.org/2000/svg";
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// The deepest `use` expansion.
const USE_DEPTH: usize = 64;

/// Reads a static SVG file (root ADR 0200).
///
/// # Errors
/// Returns the [`Error`] of the document: a lexical error first, otherwise
/// the error with the smallest `offset` (root ADR 0201).
pub fn parse(data: &[u8]) -> Result<Document, Error> {
    let nodes = xml::scan(data).map_err(|e| Error {
        kind: match e.fault {
            Fault::Malformed => ErrorKind::Malformed,
            Fault::TooComplex => ErrorKind::TooComplex,
        },
        element: e.element.to_string(),
        attribute: None,
        offset: e.offset,
    })?;
    let budget = data.len().saturating_mul(8).max(65_536);
    Reader::new(&nodes).read(budget)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Ns {
    Svg,
    XLink,
    Xml,
    Other,
}

fn classify(uri: &str) -> Ns {
    match uri {
        SVG_NS => Ns::Svg,
        XLINK_NS => Ns::XLink,
        XML_NS => Ns::Xml,
        _ => Ns::Other,
    }
}

/// The SVG elements this reader accepts, apart from the root.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tag {
    G,
    Defs,
    Use,
    Shape(ElementKind),
    Linear,
    Radial,
    Stop,
}

fn tag(local: &str) -> Option<Tag> {
    Some(match local {
        "g" => Tag::G,
        "defs" => Tag::Defs,
        "use" => Tag::Use,
        "path" => Tag::Shape(ElementKind::Path),
        "rect" => Tag::Shape(ElementKind::Rect),
        "circle" => Tag::Shape(ElementKind::Circle),
        "ellipse" => Tag::Shape(ElementKind::Ellipse),
        "polygon" => Tag::Shape(ElementKind::Polygon),
        "polyline" => Tag::Shape(ElementKind::Polyline),
        "linearGradient" => Tag::Linear,
        "radialGradient" => Tag::Radial,
        "stop" => Tag::Stop,
        _ => return None,
    })
}

/// What the namespace pass learns about one element.
#[derive(Clone, Copy)]
struct Meta<'a> {
    /// `None` for an undeclared prefix.
    ns: Option<Ns>,
    local: &'a str,
    /// Inside a subtree that is not read (root ADR 0200 I6).
    skipped: bool,
}

/// An inherited `fill` before gradients are copied.
#[derive(Clone, Copy, PartialEq)]
enum Fill {
    None,
    Solid([u8; 3]),
    Current,
    Gradient(usize),
}

/// The inherited properties and the matrix of an element.
#[derive(Clone, Copy)]
struct Style {
    matrix: Matrix,
    fill: Option<Fill>,
    fill_opacity: Option<f64>,
    fill_rule: Option<FillRule>,
}

impl Style {
    const ROOT: Self = Self {
        matrix: IDENTITY,
        fill: None,
        fill_opacity: None,
        fill_rule: None,
    };

    fn apply(self, own: &Own) -> Self {
        Self {
            matrix: compose(self.matrix, own.transform),
            fill: own.fill.or(self.fill),
            fill_opacity: own.fill_opacity.or(self.fill_opacity),
            fill_rule: own.fill_rule.or(self.fill_rule),
        }
    }
}

/// The properties written on one element.
#[derive(Clone, Copy)]
struct Own {
    transform: Matrix,
    fill: Option<Fill>,
    fill_opacity: Option<f64>,
    fill_rule: Option<FillRule>,
}

impl Own {
    const NONE: Self = Self {
        transform: IDENTITY,
        fill: None,
        fill_opacity: None,
        fill_rule: None,
    };
}

/// A read element.
enum Kind {
    Container,
    Defs,
    Use { target: usize, x: f64, y: f64 },
    Shape(ElementKind, Vec<Segment>),
    Gradient(Paint),
    Stop(GradientStop),
    Other,
}

struct Info {
    kind: Kind,
    own: Own,
}

/// One value read from an attribute or a declaration.
enum Value {
    Ignored,
    Transform(Matrix),
    Fill(Fill),
    Opacity(f64),
    Rule(FillRule),
    Number(f64),
    Coordinate(Coordinate),
    Numbers(Vec<f64>),
    Path(Vec<Segment>),
    Target(usize),
    Units(Units),
    Spread(Spread),
    Color(StopColor),
}

/// An error of one element. An element reports its attributes in written
/// order before its own errors, so the first one found is its error.
struct Found {
    kind: ErrorKind,
    attribute: Option<String>,
}

fn found(kind: ErrorKind, attribute: Option<&str>) -> Found {
    Found {
        kind,
        attribute: attribute.map(ToString::to_string),
    }
}

fn take(values: &mut BTreeMap<&str, Value>, name: &str) -> Option<Value> {
    values.remove(name)
}

fn take_number(values: &mut BTreeMap<&str, Value>, name: &str) -> Option<f64> {
    match values.remove(name) {
        Some(Value::Number(n)) => Some(n),
        _ => None,
    }
}

fn take_coordinate(values: &mut BTreeMap<&str, Value>, name: &str) -> Option<Coordinate> {
    match values.remove(name) {
        Some(Value::Coordinate(c)) => Some(c),
        _ => None,
    }
}

struct Reader<'n, 'a> {
    nodes: &'n [Node<'a>],
    meta: Vec<Meta<'a>>,
    /// The elements that `use` and `url(#id)` can reference.
    ids: BTreeMap<&'a str, usize>,
    /// The elements whose ID was written before.
    duplicates: Vec<bool>,
}

fn local_name(name: &str) -> (Option<&str>, &str) {
    name.split_once(':')
        .map_or((None, name), |(prefix, local)| (Some(prefix), local))
}

/// The `style` declarations in order, or the attribute of their error.
fn declarations(style: &str) -> Result<Vec<(&str, &str)>, (ErrorKind, &str)> {
    if style.contains("/*") || style.contains("*/") {
        return Err((ErrorKind::InvalidValue, "style"));
    }
    let mut out = Vec::new();
    for entry in style.split(';') {
        if value::trim(entry).is_empty() {
            continue;
        }
        let Some((name, value)) = entry.split_once(':') else {
            return Err((ErrorKind::InvalidValue, "style"));
        };
        let name = value::trim(name);
        if name.is_empty() {
            return Err((ErrorKind::InvalidValue, "style"));
        }
        out.push((name, value::trim(value)));
    }
    Ok(out)
}

/// The value of `display` on an element, from `style` before the
/// attribute, read leniently to decide what is skipped.
fn display<'a>(node: &Node<'a>) -> Option<&'a str> {
    node.attr("style")
        .into_iter()
        .flat_map(|style| style.split(';'))
        .rev()
        .filter_map(|entry| entry.split_once(':'))
        .find(|(key, _)| value::trim(key) == "display")
        .map(|(_, v)| value::trim(v))
        .or_else(|| node.attr("display").map(value::trim))
}

impl<'n, 'a> Reader<'n, 'a> {
    #[allow(clippy::indexing_slicing)] // Parents precede their children.
    fn new(nodes: &'n [Node<'a>]) -> Self {
        let mut meta: Vec<Meta<'a>> = Vec::with_capacity(nodes.len());
        for (i, node) in nodes.iter().enumerate() {
            let (prefix, local) = local_name(node.name);
            let ns = Self::namespace(nodes, i, prefix);
            let parent_skipped = node.parent.is_some_and(|p| meta[p].skipped);
            let skipped = i != 0
                && (parent_skipped
                    || ns != Some(Ns::Svg) && ns != Some(Ns::XLink) && ns != Some(Ns::Xml)
                    || ns == Some(Ns::Svg) && matches!(local, "title" | "desc" | "metadata")
                    || display(node) == Some("none"));
            meta.push(Meta { ns, local, skipped });
        }
        let mut ids = BTreeMap::new();
        let mut seen = BTreeMap::new();
        let mut duplicates = alloc::vec![false; nodes.len()];
        for (i, node) in nodes.iter().enumerate() {
            if let Some(id) = node.attr("id") {
                if seen.insert(id, i).is_some() {
                    duplicates[i] = true;
                } else if !meta[i].skipped {
                    ids.insert(id, i);
                }
            }
        }
        Self {
            nodes,
            meta,
            ids,
            duplicates,
        }
    }

    /// The namespace of a prefix in scope at element `i`; `None` if it
    /// is not declared. Without a prefix, the default namespace, which is
    /// SVG unless declared otherwise.
    #[allow(clippy::indexing_slicing)] // Parent indices come from the scan.
    fn namespace(nodes: &[Node<'_>], i: usize, prefix: Option<&str>) -> Option<Ns> {
        match prefix {
            Some("xml") => return Some(Ns::Xml),
            Some("xmlns") => return None,
            _ => {}
        }
        let mut at = Some(i);
        while let Some(n) = at {
            let node = &nodes[n];
            let found = node.attrs.iter().find_map(|&(name, value)| match prefix {
                None => (name == "xmlns").then_some(value),
                Some(p) => name
                    .strip_prefix("xmlns:")
                    .is_some_and(|q| q == p)
                    .then_some(value),
            });
            if let Some(uri) = found {
                return Some(classify(uri));
            }
            at = node.parent;
        }
        prefix.is_none().then_some(Ns::Svg)
    }

    #[allow(clippy::indexing_slicing)] // Indices come from the scan.
    fn error(&self, i: usize, f: Found) -> Error {
        Error {
            kind: f.kind,
            element: self.nodes[i].name.to_string(),
            attribute: f.attribute,
            offset: self.nodes[i].offset,
        }
    }

    /// The `Malformed` errors, which also count inside skipped subtrees.
    #[allow(clippy::indexing_slicing)] // Indices come from the scan.
    fn malformed(&self, i: usize) -> Option<Found> {
        let node = &self.nodes[i];
        let undeclared = self.meta[i].ns.is_none()
            || node.attrs.iter().any(|&(name, _)| {
                let (prefix, _) = local_name(name);
                prefix.is_some_and(|p| {
                    p != "xmlns" && Self::namespace(self.nodes, i, Some(p)).is_none()
                })
            });
        (node.attr_fault || undeclared || self.duplicates[i])
            .then(|| found(ErrorKind::Malformed, None))
    }

    /// Whether `i` is an SVG element of the given tag, outside skipped
    /// subtrees.
    #[allow(clippy::indexing_slicing)] // Indices come from the scan.
    fn tag_of(&self, i: usize) -> Option<Tag> {
        let m = self.meta[i];
        if m.skipped || m.ns != Some(Ns::Svg) || i == 0 {
            return None;
        }
        tag(m.local)
    }

    /// The element of a reference `#id`, if `use` can reference it.
    fn use_target(&self, href: &str) -> Option<usize> {
        let id = href.strip_prefix('#')?;
        let target = *self.ids.get(id)?;
        matches!(self.tag_of(target), Some(Tag::G | Tag::Use | Tag::Shape(_))).then_some(target)
    }

    /// The gradient of `url(#id)`.
    fn paint(&self, v: &str) -> Result<Fill, ErrorKind> {
        Ok(match v {
            "none" => Fill::None,
            "currentColor" => Fill::Current,
            _ => {
                if let Some(inner) = v.strip_prefix("url(") {
                    let inner = inner.strip_suffix(')').ok_or(ErrorKind::InvalidValue)?;
                    if inner.contains(')') {
                        return Err(ErrorKind::InvalidValue);
                    }
                    let id = value::trim(inner)
                        .strip_prefix('#')
                        .ok_or(ErrorKind::MissingReference)?;
                    let target = *self.ids.get(id).ok_or(ErrorKind::MissingReference)?;
                    if !matches!(self.tag_of(target), Some(Tag::Linear | Tag::Radial)) {
                        return Err(ErrorKind::MissingReference);
                    }
                    Fill::Gradient(target)
                } else {
                    Fill::Solid(value::color(v).ok_or(ErrorKind::InvalidValue)?)
                }
            }
        })
    }

    /// Reads one accepted property, common to every accepted element.
    fn common(&self, name: &str, v: &str) -> Option<Result<Value, ErrorKind>> {
        let invalid = ErrorKind::InvalidValue;
        Some(match name {
            "fill" => self.paint(v).map(Value::Fill),
            "fill-opacity" => value::number(v)
                .filter(|o| (0.0..=1.0).contains(o))
                .map(Value::Opacity)
                .ok_or(invalid),
            "fill-rule" => match v {
                "nonzero" => Ok(Value::Rule(FillRule::NonZero)),
                "evenodd" => Ok(Value::Rule(FillRule::EvenOdd)),
                _ => Err(invalid),
            },
            "stroke" => (v == "none").then_some(Value::Ignored).ok_or(invalid),
            "opacity" => (value::number(v) == Some(1.0))
                .then_some(Value::Ignored)
                .ok_or(invalid),
            "display" => matches!(v, "inline" | "none")
                .then_some(Value::Ignored)
                .ok_or(invalid),
            _ => return None,
        })
    }

    /// Reads one attribute or declaration of an element; `None` if it is
    /// not accepted there.
    #[allow(clippy::too_many_lines)] // One table of the accepted attributes.
    fn property(
        &self,
        element: Option<Tag>,
        name: &str,
        v: &str,
        stroke_none: bool,
        declaration: bool,
    ) -> Option<Result<Value, ErrorKind>> {
        let invalid = ErrorKind::InvalidValue;
        if v.contains('&') {
            return Some(Err(invalid));
        }
        let v = value::trim(v);
        if let Some(read) = self.common(name, v) {
            return Some(read);
        }
        if name.starts_with("stroke-") {
            return stroke_none.then_some(Ok(Value::Ignored));
        }
        if name == "transform" {
            return element.map(|_| value::transform(v).map(Value::Transform).ok_or(invalid));
        }
        let number = || value::number(v).map(Value::Number).ok_or(invalid);
        let length = || {
            value::number(v)
                .filter(|n| *n >= 0.0)
                .map(Value::Number)
                .ok_or(invalid)
        };
        let coordinate = || value::coordinate(v).map(Value::Coordinate).ok_or(invalid);
        let radius = || {
            value::coordinate(v)
                .filter(|c| match *c {
                    Coordinate::Number(n) | Coordinate::Percent(n) => n >= 0.0,
                })
                .map(Value::Coordinate)
                .ok_or(invalid)
        };
        let gradient = || {
            Some(match name {
                "gradientUnits" => match v {
                    "userSpaceOnUse" => Ok(Value::Units(Units::UserSpaceOnUse)),
                    "objectBoundingBox" => Ok(Value::Units(Units::ObjectBoundingBox)),
                    _ => Err(invalid),
                },
                "gradientTransform" => value::transform(v).map(Value::Transform).ok_or(invalid),
                "spreadMethod" => match v {
                    "pad" => Ok(Value::Spread(Spread::Pad)),
                    "reflect" => Ok(Value::Spread(Spread::Reflect)),
                    "repeat" => Ok(Value::Spread(Spread::Repeat)),
                    _ => Err(invalid),
                },
                _ => return None,
            })
        };
        let stop = || {
            Some(match name {
                "stop-color" => match v {
                    "currentColor" => Ok(Value::Color(StopColor::CurrentColor)),
                    _ => value::color(v)
                        .map(|c| Value::Color(StopColor::Rgb(c)))
                        .ok_or(invalid),
                },
                "stop-opacity" => value::number(v)
                    .filter(|o| (0.0..=1.0).contains(o))
                    .map(Value::Opacity)
                    .ok_or(invalid),
                _ => return None,
            })
        };
        if declaration {
            // Declarations are the presentation properties only.
            return match element {
                Some(Tag::Stop) => stop(),
                _ => None,
            };
        }
        Some(match (element, name) {
            (None, "viewBox") => value::number_list(v)
                .filter(|n| matches!(**n, [_, _, w, h] if w > 0.0 && h > 0.0))
                .map(Value::Numbers)
                .ok_or(invalid),
            (Some(Tag::Use), "href") => self
                .use_target(v)
                .map(Value::Target)
                .ok_or(ErrorKind::MissingReference),
            (Some(Tag::Use), "x" | "y") => number(),
            (Some(Tag::Shape(ElementKind::Path)), "d") => {
                geometry::path(v).map(Value::Path).ok_or(invalid)
            }
            (Some(Tag::Shape(ElementKind::Rect)), "x" | "y") => number(),
            (Some(Tag::Shape(ElementKind::Rect)), "width" | "height" | "rx" | "ry") => length(),
            (Some(Tag::Shape(ElementKind::Circle)), "cx" | "cy") => number(),
            (Some(Tag::Shape(ElementKind::Circle)), "r") => length(),
            (Some(Tag::Shape(ElementKind::Ellipse)), "cx" | "cy") => number(),
            (Some(Tag::Shape(ElementKind::Ellipse)), "rx" | "ry") => length(),
            (Some(Tag::Shape(ElementKind::Polygon | ElementKind::Polyline)), "points") => {
                value::number_list(v)
                    .filter(|n| !n.is_empty() && n.len() % 2 == 0)
                    .map(Value::Numbers)
                    .ok_or(invalid)
            }
            (Some(Tag::Linear), "x1" | "y1" | "x2" | "y2") => coordinate(),
            (Some(Tag::Radial), "cx" | "cy" | "fx" | "fy") => coordinate(),
            (Some(Tag::Radial), "r") => radius(),
            (Some(Tag::Linear | Tag::Radial), _) => return gradient(),
            (Some(Tag::Stop), "offset") => coordinate(),
            (Some(Tag::Stop), _) => return stop(),
            _ => return None,
        })
    }

    /// Whether an attribute is read nowhere and checked nowhere.
    fn ignored(&self, i: usize, name: &str) -> bool {
        let (prefix, local) = local_name(name);
        match prefix {
            Some("xmlns") => true,
            Some("xml") => local == "space",
            Some(p) => Self::namespace(self.nodes, i, Some(p)).is_some_and(|ns| ns == Ns::Other),
            None => {
                matches!(name, "id" | "class" | "version" | "xmlns")
                    || name.starts_with("data-")
                    || i == 0
                        && matches!(name, "x" | "y" | "width" | "height" | "preserveAspectRatio")
            }
        }
    }

    /// The name an attribute is read under: `xlink:href` with any prefix
    /// of the XLink namespace becomes `href`; other prefixed names are
    /// not accepted.
    fn accepted_name<'s>(&self, i: usize, element: Option<Tag>, name: &'s str) -> Option<&'s str> {
        match local_name(name) {
            (None, local) => Some(local),
            (Some(p), "href")
                if element == Some(Tag::Use)
                    && Self::namespace(self.nodes, i, Some(p)) == Some(Ns::XLink) =>
            {
                Some("href")
            }
            _ => None,
        }
    }

    /// Reads element `i` outside skipped subtrees: its errors in the
    /// order of root ADR 0200, or what it contributes.
    #[allow(clippy::indexing_slicing, clippy::too_many_lines)] // Indices come from the scan.
    fn element(&self, i: usize) -> Result<Info, Found> {
        let node = &self.nodes[i];
        let meta = self.meta[i];
        let unsupported = || found(ErrorKind::UnsupportedElement, None);
        if meta.ns != Some(Ns::Svg) {
            return Err(unsupported());
        }
        let element = if i == 0 {
            None
        } else {
            Some(tag(meta.local).ok_or_else(unsupported)?)
        };
        // The place of the element among its ancestors.
        let parent = node.parent.and_then(|p| self.tag_of(p));
        let in_gradient = matches!(parent, Some(Tag::Linear | Tag::Radial));
        let leaf_parent = matches!(parent, Some(Tag::Shape(_) | Tag::Use | Tag::Stop));
        if leaf_parent || in_gradient != (element == Some(Tag::Stop)) {
            return Err(unsupported());
        }

        // Attributes and declarations in written order.
        let stroke_none = {
            let declared = node.attr("style").and_then(|s| {
                declarations(s)
                    .ok()?
                    .into_iter()
                    .rev()
                    .find(|(n, _)| *n == "stroke")
                    .map(|(_, v)| v)
            });
            declared
                .or_else(|| node.attr("stroke"))
                .is_none_or(|v| value::trim(v) == "none")
        };
        let mut attributes: BTreeMap<&str, Value> = BTreeMap::new();
        let mut declared: BTreeMap<&str, Value> = BTreeMap::new();
        for &(name, v) in &node.attrs {
            if self.ignored(i, name) {
                continue;
            }
            let unsupported_attribute = || found(ErrorKind::UnsupportedAttribute, Some(name));
            let accepted = self.accepted_name(i, element, name);
            if accepted == Some("style") {
                if v.contains('&') {
                    return Err(found(ErrorKind::InvalidValue, Some(name)));
                }
                let list =
                    declarations(v).map_err(|(kind, attribute)| found(kind, Some(attribute)))?;
                for (d, dv) in list {
                    let read = if d.starts_with("stroke-") {
                        stroke_none.then_some(Ok(Value::Ignored))
                    } else if d == "transform" && element.is_some() {
                        Some(
                            value::transform(dv)
                                .map(Value::Transform)
                                .ok_or(ErrorKind::InvalidValue),
                        )
                    } else {
                        self.common(d, dv)
                            .or_else(|| self.property(element, d, dv, stroke_none, true))
                    };
                    let read = read
                        .ok_or_else(|| found(ErrorKind::UnsupportedAttribute, Some(d)))?
                        .map_err(|kind| found(kind, Some(d)))?;
                    declared.insert(d, read);
                }
                continue;
            }
            let accepted = accepted.ok_or_else(unsupported_attribute)?;
            let read = self
                .property(element, accepted, v, stroke_none, false)
                .ok_or_else(unsupported_attribute)?
                .map_err(|kind| found(kind, Some(name)))?;
            attributes.insert(accepted, read);
        }
        // A declaration takes precedence over the attribute of its name.
        let mut values = attributes;
        values.extend(declared);

        let own = Own {
            transform: match take(&mut values, "transform") {
                Some(Value::Transform(m)) => m,
                _ => IDENTITY,
            },
            fill: match take(&mut values, "fill") {
                Some(Value::Fill(f)) => Some(f),
                _ => None,
            },
            fill_opacity: match take(&mut values, "fill-opacity") {
                Some(Value::Opacity(o)) => Some(o),
                _ => None,
            },
            fill_rule: match take(&mut values, "fill-rule") {
                Some(Value::Rule(r)) => Some(r),
                _ => None,
            },
        };
        let missing = |attribute| found(ErrorKind::MissingAttribute, Some(attribute));
        let kind = match element {
            None => match take(&mut values, "viewBox") {
                Some(Value::Numbers(_)) => Kind::Container,
                _ => return Err(missing("viewBox")),
            },
            Some(Tag::G) => Kind::Container,
            Some(Tag::Defs) => Kind::Defs,
            Some(Tag::Use) => {
                let x = take_number(&mut values, "x").unwrap_or(0.0);
                let y = take_number(&mut values, "y").unwrap_or(0.0);
                match take(&mut values, "href") {
                    Some(Value::Target(target)) => Kind::Use { target, x, y },
                    _ => return Err(missing("href")),
                }
            }
            Some(Tag::Shape(shape)) => {
                let segments = match shape {
                    ElementKind::Path => match take(&mut values, "d") {
                        Some(Value::Path(p)) => p,
                        _ => return Err(missing("d")),
                    },
                    ElementKind::Polygon | ElementKind::Polyline => {
                        match take(&mut values, "points") {
                            Some(Value::Numbers(n)) => {
                                geometry::poly(&n, shape == ElementKind::Polygon)
                            }
                            _ => return Err(missing("points")),
                        }
                    }
                    ElementKind::Rect => {
                        let (x, y) = (
                            take_number(&mut values, "x").unwrap_or(0.0),
                            take_number(&mut values, "y").unwrap_or(0.0),
                        );
                        let (w, h) = (
                            take_number(&mut values, "width").unwrap_or(0.0),
                            take_number(&mut values, "height").unwrap_or(0.0),
                        );
                        let (rx, ry) = (
                            take_number(&mut values, "rx"),
                            take_number(&mut values, "ry"),
                        );
                        geometry::rect(x, y, w, h, rx, ry)
                            .ok_or_else(|| found(ErrorKind::InvalidValue, Some("width")))?
                    }
                    ElementKind::Circle | ElementKind::Ellipse => {
                        let (cx, cy) = (
                            take_number(&mut values, "cx").unwrap_or(0.0),
                            take_number(&mut values, "cy").unwrap_or(0.0),
                        );
                        let (rx, ry) = if shape == ElementKind::Circle {
                            let r = take_number(&mut values, "r").unwrap_or(0.0);
                            (r, r)
                        } else {
                            (
                                take_number(&mut values, "rx").unwrap_or(0.0),
                                take_number(&mut values, "ry").unwrap_or(0.0),
                            )
                        };
                        let attribute = if shape == ElementKind::Circle {
                            "r"
                        } else {
                            "rx"
                        };
                        geometry::ellipse(cx, cy, rx, ry)
                            .ok_or_else(|| found(ErrorKind::InvalidValue, Some(attribute)))?
                    }
                };
                Kind::Shape(shape, segments)
            }
            Some(tag @ (Tag::Linear | Tag::Radial)) => {
                let units = match take(&mut values, "gradientUnits") {
                    Some(Value::Units(u)) => u,
                    _ => Units::ObjectBoundingBox,
                };
                let transform = match take(&mut values, "gradientTransform") {
                    Some(Value::Transform(m)) => m,
                    _ => IDENTITY,
                };
                let spread = match take(&mut values, "spreadMethod") {
                    Some(Value::Spread(s)) => s,
                    _ => Spread::Pad,
                };
                let resolve = |c: Option<Coordinate>, default: f64, axis: Axis| match c {
                    None => default,
                    Some(Coordinate::Number(n)) => n,
                    Some(Coordinate::Percent(p)) => match units {
                        Units::ObjectBoundingBox => p / 100.0,
                        Units::UserSpaceOnUse => (p / 100.0) * self.reference(axis),
                    },
                };
                let paint = if tag == Tag::Linear {
                    let x1 = resolve(take_coordinate(&mut values, "x1"), 0.0, Axis::X);
                    let y1 = resolve(take_coordinate(&mut values, "y1"), 0.0, Axis::Y);
                    let x2 = resolve(
                        take_coordinate(&mut values, "x2"),
                        self.full(units, Axis::X),
                        Axis::X,
                    );
                    let y2 = resolve(take_coordinate(&mut values, "y2"), 0.0, Axis::Y);
                    Paint::Linear(LinearGradient {
                        x1,
                        y1,
                        x2,
                        y2,
                        units,
                        transform,
                        spread,
                        stops: Vec::new(),
                    })
                } else {
                    let cx = resolve(
                        take_coordinate(&mut values, "cx"),
                        self.half(units, Axis::X),
                        Axis::X,
                    );
                    let cy = resolve(
                        take_coordinate(&mut values, "cy"),
                        self.half(units, Axis::Y),
                        Axis::Y,
                    );
                    let r = resolve(
                        take_coordinate(&mut values, "r"),
                        self.half(units, Axis::R),
                        Axis::R,
                    );
                    let fx = resolve(take_coordinate(&mut values, "fx"), cx, Axis::X);
                    let fy = resolve(take_coordinate(&mut values, "fy"), cy, Axis::Y);
                    Paint::Radial(RadialGradient {
                        cx,
                        cy,
                        r,
                        fx,
                        fy,
                        units,
                        transform,
                        spread,
                        stops: Vec::new(),
                    })
                };
                Kind::Gradient(paint)
            }
            Some(Tag::Stop) => {
                let offset = match take(&mut values, "offset") {
                    Some(Value::Coordinate(Coordinate::Number(n))) => n,
                    Some(Value::Coordinate(Coordinate::Percent(p))) => p / 100.0,
                    _ => 0.0,
                };
                let color = match take(&mut values, "stop-color") {
                    Some(Value::Color(c)) => c,
                    _ => StopColor::Rgb([0, 0, 0]),
                };
                let opacity = match take(&mut values, "stop-opacity") {
                    Some(Value::Opacity(o)) => o,
                    _ => 1.0,
                };
                Kind::Stop(GradientStop {
                    offset,
                    color,
                    opacity,
                })
            }
        };
        Ok(Info { kind, own })
    }

    /// The reference length of a `userSpaceOnUse` percentage: the
    /// `viewBox` width, height, or √((w² + h²) / 2) (root ADR 0201).
    fn reference(&self, axis: Axis) -> f64 {
        let (w, h) = self.view_box_size();
        match axis {
            Axis::X => w,
            Axis::Y => h,
            Axis::R => value::sqrt((w * w + h * h) / 2.0),
        }
    }

    /// The default 100% of a coordinate in the gradient's units.
    fn full(&self, units: Units, axis: Axis) -> f64 {
        match units {
            Units::ObjectBoundingBox => 1.0,
            // (100 / 100) × ref is ref.
            Units::UserSpaceOnUse => self.reference(axis),
        }
    }

    /// The default 50% of a coordinate in the gradient's units.
    fn half(&self, units: Units, axis: Axis) -> f64 {
        match units {
            Units::ObjectBoundingBox => 0.5,
            Units::UserSpaceOnUse => (50.0 / 100.0) * self.reference(axis),
        }
    }

    fn view_box_size(&self) -> (f64, f64) {
        self.nodes
            .first()
            .and_then(|root| root.attr("viewBox"))
            .and_then(value::number_list)
            .and_then(|n| match *n {
                [_, _, w, h] => Some((w, h)),
                _ => None,
            })
            .unwrap_or((0.0, 0.0))
    }

    fn view_box(&self) -> ViewBox {
        let n = self
            .nodes
            .first()
            .and_then(|root| root.attr("viewBox"))
            .and_then(value::number_list)
            .unwrap_or_default();
        let at = |k: usize| n.get(k).copied().unwrap_or(0.0);
        ViewBox {
            min_x: at(0),
            min_y: at(1),
            width: at(2),
            height: at(3),
        }
    }

    /// Reads every element, finds cycles and expands the drawing.
    #[allow(clippy::indexing_slicing)] // Indices come from the scan.
    fn read(&self, budget: usize) -> Result<Document, Error> {
        let root = self.meta[0];
        if root.ns != Some(Ns::Svg) || root.local != "svg" {
            return Err(self.error(0, found(ErrorKind::Malformed, None)));
        }
        // The first per-element error in document order, which has the
        // smallest offset.
        let mut first: Option<(usize, Found)> = None;
        let mut infos: Vec<Info> = Vec::with_capacity(self.nodes.len());
        for i in 0..self.nodes.len() {
            let result = match self.malformed(i) {
                Some(f) => Err(f),
                None if self.meta[i].skipped => Ok(Info {
                    kind: Kind::Other,
                    own: Own::NONE,
                }),
                None => self.element(i),
            };
            let info = match result {
                Ok(info) => info,
                Err(f) => {
                    if first.is_none() {
                        first = Some((i, f));
                    }
                    self.fallback(i)
                }
            };
            infos.push(info);
        }
        let gradients = self.gradients(&infos);
        // Errors that are not per element: the smallest offset wins, and
        // the element's own errors win at the same offset.
        let other = match self.cycle(&infos) {
            Some(u) => Some((u, ErrorKind::CircularReference)),
            None => match self.expand(&infos, &gradients, budget) {
                Ok(shapes) => {
                    if let Some((i, f)) = first {
                        return Err(self.error(i, f));
                    }
                    return Ok(Document {
                        view_box: self.view_box(),
                        shapes,
                    });
                }
                Err(at) => Some((at, ErrorKind::TooComplex)),
            },
        };
        match (first, other) {
            (Some((i, f)), Some((j, _))) if i <= j => Err(self.error(i, f)),
            (_, Some((j, kind))) => Err(self.error(j, found(kind, None))),
            (Some((i, f)), None) => Err(self.error(i, f)),
            (None, None) => Ok(Document {
                view_box: self.view_box(),
                shapes: Vec::new(),
            }),
        }
    }

    /// What an element with an error keeps for the reference graph and
    /// the budget: a `g` keeps its children and a `use` its target, so
    /// that a cycle or an expansion before the error is still found.
    #[allow(clippy::indexing_slicing)] // Indices come from the scan.
    fn fallback(&self, i: usize) -> Info {
        let kind = match self.tag_of(i) {
            Some(Tag::G) => Kind::Container,
            Some(Tag::Use) => self.nodes[i]
                .attrs
                .iter()
                .filter(|&&(name, _)| self.accepted_name(i, Some(Tag::Use), name) == Some("href"))
                .find_map(|&(_, v)| self.use_target(value::trim(v)))
                .map_or(Kind::Other, |target| Kind::Use {
                    target,
                    x: 0.0,
                    y: 0.0,
                }),
            _ => Kind::Other,
        };
        Info {
            kind,
            own: Own::NONE,
        }
    }

    /// Each gradient with its stops, offsets clamped and never decreasing.
    fn gradients(&self, infos: &[Info]) -> BTreeMap<usize, Paint> {
        infos
            .iter()
            .enumerate()
            .filter_map(|(i, info)| match &info.kind {
                Kind::Gradient(paint) => {
                    let mut last = 0.0f64;
                    let stops: Vec<GradientStop> = xml::children(self.nodes, i)
                        .filter_map(|c| match &infos.get(c)?.kind {
                            Kind::Stop(stop) => Some(stop.clone()),
                            _ => None,
                        })
                        .map(|stop| {
                            last = stop.offset.clamp(0.0, 1.0).max(last);
                            GradientStop {
                                offset: last,
                                ..stop
                            }
                        })
                        .collect();
                    let mut paint = paint.clone();
                    match &mut paint {
                        Paint::Linear(g) => g.stops = stops,
                        Paint::Radial(g) => g.stops = stops,
                        _ => {}
                    }
                    Some((i, paint))
                }
                _ => None,
            })
            .collect()
    }

    /// The edges of the reference graph: the children of a `g` and the
    /// target of a `use`, outside skipped subtrees.
    fn edges(&self, infos: &[Info], i: usize) -> Vec<usize> {
        match infos.get(i).map(|info| &info.kind) {
            Some(Kind::Use { target, .. }) => alloc::vec![*target],
            Some(Kind::Container) if i != 0 => xml::children(self.nodes, i)
                .filter(|&c| self.meta.get(c).is_some_and(|m| !m.skipped))
                .collect(),
            _ => Vec::new(),
        }
    }

    /// The `use` with the smallest offset on a reference cycle, by
    /// Tarjan's strongly connected components (root ADR 0201).
    #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)] // Indices are below the node count.
    fn cycle(&self, infos: &[Info]) -> Option<usize> {
        const UNSEEN: usize = usize::MAX;
        let n = infos.len();
        let mut index = alloc::vec![UNSEEN; n];
        let mut low = alloc::vec![0usize; n];
        let mut on_stack = alloc::vec![false; n];
        let mut stack: Vec<usize> = Vec::new();
        let mut next = 0usize;
        let mut best: Option<usize> = None;
        let is_use = |i: usize| matches!(infos[i].kind, Kind::Use { .. });
        for start in (0..n).filter(|&i| is_use(i)) {
            if index[start] != UNSEEN {
                continue;
            }
            // Frames of (element, its edges, the next edge).
            let mut frames: Vec<(usize, Vec<usize>, usize)> = Vec::new();
            index[start] = next;
            low[start] = next;
            next += 1;
            stack.push(start);
            on_stack[start] = true;
            frames.push((start, self.edges(infos, start), 0));
            while let Some((v, edges, k)) = frames.last_mut() {
                let v = *v;
                if let Some(&w) = edges.get(*k) {
                    *k += 1;
                    if index[w] == UNSEEN {
                        index[w] = next;
                        low[w] = next;
                        next += 1;
                        stack.push(w);
                        on_stack[w] = true;
                        frames.push((w, self.edges(infos, w), 0));
                    } else if on_stack[w] {
                        low[v] = low[v].min(index[w]);
                    }
                    continue;
                }
                frames.pop();
                if let Some((parent, _, _)) = frames.last() {
                    low[*parent] = low[*parent].min(low[v]);
                }
                if low[v] == index[v] {
                    let mut component = Vec::new();
                    while let Some(w) = stack.pop() {
                        on_stack[w] = false;
                        component.push(w);
                        if w == v {
                            break;
                        }
                    }
                    let cyclic = component.len() > 1 || self.edges(infos, v).contains(&v);
                    if cyclic {
                        let first_use = component.iter().copied().filter(|&w| is_use(w)).min();
                        best = match (best, first_use) {
                            (Some(b), Some(u)) => Some(b.min(u)),
                            (b, u) => b.or(u),
                        };
                    }
                }
            }
        }
        best
    }

    /// Expands the drawing in document order with the budget of root
    /// ADR 0200 and the counted elements of root ADR 0201; `Err` names
    /// the element where the expansion stopped.
    #[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)] // Indices come from the scan; counts stay below the budget plus one shape.
    fn expand(
        &self,
        infos: &[Info],
        gradients: &BTreeMap<usize, Paint>,
        budget: usize,
    ) -> Result<Vec<Shape>, usize> {
        struct Task {
            node: usize,
            style: Style,
            draw: bool,
            /// The innermost `use` being expanded, and the number of
            /// `use` elements being expanded.
            within: Option<usize>,
            depth: usize,
        }
        let mut shapes = Vec::new();
        let mut count = 0usize;
        let mut tasks = alloc::vec![Task {
            node: 0,
            style: Style::ROOT,
            draw: true,
            within: None,
            depth: 0,
        }];
        let children = |task: &Task, style: Style, draw: bool, tasks: &mut Vec<Task>| {
            let start = tasks.len();
            tasks.extend(
                xml::children(self.nodes, task.node)
                    .filter(|&c| !self.meta[c].skipped)
                    .map(|c| Task {
                        node: c,
                        style,
                        draw,
                        within: task.within,
                        depth: task.depth,
                    }),
            );
            tasks[start..].reverse();
        };
        while let Some(task) = tasks.pop() {
            let info = &infos[task.node];
            match &info.kind {
                Kind::Container => {
                    if task.within.is_some() {
                        count += 1;
                        if count > budget {
                            return Err(task.within.unwrap_or(task.node));
                        }
                    }
                    let style = task.style.apply(&info.own);
                    children(&task, style, task.draw, &mut tasks);
                }
                Kind::Defs => {
                    let style = task.style.apply(&info.own);
                    children(&task, style, false, &mut tasks);
                }
                Kind::Use { target, x, y } => {
                    count += 1;
                    if count > budget || task.depth >= USE_DEPTH {
                        return Err(task.node);
                    }
                    let mut style = task.style.apply(&info.own);
                    style.matrix = compose(style.matrix, translate(*x, *y));
                    tasks.push(Task {
                        node: *target,
                        style,
                        draw: task.draw,
                        within: Some(task.node),
                        depth: task.depth + 1,
                    });
                }
                Kind::Shape(element, local) => {
                    if task.within.is_some() {
                        count += 1;
                    }
                    if task.draw {
                        let style = task.style.apply(&info.own);
                        let fill = match style.fill {
                            None => Paint::Solid([0, 0, 0]),
                            Some(Fill::None) => Paint::None,
                            Some(Fill::Solid(c)) => Paint::Solid(c),
                            Some(Fill::Current) => Paint::CurrentColor,
                            Some(Fill::Gradient(g)) => {
                                gradients.get(&g).cloned().unwrap_or(Paint::None)
                            }
                        };
                        count += local.len()
                            + match &fill {
                                Paint::Linear(g) => g.stops.len(),
                                Paint::Radial(g) => g.stops.len(),
                                _ => 0,
                            };
                        if count > budget {
                            return Err(task.within.unwrap_or(task.node));
                        }
                        shapes.push(Shape {
                            element: *element,
                            segments: local
                                .iter()
                                .map(|s| geometry::map_segment(style.matrix, s))
                                .collect(),
                            transform: style.matrix,
                            bounds: geometry::bounds(local),
                            fill,
                            fill_opacity: style.fill_opacity.unwrap_or(1.0),
                            fill_rule: style.fill_rule.unwrap_or(FillRule::NonZero),
                        });
                    } else if count > budget {
                        return Err(task.within.unwrap_or(task.node));
                    }
                }
                Kind::Gradient(_) | Kind::Stop(_) | Kind::Other => {}
            }
        }
        Ok(shapes)
    }
}

#[derive(Clone, Copy)]
enum Axis {
    X,
    Y,
    R,
}
