//! ABI encoding helpers for CLI commands.
//!
//! This module provides convenience functions that combine common patterns
//! for encoding method arguments from JSON objects.

use borsh::BorshSerialize;
use dynamic_codecs::{DynamicCodecError, args_from_object, encode_args};
use gen_contract_metadata::abi::abi_v1::AbiContract;
use serde_json::{Map, Value as JsonValue};

/// Encodes method arguments from a JSON object with named parameters.
///
/// This function combines `args_from_object` and `encode_args` to provide
/// a convenient way to encode method arguments when parameters are provided
/// as a JSON object with named fields (e.g., from CLI input).
///
/// # Arguments
///
/// * `abi` - The contract ABI containing method signatures
/// * `method_name` - The name of the method whose arguments are being encoded
/// * `params_obj` - A JSON object mapping parameter names to their values
///
/// # Returns
///
/// Returns `Ok(Vec<u8>)` with the encoded arguments, or `Err(DynamicCodecError)` if:
/// - The method is not found in the ABI
/// - Required parameters are missing
/// - Extra parameters not in the ABI are provided
/// - Parameter values don't match expected types
/// - Encoding fails
///
/// # Example
///
/// ```ignore
/// use client_sdk::abi_encoding::encode_args_from_object;
/// use gen_contract_metadata::abi::abi_v1::AbiContract;
/// use serde_json::json;
///
/// let abi: AbiContract = /* ... load or build ABI ... */;
/// let params_obj = json!({
///     "name": "Token",
///     "symbol": "TKN",
///     "decimals": 18
/// });
///
/// let encoded = encode_args_from_object(
///     &abi,
///     "deploy",
///     params_obj.as_object().unwrap()
/// )?;
/// ```
pub fn encode_args_from_object(
    abi: &AbiContract,
    method_name: &str,
    params_obj: &Map<String, JsonValue>,
) -> Result<Vec<u8>, DynamicCodecError> {
    // Convert object to ordered array based on ABI parameter order
    let ordered_values = args_from_object(abi, method_name, params_obj)?;

    // Encode the ordered arguments
    encode_args(abi, method_name, &ordered_values)
}

/// Wrapper for pre-encoded Borsh bytes that implements `BorshSerialize` as a pass-through.
///
/// When using dynamic-codecs' `encode_args_from_object` or `encode_args`, the result is
/// already Borsh-encoded. Wrapping in `PreEncodedArgs` prevents double-encoding when those
/// bytes are forwarded into payload builders or other helpers that expect a `BorshSerialize`
/// input.
pub struct PreEncodedArgs(Vec<u8>);

impl PreEncodedArgs {
    /// Creates a new wrapper from pre-encoded Borsh bytes.
    pub fn new(bytes: Vec<u8>) -> Self {
        Self(bytes)
    }
}

impl BorshSerialize for PreEncodedArgs {
    fn serialize<W: std::io::Write>(&self, writer: &mut W) -> std::io::Result<()> {
        writer.write_all(&self.0)
    }
}
