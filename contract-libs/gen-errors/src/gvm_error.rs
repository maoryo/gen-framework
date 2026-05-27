use alloc::string::{String, ToString};
use alloc::vec::Vec;
use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use gen_contract_metadata_macros::DescribeAbi;
use gen_digest::HashDigest;
use serde::{Deserialize, Serialize};
use strum::{EnumDiscriminants, IntoDiscriminant};
use thiserror::Error;

pub type GvmResult<T> = Result<T, GvmError>;

#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    Hash,
    BorshDeserialize,
    BorshSerialize,
    DescribeAbi,
    Error,
    Serialize,
    Deserialize,
)]
#[cfg_attr(not(target_arch = "riscv32"), derive(defmt::Format))]
#[error("{name}({code}): {msg}")]
pub struct GvmErrorDetails {
    // numeric code. Scoped to a "product" unit (Contract, UserCodeSystem, Kernel, etc.)
    // TODO(GVM-422): https://linear.app/genlabs/issue/GVM-422/create-type-to-hold-gvmerrordetails-code-and-name
    pub code: u16,
    // short name of the error "the enum variant name"
    // e.g. InsufficientFunds.
    // TODO(GVM-422): https://linear.app/genlabs/issue/GVM-422/create-type-to-hold-gvmerrordetails-code-and-name
    pub name: String,
    // human-readable error message with specific details for the error instance
    // e.g. 'Insufficient funds to perform "transfer" operation 100 > 50.'
    pub msg: String,
    // Borsh-serialized original error for perfect reconstruction
    // When converting from a specific error type to GvmErrorDetails, the original
    // error should be serialized and stored here to enable TryFrom back to the
    // original type without loss of information.
    pub serialized_data: Option<Vec<u8>>,
}

impl GvmErrorDetails {
    /// Creates a new `GvmErrorDetails` with the given name and message.
    ///
    /// This is a convenience constructor for infrastructure errors (like ecall or
    /// deserialization failures) that don't need a specific code or serialized data.
    pub fn new(name: impl Into<String>, msg: impl Into<String>) -> Self {
        Self {
            code: 0,
            name: name.into(),
            msg: msg.into(),
            serialized_data: None,
        }
    }

    /// Creates a new `GvmErrorDetails` with a code, name, and message.
    pub fn with_code(code: u16, name: impl Into<String>, msg: impl Into<String>) -> Self {
        Self {
            code,
            name: name.into(),
            msg: msg.into(),
            serialized_data: None,
        }
    }

    /// Try to extract a specific contract error type from these error details.
    ///
    /// # Type Parameters
    ///
    /// * `T` - The target error type to extract. Must implement `TryFrom<GvmErrorDetails>`.
    ///
    /// # Returns
    ///
    /// * `Some(T)` - If the conversion succeeds
    /// * `None` - If the error cannot be converted to type `T`
    pub fn try_as<T>(&self) -> Option<T>
    where
        T: TryFrom<Self>,
    {
        self.clone().try_into().ok()
    }

    /// Check if these error details can be converted to a specific contract error type.
    ///
    /// # Type Parameters
    ///
    /// * `T` - The target error type to check. Must implement `TryFrom<GvmErrorDetails>`.
    ///
    /// # Returns
    ///
    /// * `true` - If the details can be converted to type `T`
    /// * `false` - If the conversion would fail
    pub fn is<T>(&self) -> bool
    where
        T: TryFrom<Self>,
    {
        self.try_as::<T>().is_some()
    }
}

#[derive(
    Error,
    Debug,
    Clone,
    PartialEq,
    Eq,
    Hash,
    BorshDeserialize,
    BorshSerialize,
    DescribeAbi,
    EnumDiscriminants,
    Serialize,
    Deserialize,
)]
#[cfg_attr(not(target_arch = "riscv32"), derive(defmt::Format))]
#[repr(u8)]
#[borsh(use_discriminant = true)]
pub enum GvmError {
    /// Kernel-level error (scheduler, memory, resource limits, etc.)
    #[error("Gvm kernel error: {0}")]
    KernelError(GvmErrorDetails) = 0,
    /// Component execution error (the component returned an error)
    #[error("Gvm execution error: {0}")]
    ExecutionError(GvmErrorDetails) = 1,
    /// Ecall communication failed (yield_execution returned an error)
    #[error("Ecall error: {0}")]
    EcallError(GvmErrorDetails) = 2,
    /// Deserialization of response data failed
    #[error("Deserialization error: {0}")]
    DeserializationError(GvmErrorDetails) = 3,
    /// Execution ran out of gas
    #[error("Out of gas: {0}")]
    OutOfGas(GvmErrorDetails) = 4,
}

impl GvmError {
    pub fn code(&self) -> u16 {
        match self {
            Self::KernelError(details)
            | Self::ExecutionError(details)
            | Self::EcallError(details)
            | Self::DeserializationError(details)
            | Self::OutOfGas(details) => details.code,
        }
    }

    pub fn name(&self) -> &str {
        match self {
            Self::KernelError(details)
            | Self::ExecutionError(details)
            | Self::EcallError(details)
            | Self::DeserializationError(details)
            | Self::OutOfGas(details) => &details.name,
        }
    }

    /// Returns a reference to the inner `GvmErrorDetails`.
    pub fn details(&self) -> &GvmErrorDetails {
        match self {
            Self::KernelError(details)
            | Self::ExecutionError(details)
            | Self::EcallError(details)
            | Self::DeserializationError(details)
            | Self::OutOfGas(details) => details,
        }
    }

    /// Returns `true` if this is an `OutOfGas` error.
    pub fn is_out_of_gas(&self) -> bool {
        matches!(self, Self::OutOfGas(_))
    }

    /// Try to extract a specific contract error type from this `GvmError`.
    ///
    /// This is a convenience method that attempts to convert the `GvmError` into
    /// a specific error type (e.g., `FungibleTokenError`, `SpawnCallbackError`).
    ///
    /// # Type Parameters
    ///
    /// * `T` - The target error type to extract. Must implement `TryFrom<GvmError>`.
    ///
    /// # Returns
    ///
    /// * `Some(T)` - If the conversion succeeds
    /// * `None` - If the error cannot be converted to type `T`
    ///
    /// # Example
    ///
    /// ```ignore
    /// // Instead of:
    /// match err.try_into().ok() {
    ///     Some(FungibleTokenError::InsufficientFunds { available, required }) => { ... }
    ///     None => { ... }
    /// }
    ///
    /// // You can write:
    /// if let Some(FungibleTokenError::InsufficientFunds { available, required }) = err.try_as() {
    ///     // Handle insufficient funds
    /// }
    /// ```
    pub fn try_as<T>(&self) -> Option<T>
    where
        T: TryFrom<Self>,
    {
        self.clone().try_into().ok()
    }

    /// Check if this error can be converted to a specific contract error type.
    ///
    /// This is useful for simple checks without extracting the error data.
    ///
    /// # Type Parameters
    ///
    /// * `T` - The target error type to check. Must implement `TryFrom<GvmError>`.
    ///
    /// # Returns
    ///
    /// * `true` - If the error can be converted to type `T`
    /// * `false` - If the conversion would fail
    ///
    /// # Example
    ///
    /// ```ignore
    /// if err.is::<FungibleTokenError>() {
    ///     // This is a FungibleTokenError
    /// }
    /// ```
    pub fn is<T>(&self) -> bool
    where
        T: TryFrom<Self>,
    {
        self.try_as::<T>().is_some()
    }
}

impl From<GvmError> for GvmErrorDetails {
    fn from(error: GvmError) -> Self {
        // Note: serialization failure results in None,
        // making the error non-reconstructible but still allows for error forwarding.
        let serialized_data = borsh::to_vec(&error).ok();
        GvmErrorDetails {
            code: error.code(),
            name: error.name().to_string(),
            msg: error.to_string(),
            serialized_data,
        }
    }
}

impl TryFrom<GvmErrorDetails> for GvmError {
    type Error = &'static str;
    fn try_from(details: GvmErrorDetails) -> Result<Self, Self::Error> {
        if let Some(serialized_data) = details.serialized_data {
            borsh::from_slice(&serialized_data).map_err(|_| "Failed to deserialize")
        } else {
            Err("No serialized_data available")
        }
    }
}

impl HashDigest for GvmErrorDetails {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        // Ignoring serialized_data for hash digest since it's redundant with the other fields
        state.update(self.code.to_le_bytes());
        state.update(self.name.as_bytes());
        state.update(self.msg.as_bytes());
    }
}

impl HashDigest for GvmError {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update((self.discriminant() as u8).to_le_bytes());
        match self {
            GvmError::KernelError(details)
            | GvmError::ExecutionError(details)
            | GvmError::EcallError(details)
            | GvmError::DeserializationError(details)
            | GvmError::OutOfGas(details) => details.hash_digest(state),
        }
    }
}
