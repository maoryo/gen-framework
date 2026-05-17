//! Shared options struct and address helpers for [`crate::GenClient::transfer`]
//! and [`crate::GenClient::faucet`].

use gen_reserved_entities::fungible_token;
use vm_primitives::EntityId;
use vm_primitives::external_activation::ActivationTag;
use vm_primitives::gvm::{
    ComponentTypeIndex, ContractVersion, GvmComponentHeader, GvmComponentId, GvmComponentIndex,
    GvmContract,
};

/// Inputs for an FT holder transfer. Carries optional knobs (token
/// contract, confirmation mode, activation tag); the transfer amount is
/// passed alongside these options as a separate argument.
#[derive(Debug, Clone, Copy, bon::Builder)]
pub struct TransferOptions {
    /// Token contract to address. Defaults to the genesis FT (GEN).
    #[builder(default = fungible_token::contract())]
    token_contract: GvmContract,
    /// When true, uses `transfer_with_confirmation` (the receive chain is
    /// awaited). When false (default), uses fire-and-forget `transfer`;
    /// auto-creation still happens via the FT contract's error callback.
    #[builder(default)]
    with_confirmation: bool,
    /// Activation tag that disambiguates otherwise-identical requests.
    /// Defaults to [`ActivationTag::ZERO`] — callers that want a unique
    /// tag (e.g. retries, the CLI) should set this explicitly.
    #[builder(default = ActivationTag::ZERO)]
    tag: ActivationTag,
}

impl TransferOptions {
    pub fn token_contract(&self) -> GvmContract {
        self.token_contract
    }

    pub fn with_confirmation(&self) -> bool {
        self.with_confirmation
    }

    pub fn tag(&self) -> ActivationTag {
        self.tag
    }
}

/// FT holder "account alias" component ID for `target` under `contract`.
///
/// Built at index `ACCOUNT` with the FT Holder code metadata (derived from
/// the genesis FT contract code id and the holder component type index).
/// The activation dispatcher resolves this alias to the actually-installed
/// holder via the FT contract's default route, auto-installing the holder
/// if missing.
pub fn holder_account_alias(target: EntityId, contract: GvmContract) -> GvmComponentId {
    let header =
        GvmComponentHeader::builder()
            .version(ContractVersion::LATEST)
            .index(GvmComponentIndex::ACCOUNT)
            .contract(contract)
            .component_code_id(fungible_token::code_id().component_code_id(
                ComponentTypeIndex::new(fungible_token::HOLDER_COMPONENT_TYPE_INDEX),
            ))
            .build();
    GvmComponentId::new(target, header)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn holder_account_alias_uses_account_index_and_target_entity() {
        let target = EntityId::from([7u8; 32]);
        let alias = holder_account_alias(target, fungible_token::contract());
        assert_eq!(*alias.component_entity_id(), target);
        assert!(alias.header().index().is_account());
        assert_eq!(*alias.header().contract(), fungible_token::contract());
        // Regression guard: the alias must encode the FT Holder component
        // metadata, otherwise routing through it from `GenClient::transfer`
        // would silently route to the wrong component.
        assert_eq!(
            *alias.header().component_code_id(),
            fungible_token::code_id().component_code_id(ComponentTypeIndex::new(
                fungible_token::HOLDER_COMPONENT_TYPE_INDEX,
            )),
        );
    }
}
