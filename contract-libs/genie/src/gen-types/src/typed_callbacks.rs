//! Type-safe callback wrappers for spawn operations
//!
//! These types provide compile-time type checking for spawn callbacks, ensuring
//! that callback signatures match the return types and arguments of spawned functions.

use crate::{CallbackResult, EntryPointName, Result};
use gen_errors::gvm_error::GvmError;

/// Type alias for the phantom marker used in typed callbacks
type OnResultCallbackMarker<T, Args> =
    core::marker::PhantomData<fn(CallbackResult<T>, Args) -> Result<()>>;

/// Type-safe callback wrapper that encodes the expected return type and arguments.
///
/// This type provides compile-time type checking for spawn callbacks, ensuring
/// that the callback signature matches both the return type AND the argument types
/// of the function being spawned.
///
/// # Type Parameters
///
/// * `T` - The success return type expected by the callback (e.g., `bool`, `u32`, etc.)
/// * `Args` - A tuple of the argument types that follow the result parameter.
///   These must match the arguments passed to the spawned function.
///
/// # Important: Type Alias Limitation
///
/// **Callback parameters must use the actual type name `CallbackResult`, not type aliases.**
///
/// Due to proc macro limitations, the `#[contract]` macro cannot resolve type aliases
/// or re-exports. The callback detection works at the syntax level, matching the
/// identifier `CallbackResult` in the parameter type.
///
/// ```rust,ignore
/// // ✅ CORRECT - uses actual CallbackResult type
/// #[private]
/// pub fn on_result(result: CallbackResult<bool>) -> Result<()> { ... }
///
/// // ❌ INCORRECT - uses type alias (will cause runtime deserialization error)
/// type MyResult = CallbackResult<bool>;
/// #[private]
/// pub fn on_result(result: MyResult) -> Result<()> { ... }
/// ```
///
/// If a type alias is used, the macro will misclassify the callback as `on_success`
/// and generate incorrect deserialization code, causing a **runtime error** when the
/// callback is invoked.
///
/// Note: `Clone` and `Copy` are implemented manually to avoid requiring `T: Clone/Copy`
/// since we only store a PhantomData marker, not the actual type.
#[derive(Debug)]
pub struct TypedOnResultCallback<T, Args = ()> {
    pub entry_point: EntryPointName,
    _phantom: OnResultCallbackMarker<T, Args>,
}

impl<T, Args> Clone for TypedOnResultCallback<T, Args> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, Args> Copy for TypedOnResultCallback<T, Args> {}

impl<T, Args> TypedOnResultCallback<T, Args> {
    pub const fn new(entry_point: EntryPointName) -> Self {
        Self {
            entry_point,
            _phantom: core::marker::PhantomData,
        }
    }
}

/// Type alias for the phantom marker used in success callbacks
type OnSuccessCallbackMarker<T, Args> = core::marker::PhantomData<fn(T, Args) -> Result<()>>;

/// Type-safe success callback wrapper that encodes the expected success type and arguments.
///
/// # Type Parameters
///
/// * `T` - The success return type expected by the callback
/// * `Args` - A tuple of the argument types that follow the success value parameter.
///   These must match the arguments passed to the spawned function.
///
/// Note: `Clone` and `Copy` are implemented manually to avoid requiring `T: Clone/Copy`
/// since we only store a PhantomData marker, not the actual type.
#[derive(Debug)]
pub struct TypedOnSuccessCallback<T, Args = ()> {
    pub entry_point: EntryPointName,
    _phantom: OnSuccessCallbackMarker<T, Args>,
}

impl<T, Args> Clone for TypedOnSuccessCallback<T, Args> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T, Args> Copy for TypedOnSuccessCallback<T, Args> {}

impl<T, Args> TypedOnSuccessCallback<T, Args> {
    pub const fn new(entry_point: EntryPointName) -> Self {
        Self {
            entry_point,
            _phantom: core::marker::PhantomData,
        }
    }
}

/// Type alias for the phantom marker used in error callbacks
type OnErrorCallbackMarker<Args> = core::marker::PhantomData<fn(GvmError, Args) -> Result<()>>;

/// Type-safe error callback wrapper that encodes the expected argument types.
///
/// # Type Parameters
///
/// * `Args` - A tuple of the argument types that follow the error parameter.
///   These must match the arguments passed to the spawned function.
///
/// # Important: Type Name Limitation
///
/// **Callback parameters must use the actual type name `GvmError`, not type aliases.**
///
/// Due to proc macro limitations, the `#[contract]` macro cannot resolve type aliases
/// or re-exports. The callback detection works at the syntax level, matching the
/// identifier `GvmError` in the parameter type.
///
/// ```rust,ignore
/// // ✅ CORRECT - uses actual GvmError type
/// #[private]
/// pub fn on_error(error: GvmError) -> Result<()> { ... }
///
/// // ❌ INCORRECT - uses type alias (will cause runtime deserialization error)
/// type MyError = GvmError;
/// #[private]
/// pub fn on_error(error: MyError) -> Result<()> { ... }
/// ```
///
/// If a type alias is used, the macro will misclassify the callback and generate
/// incorrect deserialization code, causing a **runtime error** when the callback
/// is invoked.
///
/// Note: `Clone` and `Copy` are implemented manually to avoid requiring `Args: Clone/Copy`
/// since we only store a PhantomData marker, not the actual type.
#[derive(Debug)]
pub struct TypedOnErrorCallback<Args = ()> {
    pub entry_point: EntryPointName,
    _phantom: OnErrorCallbackMarker<Args>,
}

impl<Args> Clone for TypedOnErrorCallback<Args> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<Args> Copy for TypedOnErrorCallback<Args> {}

impl<Args> TypedOnErrorCallback<Args> {
    pub const fn new(entry_point: EntryPointName) -> Self {
        Self {
            entry_point,
            _phantom: core::marker::PhantomData,
        }
    }
}
