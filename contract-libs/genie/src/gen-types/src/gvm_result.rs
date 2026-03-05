extern crate alloc;

use alloc::{
    boxed::Box,
    string::{String, ToString},
};
use borsh::{BorshDeserialize, BorshSerialize};
use ecalls::types::ExecutionError;
use gen_contract_metadata_macros::DescribeAbi;
use gen_errors::gvm_error::{GvmError, GvmErrorDetails};
use gen_types_macros::GvmErrorType;
use thiserror::Error;
use vm_primitives::gvm::{GvmContract, GvmContractCodeId};

/// Type name constant for `GvmError`, used by proc macros for callback type detection.
/// Defined here to keep it in sync with the actual type name.
pub const GVM_ERROR_TYPE_NAME: &str = stringify!(GvmError);

/// Common error type for all GVM contracts.
///
/// This enum provides a lightweight alternative to 3rd party crates for contract
/// error handling, avoiding the overhead of dynamic error types while still
/// providing good error messages and compatibility.
#[derive(
    Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize, Error, GvmErrorType, DescribeAbi,
)]
pub enum GenieError {
    /// A custom error message
    #[error("Application error: {0}")]
    Custom(GvmErrorDetails),
    /// Storage operation failed
    #[error("Storage error: {0}")]
    StorageError(String),
    /// Arithmetic operation failed (overflow/underflow)
    #[error("Arithmetic error: {0}")]
    ArithmeticError(String),
    /// Permission denied
    #[error("Permission denied: {0}")]
    PermissionDenied(String),
    /// Invalid parameter or state
    #[error("Invalid input: {0}")]
    InvalidInput(String),
    /// Resource not found
    #[error("Not found: {0}")]
    NotFound(String),
    /// Operation not supported
    #[error("Not supported: {0}")]
    NotSupported(String),
    /// Execution context yield failed
    #[error("Ecall error: {0}")]
    EcallError(GvmErrorDetails),
    /// Remote component call failed
    #[error("Component call error: {0}")]
    ComponentCallError(String),
    #[error("Deserialization error: {0}")]
    DeserializationError(GvmErrorDetails),
    #[error("Serialization error: {0}")]
    SerializationError(String),
    #[error("Assertion failed: {0}")]
    AssertionFailed(String),
    #[error("System mismatch: caller={caller:?}, callee={callee:?}")]
    SystemMismatch {
        caller: GvmContract,
        callee: GvmContract,
    },
    #[error("Contract reference validation failed: {0}")]
    ContractRefError(ContractRefError),
    #[error("Self-reference validation failed: {0}")]
    SelfRefError(SelfRefError),
}

/// Error type for self-reference validation failures.
///
/// This error is returned when a `GvmComponentId` does not match the expected
/// component within the current contract instance.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize, Error, DescribeAbi)]
pub enum SelfRefError {
    /// The component belongs to a different contract instance.
    #[error("Contract mismatch: expected contract {expected:?}, got {actual:?}")]
    ContractMismatch {
        expected: Box<GvmContract>,
        actual: Box<GvmContract>,
    },
    /// The component type index does not match the expected value.
    #[error("Component type mismatch: expected index {expected}, got {actual}")]
    ComponentTypeMismatch { expected: u32, actual: u32 },
}

impl From<SelfRefError> for GenieError {
    fn from(err: SelfRefError) -> Self {
        GenieError::SelfRefError(err)
    }
}

/// Error type for contract reference validation failures.
///
/// This error is returned when a `GvmComponentId` does not match the expected
/// contract instance or implementation.
#[derive(Debug, Clone, PartialEq, Eq, BorshSerialize, BorshDeserialize, Error, DescribeAbi)]
pub enum ContractRefError {
    /// The component's contract address does not match the expected instance.
    #[error("Instance mismatch: expected contract {expected:?}, got {actual:?}")]
    InstanceMismatch {
        expected: Box<GvmContract>,
        actual: Box<GvmContract>,
    },
    /// The component's code ID does not match the expected implementation.
    #[error("Implementation mismatch: expected code {expected:?}, got {actual:?}")]
    ImplementationMismatch {
        expected: Box<GvmContractCodeId>,
        actual: Box<GvmContractCodeId>,
    },
    /// The component type index does not match the expected value.
    #[error("Component type mismatch: expected index {expected}, got {actual}")]
    ComponentTypeMismatch { expected: u32, actual: u32 },
}

impl From<ContractRefError> for GenieError {
    fn from(err: ContractRefError) -> Self {
        GenieError::ContractRefError(err)
    }
}

impl From<GenieError> for ExecutionError {
    /// Converts a `GenieError` to `ExecutionError`.
    ///
    /// For `GenieError::Custom`, extracts the inner `GvmErrorDetails` directly
    /// to avoid double-wrapping the error message.
    fn from(err: GenieError) -> Self {
        match err {
            GenieError::Custom(details) => ExecutionError::ApplicationError(details),
            other => ExecutionError::ApplicationError(other.into()),
        }
    }
}

impl From<GenieError> for GvmError {
    fn from(err: GenieError) -> Self {
        // Convert through ExecutionError to GvmError
        let exec_error: ExecutionError = err.into();
        exec_error.into()
    }
}
impl TryFrom<ExecutionError> for GenieError {
    type Error = &'static str;
    fn try_from(err: ExecutionError) -> Result<Self, Self::Error> {
        match err {
            ExecutionError::ApplicationError(app_error_details) => app_error_details.try_into(),
            _ => Err("Failed to convert ExecutionError to GenieError"),
        }
    }
}

impl From<GvmError> for GenieError {
    /// Converts a `GvmError` to `GenieError` by extracting the inner error details.
    ///
    /// For `ExecutionError`, `KernelError`, and `OutOfGas`, maps to `Custom` since these
    /// represent contract/kernel errors. For `EcallError` and `DeserializationError`,
    /// preserves the specific variant with full details.
    fn from(err: GvmError) -> Self {
        match err {
            GvmError::ExecutionError(details) => GenieError::Custom(details),
            GvmError::KernelError(details) => GenieError::Custom(details),
            GvmError::EcallError(details) => GenieError::EcallError(details),
            GvmError::DeserializationError(details) => GenieError::DeserializationError(details),
            GvmError::OutOfGas(details) => GenieError::Custom(details),
        }
    }
}

/// Type name constant for `Result`, used by proc macros for callback type detection.
/// Defined here to keep it in sync with the actual type alias name.
pub const RESULT_TYPE_NAME: &str = stringify!(Result);

/// Standard result type for all GVM contracts.
///
/// This type alias provides a consistent Result type across all contracts,
/// avoiding the need for 3rd party crates while maintaining compatibility with the
/// existing genie framework patterns.
pub type Result<T, E = GenieError> = core::result::Result<T, E>;

/// Hidden helper macro for formatting strings in the `ensure!` macro.
///
/// # Why This Exists
///
/// The `ensure!` macro needs to format strings, but it's defined in a `no_std` crate
/// and used in multiple contexts:
/// - **Contracts**: `no_std` environments with `extern crate alloc` at the crate root
/// - **Test crates**: `std` environments without `extern crate alloc`
///
/// # The Problem
///
/// We can't use `alloc::format!` directly in the macro because:
/// - In test crates (std), there's no `extern crate alloc` declaration, so `alloc`
///   isn't available as a module path
/// - We can't use `::alloc::format!` (absolute path) because that fails in std environments
///
/// # The Solution
///
/// This helper macro declares `extern crate alloc` locally within its expansion.
/// This works because:
/// - In **std environments**: `alloc` is part of `std`, so the extern crate resolves correctly
/// - In **no_std + alloc**: The extern crate declaration finds the alloc crate
///
/// The `$crate::__format_ensure!` syntax ensures we always reference this helper from
/// the defining crate (`gen-types`), regardless of where `ensure!` is invoked.
#[doc(hidden)]
#[macro_export]
macro_rules! __format_ensure {
    ($($arg:tt)*) => {{
        extern crate alloc;
        alloc::format!($($arg)*)
    }};
}

/// Type name constant for `CallbackResult`, used by proc macros for callback detection.
pub const CALLBACK_RESULT_TYPE_NAME: &str = stringify!(CallbackResult);

/// Macro for early return with custom error message.
///
/// This provides functionality similar to 3rd party crates' `ensure!` macro but
/// using our lightweight `GenieError` type.
///
/// # Forms
///
/// ## 1. String Literal with Optional Formatting
///
/// Uses the `AssertionFailed` variant with a formatted message:
/// ```ignore
/// ensure!(amount > 0, "Amount must be greater than zero");
/// ensure!(balance >= amount, "Insufficient balance: {} < {}", balance, amount);
/// ```
///
/// The first matching arm uses pattern `($cond:expr, $fmt:literal $(, $($arg:tt)*)?)` which
/// matches when the second argument is a string literal. This takes precedence over the
/// second arm due to the literal type constraint.
///
/// ## 2. Error Type Conversion
///
/// Uses `.into()` to convert any error type that implements `Into<GenieError>`:
/// ```ignore
/// ensure!(amount > 0, AmountMustBeGreaterThanZero(amount));
/// ensure!(role.is_valid(), InvalidRoleError);
/// ```
///
/// The second arm matches when the second argument is an expression (not a literal).
///
/// # Implementation Note
///
/// The string formatting uses `$crate::__format_ensure!` helper macro to handle
/// `alloc::format!` across both `std` and `no_std` environments. See
/// `__format_ensure!` documentation for details.
#[macro_export]
macro_rules! ensure {
    // For string literals (with optional formatting)
    ($cond:expr, $fmt:literal $(, $($arg:tt)*)?) => {
        if !($cond) {
            return Err($crate::GenieError::AssertionFailed($crate::__format_ensure!($fmt $(, $($arg)*)?)));
        }
    };
    // For error types that impl Into<GenieError>
    ($cond:expr, $err:expr) => {
        if !($cond) {
            return Err($err.into());
        }
    };
}

/// Macro that unwraps a Result or reverts execution on Err.
///
/// Use this instead of `?` when you need all storage changes to be rolled back
/// on failure. The `?` operator returns an error but storage changes persist.
/// This macro triggers a revert, ensuring the current scope of execution is rolled back.
///
/// # Revert Mechanism
///
/// When the Result is Err, this macro panics. The panic is caught by the GVM panic handler
/// which calls the Panic ecall, signaling the runtime to revert all storage changes.
///
/// # Example
///
/// ```ignore
/// // Debit from sender - storage is modified
/// let mut token_store = Storage::load_guarded::<TokenStore>()?;
/// token_store.debit(amount)?;
///
/// // Credit to recipient - if this fails, we MUST revert to rollback the debit
/// let client = FungibleTokenClient::new(send_to);
/// assert_ok!(client.holder.local.receive(amount));
/// ```
///
/// # Forms
///
/// ## 1. Basic (uses Debug formatting for error)
/// ```ignore
/// assert_ok!(some_result);
/// ```
///
/// ## 2. With custom message
/// ```ignore
/// assert_ok!(some_result, "Failed to credit recipient");
/// ```
#[macro_export]
macro_rules! assert_ok {
    ($result:expr) => {
        match $result {
            Ok(val) => val,
            Err(err) => panic!("assert_ok! failed: {:?}", err),
        }
    };
    ($result:expr, $msg:literal) => {
        match $result {
            Ok(val) => val,
            Err(err) => panic!("{}: {:?}", $msg, err),
        }
    };
}
