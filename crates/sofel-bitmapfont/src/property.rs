//! The properties of a BDF or PCF face, kept as FreeType keeps them
//! (root ADR 0193).

use alloc::vec::Vec;

/// A BDF or PCF property value, as FreeType's `FT_Get_BDF_Property`
/// gives it (root ADR 0193).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BdfProperty<'a> {
    /// A string. `None` is a BDF atom with an empty value, which FreeType
    /// keeps as NULL.
    Atom(Option<&'a [u8]>),
    /// A signed integer, cut to 32 bits.
    Integer(i32),
    /// An unsigned integer, cut to 32 bits (BDF only).
    Cardinal(u32),
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Value {
    Atom(Option<Vec<u8>>),
    Integer(i32),
    Cardinal(u32),
}

impl Value {
    fn borrow(&self) -> BdfProperty<'_> {
        match self {
            Self::Atom(atom) => BdfProperty::Atom(atom.as_deref()),
            Self::Integer(value) => BdfProperty::Integer(*value),
            Self::Cardinal(value) => BdfProperty::Cardinal(*value),
        }
    }
}

impl From<BdfProperty<'_>> for Value {
    fn from(value: BdfProperty<'_>) -> Self {
        match value {
            BdfProperty::Atom(atom) => Self::Atom(atom.map(<[u8]>::to_vec)),
            BdfProperty::Integer(value) => Self::Integer(value),
            BdfProperty::Cardinal(value) => Self::Cardinal(value),
        }
    }
}

/// The properties of a face in file order, each name once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Properties(Vec<(Vec<u8>, Value)>);

/// Which value a repeated name keeps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Repeat {
    /// The later value replaces the earlier one, in place (BDF).
    Last,
    /// The earlier value stays (PCF).
    First,
}

impl Properties {
    /// Adds a property, or handles a repeated name as `repeat` says.
    pub(crate) fn add(&mut self, name: &[u8], value: BdfProperty<'_>, repeat: Repeat) {
        match self
            .0
            .iter_mut()
            .find(|(known, _)| known.as_slice() == name)
        {
            Some((_, old)) if repeat == Repeat::Last => *old = value.into(),
            Some(_) => {}
            None => self.0.push((name.to_vec(), value.into())),
        }
    }

    /// The value of the property `name`.
    pub(crate) fn get(&self, name: &[u8]) -> Option<BdfProperty<'_>> {
        self.0
            .iter()
            .find(|(known, _)| known.as_slice() == name)
            .map(|(_, value)| value.borrow())
    }

    /// `CHARSET_ENCODING` and `CHARSET_REGISTRY` when both are strings.
    /// A BDF atom with no value does not count.
    pub(crate) fn charset_id(&self) -> Option<(&[u8], &[u8])> {
        let atom = |name: &[u8]| match self.get(name)? {
            BdfProperty::Atom(atom) => atom,
            _ => None,
        };
        Some((atom(b"CHARSET_ENCODING")?, atom(b"CHARSET_REGISTRY")?))
    }
}
