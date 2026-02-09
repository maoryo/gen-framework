//! Derive macros for `gen-contract-metadata`.
//!
//! # DescribeAbi Derive Macro
//!
//! The `DescribeAbi` derive macro automatically generates ABI layout information
//! for structs and enums.
//!
//! ## Supported Types
//!
//! ### Structs
//!
//! - **Named fields**: Generated as `AbiValueType::Struct` with named fields
//! - **Tuple structs**: Generated as `AbiValueType::Tuple` (including single-field new-types)
//! - **Unit structs**: Generated as `AbiValueType::Struct` with no fields
//!
//! ### Enums
//!
//! - **Unit variants**: Generated as unit variants
//! - **Tuple variants**: Generated as tuple variants with element types
//! - **Named variants**: Generated as named variants with fields
//!
//! ## Examples
//!
//! ```ignore
//! use gen_contract_metadata_macros::DescribeAbi;
//!
//! // Named field struct
//! #[derive(DescribeAbi)]
//! struct Config {
//!     timeout: u64,
//!     enabled: bool,
//! }
//!
//! // Newtype (single-field tuple struct) - generates a 1-element tuple
//! #[derive(DescribeAbi)]
//! struct UserId(u64);
//!
//! // Enum with mixed variants
//! #[derive(DescribeAbi)]
//! enum Status {
//!     Active,
//!     Pending { count: u32 },
//!     Error(String),
//! }
//! ```
//!
//! ## Span Strategy
//!
//! We use `Span::call_site()` for user-facing errors and to attribute generated
//! impls to the caller location. All generated paths are fully qualified to avoid
//! hygiene issues.

use proc_macro::TokenStream;

mod describe_abi_derive;

/// Derives `DescribeAbi` for structs and enums to generate ABI layouts.
///
/// This macro generates an implementation of the `DescribeAbi` trait, which provides
/// the `describe()` method that returns the ABI layout for the type.
///
/// ## Struct Handling
///
/// - Named field structs become `AbiValueType::Struct`
/// - Tuple structs (including new-types) become `AbiValueType::Tuple`
/// - Unit structs become empty `AbiValueType::Struct`
///
/// ## Enum Handling
///
/// All enum variants are supported (unit, tuple, and named).
///
/// ## Generics
///
/// Generic types are supported. Type parameters automatically get a `DescribeAbi` bound.
#[proc_macro_derive(DescribeAbi)]
pub fn derive_describe_abi(input: TokenStream) -> TokenStream {
    describe_abi_derive::derive_describe_abi(input)
}
