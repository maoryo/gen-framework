//! Wire-format type for u64 values serialized as decimal strings.

use gen_serialization::define_numeric_string;

define_numeric_string! {
    /// A u64 value that serializes as a decimal string.
    ///
    /// Deserialization expects a string and rejects numeric inputs
    /// to ensure the caller does not lose precision.
    pub struct U64String(u64);
}
