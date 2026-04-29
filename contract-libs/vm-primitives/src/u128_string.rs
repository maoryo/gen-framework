//! Wire-format type for u128 values serialized as decimal strings.

use gen_serialization::define_numeric_string;

define_numeric_string! {
    /// A u128 value that serializes as a decimal string.
    ///
    /// Deserialization expects a string and rejects numeric inputs
    /// to ensure the caller does not lose precision.
    pub struct U128String(u128);
}

impl From<u64> for U128String {
    fn from(value: u64) -> Self {
        Self(u128::from(value))
    }
}
