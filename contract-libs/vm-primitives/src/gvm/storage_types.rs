//! Storage types for GVM component installation.
//!
//! This module contains compact storage representations used internally
//! by the account for storing component installation metadata.

#[cfg(not(feature = "std"))]
use alloc::boxed::Box;
use bon::bon;
use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use gen_digest::HashDigest;
use gen_serialization::GenSafeSerialize;
use thiserror::Error;
use zerocopy_derive::{FromBytes, Immutable, IntoBytes, KnownLayout};

use super::{
    ComponentInstallationStatus, ComponentOwner, ContractVersion, GvmComponentCodeId,
    GvmComponentId, GvmContract, InstalledComponentInfo,
};
use crate::{EntityId, U32Le, VmComponentIndex};

/// Error when converting `InstalledComponentInfo` to `InstalledAccountInfo`.
///
/// This error occurs when the full component info contains non-default values
/// for fields that must be default for account storage.
#[derive(Debug, PartialEq, Eq, Hash, Error)]
pub enum InstalledAccountInfoConversionError {
    /// The `gvm_contract` field is not the default value.
    #[error("gvm_contract must be default for account, got {0:?}")]
    NonDefaultGvmContract(GvmContract),

    /// The `component_code_id` field is not the default value.
    #[error("component_code_id must be default for account, got {0:?}")]
    NonDefaultComponentCodeId(GvmComponentCodeId),

    /// The `installed_version` field does not match the required account version.
    #[error("installed_version must be {expected:?} for account, got {actual:?}")]
    NonDefaultInstalledVersion {
        expected: ContractVersion,
        actual: ContractVersion,
    },
}

/// Compact storage representation for non-account installed components.
///
/// This type stores all installation fields except the full owner origin.
/// Instead of storing a full owner `GvmComponentId`, it stores only the owner's
/// component index in the same entity.
///
/// On read, callers reconstruct full owner metadata by reading the owner's
/// installed component info and building a full `GvmComponentId`.
#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    BorshDeserialize,
    BorshSerialize,
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
)]
#[repr(transparent)]
struct InstalledCompactComponentStatusInStorage(U32Le);

impl From<ComponentInstallationStatus> for InstalledCompactComponentStatusInStorage {
    fn from(value: ComponentInstallationStatus) -> Self {
        Self(U32Le::new(value as u32))
    }
}

impl From<InstalledCompactComponentStatusInStorage> for ComponentInstallationStatus {
    fn from(value: InstalledCompactComponentStatusInStorage) -> Self {
        match u8::try_from(value.0.get()) {
            Ok(status_in_storage) => {
                match ComponentInstallationStatus::from_repr(status_in_storage) {
                    Some(status) => status,
                    None => ComponentInstallationStatus::Uninstalling,
                }
            }
            Err(_) => ComponentInstallationStatus::Uninstalling,
        }
    }
}

#[derive(
    Debug,
    Clone,
    Copy,
    PartialEq,
    Eq,
    BorshDeserialize,
    BorshSerialize,
    FromBytes,
    IntoBytes,
    KnownLayout,
    Immutable,
)]
#[repr(C)]
pub struct InstalledCompactComponentInfo {
    gvm_contract: GvmContract,
    component_code_id: GvmComponentCodeId,
    owner_component_index_in_entity: VmComponentIndex,
    status: InstalledCompactComponentStatusInStorage,
    installed_version: ContractVersion,
}

#[bon]
impl InstalledCompactComponentInfo {
    #[builder]
    pub fn new(
        gvm_contract: GvmContract,
        component_code_id: GvmComponentCodeId,
        owner_component_index_in_entity: VmComponentIndex,
        status: ComponentInstallationStatus,
        installed_version: ContractVersion,
    ) -> Self {
        Self {
            gvm_contract,
            component_code_id,
            owner_component_index_in_entity,
            status: status.into(),
            installed_version,
        }
    }
}

/// Error when converting `InstalledComponentInfo` to `InstalledCompactComponentInfo`.
#[derive(Debug, Clone, PartialEq, Eq, Error, BorshSerialize, BorshDeserialize)]
pub enum InstalledCompactComponentInfoConversionError {
    /// The `owner` field is not a component.
    #[error("owner must be a component for compact component storage")]
    NonComponentOwner,
}

/// Error when reconstructing `InstalledComponentInfo` from compact storage.
#[derive(Debug, Clone, PartialEq, Eq, Error, BorshSerialize, BorshDeserialize)]
pub enum InstalledCompactComponentInfoReconstructionError {
    /// The owner component's entity does not match the expected entity.
    #[error("owner entity mismatch: expected {expected:?}, got {actual:?}")]
    OwnerEntityMismatch {
        expected: Box<EntityId>,
        actual: Box<EntityId>,
    },

    /// The owner component's index does not match the stored index.
    #[error("owner index mismatch: expected {expected:?}, got {actual:?}")]
    OwnerIndexMismatch {
        expected: VmComponentIndex,
        actual: VmComponentIndex,
    },
}

impl InstalledCompactComponentInfo {
    /// Returns the target component contract for this installed component.
    pub fn gvm_contract(&self) -> GvmContract {
        self.gvm_contract
    }

    /// Returns the component code ID for this installed component.
    pub fn component_code_id(&self) -> GvmComponentCodeId {
        self.component_code_id
    }

    /// Returns the owner component index in the same entity.
    pub fn owner_component_index_in_entity(&self) -> VmComponentIndex {
        self.owner_component_index_in_entity
    }

    /// Returns the installation status.
    pub fn status(&self) -> ComponentInstallationStatus {
        self.status.into()
    }

    /// Returns the installed contract version.
    pub fn installed_version(&self) -> ContractVersion {
        self.installed_version
    }

    /// Converts from full `InstalledComponentInfo` to compact storage form.
    ///
    pub fn from_component_info(
        info: &InstalledComponentInfo,
    ) -> Result<Self, InstalledCompactComponentInfoConversionError> {
        let owner_component_id = info
            .owner
            .component_id()
            .ok_or(InstalledCompactComponentInfoConversionError::NonComponentOwner)?;

        let owner_component_index_in_entity: VmComponentIndex =
            (*owner_component_id.header().index()).into();

        Ok(Self::builder()
            .gvm_contract(info.gvm_contract)
            .component_code_id(info.component_code_id)
            .owner_component_index_in_entity(owner_component_index_in_entity)
            .status(info.status)
            .installed_version(info.installed_version)
            .build())
    }

    /// Reconstructs full `InstalledComponentInfo` with resolved owner metadata.
    ///
    /// Verifies that the given `owner_component_id` matches the stored
    /// `owner_component_index_in_entity` and belongs to `entity_id`.
    pub fn to_component_info(
        &self,
        entity_id: EntityId,
        owner_component_id: GvmComponentId,
    ) -> Result<InstalledComponentInfo, InstalledCompactComponentInfoReconstructionError> {
        let actual_entity = *owner_component_id.component_entity_id();
        if entity_id != actual_entity {
            return Err(
                InstalledCompactComponentInfoReconstructionError::OwnerEntityMismatch {
                    expected: Box::new(entity_id),
                    actual: Box::new(actual_entity),
                },
            );
        }

        let actual_index: VmComponentIndex = (*owner_component_id.header().index()).into();
        if self.owner_component_index_in_entity != actual_index {
            return Err(
                InstalledCompactComponentInfoReconstructionError::OwnerIndexMismatch {
                    expected: self.owner_component_index_in_entity,
                    actual: actual_index,
                },
            );
        }

        Ok(InstalledComponentInfo::builder()
            .gvm_contract(self.gvm_contract)
            .component_code_id(self.component_code_id)
            .owner(ComponentOwner::component(owner_component_id))
            .status(self.status())
            .installed_version(self.installed_version)
            .build())
    }
}

impl HashDigest for InstalledCompactComponentInfo {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.gvm_contract.hash_digest(state);
        self.component_code_id.hash_digest(state);
        self.owner_component_index_in_entity.hash_digest(state);
        self.status().hash_digest(state);
        self.installed_version.hash_digest(state);
    }
}

impl GenSafeSerialize for InstalledCompactComponentInfo {}

/// Compact storage representation for account installation info.
///
/// This type stores only the essential fields (`owner` and `status`) for the
/// account component. The other fields (`gvm_contract`, `component_code_id`,
/// `installed_version`) are always default values for account and are
/// reconstructed on read.
///
/// Use [`InstalledAccountInfo::from_account_component_info`] to convert
/// from full `InstalledComponentInfo` with validation, and
/// [`InstalledAccountInfo::to_account_component_info`] to reconstruct
/// the full type.
#[derive(Debug, Clone, PartialEq, Eq, BorshDeserialize, BorshSerialize)]
pub struct InstalledAccountInfo {
    owner: ComponentOwner,
    status: ComponentInstallationStatus,
}

impl InstalledAccountInfo {
    /// Creates a new `InstalledAccountInfo` with the given owner and status.
    ///
    /// The stored owner is normalized to the compact account representation by
    /// upgrading component owners to `ContractVersion::LATEST` and
    /// canonicalizing same-entity signer ownership.
    pub fn new(
        owner: ComponentOwner,
        status: ComponentInstallationStatus,
        entity_id: EntityId,
    ) -> Self {
        Self {
            owner: owner.normalize_for_entity(entity_id),
            status,
        }
    }

    /// Returns the owner of this account.
    pub fn owner(&self) -> &ComponentOwner {
        &self.owner
    }

    /// Returns the installation status.
    pub fn status(&self) -> ComponentInstallationStatus {
        self.status
    }

    /// Converts from `InstalledComponentInfo` to compact `InstalledAccountInfo`.
    ///
    /// This conversion validates that the account-specific fields have
    /// their expected default values:
    /// - `gvm_contract` must equal `GvmContract::default()`
    /// - `component_code_id` must equal `GvmComponentCodeId::default()`
    /// - `installed_version` must equal `ContractVersion::INITIAL_CODE_VERSION`
    ///
    /// # Arguments
    ///
    /// * `info` - The full component info to convert
    /// * `entity_id` - Entity that owns the account component and drives owner
    ///   normalization for compact storage
    /// # Returns
    ///
    /// * `Ok(InstalledAccountInfo)` if all account fields are default
    /// * `Err(InstalledAccountInfoConversionError)` if any field is non-default
    ///
    /// # Errors
    ///
    /// Returns an error variant indicating which field was non-default.
    pub fn from_account_component_info(
        info: &InstalledComponentInfo,
        entity_id: EntityId,
    ) -> Result<Self, InstalledAccountInfoConversionError> {
        if info.gvm_contract != GvmContract::default() {
            return Err(InstalledAccountInfoConversionError::NonDefaultGvmContract(
                info.gvm_contract,
            ));
        }

        if info.component_code_id != GvmComponentCodeId::default() {
            return Err(
                InstalledAccountInfoConversionError::NonDefaultComponentCodeId(
                    info.component_code_id,
                ),
            );
        }

        if info.installed_version != ContractVersion::INITIAL_CODE_VERSION {
            return Err(
                InstalledAccountInfoConversionError::NonDefaultInstalledVersion {
                    expected: ContractVersion::INITIAL_CODE_VERSION,
                    actual: info.installed_version,
                },
            );
        }

        Ok(Self::new(info.owner.clone(), info.status, entity_id))
    }

    /// Converts this compact info to a full `InstalledComponentInfo`.
    ///
    /// This method reconstructs the full type by materializing the default
    /// account values:
    /// - `gvm_contract` = `GvmContract::default()`
    /// - `component_code_id` = `GvmComponentCodeId::default()`
    /// - `installed_version` = `ContractVersion::INITIAL_CODE_VERSION`
    pub fn to_account_component_info(&self) -> InstalledComponentInfo {
        InstalledComponentInfo::builder()
            .gvm_contract(GvmContract::default())
            .component_code_id(GvmComponentCodeId::default())
            .owner(self.owner.clone())
            .status(self.status)
            .installed_version(ContractVersion::INITIAL_CODE_VERSION)
            .build()
    }
}

impl HashDigest for InstalledAccountInfo {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.owner.hash_digest(state);
        self.status.hash_digest(state);
    }
}

impl GenSafeSerialize for InstalledAccountInfo {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gvm::{
        ComponentTypeIndex, GVM_ACCOUNT_COMPONENT_INDEX, GvmComponentHeader, GvmComponentIndex,
        GvmPushIndex,
    };
    use crate::signer::EntityIdSigner;

    fn make_test_owner() -> ComponentOwner {
        let entity = EntityId::from_u64(42);
        ComponentOwner::signer(EntityIdSigner::from(entity))
    }

    fn make_component_owner(
        entity: EntityId,
        owner_component_index: GvmComponentIndex,
        owner_version: ContractVersion,
    ) -> ComponentOwner {
        let owner_contract = GvmContract::new(entity, owner_component_index);
        let owner_code_id =
            GvmComponentCodeId::new(entity, GvmPushIndex::new(7), ComponentTypeIndex::new(0));
        let owner_component_id = GvmComponentId::new(
            entity,
            GvmComponentHeader::builder()
                .version(owner_version)
                .index(owner_component_index)
                .contract(owner_contract)
                .component_code_id(owner_code_id)
                .build(),
        );
        ComponentOwner::component(owner_component_id)
    }

    #[test]
    fn new_preserves_external_signer_owner() {
        let owner = make_test_owner();
        let status = ComponentInstallationStatus::Ready;
        let entity = EntityId::from_u64(7);

        let info = InstalledAccountInfo::new(owner.clone(), status, entity);

        assert_eq!(info.owner(), &owner);
        assert_eq!(info.status(), status);
    }

    #[test]
    fn new_canonicalizes_matching_signer_owner() {
        let entity = EntityId::from_u64(42);
        let info = InstalledAccountInfo::new(
            make_test_owner(),
            ComponentInstallationStatus::Ready,
            entity,
        );

        assert_eq!(info.owner(), &ComponentOwner::Canonical);
    }

    #[test]
    fn new_upgrades_component_owner_to_latest_version() {
        let entity = EntityId::from_u64(43);
        let owner = make_component_owner(
            entity,
            GvmComponentIndex::specified(VmComponentIndex::new(3)),
            ContractVersion::specific(9),
        );
        let info = InstalledAccountInfo::new(owner, ComponentInstallationStatus::Ready, entity);

        assert!(matches!(
            info.owner(),
            ComponentOwner::Component(component_id)
                if component_id.header().version() == &ContractVersion::LATEST
        ));
    }

    #[test]
    fn from_account_component_info_succeeds_with_defaults() {
        let owner = make_test_owner();
        let entity = EntityId::from_u64(7);
        let full_info = InstalledComponentInfo::builder()
            .gvm_contract(GvmContract::default())
            .component_code_id(GvmComponentCodeId::default())
            .owner(owner.clone())
            .status(ComponentInstallationStatus::Ready)
            .installed_version(ContractVersion::INITIAL_CODE_VERSION)
            .build();

        let result = InstalledAccountInfo::from_account_component_info(&full_info, entity);

        assert!(result.is_ok());
        let compact = result.unwrap();
        assert_eq!(compact.owner(), &owner);
        assert_eq!(compact.status(), ComponentInstallationStatus::Ready);
    }

    #[test]
    fn from_account_component_info_canonicalizes_matching_signer_owner() {
        let entity = EntityId::from_u64(42);
        let owner = make_test_owner();
        let full_info = InstalledComponentInfo::builder()
            .gvm_contract(GvmContract::default())
            .component_code_id(GvmComponentCodeId::default())
            .owner(owner)
            .status(ComponentInstallationStatus::Ready)
            .installed_version(ContractVersion::INITIAL_CODE_VERSION)
            .build();

        let compact = InstalledAccountInfo::from_account_component_info(&full_info, entity)
            .expect("account conversion should succeed");

        assert_eq!(compact.owner(), &ComponentOwner::Canonical);
    }

    #[test]
    fn from_account_component_info_sets_component_owner_to_latest_version() {
        let entity = EntityId::from_u64(43);
        let owner = make_component_owner(
            entity,
            GvmComponentIndex::specified(VmComponentIndex::new(3)),
            ContractVersion::specific(9),
        );
        let full_info = InstalledComponentInfo::builder()
            .gvm_contract(GvmContract::default())
            .component_code_id(GvmComponentCodeId::default())
            .owner(owner)
            .status(ComponentInstallationStatus::Ready)
            .installed_version(ContractVersion::INITIAL_CODE_VERSION)
            .build();

        let compact = InstalledAccountInfo::from_account_component_info(&full_info, entity)
            .expect("account conversion should succeed");

        assert!(matches!(
            compact.owner(),
            ComponentOwner::Component(component_id)
                if component_id.header().version() == &ContractVersion::LATEST
        ));
    }

    #[test]
    fn from_account_component_info_fails_with_non_default_gvm_contract() {
        let owner = make_test_owner();
        let entity = EntityId::from_u64(7);
        let contract_entity = EntityId::from_u64(99);
        let non_default_contract = GvmContract::new(
            contract_entity,
            GvmComponentIndex::from(VmComponentIndex::new(5)),
        );

        let full_info = InstalledComponentInfo::builder()
            .gvm_contract(non_default_contract)
            .component_code_id(GvmComponentCodeId::default())
            .owner(owner)
            .status(ComponentInstallationStatus::Ready)
            .installed_version(ContractVersion::INITIAL_CODE_VERSION)
            .build();

        let result = InstalledAccountInfo::from_account_component_info(&full_info, entity);

        assert!(matches!(
            result,
            Err(InstalledAccountInfoConversionError::NonDefaultGvmContract(
                _
            ))
        ));
    }

    #[test]
    fn from_account_component_info_fails_with_non_default_component_code_id() {
        let owner = make_test_owner();
        let entity = EntityId::from_u64(7);
        let code_entity = EntityId::from_u64(99);
        let non_default_code_id = GvmComponentCodeId::new(
            code_entity,
            GvmPushIndex::new(1),
            ComponentTypeIndex::new(0),
        );

        let full_info = InstalledComponentInfo::builder()
            .gvm_contract(GvmContract::default())
            .component_code_id(non_default_code_id)
            .owner(owner)
            .status(ComponentInstallationStatus::Ready)
            .installed_version(ContractVersion::INITIAL_CODE_VERSION)
            .build();

        let result = InstalledAccountInfo::from_account_component_info(&full_info, entity);

        assert!(matches!(
            result,
            Err(InstalledAccountInfoConversionError::NonDefaultComponentCodeId(_))
        ));
    }

    #[test]
    fn from_account_component_info_fails_with_non_required_version() {
        let owner = make_test_owner();
        let entity = EntityId::from_u64(7);
        let non_required_version = ContractVersion::specific(100);

        let full_info = InstalledComponentInfo::builder()
            .gvm_contract(GvmContract::default())
            .component_code_id(GvmComponentCodeId::default())
            .owner(owner)
            .status(ComponentInstallationStatus::Ready)
            .installed_version(non_required_version)
            .build();

        let result = InstalledAccountInfo::from_account_component_info(&full_info, entity);

        assert!(matches!(
            result,
            Err(InstalledAccountInfoConversionError::NonDefaultInstalledVersion { .. })
        ));
    }

    #[test]
    fn to_account_component_info_reconstructs_defaults() {
        let owner = make_test_owner();
        let compact = InstalledAccountInfo::new(
            owner.clone(),
            ComponentInstallationStatus::Ready,
            EntityId::from_u64(7),
        );

        let full_info = compact.to_account_component_info();

        assert_eq!(full_info.gvm_contract, GvmContract::default());
        assert_eq!(full_info.component_code_id, GvmComponentCodeId::default());
        assert_eq!(full_info.owner, owner);
        assert_eq!(full_info.status, ComponentInstallationStatus::Ready);
        assert_eq!(
            full_info.installed_version,
            ContractVersion::INITIAL_CODE_VERSION
        );
    }

    #[test]
    fn roundtrip_conversion_preserves_data() {
        let owner = make_test_owner();
        let entity = EntityId::from_u64(7);
        let original = InstalledComponentInfo::builder()
            .gvm_contract(GvmContract::default())
            .component_code_id(GvmComponentCodeId::default())
            .owner(owner)
            .status(ComponentInstallationStatus::Ready)
            .installed_version(ContractVersion::INITIAL_CODE_VERSION)
            .build();

        let compact = InstalledAccountInfo::from_account_component_info(&original, entity).unwrap();
        let reconstructed = compact.to_account_component_info();

        assert_eq!(original, reconstructed);
    }

    #[test]
    fn borsh_roundtrip() {
        let owner = make_test_owner();
        let original = InstalledAccountInfo::new(
            owner,
            ComponentInstallationStatus::Ready,
            EntityId::from_u64(7),
        );

        let bytes = borsh::to_vec(&original).expect("serialization should succeed");
        let decoded =
            InstalledAccountInfo::try_from_slice(&bytes).expect("deserialization should succeed");

        assert_eq!(original, decoded);
    }

    #[test]
    fn compact_from_component_info_succeeds_with_component_owner() {
        let entity = EntityId::from_u64(101);
        let owner_component_index = VmComponentIndex::new(9);
        let owner = make_component_owner(
            entity,
            GvmComponentIndex::specified(owner_component_index),
            ContractVersion::specific(4),
        );
        let full_info = InstalledComponentInfo::builder()
            .gvm_contract(GvmContract::new(
                entity,
                GvmComponentIndex::specified(VmComponentIndex::new(1)),
            ))
            .component_code_id(GvmComponentCodeId::new(
                entity,
                GvmPushIndex::new(2),
                ComponentTypeIndex::new(3),
            ))
            .owner(owner)
            .status(ComponentInstallationStatus::Ready)
            .installed_version(ContractVersion::specific(11))
            .build();

        let compact = InstalledCompactComponentInfo::from_component_info(&full_info)
            .expect("compact conversion should succeed");

        assert_eq!(compact.gvm_contract(), full_info.gvm_contract);
        assert_eq!(compact.component_code_id(), full_info.component_code_id);
        assert_eq!(
            compact.owner_component_index_in_entity(),
            owner_component_index
        );
        assert_eq!(compact.status(), full_info.status);
        assert_eq!(compact.installed_version(), full_info.installed_version);
    }

    #[test]
    fn compact_from_component_info_fails_for_signer_owner() {
        let entity = EntityId::from_u64(202);
        let owner = make_test_owner();
        let full_info = InstalledComponentInfo::builder()
            .gvm_contract(GvmContract::new(
                entity,
                GvmComponentIndex::specified(VmComponentIndex::new(1)),
            ))
            .component_code_id(GvmComponentCodeId::new(
                entity,
                GvmPushIndex::new(3),
                ComponentTypeIndex::new(1),
            ))
            .owner(owner)
            .status(ComponentInstallationStatus::Ready)
            .installed_version(ContractVersion::specific(9))
            .build();

        let result = InstalledCompactComponentInfo::from_component_info(&full_info);
        assert!(matches!(
            result,
            Err(InstalledCompactComponentInfoConversionError::NonComponentOwner)
        ));
    }

    #[test]
    fn compact_from_component_info_maps_unspecified_owner_to_account_index() {
        let entity = EntityId::from_u64(303);
        let owner =
            make_component_owner(entity, GvmComponentIndex::ACCOUNT, ContractVersion::LATEST);
        let full_info = InstalledComponentInfo::builder()
            .gvm_contract(GvmContract::new(
                entity,
                GvmComponentIndex::specified(VmComponentIndex::new(2)),
            ))
            .component_code_id(GvmComponentCodeId::new(
                entity,
                GvmPushIndex::new(4),
                ComponentTypeIndex::new(2),
            ))
            .owner(owner)
            .status(ComponentInstallationStatus::Installing)
            .installed_version(ContractVersion::specific(5))
            .build();

        let compact = InstalledCompactComponentInfo::from_component_info(&full_info)
            .expect("compact conversion should succeed");
        assert_eq!(
            compact.owner_component_index_in_entity(),
            GVM_ACCOUNT_COMPONENT_INDEX
        );
    }

    #[test]
    fn compact_to_component_info_reconstructs_owner() {
        let entity = EntityId::from_u64(404);
        let owner_component_id = GvmComponentId::new(
            entity,
            GvmComponentHeader::builder()
                .version(ContractVersion::specific(3))
                .index(GvmComponentIndex::specified(VmComponentIndex::new(6)))
                .contract(GvmContract::new(
                    entity,
                    GvmComponentIndex::specified(VmComponentIndex::new(1)),
                ))
                .component_code_id(GvmComponentCodeId::new(
                    entity,
                    GvmPushIndex::new(55),
                    ComponentTypeIndex::new(1),
                ))
                .build(),
        );
        let compact = InstalledCompactComponentInfo::builder()
            .gvm_contract(GvmContract::new(
                entity,
                GvmComponentIndex::specified(VmComponentIndex::new(7)),
            ))
            .component_code_id(GvmComponentCodeId::new(
                entity,
                GvmPushIndex::new(8),
                ComponentTypeIndex::new(0),
            ))
            .owner_component_index_in_entity(VmComponentIndex::new(6))
            .status(ComponentInstallationStatus::Ready)
            .installed_version(ContractVersion::specific(12))
            .build();

        let reconstructed = compact
            .to_component_info(entity, owner_component_id)
            .expect("reconstruction should succeed");
        assert_eq!(reconstructed.gvm_contract, compact.gvm_contract());
        assert_eq!(reconstructed.component_code_id, compact.component_code_id());
        assert_eq!(
            reconstructed.owner,
            ComponentOwner::component(owner_component_id)
        );
        assert_eq!(reconstructed.status, compact.status());
        assert_eq!(reconstructed.installed_version, compact.installed_version());
    }

    #[test]
    fn compact_to_component_info_fails_for_owner_entity_mismatch() {
        let expected_entity = EntityId::from_u64(404);
        let actual_owner_entity = EntityId::from_u64(405);
        let owner_component_id = GvmComponentId::new(
            actual_owner_entity,
            GvmComponentHeader::builder()
                .version(ContractVersion::specific(3))
                .index(GvmComponentIndex::specified(VmComponentIndex::new(6)))
                .contract(GvmContract::new(
                    actual_owner_entity,
                    GvmComponentIndex::specified(VmComponentIndex::new(1)),
                ))
                .component_code_id(GvmComponentCodeId::new(
                    actual_owner_entity,
                    GvmPushIndex::new(55),
                    ComponentTypeIndex::new(1),
                ))
                .build(),
        );
        let compact = InstalledCompactComponentInfo::builder()
            .gvm_contract(GvmContract::new(
                expected_entity,
                GvmComponentIndex::specified(VmComponentIndex::new(7)),
            ))
            .component_code_id(GvmComponentCodeId::new(
                expected_entity,
                GvmPushIndex::new(8),
                ComponentTypeIndex::new(0),
            ))
            .owner_component_index_in_entity(VmComponentIndex::new(6))
            .status(ComponentInstallationStatus::Ready)
            .installed_version(ContractVersion::specific(12))
            .build();

        let result = compact.to_component_info(expected_entity, owner_component_id);
        assert!(matches!(
            result,
            Err(InstalledCompactComponentInfoReconstructionError::OwnerEntityMismatch {
                expected,
                actual,
            }) if *expected == expected_entity && *actual == actual_owner_entity
        ));
    }

    #[test]
    fn compact_to_component_info_fails_for_owner_index_mismatch() {
        let entity = EntityId::from_u64(404);
        let owner_component_id = GvmComponentId::new(
            entity,
            GvmComponentHeader::builder()
                .version(ContractVersion::specific(3))
                .index(GvmComponentIndex::specified(VmComponentIndex::new(7)))
                .contract(GvmContract::new(
                    entity,
                    GvmComponentIndex::specified(VmComponentIndex::new(1)),
                ))
                .component_code_id(GvmComponentCodeId::new(
                    entity,
                    GvmPushIndex::new(55),
                    ComponentTypeIndex::new(1),
                ))
                .build(),
        );
        let compact = InstalledCompactComponentInfo::builder()
            .gvm_contract(GvmContract::new(
                entity,
                GvmComponentIndex::specified(VmComponentIndex::new(7)),
            ))
            .component_code_id(GvmComponentCodeId::new(
                entity,
                GvmPushIndex::new(8),
                ComponentTypeIndex::new(0),
            ))
            .owner_component_index_in_entity(VmComponentIndex::new(6))
            .status(ComponentInstallationStatus::Ready)
            .installed_version(ContractVersion::specific(12))
            .build();

        let result = compact.to_component_info(entity, owner_component_id);
        assert!(matches!(
            result,
            Err(InstalledCompactComponentInfoReconstructionError::OwnerIndexMismatch {
                expected,
                actual,
            }) if expected == VmComponentIndex::new(6) && actual == VmComponentIndex::new(7)
        ));
    }

    #[test]
    fn compact_zerocopy_roundtrip() {
        let entity = EntityId::from_u64(505);
        let original = InstalledCompactComponentInfo::builder()
            .gvm_contract(GvmContract::new(
                entity,
                GvmComponentIndex::specified(VmComponentIndex::new(4)),
            ))
            .component_code_id(GvmComponentCodeId::new(
                entity,
                GvmPushIndex::new(9),
                ComponentTypeIndex::new(2),
            ))
            .owner_component_index_in_entity(VmComponentIndex::new(1))
            .status(ComponentInstallationStatus::Installing)
            .installed_version(ContractVersion::specific(18))
            .build();

        let bytes = <InstalledCompactComponentInfo as zerocopy::IntoBytes>::as_bytes(&original);
        let decoded =
            <InstalledCompactComponentInfo as zerocopy::FromBytes>::read_from_bytes(bytes)
                .expect("zerocopy deserialization should succeed");

        assert_eq!(original, decoded);
    }

    #[test]
    fn compact_status_clamps_out_of_range_values_to_last_variant() {
        let entity = EntityId::from_u64(606);
        let original = InstalledCompactComponentInfo::builder()
            .gvm_contract(GvmContract::new(
                entity,
                GvmComponentIndex::specified(VmComponentIndex::new(4)),
            ))
            .component_code_id(GvmComponentCodeId::new(
                entity,
                GvmPushIndex::new(9),
                ComponentTypeIndex::new(2),
            ))
            .owner_component_index_in_entity(VmComponentIndex::new(1))
            .status(ComponentInstallationStatus::Ready)
            .installed_version(ContractVersion::specific(18))
            .build();

        let mut bytes =
            <InstalledCompactComponentInfo as zerocopy::IntoBytes>::as_bytes(&original).to_vec();
        let status_offset_in_bytes = size_of::<GvmContract>()
            .saturating_add(size_of::<GvmComponentCodeId>())
            .saturating_add(size_of::<VmComponentIndex>());
        bytes[status_offset_in_bytes] = u8::MAX;
        let decoded = <InstalledCompactComponentInfo as zerocopy::FromBytes>::read_from_bytes(
            bytes.as_slice(),
        )
        .expect("zerocopy deserialization should succeed");

        assert_eq!(decoded.status(), ComponentInstallationStatus::Uninstalling);
    }
}
