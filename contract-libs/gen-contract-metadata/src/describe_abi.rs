use crate::abi::abi_v1::{AbiValueType, PrimitiveType};
#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};

/// Trait for types that can describe their ABI layout.
///
/// Implementations must be deterministic and stable across compilations.
pub trait DescribeAbi {
    /// Describe this type as an [`AbiValueType`].
    ///
    /// # Returns
    ///
    /// The ABI layout description for `Self`.
    ///
    /// # Panics
    ///
    /// Must not panic.
    fn describe() -> AbiValueType;
}

/// Implements `DescribeAbi` for a primitive type.
///
/// Generates an implementation that returns `AbiValueType::primitive`
/// with the specified `PrimitiveType` variant.
///
/// # Arguments
///
/// * `$type` - The Rust primitive type to implement `DescribeAbi` for
/// * `$primitive` - The corresponding `PrimitiveType` variant
macro_rules! impl_primitive {
    ($type:ty, $primitive:expr) => {
        impl DescribeAbi for $type {
            fn describe() -> AbiValueType {
                AbiValueType::primitive($primitive)
            }
        }
    };
}

impl_primitive!(bool, PrimitiveType::Bool);
impl_primitive!(u8, PrimitiveType::U8);
impl_primitive!(u16, PrimitiveType::U16);
impl_primitive!(u32, PrimitiveType::U32);
impl_primitive!(u64, PrimitiveType::U64);
impl_primitive!(u128, PrimitiveType::U128);
impl_primitive!(i8, PrimitiveType::I8);
impl_primitive!(i16, PrimitiveType::I16);
impl_primitive!(i32, PrimitiveType::I32);
impl_primitive!(i64, PrimitiveType::I64);
impl_primitive!(i128, PrimitiveType::I128);
impl_primitive!(String, PrimitiveType::String);

/// Implements `DescribeAbi` for fixed-size arrays.
///
/// Note: The ABI model stores array lengths as `u32`. Arrays with length > `u32::MAX` are not
/// representable and will produce a compile-time error when this implementation is instantiated.
impl<T: DescribeAbi, const N: usize> DescribeAbi for [T; N] {
    fn describe() -> AbiValueType {
        let _: () = const {
            // This is a compile-time check to ensure that the array length is not too large to be represented as a `u32`.
            if N > u32::MAX as usize {
                panic!("ABI only supports fixed-size arrays up to u32::MAX elements");
            }
        };

        AbiValueType::array(T::describe(), N as u32)
    }
}

impl<T: DescribeAbi> DescribeAbi for Vec<T> {
    fn describe() -> AbiValueType {
        AbiValueType::vector(T::describe())
    }
}

impl<T: DescribeAbi> DescribeAbi for Option<T> {
    fn describe() -> AbiValueType {
        AbiValueType::option(T::describe())
    }
}
