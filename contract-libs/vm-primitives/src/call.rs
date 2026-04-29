use alloc::string::{String as AllocString, ToString as _};
use borsh::{BorshDeserialize, BorshSerialize};
use digest::Digest;
use gen_digest::HashDigest;

use crate::gvm::{DefaultGvmOrigin, GvmComponentHeader, GvmComponentId, VmBytes};
use crate::{
    AbacAttribute, AbacAttributes, GrantScope, UserDelegatedAccessModifier,
    UserDelegatedAccessModifierContainer, UserOperationMetadata,
};

/// Types that can be used as the scope target for delegated access helpers.
pub trait DelegatedAccessScopeTarget {
    /// Returns the component ID used as the delegated access scope.
    ///
    /// `DelegatedAccessScopeTarget::delegated_access_scope_target` is used by
    /// delegated-access builder helpers to convert wrapper types into the
    /// concrete component ID that bounds the grant.
    ///
    /// # Returns
    ///
    /// The `GvmComponentId` used as the delegated access scope target.
    fn delegated_access_scope_target(&self) -> GvmComponentId;
}

impl DelegatedAccessScopeTarget for GvmComponentId {
    fn delegated_access_scope_target(&self) -> GvmComponentId {
        *self
    }
}

impl<T> DelegatedAccessScopeTarget for &T
where
    T: DelegatedAccessScopeTarget + ?Sized,
{
    fn delegated_access_scope_target(&self) -> GvmComponentId {
        (*self).delegated_access_scope_target()
    }
}

/// Builder-style call configuration for generated contract routers.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize)]
pub struct CallOptions {
    metadata: UserOperationMetadata,
}

impl CallOptions {
    /// Creates an empty set of call options.
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns the attached operation metadata, if any.
    pub fn metadata(&self) -> Option<&UserOperationMetadata> {
        (!self.metadata.is_empty()).then_some(&self.metadata)
    }

    /// Returns the attached operation metadata, if any, consuming these options.
    pub fn into_metadata(self) -> Option<UserOperationMetadata> {
        (!self.metadata.is_empty()).then_some(self.metadata)
    }

    /// Merges these options with another set of options.
    pub fn merge(mut self, other: Self) -> Self {
        self.metadata = self.metadata.merge(other.metadata);
        self
    }

    /// Adds raw operation metadata to these call options.
    pub fn with_metadata(self, metadata: UserOperationMetadata) -> Self {
        self.merge(Self { metadata })
    }

    /// Adds delegated access grants to these call options.
    pub fn with_delegated_access(
        self,
        delegated_access: UserDelegatedAccessModifierContainer,
    ) -> Self {
        self.with_metadata(UserOperationMetadata::default().with_delegated_access(delegated_access))
    }

    /// Adds delegated Owner access for the provided scope target.
    pub fn with_delegated_owner<S>(self, grantee: DefaultGvmOrigin, scope: S) -> Self
    where
        S: DelegatedAccessScopeTarget,
    {
        let grant = UserDelegatedAccessModifier::new(
            grantee,
            GrantScope::Specific(scope.delegated_access_scope_target()),
            AbacAttributes::from_single(AbacAttribute::Owner),
        );

        self.with_delegated_access(UserDelegatedAccessModifierContainer::from_single(grant))
    }
}

impl From<UserOperationMetadata> for CallOptions {
    fn from(metadata: UserOperationMetadata) -> Self {
        Self { metadata }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize)]
pub struct ComponentCall {
    pub target: GvmComponentId,
    pub call_data: FunctionCall,
    pub metadata: Option<UserOperationMetadata>,
}

impl ComponentCall {
    pub fn new(target: GvmComponentId, entry_point: &str, input: impl Into<VmBytes>) -> Self {
        Self {
            target,
            call_data: FunctionCall::new(entry_point, input),
            metadata: None,
        }
    }

    pub fn with_options(mut self, options: CallOptions) -> Self {
        if let Some(metadata) = options.into_metadata() {
            self.metadata = Some(match self.metadata.take() {
                Some(existing) => existing.merge(metadata),
                None => metadata,
            });
        }

        self
    }
}

impl HashDigest for ComponentCall {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.target.hash_digest(state);
        self.call_data.hash_digest(state);
        if let Some(ref metadata) = self.metadata {
            state.update([1u8]);
            metadata.hash_digest(state);
        } else {
            state.update([0u8]);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize)]
pub struct SameEntityComponentCall {
    pub component_header: GvmComponentHeader,
    pub call_data: FunctionCall,
    pub metadata: Option<UserOperationMetadata>,
}

impl SameEntityComponentCall {
    pub fn new(
        component_header: GvmComponentHeader,
        entry_point: &str,
        input: impl Into<VmBytes>,
    ) -> Self {
        Self {
            component_header,
            call_data: FunctionCall::new(entry_point, input),
            metadata: None,
        }
    }

    pub fn new_from_function_call(
        component_header: GvmComponentHeader,
        function_call: FunctionCall,
    ) -> Self {
        Self {
            component_header,
            call_data: function_call,
            metadata: None,
        }
    }

    pub fn with_options(mut self, options: CallOptions) -> Self {
        if let Some(metadata) = options.into_metadata() {
            self.metadata = Some(match self.metadata.take() {
                Some(existing) => existing.merge(metadata),
                None => metadata,
            });
        }

        self
    }
}

impl HashDigest for SameEntityComponentCall {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        self.component_header.hash_digest(state);
        self.call_data.hash_digest(state);
        if let Some(ref metadata) = self.metadata {
            state.update([1u8]);
            metadata.hash_digest(state);
        } else {
            state.update([0u8]);
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash, BorshDeserialize, BorshSerialize)]
pub struct FunctionCall {
    pub entry_point: AllocString,
    pub input: VmBytes,
}

impl FunctionCall {
    pub fn new(entry_point: &str, input: impl Into<VmBytes>) -> Self {
        Self {
            entry_point: entry_point.to_string(),
            input: input.into(),
        }
    }
}

impl HashDigest for FunctionCall {
    fn hash_digest<D: Digest>(&self, state: &mut D) {
        state.update(self.entry_point.as_bytes());
        state.update(self.input.as_ref());
    }
}
