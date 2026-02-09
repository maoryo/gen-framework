//! Types for the GetContract RPC.
//!
//! This module defines the request and response types for the GetContract RPC,
//! which returns all component ABIs and contract details for a deployed contract.

use borsh::{BorshDeserialize, BorshSerialize};
use gen_contract_metadata::abi::Abi;
use schemars::JsonSchema;
use serde::{Deserialize, Serialize};
use vm_primitives::gvm::{DefaultGvmOrigin, GvmContract, GvmContractCodeId};

/// Request for the GetContract RPC.
///
/// Contains the contract identifier to query.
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
pub struct GetContractRequest {
    /// The contract to get information for.
    pub contract: GvmContract,
}

impl GetContractRequest {
    /// Creates a new GetContract request.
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

impl From<GvmContract> for GetContractRequest {
    fn from(contract: GvmContract) -> Self {
        Self::new(contract)
    }
}

/// Response payload returned by the GetContract RPC.
///
/// Contains all component ABIs and contract details.
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize, Serialize, Deserialize, JsonSchema)]
pub struct GetContractResponse {
    /// ABIs for all components in the contract.
    pub abis: Vec<Abi>,
    /// Contract details (code ID, owner).
    pub details: ContractDetails,
}

impl GetContractResponse {
    /// Creates a new GetContract response.
    pub fn new(abis: Vec<Abi>, details: ContractDetails) -> Self {
        Self { abis, details }
    }
}

/// Contract details returned by GetContract.
///
/// Contains metadata about a deployed contract. Designed to be forward-compatible
/// for future fields like balance, name, or metadata.
#[derive(Debug, Clone, BorshSerialize, BorshDeserialize, Serialize, Deserialize, JsonSchema)]
pub struct ContractDetails {
    /// The contract code identifier.
    pub contract_code_id: GvmContractCodeId,
    /// The owner of the contract.
    pub owner: DefaultGvmOrigin,
}

impl ContractDetails {
    /// Creates a new ContractDetails instance.
    pub fn new(contract_code_id: GvmContractCodeId, owner: DefaultGvmOrigin) -> Self {
        Self {
            contract_code_id,
            owner,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use vm_primitives::EntityId;
    use vm_primitives::VmComponentIndex;
    use vm_primitives::gvm::GvmComponentIndex;

    #[test]
    fn get_contract_request_roundtrip() {
        // Create a GvmContract with non-zero component index
        let entity_id = EntityId::from([0x22; 32]);
        let gvm_contract = GvmContract::new(
            entity_id,
            GvmComponentIndex::Specified(VmComponentIndex::new(5)),
        );

        // Create request directly from GvmContract
        let request = GetContractRequest::from(gvm_contract);

        // Verify the contract is preserved
        assert_eq!(*request.contract(), gvm_contract);
        assert_eq!(request.entity_id(), entity_id);

        // Verify roundtrip through Borsh serialization
        let serialized = borsh::to_vec(&request).expect("should serialize GetContractRequest");
        let deserialized: GetContractRequest =
            borsh::from_slice(&serialized).expect("should deserialize GetContractRequest");
        assert_eq!(*deserialized.contract(), gvm_contract);
    }
}
