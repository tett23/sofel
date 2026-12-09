//! Index of SVG elements for glyph selection and local fragment references.
use super::{ParseError, attr, attributes};
use alloc::{collections::BTreeMap, vec::Vec};

pub(crate) struct Node<'a> {
    pub name: &'a str,
    pub attrs: Vec<(&'a str, &'a str)>,
    pub parent: Option<usize>,
    pub content_len: usize,
    pub accessible: bool,
    pub glyph_scope: Option<usize>,
    /// The byte position of the element's `<` (root ADR 0200).
    pub offset: usize,
    /// Whether the attribute list breaks the attribute grammar: a value
    /// without quotes, an attribute without `=`, two attributes with the
    /// same name, or two attributes without white space between them
    /// (root ADR 0200). The callers of [`Document::parse`] do not read it.
    pub attr_fault: bool,
    end: usize,
}

impl<'a> Node<'a> {
    pub fn attr(&self, name: &str) -> Option<&'a str> {
        attr(&self.attrs, name)
    }

    /// An inline style declaration takes precedence over its presentation attribute.
    pub fn property(&self, name: &str) -> Option<&'a str> {
        self.attr("style")
            .into_iter()
            .flat_map(|style| style.split(';'))
            .rev()
            .filter_map(|entry| entry.split_once(':'))
            .find(|(key, _)| key.trim() == name)
            .map(|(_, value)| value.trim())
            .or_else(|| self.attr(name))
    }
}

/// The kind of a lexical error of [`scan`] (root ADR 0201).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fault {
    /// Not UTF-8, empty, an unterminated tag, an unmatched end tag, a
    /// declaration such as DOCTYPE, or a second root element.
    Malformed,
    /// Elements nested deeper than 64, or more than 65,536 elements.
    TooComplex,
}

/// The first lexical error of a document, in document order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ScanError<'a> {
    pub fault: Fault,
    /// The byte position where the error was found.
    pub offset: usize,
    /// The element the error belongs to, or empty.
    pub element: &'a str,
}

fn malformed<'a>(offset: usize) -> ScanError<'a> {
    ScanError {
        fault: Fault::Malformed,
        offset,
        element: "",
    }
}

/// Splits a document into its elements in document order with the
/// lexical checks only; neither the root's name nor the IDs are checked.
/// Shared by [`Document::parse`] and `file::parse` (root ADR 0200).
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)] // All slices terminate at ASCII delimiters; indices come from the loop.
pub(crate) fn scan(data: &[u8]) -> Result<Vec<Node<'_>>, ScanError<'_>> {
    let mut text = core::str::from_utf8(data).map_err(|e| malformed(e.valid_up_to()))?;
    let total = text.len();
    let mut nodes: Vec<Node<'_>> = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    while let Some((_, rest)) = text.split_once('<') {
        let offset = total - rest.len() - 1;
        if let Some(body) = rest.strip_prefix("!--") {
            text = body.split_once("-->").ok_or(malformed(offset))?.1;
            continue;
        }
        if let Some(body) = rest.strip_prefix("![CDATA[") {
            text = body.split_once("]]>").ok_or(malformed(offset))?.1;
            continue;
        }
        if let Some(body) = rest.strip_prefix('?') {
            text = body.split_once("?>").ok_or(malformed(offset))?.1;
            continue;
        }
        // DTDs and external entities are outside the OT-SVG input subset.
        if rest.starts_with('!') {
            return Err(malformed(offset));
        }
        let mut quote = None;
        let end = rest
            .bytes()
            .position(|b| {
                if let Some(q) = quote {
                    if q == b {
                        quote = None;
                    }
                } else if b == b'\'' || b == b'"' {
                    quote = Some(b);
                } else if b == b'>' {
                    return true;
                }
                false
            })
            .ok_or(malformed(offset))?;
        let tag = rest[..end].trim();
        text = &rest[end + 1..];
        if let Some(close) = tag.strip_prefix('/') {
            let i = stack.pop().ok_or(malformed(offset))?;
            if nodes[i].name != close.trim() {
                return Err(malformed(offset));
            }
            nodes[i].end = nodes.len();
            continue;
        }
        let content = tag.trim_end_matches('/').trim_end();
        let name = content
            .split_ascii_whitespace()
            .next()
            .ok_or(malformed(offset))?;
        let parent = stack.last().copied();
        if parent.is_none() && !nodes.is_empty() {
            return Err(ScanError {
                element: name,
                ..malformed(offset)
            });
        }
        if stack.len() >= 64 || nodes.len() >= 65_536 {
            return Err(ScanError {
                fault: Fault::TooComplex,
                offset,
                element: name,
            });
        }
        let attrs = attributes(content);
        let i = nodes.len();
        // Descendants of script, metadata and foreign content do not
        // provide glyphs or resources, even when addressed by ID.
        let accessible = parent.is_none_or(|n| {
            nodes[n].accessible
                && matches!(
                    nodes[n].name,
                    "svg"
                        | "g"
                        | "defs"
                        | "symbol"
                        | "clipPath"
                        | "linearGradient"
                        | "radialGradient"
                )
        });
        let id = attr(&attrs, "id");
        let is_glyph = id
            .and_then(|v| v.strip_prefix("glyph"))
            .is_some_and(|v| !v.is_empty() && v.bytes().all(|b| b.is_ascii_digit()));
        let inherited_scope = parent.and_then(|n| nodes[n].glyph_scope);
        let glyph_scope = if is_glyph { Some(i) } else { inherited_scope };
        nodes.push(Node {
            name,
            accessible,
            glyph_scope,
            content_len: content.len(),
            attr_fault: attribute_fault(content),
            attrs,
            parent,
            offset,
            end: i + 1,
        });
        if !tag.ends_with('/') {
            stack.push(i);
        }
    }
    if !stack.is_empty() || nodes.is_empty() {
        return Err(malformed(total));
    }
    Ok(nodes)
}

/// Whether the attributes of a tag's content (without its `/`) break the
/// grammar `name = "value"` or `name = 'value'`, each attribute preceded
/// by white space and each name written once.
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)] // Each index is checked against the length.
fn attribute_fault(content: &str) -> bool {
    let bytes = content.as_bytes();
    let skip_space = |mut i: usize| {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        i
    };
    let mut names: Vec<&str> = Vec::new();
    let mut i = content
        .find(|c: char| c.is_ascii_whitespace())
        .unwrap_or(content.len());
    while i < bytes.len() {
        let start = skip_space(i);
        if start == bytes.len() {
            return false;
        }
        if start == i {
            // No white space before this attribute.
            return true;
        }
        let mut j = start;
        while j < bytes.len()
            && !bytes[j].is_ascii_whitespace()
            && !matches!(bytes[j], b'=' | b'"' | b'\'' | b'/' | b'<' | b'>')
        {
            j += 1;
        }
        let name = &content[start..j];
        if name.is_empty() || names.contains(&name) {
            return true;
        }
        names.push(name);
        j = skip_space(j);
        if bytes.get(j) != Some(&b'=') {
            return true;
        }
        j = skip_space(j + 1);
        let Some(&quote @ (b'"' | b'\'')) = bytes.get(j) else {
            return true;
        };
        let Some(len) = bytes[j + 1..].iter().position(|&b| b == quote) else {
            return true;
        };
        i = j + len + 2;
    }
    false
}

/// The children of `i` among the elements of [`scan`].
#[allow(clippy::indexing_slicing, clippy::arithmetic_side_effects)] // Indices and subtree ends come from the parser.
pub(crate) fn children<'n>(nodes: &'n [Node<'_>], i: usize) -> impl Iterator<Item = usize> + 'n {
    let end = nodes[i].end;
    core::iter::successors((i + 1 < end).then_some(i + 1), move |&n| {
        let next = nodes[n].end;
        (next < end).then_some(next)
    })
}

pub(crate) struct Document<'a> {
    pub nodes: Vec<Node<'a>>,
    ids: BTreeMap<(Option<usize>, &'a str), usize>,
}

impl<'a> Document<'a> {
    pub fn parse(data: &'a [u8]) -> Result<Self, ParseError> {
        let nodes = scan(data).map_err(|_| ParseError)?;
        let mut ids = BTreeMap::new();
        for (i, node) in nodes.iter().enumerate() {
            if node.accessible
                && let Some(id) = node.attr("id")
            {
                // A glyph element registers its own ID outside any scope.
                let scope = node.glyph_scope.filter(|&scope| scope != i);
                if ids.insert((scope, id), i).is_some() {
                    return Err(ParseError);
                }
            }
        }
        if nodes.first().is_none_or(|n| n.name != "svg") {
            return Err(ParseError);
        }
        Ok(Self { nodes, ids })
    }

    pub fn lookup(&self, scope: Option<usize>, id: &str) -> Option<usize> {
        self.ids
            .get(&(scope, id))
            .or_else(|| self.ids.get(&(None, id)))
            .copied()
    }

    pub fn children(&self, i: usize) -> impl Iterator<Item = usize> + '_ {
        children(&self.nodes, i)
    }
}
