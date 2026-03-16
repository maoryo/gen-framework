use crate::abi::abi_v1::{AbiTypeDefinition, AbiTypeInfo, AbiValueType, PrimitiveType, TypeName};
#[cfg(not(feature = "std"))]
use alloc::{
    boxed::Box,
    collections::{BTreeMap, BTreeSet, VecDeque},
    string::String,
    vec,
    vec::Vec,
};
use bytes::Bytes;
#[cfg(feature = "std")]
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

/// Trait for types that can describe their ABI representation.
///
/// This trait enables cross-crate ABI generation by allowing types to
/// carry their own schema metadata. Types can either:
/// 1. Be parsed locally by the contract macro (same crate)
/// 2. Implement this trait for cross-crate usage (typically via `#[derive(DescribeAbi)]`)
///
/// ## Design
///
/// The model I'm running is: reference–definition–collection.
///
/// The trait has two methods:
///
/// - [`describe`](Self::describe): Returns both the **type reference** (how this type
///   appears when used as a field/parameter) and the **type definition** (the full
///   structural layout for the ABI types table). Primitives and collections return
///   `definition = None`.
///
/// - [`collect_definitions`](Self::collect_definitions): Recursively gathers this
///   type's definition and all nested type definitions into a collector.
///
/// Implementations must be deterministic and stable across compilations.
pub trait DescribeAbi {
    /// Returns the ABI type info for this type, containing both reference and definition.
    ///
    /// ## Reference
    ///
    /// The `reference` field describes how this type appears when used:
    /// - **Primitives**: `Primitive(U64)`, `Primitive(Bool)`, etc.
    /// - **Named types** (structs, enums): `Named("TypeName")`
    /// - **Collections**: the wrapper with inner types referenced, e.g.
    ///   `Vector(Named("Foo"))`, `Option(Primitive(U32))`, `Map(Primitive(String), Named("Bar"))`
    /// - **Tuples**: `Tuple([...element references...])`
    /// - **Arrays**: `Array { inner: ..., length: N }`
    ///
    /// ## Definition
    ///
    /// The `definition` field contains the full structural layout:
    /// - `Some(AbiTypeDefinition)` — for structs and enums that need a definition in the
    ///   ABI types table.
    /// - `None` — for primitives, collections, and tuples, which are described inline.
    ///
    /// # Panics
    ///
    /// Must not panic.
    fn describe() -> AbiTypeInfo;

    /// Recursively collects this type's definition and all nested type definitions.
    ///
    /// Implementations should add their own definition first (to guard against infinite
    /// recursion in self-referential types), then recurse into field/variant types.
    /// Deduplication is performed by type name via the `BTreeMap` key.
    ///
    /// # Arguments
    ///
    /// * `collector` - Accumulator for type definitions keyed by type name. Using a
    ///   `BTreeMap` gives O(log n) dedup and deterministic sorted output.
    fn collect_definitions(collector: &mut BTreeMap<TypeName, AbiTypeDefinition>) {
        if let Some(def) = Self::describe().definition {
            collector.entry(def.name.clone()).or_insert(def);
        }
    }

    /// Hidden method that suppresses `dead_code` warnings on types annotated
    /// with `#[derive(DescribeAbi)]`.
    ///
    /// The derive macro overrides this with a destructure of all fields/variants,
    /// which the compiler considers a "use" since trait methods are potentially
    /// callable. This is the same technique used by `serde::Serialize`.
    ///
    /// Manual implementors should NOT override this method.
    #[doc(hidden)]
    fn __abi_fields_in_use(&self) {}
}

// =============================================================================
// Primitives
// =============================================================================

macro_rules! impl_primitive {
    ($type:ty, $primitive:expr) => {
        impl DescribeAbi for $type {
            fn describe() -> AbiTypeInfo {
                AbiTypeInfo::reference_only(AbiValueType::primitive($primitive))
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

// =============================================================================
// Fixed-size arrays
// =============================================================================

/// Note: The ABI model stores array lengths as `u32`. Arrays with length > `u32::MAX` are not
/// representable and will produce a compile-time error when this implementation is instantiated.
impl<T: DescribeAbi, const N: usize> DescribeAbi for [T; N] {
    fn describe() -> AbiTypeInfo {
        let _: () = const {
            if N > u32::MAX as usize {
                panic!("ABI only supports fixed-size arrays up to u32::MAX elements");
            }
        };
        AbiTypeInfo::reference_only(AbiValueType::array(T::describe().reference, N as u32))
    }

    fn collect_definitions(collector: &mut BTreeMap<TypeName, AbiTypeDefinition>) {
        T::collect_definitions(collector);
    }
}

// =============================================================================
// Wrapper collections (transparent — delegate fully to inner type)
// =============================================================================

impl<T: DescribeAbi> DescribeAbi for Box<T> {
    fn describe() -> AbiTypeInfo {
        T::describe()
    }

    fn collect_definitions(collector: &mut BTreeMap<TypeName, AbiTypeDefinition>) {
        T::collect_definitions(collector);
    }
}

// =============================================================================
// Single-type-parameter collections
// =============================================================================

macro_rules! impl_single_collection {
    (vector: $($ty:ty),+ $(,)?) => {
        $(
            impl<T: DescribeAbi> DescribeAbi for $ty {
                fn describe() -> AbiTypeInfo {
                    AbiTypeInfo::reference_only(AbiValueType::vector(T::describe().reference))
                }

                fn collect_definitions(collector: &mut BTreeMap<TypeName, AbiTypeDefinition>) {
                    T::collect_definitions(collector);
                }
            }
        )+
    };
    (set: $($ty:ty),+ $(,)?) => {
        $(
            impl<T: DescribeAbi> DescribeAbi for $ty {
                fn describe() -> AbiTypeInfo {
                    AbiTypeInfo::reference_only(AbiValueType::set(T::describe().reference))
                }

                fn collect_definitions(collector: &mut BTreeMap<TypeName, AbiTypeDefinition>) {
                    T::collect_definitions(collector);
                }
            }
        )+
    };
}

impl_single_collection!(vector: Vec<T>, VecDeque<T>);
impl_single_collection!(set: BTreeSet<T>);

#[cfg(feature = "std")]
impl_single_collection!(set: HashSet<T>);

impl DescribeAbi for Bytes {
    fn describe() -> AbiTypeInfo {
        AbiTypeInfo::reference_only(AbiValueType::vector(AbiValueType::primitive(
            PrimitiveType::U8,
        )))
    }
}

impl<T: DescribeAbi> DescribeAbi for Option<T> {
    fn describe() -> AbiTypeInfo {
        AbiTypeInfo::reference_only(AbiValueType::option(T::describe().reference))
    }

    fn collect_definitions(collector: &mut BTreeMap<TypeName, AbiTypeDefinition>) {
        T::collect_definitions(collector);
    }
}

// =============================================================================
// Map collections
// =============================================================================

macro_rules! impl_map_collection {
    ($($ty:ty),+ $(,)?) => {
        $(
            impl<K: DescribeAbi, V: DescribeAbi> DescribeAbi for $ty {
                fn describe() -> AbiTypeInfo {
                    AbiTypeInfo::reference_only(AbiValueType::map(
                        K::describe().reference,
                        V::describe().reference,
                    ))
                }

                fn collect_definitions(collector: &mut BTreeMap<TypeName, AbiTypeDefinition>) {
                    K::collect_definitions(collector);
                    V::collect_definitions(collector);
                }
            }
        )+
    };
}

impl_map_collection!(BTreeMap<K, V>);

#[cfg(feature = "std")]
impl_map_collection!(HashMap<K, V>);

// =============================================================================
// Tuples
// =============================================================================

impl DescribeAbi for () {
    fn describe() -> AbiTypeInfo {
        AbiTypeInfo::reference_only(AbiValueType::tuple(vec![]))
    }
}

macro_rules! impl_tuple {
    ($($T:ident),+) => {
        impl<$($T: DescribeAbi),+> DescribeAbi for ($($T,)+) {
            fn describe() -> AbiTypeInfo {
                AbiTypeInfo::reference_only(AbiValueType::tuple(vec![$($T::describe().reference),+]))
            }

            fn collect_definitions(collector: &mut BTreeMap<TypeName, AbiTypeDefinition>) {
                $($T::collect_definitions(collector);)+
            }
        }
    };
}

// Rust does not support variadic generics, so tuple trait impls must be stamped
// out for each arity individually. The standard library does the same for traits
// like `Debug`, `Hash`, `PartialEq`, etc. (up to 12 elements).
impl_tuple!(A);
impl_tuple!(A, B);
impl_tuple!(A, B, C);
impl_tuple!(A, B, C, D);
impl_tuple!(A, B, C, D, E);
impl_tuple!(A, B, C, D, E, F);
impl_tuple!(A, B, C, D, E, F, G);
impl_tuple!(A, B, C, D, E, F, G, H);
impl_tuple!(A, B, C, D, E, F, G, H, I);
impl_tuple!(A, B, C, D, E, F, G, H, I, J);
impl_tuple!(A, B, C, D, E, F, G, H, I, J, K);
impl_tuple!(A, B, C, D, E, F, G, H, I, J, K, L);
