use ecalls::types::ACCOUNT_CREATE_ENTITY_WITH_ID_FUNC;
use gen_crypto::eddsa::{EddsaPrivateKey, EddsaPublicKey};
use gen_reserved_entities::{faucet, fungible_token};
use gen_types::AmountInSubunits;
use vm_primitives::EntityId;
use vm_primitives::external_activation::ActivationTag;
use vm_primitives::gvm::{
    ComponentTypeIndex, ContractVersion, GvmAccount, GvmComponentCodeId, GvmComponentHeader,
    GvmComponentId, GvmComponentIndex, GvmContract, GvmPushIndex,
};

use crate::gen_client::ActivationPayload;
use crate::payload::{build_activation_payload, encode_args};

/// Component-type index of the holder role within the genesis FT contract.
const GENESIS_FT_HOLDER_COMPONENT_TYPE_INDEX: ComponentTypeIndex =
    ComponentTypeIndex::new(fungible_token::HOLDER_COMPONENT_TYPE_INDEX);

/// Fire-and-forget `transfer` method name on the FT holder component.
pub const FAUCET_TRANSFER_METHOD: &str = "transfer";

/// `transfer_with_confirmation` method name on the FT holder component.
///
/// The confirmation variant awaits the receive chain (which performs
/// `with_entity_auto_creation` on a missing recipient), producing a
/// terminal status that reflects the full receive chain.
pub const FAUCET_TRANSFER_WITH_CONFIRMATION_METHOD: &str = "transfer_with_confirmation";

/// Ed25519 public key of the faucet entity.
pub fn public_key() -> EddsaPublicKey {
    EddsaPublicKey::from_private_key(&private_key())
}

/// Ed25519 private key of the faucet entity, for signing activations.
pub fn private_key() -> EddsaPrivateKey {
    let identity = faucet::identity();
    EddsaPrivateKey::from_bytes(&identity.private_key().to_bytes())
        .expect("round-tripping private key bytes always succeeds")
}

fn fungible_token_holder_for(entity_id: EntityId, contract: GvmContract) -> GvmComponentId {
    let ft_entity = fungible_token::entity_id();
    let header = GvmComponentHeader::builder()
        .version(ContractVersion::LATEST)
        .index(GvmComponentIndex::ACCOUNT)
        .contract(contract)
        .component_code_id(GvmComponentCodeId::new(
            ft_entity,
            GvmPushIndex::FIRST,
            GENESIS_FT_HOLDER_COMPONENT_TYPE_INDEX,
        ))
        .build();
    GvmComponentId::new(entity_id, header)
}

/// Inputs for the funded `faucet` flow. Carries optional knobs (token
/// contract, confirmation mode); the transfer amount is passed alongside
/// these options as a separate argument.
#[derive(Debug, Clone, Copy, bon::Builder)]
pub struct FaucetTransferOptions {
    /// Token contract to address. Defaults to the genesis FT (GEN).
    #[builder(default = fungible_token::contract())]
    token_contract: GvmContract,
    /// When true, uses `transfer_with_confirmation` (the receive chain is
    /// awaited). When false (default), uses fire-and-forget `transfer`;
    /// auto-creation still happens via the FT contract's error callback.
    #[builder(default)]
    with_confirmation: bool,
    /// Activation tag used to make otherwise-identical funded faucet requests
    /// distinct when needed.
    #[builder(default = ActivationTag::ZERO)]
    tag: ActivationTag,
}

impl FaucetTransferOptions {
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

/// Builds an `ActivationPayload` that calls `Account::create_entity_with_id`
/// on the faucet entity to create a canonically owned account at `new_account`.
///
/// # Errors
///
/// Returns an error if borsh serialization of the account fails or if
/// the payload builder is missing required fields.
pub fn build_create_account_payload(new_account: GvmAccount) -> Result<ActivationPayload, String> {
    let faucet_entity = faucet::entity_id();
    let account_component = GvmComponentId::account_for(faucet_entity);
    let new_entity_id = new_account.entity_id();
    let input =
        borsh::to_vec(&new_entity_id).map_err(|e| format!("Failed to serialize account: {e}"))?;

    Ok(ActivationPayload::builder()
        .component_id(account_component)
        .function(ACCOUNT_CREATE_ENTITY_WITH_ID_FUNC)
        .args_bytes(input)
        .build())
}

pub fn build_transfer_payload(
    recipient: GvmAccount,
    amount: AmountInSubunits,
    options: FaucetTransferOptions,
) -> Result<ActivationPayload, String> {
    if amount.is_zero() {
        return Err("Faucet transfer amount must be > 0".to_owned());
    }

    let sender_holder = fungible_token_holder_for(faucet::entity_id(), options.token_contract());
    let recipient_holder =
        fungible_token_holder_for(recipient.entity_id(), options.token_contract());
    let args_bytes = encode_args(&(amount, recipient_holder))
        .map_err(|e| format!("Failed to encode transfer args: {e}"))?;
    let method = if options.with_confirmation() {
        FAUCET_TRANSFER_WITH_CONFIRMATION_METHOD
    } else {
        FAUCET_TRANSFER_METHOD
    };
    build_activation_payload(sender_holder, method, args_bytes)
        .map_err(|e| format!("Failed to build transfer activation payload: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_create_account_payload_targets_faucet() {
        let target = GvmAccount::from(EntityId::from_str_id("test-entity"));
        let payload = build_create_account_payload(target).expect("should build");
        assert_eq!(payload.target_entity_id(), faucet::entity_id());
        assert_eq!(payload.func(), ACCOUNT_CREATE_ENTITY_WITH_ID_FUNC);
    }

    #[test]
    fn build_transfer_payload_uses_genesis_ft_and_fire_and_forget_by_default() {
        let recipient = GvmAccount::from(EntityId::from_str_id("recipient-test"));
        let options = FaucetTransferOptions::builder().build();
        let payload =
            build_transfer_payload(recipient, AmountInSubunits::new(123), options).expect("builds");

        assert_eq!(payload.target_entity_id(), faucet::entity_id());
        assert_eq!(payload.func(), FAUCET_TRANSFER_METHOD);
    }

    #[test]
    fn build_transfer_payload_uses_confirmation_method_when_requested() {
        let recipient = GvmAccount::from(EntityId::from_str_id("recipient-test"));
        let options = FaucetTransferOptions::builder()
            .with_confirmation(true)
            .build();
        let payload =
            build_transfer_payload(recipient, AmountInSubunits::new(123), options).expect("builds");

        assert_eq!(payload.target_entity_id(), faucet::entity_id());
        assert_eq!(payload.func(), FAUCET_TRANSFER_WITH_CONFIRMATION_METHOD);
    }

    #[test]
    fn faucet_transfer_options_default_token_contract_is_genesis_ft() {
        let options = FaucetTransferOptions::builder().build();
        assert_eq!(options.token_contract(), fungible_token::contract());
        assert!(!options.with_confirmation());
    }

    #[test]
    fn build_transfer_payload_rejects_zero_amount() {
        let recipient = GvmAccount::from(EntityId::from_str_id("recipient-test"));
        let options = FaucetTransferOptions::builder().build();
        let err = build_transfer_payload(recipient, AmountInSubunits::new(0), options)
            .expect_err("zero amount should be rejected at the SDK boundary");
        assert!(
            err.contains("must be > 0"),
            "unexpected error message: {err}"
        );
    }
}
