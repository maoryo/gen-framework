//! Delegated Access types for GVM components.
//!
//! This module provides types for delegating access permissions from one origin to another
//! during call chains. Delegated access allows a caller to grant its permissions to callees,
//! enabling operations that would otherwise be denied.

#[cfg(not(feature = "std"))]
extern crate alloc;

#[cfg(not(feature = "std"))]
use alloc::vec::Vec;

use crate::NoGranter;
use crate::abac::AbacAttribute;
use crate::abac::AbacAttributes;
use crate::gvm::{DefaultGvmOrigin, GvmComponentId};
use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use gen_digest::HashDigest;
impl HashDigest for NoGranter {
    fn hash_digest<D: Digest>(&self, _state: &mut D) {}
}

/// Scope of a delegated access grant.
///
/// Determines which components the grantee can access using the granted permissions.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
#[borsh(use_discriminant = true)]
#[repr(u8)]
pub enum GrantScope {
    /// Grant applies to all components.
    Everything = 0,
    /// Grant applies only to a specific component.
    Specific(GvmComponentId) = 1,
}

impl GrantScope {
    /// Returns true if this scope matches the given component ID.
    ///
    /// `Everything` matches all components, `Specific` only matches the component.
    /// Version comparison is handled by `GvmComponentId::eq` which treats `Latest` as a wildcard.
    pub fn matches(&self, component_id: &GvmComponentId) -> bool {
        match self {
            GrantScope::Everything => true,
            GrantScope::Specific(scope_id) => scope_id == component_id,
        }
    }

    /// Returns true if this scope contains another scope.
    ///
    /// `Everything` contains all scopes, `Specific(A)` only contains `Specific(A)`.
    pub fn contains(&self, other: &GrantScope) -> bool {
        match (self, other) {
            (GrantScope::Everything, _) => true,
            (GrantScope::Specific(a), GrantScope::Specific(b)) => a == b,
            (GrantScope::Specific(_), GrantScope::Everything) => false,
        }
    }
}

impl HashDigest for GrantScope {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        match self {
            GrantScope::Everything => {
                state.update([0u8]);
            }
            GrantScope::Specific(component_id) => {
                state.update([1u8]);
                component_id.hash_digest(state);
            }
        }
    }
}

/// A single delegated access modifier.
///
/// Represents a grant from one origin (granter) to another (grantee) for accessing
/// components within a specified scope with certain attributes.
#[derive(Clone, Debug, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct DelegatedAccessModifier<Granter = DefaultGvmOrigin> {
    granter: Granter,
    grantee: DefaultGvmOrigin,
    grant_scope: GrantScope,
    granted_attributes: AbacAttributes,
}

impl DelegatedAccessModifier<DefaultGvmOrigin> {
    /// Creates a new delegated access modifier.
    ///
    /// # Arguments
    ///
    /// * `granter` - The origin granting access
    /// * `grantee` - The origin receiving the grant
    /// * `grant_scope` - Which components the grant applies to
    /// * `granted_attributes` - The attributes being granted (currently only Owner is supported)
    ///
    /// # Returns
    ///
    /// * `Some(modifier)` if the granted attributes are valid (currently only Owner and/or SameEntity)
    /// * `None` if the granted attributes contain unsupported attributes
    pub fn new(
        granter: DefaultGvmOrigin,
        grantee: DefaultGvmOrigin,
        grant_scope: GrantScope,
        granted_attributes: AbacAttributes,
    ) -> Option<Self> {
        // Only Owner and SameEntity attributes are supported for delegation
        // Owner allows access to components which normally allow only a single owner
        // SameEntity allows access to account restricted functionality such as install and deploy
        let allowed = AbacAttributes::from_single(AbacAttribute::Owner) | AbacAttribute::SameEntity;
        if !allowed.contains_all(granted_attributes) {
            return None;
        }

        Some(Self {
            granter,
            grantee,
            grant_scope,
            granted_attributes,
        })
    }

    /// Returns the granter origin.
    pub fn granter(&self) -> &DefaultGvmOrigin {
        &self.granter
    }
}

impl DelegatedAccessModifier<NoGranter> {
    /// Creates a new user delegated access modifier.
    ///
    /// # Arguments
    ///
    /// * `grantee` - The origin receiving the grant
    /// * `grant_scope` - Which components the grant applies to
    /// * `granted_attributes` - The attributes being granted
    ///
    /// # Returns
    ///
    /// The new modifier. Note that attribute validation (e.g., only Owner is allowed)
    /// happens when the kernel converts this to a full `DelegatedAccessModifier`.
    pub fn new(
        grantee: DefaultGvmOrigin,
        grant_scope: GrantScope,
        granted_attributes: AbacAttributes,
    ) -> Self {
        Self {
            granter: NoGranter,
            grantee,
            grant_scope,
            granted_attributes,
        }
    }

    /// Converts this user modifier to a full `DelegatedAccessModifier` by adding the granter.
    ///
    /// This is called by the kernel when processing spawn calls or other outgoing operations.
    /// The granter is set to the origin (caller) of the current activation.
    ///
    /// # Arguments
    ///
    /// * `granter` - The origin that is granting access (set by the kernel)
    ///
    /// # Returns
    ///
    /// * `Some(modifier)` if the granted attributes are valid
    /// * `None` if the granted attributes contain unsupported attributes
    pub fn into_full_modifier(
        self,
        granter: DefaultGvmOrigin,
    ) -> Option<DelegatedAccessModifier<DefaultGvmOrigin>> {
        DelegatedAccessModifier::<DefaultGvmOrigin>::new(
            granter,
            self.grantee,
            self.grant_scope,
            self.granted_attributes,
        )
    }
}

impl<Granter> DelegatedAccessModifier<Granter> {
    /// Returns the grantee origin.
    pub fn grantee(&self) -> &DefaultGvmOrigin {
        &self.grantee
    }

    /// Returns the grant scope.
    pub fn grant_scope(&self) -> &GrantScope {
        &self.grant_scope
    }

    /// Returns the granted attributes.
    pub fn granted_attributes(&self) -> AbacAttributes {
        self.granted_attributes
    }

    /// Returns true if this modifier applies to the given grantee and component.
    pub fn applies_to(&self, grantee: &DefaultGvmOrigin, component_id: &GvmComponentId) -> bool {
        &self.grantee == grantee && self.grant_scope.matches(component_id)
    }
}

impl<Granter: PartialEq> DelegatedAccessModifier<Granter> {
    /// Returns true if this modifier strongly contains another.
    ///
    /// A modifier strongly contains another if:
    /// - Same granter and grantee
    /// - This scope contains the other scope
    /// - This attributes contain all of the other's attributes
    pub fn contains(&self, other: &DelegatedAccessModifier<Granter>) -> bool {
        self.granter == other.granter
            && self.grantee == other.grantee
            && self.grant_scope.contains(&other.grant_scope)
            && self
                .granted_attributes
                .contains_all(other.granted_attributes)
    }

    /// Returns true if this modifier can be merged with another.
    ///
    /// Modifiers can be merged if they have the same granter, grantee, and scope.
    pub fn can_merge_with(&self, other: &DelegatedAccessModifier<Granter>) -> bool {
        self.granter == other.granter
            && self.grantee == other.grantee
            && self.grant_scope == other.grant_scope
    }

    /// Merges another modifier's attributes into this one.
    ///
    /// Only call this if `can_merge_with` returns true.
    pub fn merge_attributes(&mut self, other: &DelegatedAccessModifier<Granter>) {
        self.granted_attributes |= other.granted_attributes;
    }
}

impl<Granter: HashDigest> HashDigest for DelegatedAccessModifier<Granter> {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.granter.hash_digest(state);
        self.grantee.hash_digest(state);
        self.grant_scope.hash_digest(state);
        state.update(self.granted_attributes.bits().to_le_bytes());
    }
}

/// Container for delegated access modifiers.
///
/// Provides:
/// - Borsh serialization with deterministic ordering
/// - Adding modifiers with automatic deduplication
/// - Enumeration of all modifiers
/// - Filtering by grantee and component
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize)]
pub struct DelegatedAccessModifierContainer<Granter = DefaultGvmOrigin> {
    modifiers: Vec<DelegatedAccessModifier<Granter>>,
}

impl<Granter> DelegatedAccessModifierContainer<Granter> {
    /// Creates an empty container.
    pub fn new() -> Self {
        Self {
            modifiers: Vec::new(),
        }
    }

    /// Creates a container with a single modifier.
    #[expect(
        clippy::vec_init_then_push,
        reason = "vec! macro not available in no_std"
    )]
    pub fn from_single(modifier: DelegatedAccessModifier<Granter>) -> Self {
        let mut modifiers = Vec::with_capacity(1);
        modifiers.push(modifier);
        Self { modifiers }
    }

    /// Returns true if the container is empty.
    pub fn is_empty(&self) -> bool {
        self.modifiers.is_empty()
    }

    /// Returns the number of modifiers in the container.
    pub fn len(&self) -> usize {
        self.modifiers.len()
    }

    /// Returns an iterator over the modifiers.
    pub fn iter(&self) -> impl Iterator<Item = &DelegatedAccessModifier<Granter>> {
        self.modifiers.iter()
    }
}

fn add_modifier_with_merge<Granter: PartialEq>(
    modifiers: &mut Vec<DelegatedAccessModifier<Granter>>,
    modifier: DelegatedAccessModifier<Granter>,
) {
    // Check if any existing modifier contains the new one
    for existing in modifiers.iter() {
        if existing.contains(&modifier) {
            return;
        }
    }

    // Remove any modifiers that the new one contains
    modifiers.retain(|existing| !modifier.contains(existing));

    // Check for merge candidates (same granter/grantee/scope)
    for existing in modifiers.iter_mut() {
        if existing.can_merge_with(&modifier) {
            existing.merge_attributes(&modifier);
            return;
        }
    }

    // No merge candidate found, add as new
    modifiers.push(modifier);
}

impl DelegatedAccessModifierContainer<DefaultGvmOrigin> {
    /// Adds a modifier to the container with deduplication.
    ///
    /// Deduplication rules:
    /// - If an existing modifier strongly contains the new one, the new one is discarded
    /// - If the new modifier strongly contains an existing one, the existing one is removed
    /// - If modifiers have the same granter/grantee/scope, their attributes are merged
    pub fn add(&mut self, modifier: DelegatedAccessModifier<DefaultGvmOrigin>) {
        add_modifier_with_merge(&mut self.modifiers, modifier);
    }

    /// Adds all modifiers from another container.
    pub fn add_all(&mut self, other: &Self) {
        for modifier in &other.modifiers {
            self.add(modifier.clone());
        }
    }

    /// Returns a filtered container with only modifiers whose scope matches the given component.
    ///
    /// This filters by scope only (not by grantee), keeping modifiers where:
    /// - Scope is `Everything`, or
    /// - Scope is `Specific(component_id)` matching the given component
    ///
    /// Use this before passing to access control to reduce unnecessary modifiers
    /// without filtering by granter/grantee (which the BFS handles).
    pub fn filter_by_scope(&self, component_id: &GvmComponentId) -> Self {
        let filtered: Vec<_> = self
            .modifiers
            .iter()
            .filter(|m| m.grant_scope().matches(component_id))
            .cloned()
            .collect();

        Self {
            modifiers: filtered,
        }
    }

    /// Creates a new container for outgoing calls by cloning this container and adding additional grants.
    ///
    /// This is used when propagating metadata through the call chain.
    pub fn new_outgoing(&self, additional_grants: Option<&Self>) -> Self {
        let mut result = self.clone();
        if let Some(additional) = additional_grants {
            result.add_all(additional);
        }
        result
    }
}

impl DelegatedAccessModifierContainer<NoGranter> {
    /// Adds a modifier to the container with deduplication and attribute merging.
    pub fn add(&mut self, modifier: DelegatedAccessModifier<NoGranter>) {
        add_modifier_with_merge(&mut self.modifiers, modifier);
    }

    /// Adds all modifiers from another container.
    pub fn add_all(&mut self, other: &Self) {
        for modifier in &other.modifiers {
            self.add(modifier.clone());
        }
    }

    /// Converts this user container to a full `DelegatedAccessModifierContainer`.
    ///
    /// The granter is set to the origin (caller) for all modifiers.
    ///
    /// # Arguments
    ///
    /// * `granter` - The origin that is granting access (set by the kernel)
    ///
    /// # Returns
    ///
    /// * `Some(container)` if all modifiers have valid granted attributes
    /// * `None` if any modifier has unsupported attributes
    pub fn into_full_container(
        self,
        granter: DefaultGvmOrigin,
    ) -> Option<DelegatedAccessModifierContainer<DefaultGvmOrigin>> {
        let mut container = DelegatedAccessModifierContainer::<DefaultGvmOrigin>::new();
        for modifier in self.modifiers {
            let full_modifier = modifier.into_full_modifier(granter)?;
            container.add(full_modifier);
        }
        Some(container)
    }
}

impl<Granter: HashDigest> HashDigest for DelegatedAccessModifierContainer<Granter> {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update((self.modifiers.len() as u64).to_le_bytes());
        for modifier in &self.modifiers {
            modifier.hash_digest(state);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::gvm::{
        ComponentTypeIndex, ContractVersion, GvmComponentCodeId, GvmComponentHeader,
        GvmComponentIndex, GvmContract, GvmPushIndex,
    };
    use crate::{EntityId, VmComponentIndex};

    fn make_entity_id(byte: u8) -> EntityId {
        let mut bytes = [0u8; 32];
        bytes[0] = byte;
        EntityId::from_bytes(bytes)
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

    fn make_origin(entity_byte: u8) -> DefaultGvmOrigin {
        DefaultGvmOrigin::from(make_entity_id(entity_byte))
    }

    #[test]
    fn test_grant_scope_matches() {
        let comp1 = make_component_id(1, 1);
        let comp2 = make_component_id(2, 2);

        let everything = GrantScope::Everything;
        let specific1 = GrantScope::Specific(comp1);

        assert!(everything.matches(&comp1));
        assert!(everything.matches(&comp2));
        assert!(specific1.matches(&comp1));
        assert!(!specific1.matches(&comp2));
    }

    #[test]
    fn test_grant_scope_contains() {
        let comp1 = make_component_id(1, 1);
        let comp2 = make_component_id(2, 2);

        let everything = GrantScope::Everything;
        let specific1 = GrantScope::Specific(comp1);
        let specific2 = GrantScope::Specific(comp2);

        assert!(everything.contains(&everything));
        assert!(everything.contains(&specific1));
        assert!(specific1.contains(&specific1));
        assert!(!specific1.contains(&everything));
        assert!(!specific1.contains(&specific2));
    }

    #[test]
    fn test_modifier_creation_only_owner() {
        let granter = make_origin(1);
        let grantee = make_origin(2);
        let scope = GrantScope::Everything;

        // Owner is allowed
        let owner_attrs = AbacAttributes::from_single(AbacAttribute::Owner);
        assert!(
            DelegatedAccessModifier::<DefaultGvmOrigin>::new(
                granter,
                grantee,
                scope.clone(),
                owner_attrs
            )
            .is_some()
        );

        // Public is not allowed
        let public_attrs = AbacAttributes::from_single(AbacAttribute::Public);
        assert!(
            DelegatedAccessModifier::<DefaultGvmOrigin>::new(granter, grantee, scope, public_attrs)
                .is_none()
        );
    }

    #[test]
    fn test_container_deduplication_strong_containment() {
        let granter = make_origin(1);
        let grantee = make_origin(2);
        let comp = make_component_id(3, 3);
        let owner = AbacAttributes::from_single(AbacAttribute::Owner);

        let mut container = DelegatedAccessModifierContainer::<DefaultGvmOrigin>::new();

        // Add "everything" scope first
        let everything_mod = DelegatedAccessModifier::<DefaultGvmOrigin>::new(
            granter,
            grantee,
            GrantScope::Everything,
            owner,
        )
        .unwrap();
        container.add(everything_mod);

        // Add "specific" scope - should be discarded (contained by everything)
        let specific_mod = DelegatedAccessModifier::<DefaultGvmOrigin>::new(
            granter,
            grantee,
            GrantScope::Specific(comp),
            owner,
        )
        .unwrap();
        container.add(specific_mod);

        assert_eq!(container.len(), 1);
        assert_eq!(
            container.iter().next().unwrap().grant_scope(),
            &GrantScope::Everything
        );
    }

    #[test]
    fn test_container_deduplication_specific_then_everything() {
        let granter = make_origin(1);
        let grantee = make_origin(2);
        let comp = make_component_id(3, 3);
        let owner = AbacAttributes::from_single(AbacAttribute::Owner);

        let mut container = DelegatedAccessModifierContainer::<DefaultGvmOrigin>::new();

        // Add "specific" scope first
        let specific_mod = DelegatedAccessModifier::<DefaultGvmOrigin>::new(
            granter,
            grantee,
            GrantScope::Specific(comp),
            owner,
        )
        .unwrap();
        container.add(specific_mod);

        // Add "everything" scope - should remove specific
        let everything_mod = DelegatedAccessModifier::<DefaultGvmOrigin>::new(
            granter,
            grantee,
            GrantScope::Everything,
            owner,
        )
        .unwrap();
        container.add(everything_mod);

        assert_eq!(container.len(), 1);
        assert_eq!(
            container.iter().next().unwrap().grant_scope(),
            &GrantScope::Everything
        );
    }

    #[test]
    fn test_user_container_deduplicates_identical_modifiers() {
        let grantee = make_origin(2);
        let scope = GrantScope::Specific(make_component_id(3, 3));
        let owner = AbacAttributes::from_single(AbacAttribute::Owner);

        let modifier = DelegatedAccessModifier::<NoGranter>::new(grantee, scope.clone(), owner);
        let mut container = DelegatedAccessModifierContainer::<NoGranter>::new();
        container.add(modifier.clone());
        container.add(modifier);

        assert_eq!(container.len(), 1);
        assert_eq!(container.iter().next().unwrap().grant_scope(), &scope);
    }
}
