//! Re-exported types from the framework crates for use in generated client code.
//!
//! This module provides all the system types that contracts can use in their
//! method signatures. Generated client code references these types via
//! `::client_sdk::types::*` so that users only need to depend on `client-sdk`.
//!
//! The types exported here must match `gen_system_types::SystemType`.
//! A test verifies this invariant.

// Core identity types from vm-primitives
pub use gen_riscv_artifact::RiscvCodeArtifact;
pub use vm_primitives::ActivationId;
pub use vm_primitives::EntityId;
pub use vm_primitives::gvm::{
    ComponentOwner, ComponentTypeIndex, ContractVersion, DefaultGvmOrigin, GvmAccount,
    GvmComponentCodeId, GvmComponentHeader, GvmComponentId, GvmComponentIndex, GvmContract,
    GvmContractCodeId, GvmPushIndex, InstalledComponentInfo, VmBytes,
};

// Collection types from vm-primitives for Borsh-serializable maps and sets
// These types have custom Borsh implementations that ensure serialization compatibility
// between smart contracts (no_std) and client code (std).
pub use vm_primitives::{HashMap, HashSet, IndexMap, IndexSet};

// Standard library collections (already Borsh-serializable)
pub use std::collections::{BTreeMap, BTreeSet, VecDeque};

// Builtin component types (used by Account and other builtin component clients)
// These are implementation types that need to be accessible for generated clients
pub use ecalls::types::NewComponent;

// Types from gen-types
pub use gen_types::CallbackResult;
pub use gen_types::Result as GenieResult;
pub use gen_types::{AmountInSubunits, CallerIdentity, GenieError, GvmError};

#[cfg(test)]
mod tests {
    use gen_system_types::SystemType;
    use strum::VariantArray;

    /// Verifies that all system types defined in `SystemType::VARIANTS`
    /// are exported from this module.
    ///
    /// This test ensures the client-sdk exports stay in sync with the authoritative
    /// system types list. The test uses compile-time type checks - if a type is missing
    /// from this module, the test will fail to compile.
    #[test]
    fn test_all_system_types_are_exported() {
        // Helper macro to verify a type exists and is accessible.
        // This is checked at compile-time.
        macro_rules! assert_type_exported {
            ($type:ty) => {
                fn _check<T>(_: ::core::option::Option<$type>) {}
            };
        }

        // Using the enum directly gives us compile-time exhaustiveness checking.
        // If a new variant is added to SystemType, this match will fail to compile.
        for system_type in SystemType::VARIANTS {
            match system_type {
                SystemType::AmountInSubunits => {
                    assert_type_exported!(super::AmountInSubunits);
                }
                SystemType::EntityId => {
                    assert_type_exported!(super::EntityId);
                }
                SystemType::GvmComponentId => {
                    assert_type_exported!(super::GvmComponentId);
                }
                SystemType::GvmComponentHeader => {
                    assert_type_exported!(super::GvmComponentHeader);
                }
                SystemType::GvmComponentIndex => {
                    assert_type_exported!(super::GvmComponentIndex);
                }
                SystemType::GvmPushIndex => {
                    assert_type_exported!(super::GvmPushIndex);
                }
                SystemType::GvmContract => {
                    assert_type_exported!(super::GvmContract);
                }
                SystemType::GvmContractCodeId => {
                    assert_type_exported!(super::GvmContractCodeId);
                }
                SystemType::ContractVersion => {
                    assert_type_exported!(super::ContractVersion);
                }
                SystemType::GvmComponentCodeId => {
                    assert_type_exported!(super::GvmComponentCodeId);
                }
                SystemType::ComponentTypeIndex => {
                    assert_type_exported!(super::ComponentTypeIndex);
                }
                SystemType::CallerIdentity => {
                    assert_type_exported!(super::CallerIdentity);
                }
                SystemType::ComponentOwner => {
                    assert_type_exported!(super::ComponentOwner);
                }
                SystemType::DefaultGvmOrigin => {
                    assert_type_exported!(super::DefaultGvmOrigin);
                }
                SystemType::GenieError => {
                    assert_type_exported!(super::GenieError);
                }
                SystemType::GenieResult => {
                    // GenieResult is a generic type alias Result<T, GenieError>
                    assert_type_exported!(super::GenieResult<()>);
                }
                SystemType::CallbackResult => {
                    assert_type_exported!(super::CallbackResult<()>);
                }
                SystemType::GvmError => {
                    assert_type_exported!(super::GvmError);
                }
                SystemType::VmBytes => {
                    assert_type_exported!(super::VmBytes);
                }
            }
        }
    }
}
