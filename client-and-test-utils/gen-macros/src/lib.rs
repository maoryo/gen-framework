//! Genie Procedural Macros
//!
//! This crate provides the macro system for the Genie framework.
//! It simplifies contract development by providing a unified approach where
//! everything is generated directly from component implementations with
//! automatic infrastructure generation including routers, clients, and installers.

mod abi;
mod abi_generation;
mod async_generation;
mod attribute_names;
mod contract_entry_point;
mod contract_macro;
mod error_type_macro;
mod event_type_macro;
mod parse_permission_macro;
mod utils;

use crate::async_generation::handle_entry_function;
use crate::attribute_names::{DEPLOY, INSTALL, INSTALLATION_REQUEST, OWNER, PRIVATE, PUBLIC, VIEW};
use proc_macro::TokenStream;

#[proc_macro_attribute]
pub fn contract(attr: TokenStream, item: TokenStream) -> TokenStream {
    contract_macro::contract_macro_impl(attr.into(), item.into()).into()
}

/// Read-only methods that can't mutate storage
#[proc_macro_attribute]
pub fn view(attr: TokenStream, item: TokenStream) -> TokenStream {
    handle_entry_function(attr.into(), item.into(), VIEW).into()
}

/// Methods accessible only by the component owner
#[proc_macro_attribute]
pub fn owner(attr: TokenStream, item: TokenStream) -> TokenStream {
    handle_entry_function(attr.into(), item.into(), OWNER).into()
}

/// Public methods accessible by any caller
#[proc_macro_attribute]
pub fn public(attr: TokenStream, item: TokenStream) -> TokenStream {
    handle_entry_function(attr.into(), item.into(), PUBLIC).into()
}

/// Private methods that can only be called by the root component of the same contract
#[proc_macro_attribute]
pub fn private(attr: TokenStream, item: TokenStream) -> TokenStream {
    handle_entry_function(attr.into(), item.into(), PRIVATE).into()
}

/// Installation method that runs when the component is installed
#[proc_macro_attribute]
pub fn install(attr: TokenStream, item: TokenStream) -> TokenStream {
    handle_entry_function(attr.into(), item.into(), INSTALL).into()
}

/// Deployment method that runs when the root component is deployed
#[proc_macro_attribute]
pub fn deploy(attr: TokenStream, item: TokenStream) -> TokenStream {
    handle_entry_function(attr.into(), item.into(), DEPLOY).into()
}

/// Installation request handler for root components
///
/// This macro marks a function that handles component installation requests.
/// The function signature must be:
/// ```rust,ignore
/// #[installation_request]
/// pub async fn installation_request(
///     &mut self,
///     _component_type: YourComponentsEnum,
/// ) -> Result<YourReturnType> {
///     // implementation
/// }
/// ```
///
/// The macro automatically:
/// - Extracts `YourComponentsEnum` from the first parameter after &mut self
/// - Extracts `YourReturnType` from the return type Result<YourReturnType>
/// - Validates that #[install] functions use `super::root::YourReturnType` or just `YourReturnType` as their first parameter
///   (the macro auto-generates `use super::root::YourReturnType;` for non-root components)
/// - When `installation_request` returns `Result<()>`, the #[install] function's first parameter can be omitted entirely
///   or explicitly declared as `()`. Both `fn install()` and `fn install(_data: ())` are valid.
#[proc_macro_attribute]
pub fn installation_request(attr: TokenStream, item: TokenStream) -> TokenStream {
    handle_entry_function(attr.into(), item.into(), INSTALLATION_REQUEST).into()
}

/// Gas configuration attribute for setting min/max gas limits on entry points
/// Can be used standalone with any entry point attribute
#[proc_macro_attribute]
pub fn gas(_attr: TokenStream, item: TokenStream) -> TokenStream {
    // Gas attribute is parsed by the contract macro during component extraction
    // This is just a pass-through marker attribute
    item
}

/// Opt out of the contract macro error for intentionally-public helper methods that are not
/// contract entrypoints.
#[proc_macro_attribute]
pub fn allow_pub_on_non_entrypoint(_attr: TokenStream, item: TokenStream) -> TokenStream {
    item
}

/// Parses a string into a Permissions enum value.
///
/// # Usage
///
/// ```rust,ignore
/// use gen_macros::parse_permission;
///
/// let perm = parse_permission!("Admin");
/// let custom_perm = parse_permission!("Custom(123)");
/// ```
///
/// # Error Handling
///
/// For string literals, errors are caught at compile time. For variables,
/// errors will panic at runtime with a descriptive message.
#[proc_macro]
pub fn parse_permission(input: TokenStream) -> TokenStream {
    parse_permission_macro::parse_permission_impl(input)
}

/// Marks an error enum as the component's error type
///
/// This attribute macro should be applied to error enums within a component module.
/// It generates the necessary conversions to/from GenieError, allowing the error
/// to be used seamlessly with the Genie framework.
///
/// # Usage
///
/// ```rust,ignore
/// #[error_type]
/// pub enum MyComponentError {
///     #[error("Something went wrong")]
///     SomethingWrong,
/// }
/// ```
///
/// # Requirements
///
/// - Must be applied to an enum
/// - Only one `#[error_type]` per component is allowed
///
/// # Automatically Derived Traits
///
/// The macro injects the following derives so users don't need to add them manually:
/// `Error`, `Debug`, `PartialEq`, `Eq`, `Clone`, `BorshSerialize`, `BorshDeserialize`,
/// `GvmErrorType`
///
/// # Generated Code
///
/// This macro generates:
/// - All derives listed above
/// - `From<ErrorType> for GenieError` - Convert your error to GenieError
/// - `TryFrom<GenieError> for ErrorType` - Extract your error from GenieError
/// - `TryFrom<GvmError> for ErrorType` - Direct conversion from GvmError
#[proc_macro_attribute]
pub fn error_type(attr: TokenStream, item: TokenStream) -> TokenStream {
    error_type_macro::error_type_impl(attr.into(), item.into()).into()
}

/// Marks a struct as an event type for structured event emission
///
/// This attribute macro should be applied to structs that represent events
/// within a component module. It generates the `EventTypeName` implementation,
/// an inherent `emit()` method, and allows the event to be included in the contract's ABI.
///
/// # Usage
///
/// ```rust,ignore
/// #[event_type]
/// pub struct TokenTransferred {
///     pub from: Address,
///     pub to: Address,
///     pub amount: u64,
/// }
///
/// TokenTransferred { from, to, amount }.emit();
/// ```
///
/// # Requirements
///
/// - Must be applied to a struct (not enum or union)
///
/// # Generated Code
///
/// This macro generates:
/// - `#[derive(borsh::BorshSerialize)]` - Added automatically if not present
/// - `impl EventTypeName for EventStruct` - Provides the event name
/// - `impl EventStruct { pub fn emit(&self) }` - Inherent method for emitting (no trait import needed)
#[proc_macro_attribute]
pub fn event_type(attr: TokenStream, item: TokenStream) -> TokenStream {
    event_type_macro::event_type_impl(attr.into(), item.into()).into()
}

#[cfg(test)]
mod tests {
    mod abi_macro_tests;
    mod contract_macro_tests;
    mod custom_matchers;
    mod parse_permission_tests;
}
