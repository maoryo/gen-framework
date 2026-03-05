//! Types for the GetAbi RPC endpoints.
//!
//! This module defines the request and response types for the GetAbiByContractId
//! and GetAbiByContractCodeId RPCs, which return component ABIs for contracts.

use borsh::{BorshDeserialize, BorshSerialize};
use gen_contract_metadata::abi::Abi;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vm_primitives::gvm::{GvmContract, GvmContractCodeId};

// ============================================================================
// GetAbiByContractId
// ============================================================================

/// Request for the GetAbiByContractId RPC.
///
/// Contains the contract identifier to query ABIs for.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    Serialize,
    Deserialize,
    JsonSchema,
)]
pub struct GetAbiByContractIdRequest {
    /// The contract to get ABIs for.
    pub contract: GvmContract,
}

impl GetAbiByContractIdRequest {
    /// Creates a new GetAbiByContractId request.
    pub fn new(contract: GvmContract) -> Self {
        Self { contract }
    }

    /// Returns the contract being queried.
    pub fn contract(&self) -> &GvmContract {
        &self.contract
    }

    /// Returns the entity ID (deployer) from the contract.
    pub fn entity_id(&self) -> vm_primitives::EntityId {
        self.contract.deployer()
    }
}

impl From<GvmContract> for GetAbiByContractIdRequest {
    fn from(contract: GvmContract) -> Self {
        Self::new(contract)
    }
}

/// Response payload returned by the GetAbiByContractId RPC.
///
/// Contains all component ABIs for the contract.
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize, Serialize, Deserialize, JsonSchema)]
pub struct GetAbiByContractIdResponse {
    /// ABIs for all components in the contract.
    pub abis: Vec<Abi>,
}

impl GetAbiByContractIdResponse {
    /// Creates a new GetAbiByContractId response.
    pub fn new(abis: Vec<Abi>) -> Self {
        Self { abis }
    }
}

// ============================================================================
// GetAbiByContractCodeId
// ============================================================================

/// Request for the GetAbiByContractCodeId RPC.
///
/// Contains the contract code identifier to query ABIs for.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    Serialize,
    Deserialize,
    JsonSchema,
)]
pub struct GetAbiByContractCodeIdRequest {
    /// The contract code ID to get ABIs for.
    pub contract_code_id: GvmContractCodeId,
}

impl GetAbiByContractCodeIdRequest {
    /// Creates a new GetAbiByContractCodeId request.
    pub fn new(contract_code_id: GvmContractCodeId) -> Self {
        Self { contract_code_id }
    }

    /// Returns the contract code ID being queried.
    pub fn contract_code_id(&self) -> &GvmContractCodeId {
        &self.contract_code_id
    }

    /// Returns the entity ID (pusher) from the contract code ID.
    pub fn entity_id(&self) -> vm_primitives::EntityId {
        self.contract_code_id.pusher_entity
    }
}

impl From<GvmContractCodeId> for GetAbiByContractCodeIdRequest {
    fn from(contract_code_id: GvmContractCodeId) -> Self {
        Self::new(contract_code_id)
    }
}

/// Response payload returned by the GetAbiByContractCodeId RPC.
///
/// Contains all component ABIs for the contract code.
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize, Serialize, Deserialize, JsonSchema)]
pub struct GetAbiByContractCodeIdResponse {
    /// ABIs for all components in the contract code.
    pub abis: Vec<Abi>,
}

impl GetAbiByContractCodeIdResponse {
    /// Creates a new GetAbiByContractCodeId response.
    pub fn new(abis: Vec<Abi>) -> Self {
        Self { abis }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vm_primitives::EntityId;
    use vm_primitives::VmComponentIndex;
    use vm_primitives::gvm::{GvmComponentIndex, GvmPushIndex};

    mod borsh_roundtrip {
        use super::*;

        #[test]
        fn get_abi_by_contract_id_request() {
            let entity_id = EntityId::from([0x22; 32]);
            let gvm_contract = GvmContract::new(
                entity_id,
                GvmComponentIndex::specified(VmComponentIndex::new(5)),
            );

            let request = GetAbiByContractIdRequest::from(gvm_contract);

            assert_eq!(*request.contract(), gvm_contract);
            assert_eq!(request.entity_id(), entity_id);

            let serialized =
                borsh::to_vec(&request).expect("should serialize GetAbiByContractIdRequest");
            let deserialized: GetAbiByContractIdRequest = borsh::from_slice(&serialized)
                .expect("should deserialize GetAbiByContractIdRequest");
            assert_eq!(*deserialized.contract(), gvm_contract);
        }

        #[test]
        fn get_abi_by_contract_code_id_request() {
            let entity_id = EntityId::from([0x33; 32]);
            let contract_code_id = GvmContractCodeId::new(entity_id, GvmPushIndex::new(42));

            let request = GetAbiByContractCodeIdRequest::from(contract_code_id);

            assert_eq!(*request.contract_code_id(), contract_code_id);
            assert_eq!(request.entity_id(), entity_id);

            let serialized =
                borsh::to_vec(&request).expect("should serialize GetAbiByContractCodeIdRequest");
            let deserialized: GetAbiByContractCodeIdRequest = borsh::from_slice(&serialized)
                .expect("should deserialize GetAbiByContractCodeIdRequest");
            assert_eq!(*deserialized.contract_code_id(), contract_code_id);
        }

        #[test]
        fn get_abi_response() {
            let response = GetAbiByContractIdResponse::new(vec![]);

            let serialized =
                borsh::to_vec(&response).expect("should serialize GetAbiByContractIdResponse");
            let deserialized: GetAbiByContractIdResponse = borsh::from_slice(&serialized)
                .expect("should deserialize GetAbiByContractIdResponse");
            assert_eq!(deserialized.abis.len(), 0);
        }
    }

    mod json_roundtrip {
        use super::*;

        #[test]
        fn get_abi_by_contract_id_request_serializes_contract_as_hex() {
            let entity_id = EntityId::from([0xab; 32]);
            let gvm_contract = GvmContract::new(
                entity_id,
                GvmComponentIndex::specified(VmComponentIndex::new(7)),
            );

            let request = GetAbiByContractIdRequest::from(gvm_contract);
            let json = serde_json::to_string(&request).expect("should serialize to JSON");

            // Verify the contract is serialized as a hex string with 0x prefix
            assert!(
                json.contains("\"0x"),
                "contract should be serialized as hex: {json}"
            );

            let deserialized: GetAbiByContractIdRequest =
                serde_json::from_str(&json).expect("should deserialize from JSON");
            assert_eq!(deserialized, request);
        }

        #[test]
        fn get_abi_by_contract_code_id_request_serializes_code_id_as_hex() {
            let entity_id = EntityId::from([0xcd; 32]);
            let contract_code_id = GvmContractCodeId::new(entity_id, GvmPushIndex::new(99));

            let request = GetAbiByContractCodeIdRequest::from(contract_code_id);
            let json = serde_json::to_string(&request).expect("should serialize to JSON");

            // Verify the contract_code_id is serialized as a hex string with 0x prefix
            assert!(
                json.contains("\"0x"),
                "contract_code_id should be serialized as hex: {json}"
            );

            let deserialized: GetAbiByContractCodeIdRequest =
                serde_json::from_str(&json).expect("should deserialize from JSON");
            assert_eq!(deserialized, request);
        }

        #[test]
        fn get_abi_by_contract_id_response_roundtrip() {
            let response = GetAbiByContractIdResponse::new(vec![]);
            let json = serde_json::to_string(&response).expect("should serialize to JSON");
            let deserialized: GetAbiByContractIdResponse =
                serde_json::from_str(&json).expect("should deserialize from JSON");
            assert_eq!(deserialized.abis.len(), 0);
        }

        #[test]
        fn get_abi_by_contract_code_id_response_roundtrip() {
            let response = GetAbiByContractCodeIdResponse::new(vec![]);
            let json = serde_json::to_string(&response).expect("should serialize to JSON");
            let deserialized: GetAbiByContractCodeIdResponse =
                serde_json::from_str(&json).expect("should deserialize from JSON");
            assert_eq!(deserialized.abis.len(), 0);
        }

        #[test]
        fn get_abi_by_contract_id_request_deserializes_from_hex_string() {
            // Manually construct JSON with a hex-encoded contract
            let json = r#"{"contract":"0xabababababababababababababababababababababababababababababababab07000000"}"#;
            let request: GetAbiByContractIdRequest =
                serde_json::from_str(json).expect("should deserialize from hex JSON");
            assert_eq!(request.contract().deployer(), EntityId::from([0xab; 32]));
        }

        #[test]
        fn get_abi_by_contract_code_id_request_deserializes_from_hex_string() {
            // Manually construct JSON with a hex-encoded contract_code_id
            // Format: 32 bytes entity_id + 4 bytes push_index (little endian)
            let json = r#"{"contract_code_id":"0xcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcdcd63000000"}"#;
            let request: GetAbiByContractCodeIdRequest =
                serde_json::from_str(json).expect("should deserialize from hex JSON");
            assert_eq!(
                request.contract_code_id().pusher_entity,
                EntityId::from([0xcd; 32])
            );
        }
    }
}
