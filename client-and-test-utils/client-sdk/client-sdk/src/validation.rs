//! Validation functions for contract reference types.
//!
//! These functions validate that a `GvmComponentId` matches the expected
//! contract instance or implementation parameters. They are used by generated
//! contract reference wrapper types.

use vm_primitives::gvm::{GvmComponentId, GvmContract};

use crate::errors::{ContractRefError, SelfRefError};

/// Validates that a component ID matches the expected contract instance parameters.
///
/// This function checks that the component was deployed by the expected entity
/// with the expected component index.
///
/// # Arguments
///
/// * `id` - The component ID to validate
/// * `expected_deployer` - Expected deployer entity as 32 bytes
/// * `expected_component_index` - Expected component index
///
/// # Returns
///
/// `Ok(())` if validation passes, or `Err(ContractRefError::InstanceMismatch)` if
/// the deployer or component index doesn't match.
///
/// # Example
///
/// ```ignore
/// const EXPECTED_DEPLOYER: [u8; 32] = [...];
/// const EXPECTED_COMPONENT_INDEX: u32 = 1;
///
/// validate_instance(&component_id, &EXPECTED_DEPLOYER, EXPECTED_COMPONENT_INDEX)?;
/// ```
pub fn validate_instance(
    id: &GvmComponentId,
    expected_deployer: &[u8; 32],
    expected_component_index: u32,
) -> Result<(), ContractRefError> {
    let contract_info = id.header().contract();
    let deployer_bytes: [u8; 32] = contract_info.deployer().into();
    let actual_index: u32 = contract_info.component_index().into();

    if deployer_bytes != *expected_deployer || actual_index != expected_component_index {
        return Err(ContractRefError::InstanceMismatch {
            expected_deployer: *expected_deployer,
            expected_component_index,
            actual_deployer: deployer_bytes,
            actual_component_index: actual_index,
        });
    }

    Ok(())
}

/// Validates that a component ID matches the expected implementation parameters.
///
/// This function checks that the component was deployed from code pushed by
/// the expected entity with the expected push index.
///
/// # Arguments
///
/// * `id` - The component ID to validate
/// * `expected_pusher` - Expected pusher entity as 32 bytes
/// * `expected_push_index` - Expected push index
///
/// # Returns
///
/// `Ok(())` if validation passes, or `Err(ContractRefError::ImplementationMismatch)` if
/// the pusher or push index doesn't match.
///
/// # Example
///
/// ```ignore
/// const EXPECTED_PUSHER: [u8; 32] = [...];
/// const EXPECTED_PUSH_INDEX: u32 = 1;
///
/// validate_implementation(&component_id, &EXPECTED_PUSHER, EXPECTED_PUSH_INDEX)?;
/// ```
pub fn validate_implementation(
    id: &GvmComponentId,
    expected_pusher: &[u8; 32],
    expected_push_index: u32,
) -> Result<(), ContractRefError> {
    let code_id = id.header().component_code_id();
    let contract_code_id = code_id.contract_code_id();
    let pusher_bytes: [u8; 32] = contract_code_id.pusher_entity.into();
    let actual_push_index: u32 = contract_code_id.push_index.into();

    if pusher_bytes != *expected_pusher || actual_push_index != expected_push_index {
        return Err(ContractRefError::ImplementationMismatch {
            expected_pusher: *expected_pusher,
            expected_push_index,
            actual_pusher: pusher_bytes,
            actual_push_index,
        });
    }

    Ok(())
}

/// Validates that a component ID matches the expected instance AND component type parameters.
///
/// This function checks that the component was deployed by the expected entity
/// with the expected component index AND has the expected component type index.
///
/// # Arguments
///
/// * `id` - The component ID to validate
/// * `expected_deployer` - Expected deployer entity as 32 bytes
/// * `expected_component_index` - Expected component index
/// * `expected_type_index` - Expected component type index
///
/// # Returns
///
/// `Ok(())` if validation passes.
///
/// # Errors
///
/// * `ContractRefError::InstanceMismatch` - If deployer or component index doesn't match
/// * `ContractRefError::ComponentTypeMismatch` - If component type index doesn't match
pub fn validate_instance_component(
    id: &GvmComponentId,
    expected_deployer: &[u8; 32],
    expected_component_index: u32,
    expected_type_index: u32,
) -> Result<(), ContractRefError> {
    // First validate the instance
    validate_instance(id, expected_deployer, expected_component_index)?;

    // Then validate the component type index
    let actual_type_index = id
        .header()
        .component_code_id()
        .component_type_index()
        .as_u32();
    if actual_type_index != expected_type_index {
        return Err(ContractRefError::ComponentTypeMismatch {
            expected: expected_type_index,
            actual: actual_type_index,
        });
    }

    Ok(())
}

/// Validates that a component ID matches the expected implementation AND component type parameters.
///
/// This function checks that the component was deployed from code pushed by
/// the expected entity with the expected push index AND has the expected component type index.
///
/// # Arguments
///
/// * `id` - The component ID to validate
/// * `expected_pusher` - Expected pusher entity as 32 bytes
/// * `expected_push_index` - Expected push index
/// * `expected_type_index` - Expected component type index
///
/// # Returns
///
/// `Ok(())` if validation passes.
///
/// # Errors
///
/// * `ContractRefError::ImplementationMismatch` - If pusher or push index doesn't match
/// * `ContractRefError::ComponentTypeMismatch` - If component type index doesn't match
pub fn validate_implementation_component(
    id: &GvmComponentId,
    expected_pusher: &[u8; 32],
    expected_push_index: u32,
    expected_type_index: u32,
) -> Result<(), ContractRefError> {
    // First validate the implementation
    validate_implementation(id, expected_pusher, expected_push_index)?;

    // Then validate the component type index
    let actual_type_index = id
        .header()
        .component_code_id()
        .component_type_index()
        .as_u32();
    if actual_type_index != expected_type_index {
        return Err(ContractRefError::ComponentTypeMismatch {
            expected: expected_type_index,
            actual: actual_type_index,
        });
    }

    Ok(())
}

/// Validates that a component ID belongs to the specified contract and has the expected type index.
///
/// This function is used for self-reference types, where the contract is not known at compile
/// time but is provided at runtime (typically from a deployment result).
///
/// # Arguments
///
/// * `id` - The component ID to validate
/// * `contract` - The expected contract instance (from deployment result)
/// * `expected_type_index` - Expected component type index
///
/// # Returns
///
/// `Ok(())` if validation passes.
///
/// # Errors
///
/// * `SelfRefError::ContractMismatch` - If the component doesn't belong to the contract
/// * `SelfRefError::ComponentTypeMismatch` - If component type index doesn't match
///
/// # Example
///
/// ```ignore
/// let deploy_result = my_contract::deploy_contract(...).await?;
/// let contract = deploy_result.contract;
///
/// // Validate that holder_id belongs to the deployed contract and is a Holder (type index 1)
/// validate_self_ref(&holder_id, &contract, 1)?;
/// ```
pub fn validate_self_ref(
    id: &GvmComponentId,
    expected_contract: &GvmContract,
    expected_type_index: u32,
) -> Result<(), SelfRefError> {
    // Validate the component belongs to the expected contract
    let actual_contract = id.header().contract();
    let expected_deployer: [u8; 32] = expected_contract.deployer().into();
    let expected_component_index: u32 = expected_contract.component_index().into();
    let actual_deployer: [u8; 32] = actual_contract.deployer().into();
    let actual_component_index: u32 = actual_contract.component_index().into();

    if expected_deployer != actual_deployer || expected_component_index != actual_component_index {
        return Err(SelfRefError::ContractMismatch {
            expected_deployer,
            expected_component_index,
            actual_deployer,
            actual_component_index,
        });
    }

    // Validate the component type index
    let actual_type_index = id
        .header()
        .component_code_id()
        .component_type_index()
        .as_u32();
    if actual_type_index != expected_type_index {
        return Err(SelfRefError::ComponentTypeMismatch {
            expected: expected_type_index,
            actual: actual_type_index,
        });
    }

    Ok(())
}
