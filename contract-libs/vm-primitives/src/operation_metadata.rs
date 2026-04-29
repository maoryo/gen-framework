//! Operation metadata for GVM operations.
//!
//! This module provides the `OperationMetadata` struct which carries additional
//! metadata through call chains, including delegated access modifiers.

use core::fmt;

use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use gen_digest::HashDigest;
use gen_serialization::GenSafeSerialize;

use crate::DelegatedAccessModifierContainer;
use crate::NoGranter;
use crate::gvm::{DefaultGvmOrigin, GvmComponentId};

/// Error returned when converting user operation metadata to full metadata fails.
///
/// This occurs when the metadata contains delegated access modifiers with
/// unsupported attributes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvalidMetadataError;

impl fmt::Display for InvalidMetadataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Operation metadata contains unsupported attributes")
    }
}

#[cfg(feature = "std")]
impl std::error::Error for InvalidMetadataError {}

/// Metadata that accompanies GVM operations through call chains.
///
/// This struct carries additional context that needs to propagate through
/// the call chain, such as delegated access modifiers.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct OperationMetadata<Granter = DefaultGvmOrigin> {
    delegated_access: Option<DelegatedAccessModifierContainer<Granter>>,
}

trait MergeDelegatedAccess: Sized {
    fn merge(self, other: Self) -> Self;
}

impl MergeDelegatedAccess for DelegatedAccessModifierContainer<NoGranter> {
    fn merge(mut self, other: Self) -> Self {
        self.add_all(&other);
        self
    }
}

impl MergeDelegatedAccess for DelegatedAccessModifierContainer<DefaultGvmOrigin> {
    fn merge(mut self, other: Self) -> Self {
        self.add_all(&other);
        self
    }
}

impl<Granter> Default for OperationMetadata<Granter> {
    fn default() -> Self {
        Self::new()
    }
}

impl<Granter> OperationMetadata<Granter> {
    /// Creates an empty metadata instance.
    pub fn new() -> Self {
        Self {
            delegated_access: None,
        }
    }

    /// Builder method to add delegated access modifiers.
    ///
    /// # Example
    /// ```ignore
    /// let metadata = OperationMetadata::default().with_delegated_access(container);
    /// ```
    pub fn with_delegated_access(
        mut self,
        delegated_access: DelegatedAccessModifierContainer<Granter>,
    ) -> Self {
        self.delegated_access = Some(delegated_access);
        self
    }

    /// Returns the delegated access modifiers, if any.
    pub fn delegated_access(&self) -> Option<&DelegatedAccessModifierContainer<Granter>> {
        self.delegated_access.as_ref()
    }

    /// Returns a mutable reference to the delegated access modifiers, if any.
    pub fn delegated_access_mut(
        &mut self,
    ) -> Option<&mut DelegatedAccessModifierContainer<Granter>> {
        self.delegated_access.as_mut()
    }

    /// Takes ownership of the delegated access modifiers, leaving None in its place.
    pub fn take_delegated_access(&mut self) -> Option<DelegatedAccessModifierContainer<Granter>> {
        self.delegated_access.take()
    }

    /// Sets the delegated access modifiers.
    pub fn set_delegated_access(
        &mut self,
        delegated_access: DelegatedAccessModifierContainer<Granter>,
    ) {
        self.delegated_access = Some(delegated_access);
    }

    /// Returns true if this metadata has no content.
    pub fn is_empty(&self) -> bool {
        let OperationMetadata { delegated_access } = self;
        delegated_access.is_none()
    }
}

fn merge_operation_metadata<Granter>(
    mut metadata: OperationMetadata<Granter>,
    other: OperationMetadata<Granter>,
) -> OperationMetadata<Granter>
where
    DelegatedAccessModifierContainer<Granter>: MergeDelegatedAccess,
{
    let OperationMetadata {
        delegated_access: other_delegated_access,
    } = other;

    metadata.delegated_access = match (metadata.delegated_access.take(), other_delegated_access) {
        (Some(existing), Some(additional)) => Some(existing.merge(additional)),
        (Some(existing), None) => Some(existing),
        (None, Some(additional)) => Some(additional),
        (None, None) => None,
    };

    metadata
}

impl OperationMetadata<NoGranter> {
    /// Merges another metadata value into this one.
    ///
    /// This is the central merge point for `OperationMetadata`. Keep this
    /// implementation exhaustive so adding fields to `OperationMetadata`
    /// forces an explicit merge decision for the new field.
    pub fn merge(self, other: Self) -> Self {
        merge_operation_metadata(self, other)
    }
}

impl OperationMetadata<NoGranter> {
    /// Converts this user metadata to full `OperationMetadata`.
    ///
    /// The granter for all delegated access modifiers is set to the provided origin.
    ///
    /// # Arguments
    ///
    /// * `granter` - The origin that is granting access (set by the kernel)
    ///
    /// # Returns
    ///
    /// * `Ok(metadata)` if conversion succeeds
    /// * `Err(InvalidMetadataError)` if any modifier has unsupported attributes
    pub fn into_full_metadata(
        self,
        granter: DefaultGvmOrigin,
    ) -> Result<OperationMetadata<DefaultGvmOrigin>, InvalidMetadataError> {
        let OperationMetadata {
            delegated_access: partial_delegated_access,
        } = self;
        let full_delegated_access = match partial_delegated_access {
            Some(container) => Some(
                container
                    .into_full_container(granter)
                    .ok_or(InvalidMetadataError)?,
            ),
            None => None,
        };

        Ok(OperationMetadata::<DefaultGvmOrigin> {
            delegated_access: full_delegated_access,
        })
    }
}

impl OperationMetadata<DefaultGvmOrigin> {
    /// Merges another metadata value into this one.
    ///
    /// This is the central merge point for `OperationMetadata`. Keep this
    /// implementation exhaustive so adding fields to `OperationMetadata`
    /// forces an explicit merge decision for the new field.
    pub fn merge(self, other: Self) -> Self {
        merge_operation_metadata(self, other)
    }

    /// Creates new metadata for outgoing calls by cloning and optionally adding grants.
    ///
    /// This is used when propagating metadata through the call chain.
    /// The additional grants are merged into the existing delegated access modifiers.
    pub fn new_outgoing(
        &self,
        additional_grants: Option<&DelegatedAccessModifierContainer>,
    ) -> OperationMetadata<DefaultGvmOrigin> {
        let delegated_access = match (&self.delegated_access, additional_grants) {
            (None, None) => None,
            (Some(existing), None) => Some(existing.clone()),
            (None, Some(additional)) => Some(additional.clone()),
            (Some(existing), Some(additional)) => Some(existing.new_outgoing(Some(additional))),
        };

        OperationMetadata { delegated_access }
    }

    /// Returns delegated access modifiers filtered by scope, only cloning matching modifiers.
    ///
    /// Only clones modifiers whose scope matches the target component.
    pub fn delegated_access_for_component(
        &self,
        component_id: &GvmComponentId,
    ) -> Option<DelegatedAccessModifierContainer> {
        self.delegated_access
            .as_ref()
            .map(|da| da.filter_by_scope(component_id))
            .filter(|da| !da.is_empty())
    }
}

/// Extension methods for optional `OperationMetadata<DefaultGvmOrigin>`.
pub trait OperationMetadataFullOptionExt {
    /// Returns delegated access modifiers filtered by scope, only cloning matching modifiers.
    ///
    /// Only clones modifiers whose scope matches the target component.
    ///
    /// # Arguments
    ///
    /// * `component_id` - The component ID to filter delegated access modifiers by scope
    ///
    /// # Returns
    ///
    /// Returns `Some(DelegatedAccessModifierContainer)` containing only the modifiers whose
    /// scope matches the target component. Returns `None` if:
    /// * The metadata contains no delegated access modifiers, or
    /// * After filtering by scope, no matching modifiers remain (empty container)
    fn delegated_access_for_component(
        &self,
        component_id: &GvmComponentId,
    ) -> Option<DelegatedAccessModifierContainer>;
}

impl OperationMetadataFullOptionExt for Option<OperationMetadata<DefaultGvmOrigin>> {
    fn delegated_access_for_component(
        &self,
        component_id: &GvmComponentId,
    ) -> Option<DelegatedAccessModifierContainer> {
        self.as_ref()?.delegated_access_for_component(component_id)
    }
}

impl OperationMetadataFullOptionExt for Option<&OperationMetadata<DefaultGvmOrigin>> {
    fn delegated_access_for_component(
        &self,
        component_id: &GvmComponentId,
    ) -> Option<DelegatedAccessModifierContainer> {
        self.as_ref()?.delegated_access_for_component(component_id)
    }
}

impl<Granter: HashDigest> HashDigest for OperationMetadata<Granter> {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        let OperationMetadata { delegated_access } = self;
        delegated_access.hash_digest(state);
    }
}

impl GenSafeSerialize for OperationMetadata<DefaultGvmOrigin> {}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        AbacAttribute, AbacAttributes, DelegatedAccessModifier, EntityId, GrantScope,
        VmComponentIndex,
        gvm::{
            ComponentTypeIndex, ContractVersion, GvmComponentCodeId, GvmComponentHeader,
            GvmComponentIndex, GvmContract, GvmPushIndex,
        },
    };

    fn make_entity_id(byte: u8) -> EntityId {
        let mut bytes = [0u8; 32];
        bytes[0] = byte;
        EntityId::from_bytes(bytes)
    }

    fn make_origin(entity_byte: u8) -> DefaultGvmOrigin {
        DefaultGvmOrigin::from(make_entity_id(entity_byte))
    }

    fn make_component_id(entity_byte: u8, index: u32) -> GvmComponentId {
        let entity_id = make_entity_id(entity_byte);
        let root = GvmContract::new(entity_id, GvmComponentIndex::default());
        let code_id =
            GvmComponentCodeId::new(entity_id, GvmPushIndex::new(0), ComponentTypeIndex::new(0));

        GvmComponentId::new(
            entity_id,
            GvmComponentHeader::builder()
                .version(ContractVersion::LATEST)
                .index(GvmComponentIndex::specified(VmComponentIndex::new(index)))
                .contract(root)
                .component_code_id(code_id)
                .build(),
        )
    }

    #[test]
    fn test_empty_metadata() {
        let metadata = OperationMetadata::<DefaultGvmOrigin>::new();
        assert!(metadata.is_empty());
        assert!(metadata.delegated_access().is_none());
    }

    #[test]
    fn test_with_delegated_access() {
        let granter = make_origin(1);
        let grantee = make_origin(2);
        let owner = AbacAttributes::from_single(AbacAttribute::Owner);

        let modifier = DelegatedAccessModifier::<DefaultGvmOrigin>::new(
            granter,
            grantee,
            GrantScope::Everything,
            owner,
        )
        .expect("DelegatedAccessModifier creation should succeed with valid inputs");

        let container = DelegatedAccessModifierContainer::from_single(modifier);
        let metadata =
            OperationMetadata::<DefaultGvmOrigin>::default().with_delegated_access(container);

        assert!(!metadata.is_empty());
        assert!(metadata.delegated_access().is_some());
    }

    #[test]
    fn test_new_outgoing_empty() {
        let metadata = OperationMetadata::<DefaultGvmOrigin>::new();
        let outgoing = metadata.new_outgoing(None);
        assert!(outgoing.is_empty());
    }

    #[test]
    fn test_new_outgoing_with_additional() {
        let granter = make_origin(1);
        let grantee = make_origin(2);
        let owner = AbacAttributes::from_single(AbacAttribute::Owner);

        let modifier = DelegatedAccessModifier::<DefaultGvmOrigin>::new(
            granter,
            grantee,
            GrantScope::Everything,
            owner,
        )
        .expect("DelegatedAccessModifier creation should succeed with valid inputs");

        let container = DelegatedAccessModifierContainer::from_single(modifier);

        let metadata = OperationMetadata::<DefaultGvmOrigin>::new();
        let outgoing = metadata.new_outgoing(Some(&container));

        assert!(!outgoing.is_empty());
        assert_eq!(
            outgoing
                .delegated_access()
                .expect("outgoing should have delegated access")
                .len(),
            1
        );
    }

    #[test]
    fn test_option_ref_delegated_access_for_component() {
        let granter = make_origin(1);
        let grantee = make_origin(2);
        let component = make_component_id(5, 5);
        let other_component = make_component_id(6, 6);
        let owner = AbacAttributes::from_single(AbacAttribute::Owner);

        let modifier = DelegatedAccessModifier::<DefaultGvmOrigin>::new(
            granter,
            grantee,
            GrantScope::Specific(component),
            owner,
        )
        .expect("DelegatedAccessModifier creation should succeed with valid inputs");

        let metadata = OperationMetadata::<DefaultGvmOrigin>::default()
            .with_delegated_access(DelegatedAccessModifierContainer::from_single(modifier));
        let borrowed_metadata: Option<&OperationMetadata<DefaultGvmOrigin>> = Some(&metadata);
        let no_metadata: Option<&OperationMetadata<DefaultGvmOrigin>> = None;

        assert!(
            no_metadata
                .delegated_access_for_component(&component)
                .is_none()
        );
        assert!(
            borrowed_metadata
                .delegated_access_for_component(&component)
                .is_some()
        );
        assert!(
            borrowed_metadata
                .delegated_access_for_component(&other_component)
                .is_none()
        );
    }

    #[test]
    fn test_new_outgoing_merges() {
        let granter1 = make_origin(1);
        let grantee1 = make_origin(2);
        let granter2 = make_origin(3);
        let grantee2 = make_origin(4);
        let comp = make_component_id(5, 5);
        let owner = AbacAttributes::from_single(AbacAttribute::Owner);

        let modifier1 = DelegatedAccessModifier::<DefaultGvmOrigin>::new(
            granter1,
            grantee1,
            GrantScope::Everything,
            owner,
        )
        .unwrap();

        let modifier2 = DelegatedAccessModifier::<DefaultGvmOrigin>::new(
            granter2,
            grantee2,
            GrantScope::Specific(comp),
            owner,
        )
        .unwrap();

        let container1 = DelegatedAccessModifierContainer::from_single(modifier1);
        let container2 = DelegatedAccessModifierContainer::from_single(modifier2);

        let metadata =
            OperationMetadata::<DefaultGvmOrigin>::default().with_delegated_access(container1);
        let outgoing = metadata.new_outgoing(Some(&container2));

        assert_eq!(outgoing.delegated_access().unwrap().len(), 2);
    }

    #[test]
    fn test_merge_merges_delegated_access() {
        let grantee = make_origin(9);
        let component_a = make_component_id(10, 10);
        let component_b = make_component_id(11, 11);
        let owner = AbacAttributes::from_single(AbacAttribute::Owner);

        let metadata_a = OperationMetadata::<NoGranter>::default().with_delegated_access(
            DelegatedAccessModifierContainer::from_single(
                DelegatedAccessModifier::<NoGranter>::new(
                    grantee,
                    GrantScope::Specific(component_a),
                    owner,
                ),
            ),
        );
        let metadata_b = OperationMetadata::<NoGranter>::default().with_delegated_access(
            DelegatedAccessModifierContainer::from_single(
                DelegatedAccessModifier::<NoGranter>::new(
                    grantee,
                    GrantScope::Specific(component_b),
                    owner,
                ),
            ),
        );

        let merged = metadata_a.merge(metadata_b);

        assert_eq!(
            merged
                .delegated_access()
                .expect("merged metadata should contain delegated access")
                .len(),
            2
        );
    }

    #[test]
    fn test_merge_deduplicates_identical_delegated_access() {
        let grantee = make_origin(9);
        let component = make_component_id(10, 10);
        let owner = AbacAttributes::from_single(AbacAttribute::Owner);

        let metadata_a = OperationMetadata::<NoGranter>::default().with_delegated_access(
            DelegatedAccessModifierContainer::from_single(
                DelegatedAccessModifier::<NoGranter>::new(
                    grantee,
                    GrantScope::Specific(component),
                    owner,
                ),
            ),
        );
        let metadata_b = OperationMetadata::<NoGranter>::default().with_delegated_access(
            DelegatedAccessModifierContainer::from_single(
                DelegatedAccessModifier::<NoGranter>::new(
                    grantee,
                    GrantScope::Specific(component),
                    owner,
                ),
            ),
        );

        let merged = metadata_a.merge(metadata_b);

        assert_eq!(
            merged
                .delegated_access()
                .expect("merged metadata should contain delegated access")
                .len(),
            1
        );
    }
}
