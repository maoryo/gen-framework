//! Conversion functions between RPC types and vm-primitives types.
//!
//! This module holds conversions that involve types defined in vm-primitives
//! (or re-exported by blockchain-core from vm-primitives, e.g. `ActivationId`,
//! `EntityId`, `BlockIndex`, `TransactionId`, `ComponentId`) and the
//! corresponding RPC types from this crate.

use borsh::{from_slice, to_vec};
use thiserror::Error;
use vm_primitives::gvm::{DefaultGvmOrigin, GvmComponentId, GvmContractBytesError};
use vm_primitives::{
    ACTIVATION_ID_BYTES_LENGTH, ACTIVATION_ID_ENTITY_ID_STARTS_BYTES_INDEX, ActivationId,
    BlockIndex, ComponentId, ComponentIdBytesError, EntityId, H256, TransactionId,
};

/// Error type for vm-primitives ↔ RPC conversion failures.
#[derive(Debug, Error)]
pub enum VmRpcConversionError {
    #[error("invalid hex string: {0}")]
    InvalidHex(String),
    #[error("{target} must be {expected} bytes, got {actual}")]
    InvalidLength {
        target: &'static str,
        expected: usize,
        actual: usize,
    },
    #[error("borsh decode failed for {target}: {error}")]
    BorshDecode { target: &'static str, error: String },
    #[error("borsh encode failed for {target}: {error}")]
    BorshEncode { target: &'static str, error: String },
    #[error("gvm system bytes error: {0}")]
    GvmContractBytesError(#[from] GvmContractBytesError),
    #[error("component id bytes error: {0}")]
    ComponentIdBytesError(#[from] ComponentIdBytesError),
}

fn strip_0x(value: &str) -> &str {
    value.strip_prefix("0x").unwrap_or(value)
}

fn decode_hex_bytes(value: &str) -> Result<Vec<u8>, VmRpcConversionError> {
    let trimmed = strip_0x(value);
    if trimmed.is_empty() || !trimmed.len().is_multiple_of(2) {
        return Err(VmRpcConversionError::InvalidHex(value.to_string()));
    }
    hex::decode(trimmed).map_err(|_| VmRpcConversionError::InvalidHex(value.to_string()))
}

fn encode_prefixed_hex(bytes: &[u8]) -> String {
    format!("0x{}", hex::encode(bytes))
}

fn decode_fixed_hex<const N: usize>(
    value: &str,
    target: &'static str,
) -> Result<[u8; N], VmRpcConversionError> {
    let bytes = decode_hex_bytes(value)?;
    if bytes.len() != N {
        return Err(VmRpcConversionError::InvalidLength {
            target,
            expected: N,
            actual: bytes.len(),
        });
    }
    let mut array = [0u8; N];
    array.copy_from_slice(&bytes);
    Ok(array)
}

/// Converts `crate::types::BlockIndex` to `BlockIndex` (vm-primitives).
pub fn block_index_to_core(value: crate::types::BlockIndex) -> BlockIndex {
    BlockIndex::new(value.value())
}

/// Converts `crate::types::EntityId` to `EntityId` (vm-primitives).
pub fn entity_id_from_rpc(value: crate::types::EntityId) -> Result<EntityId, VmRpcConversionError> {
    let bytes = decode_fixed_hex::<32>(&value.0, "EntityId")?;
    Ok(EntityId::new(H256::from_slice(&bytes)))
}

/// Converts `EntityId` (vm-primitives) to `crate::types::EntityId`.
pub fn entity_id_to_rpc(value: EntityId) -> crate::types::EntityId {
    crate::types::EntityId(encode_prefixed_hex(value.as_array()))
}

/// Converts `crate::types::ActivationId` to `ActivationId` (vm-primitives).
pub fn activation_id_from_rpc(
    value: crate::types::ActivationId,
) -> Result<ActivationId, VmRpcConversionError> {
    let bytes = decode_fixed_hex::<ACTIVATION_ID_BYTES_LENGTH>(&value.0, "ActivationId")?;
    let entity_id = EntityId::from_slice(
        &bytes[ACTIVATION_ID_ENTITY_ID_STARTS_BYTES_INDEX..ACTIVATION_ID_BYTES_LENGTH],
    );
    let hash = H256::from_slice(&bytes[..ACTIVATION_ID_ENTITY_ID_STARTS_BYTES_INDEX]);
    Ok(ActivationId::new(hash, entity_id))
}

/// Converts `ActivationId` (vm-primitives) to `crate::types::ActivationId`.
pub fn activation_id_to_rpc(value: ActivationId) -> crate::types::ActivationId {
    crate::types::ActivationId(value.to_string())
}

/// Converts `crate::types::TransactionId` to `TransactionId` (vm-primitives).
pub fn transaction_id_from_rpc(
    value: crate::types::TransactionId,
) -> Result<TransactionId, VmRpcConversionError> {
    let bytes = decode_fixed_hex::<ACTIVATION_ID_BYTES_LENGTH>(&value.0, "TransactionId")?;
    let entity_id = EntityId::from_slice(
        &bytes[ACTIVATION_ID_ENTITY_ID_STARTS_BYTES_INDEX..ACTIVATION_ID_BYTES_LENGTH],
    );
    let activation_id = ActivationId::new(
        H256::from_slice(&bytes[..ACTIVATION_ID_ENTITY_ID_STARTS_BYTES_INDEX]),
        entity_id,
    );
    Ok(TransactionId::new(activation_id))
}

/// Converts `TransactionId` (vm-primitives) to `crate::types::TransactionId`.
pub fn transaction_id_to_rpc(value: TransactionId) -> crate::types::TransactionId {
    crate::types::TransactionId(encode_prefixed_hex(&value.to_array()))
}

/// Converts `crate::types::ComponentId` to `ComponentId` (vm-primitives).
pub fn component_id_from_rpc(
    value: crate::types::ComponentId,
) -> Result<ComponentId, VmRpcConversionError> {
    let bytes = decode_hex_bytes(&value.0)?;
    ComponentId::try_from_serialized_bytes(bytes.as_slice()).map_err(Into::into)
}

/// Converts `ComponentId` (vm-primitives) to `crate::types::ComponentId`.
pub fn component_id_to_rpc(value: ComponentId) -> crate::types::ComponentId {
    let bytes = value.to_serialized_bytes();
    crate::types::ComponentId(encode_prefixed_hex(&bytes))
}

/// Converts `crate::types::GvmComponentId` to `GvmComponentId`.
pub fn gvm_component_id_from_rpc(
    value: crate::types::GvmComponentId,
) -> Result<GvmComponentId, VmRpcConversionError> {
    let bytes = decode_hex_bytes(&value.0)?;
    from_slice(bytes.as_slice()).map_err(|e| VmRpcConversionError::BorshDecode {
        target: "GvmComponentId",
        error: e.to_string(),
    })
}

/// Converts `GvmComponentId` to `crate::types::GvmComponentId`.
pub fn gvm_component_id_to_rpc(
    value: GvmComponentId,
) -> Result<crate::types::GvmComponentId, VmRpcConversionError> {
    let bytes = to_vec(&value).map_err(|e| VmRpcConversionError::BorshEncode {
        target: "GvmComponentId",
        error: e.to_string(),
    })?;
    Ok(crate::types::GvmComponentId(encode_prefixed_hex(&bytes)))
}

/// Converts `crate::types::DefaultGvmOrigin` to `DefaultGvmOrigin`.
pub fn default_gvm_origin_from_rpc(
    value: crate::types::DefaultGvmOrigin,
) -> Result<DefaultGvmOrigin, VmRpcConversionError> {
    let bytes = decode_hex_bytes(&value.0)?;
    from_slice(bytes.as_slice()).map_err(|e| VmRpcConversionError::BorshDecode {
        target: "DefaultGvmOrigin",
        error: e.to_string(),
    })
}

/// Converts `DefaultGvmOrigin` to `crate::types::DefaultGvmOrigin`.
pub fn default_gvm_origin_to_rpc(
    value: DefaultGvmOrigin,
) -> Result<crate::types::DefaultGvmOrigin, VmRpcConversionError> {
    let bytes = to_vec(&value).map_err(|e| VmRpcConversionError::BorshEncode {
        target: "DefaultGvmOrigin",
        error: e.to_string(),
    })?;
    Ok(crate::types::DefaultGvmOrigin(encode_prefixed_hex(&bytes)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use gen_contract_metadata::{
        abi::{
            Abi,
            abi_v1::{
                AbiContract, AbiEncoding, AbiMethod, AbiMethodValueType, AbiParam,
                ComponentTypeIndex, ParamName, PrimitiveType,
            },
        },
        access_modifiers::AccessModifier,
    };
    use vm_primitives::gvm::{GvmContractCodeId, GvmPushIndex};

    #[test]
    fn get_contract_info_response_to_rpc() {
        let method1 = AbiMethod {
            name: "initialize".into(),
            access_modifier: AccessModifier::Public,
            params: vec![
                AbiParam::new(
                    ParamName::from("owner"),
                    AbiMethodValueType::primitive(PrimitiveType::String),
                ),
                AbiParam::new(
                    ParamName::from("initial_supply"),
                    AbiMethodValueType::primitive(PrimitiveType::U64),
                ),
            ],
            returns: vec![AbiParam::new(
                ParamName::from("success"),
                AbiMethodValueType::primitive(PrimitiveType::Bool),
            )],
            is_async: false,
            min_gas: None,
            max_gas: None,
        };

        let method2 = AbiMethod {
            name: "transfer".into(),
            access_modifier: AccessModifier::Public,
            params: vec![AbiParam::new(
                ParamName::from("amount"),
                AbiMethodValueType::primitive(PrimitiveType::U64),
            )],
            returns: vec![AbiParam::new(
                ParamName::from("success"),
                AbiMethodValueType::primitive(PrimitiveType::Bool),
            )],
            is_async: false,
            min_gas: None,
            max_gas: None,
        };

        let contract = AbiContract {
            contract_name: "TestContract".into(),
            encoding: AbiEncoding::Borsh,
            module_name: "test_module".into(),
            component_type_index: ComponentTypeIndex::new(0),
            contract_version: "1.0.0".into(),
            methods: vec![method1, method2],
            types: vec![],
            errors: vec![],
            events: vec![],
            storage: None,
        };

        let abi = Abi::V1(contract);
        let entity_id = EntityId::from([0xCD; 32]);

        let response = rpc_types::GetContractResponse::new(
            vec![abi],
            rpc_types::ContractDetails::new(
                GvmContractCodeId::new(entity_id, GvmPushIndex::FIRST),
                DefaultGvmOrigin::from(entity_id),
            ),
        );

        // GetContractResponse from rpc_types; validate structure
        assert_eq!(response.abis.len(), 1);

        let abi_contract = response.abis[0]
            .as_contract()
            .expect("should have V1 contract");

        assert_eq!(abi_contract.contract_name.as_ref(), "TestContract");
        assert_eq!(abi_contract.methods.len(), 2);

        // Check first method
        assert_eq!(abi_contract.methods[0].name.as_ref(), "initialize");
        assert_eq!(abi_contract.methods[0].params.len(), 2);
        assert_eq!(abi_contract.methods[0].params[0].name.as_ref(), "owner");
        assert_eq!(
            abi_contract.methods[0].params[1].name.as_ref(),
            "initial_supply"
        );

        // Check second method
        assert_eq!(abi_contract.methods[1].name.as_ref(), "transfer");
        assert_eq!(abi_contract.methods[1].params.len(), 1);
        assert_eq!(abi_contract.methods[1].params[0].name.as_ref(), "amount");
    }
}
