use core::{error::Error, fmt, marker::PhantomData};

/// Unified error type for parsing big-number primitives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ParseError<T>
where
    T: fmt::Debug,
{
    /// Invalid hex string.
    InvalidHex,
    /// Invalid decimal string format (for `U256`).
    InvalidFormat,
    /// Number too large to fit in target type.
    Overflow,
    /// Empty string provided.
    EmptyString,
    /// Invalid length for the parsed value.
    InvalidLength,
    /// Invalid character in the input.
    InvalidCharacter,
    /// Phantom marker to keep the type parameter.
    _Phantom(PhantomData<T>),
}

impl<T> fmt::Display for ParseError<T>
where
    T: fmt::Debug,
{
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ParseError::InvalidHex => write!(f, "Invalid hex string"),
            ParseError::InvalidFormat => write!(f, "Invalid decimal string format"),
            ParseError::Overflow => write!(f, "Number too large to fit in target type"),
            ParseError::EmptyString => write!(f, "Empty string provided"),
            ParseError::InvalidLength => write!(f, "Invalid length for hash"),
            ParseError::InvalidCharacter => write!(f, "Invalid character in string"),
            ParseError::_Phantom(_) => unreachable!(),
        }
    }
}

/// Type alias for `U256` parsing errors.
pub type U256ParseError = ParseError<crate::u256::U256>;
/// Type alias for `H160` parsing errors.
pub type H160ParseError = ParseError<crate::hash_types::H160>;
/// Type alias for `H256` parsing errors.
pub type H256ParseError = ParseError<crate::hash_types::H256>;
/// Type alias for `EntityId` parsing errors.
pub type EntityIdParseError = ParseError<crate::entity_id::EntityId>;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct IncrementError<T: fmt::Display> {
    pub value: T,
}

impl<T: fmt::Display> fmt::Display for IncrementError<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Increment would overflow: {}", self.value)
    }
}

impl<T: fmt::Display + fmt::Debug> Error for IncrementError<T> {}
