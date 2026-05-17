//! Faucet-specific helpers: signing keys, the reserved entity ID, and the
//! create-account payload. The funded `faucet` transfer is driven through
//! [`crate::GenClient::transfer`] using
//! [`crate::transfer::TransferOptions`].

use ecalls::types::ACCOUNT_CREATE_ENTITY_WITH_ID_FUNC;
use gen_crypto::eddsa::{EddsaPrivateKey, EddsaPublicKey};
use gen_reserved_entities::{faucet, fungible_token};
use vm_primitives::EntityId;
use vm_primitives::gvm::{GvmAccount, GvmComponentId};

use crate::gen_client::ActivationPayload;
use crate::gen_signer::{GenSigner, SignerError};

/// Maximum number of whole GEN tokens accepted by a single faucet
/// request. The subunit limit ([`FAUCET_MAX_REQUEST_SUBUNITS`]) is
/// derived from this and the shared [`fungible_token::DECIMALS`] const.
pub const FAUCET_MAX_REQUEST_GEN: u128 = 1_000_000;

/// Maximum amount (in GEN subunits) accepted by a single faucet request.
/// Derived from [`FAUCET_MAX_REQUEST_GEN`] and the shared
/// [`fungible_token::DECIMALS`] const so it stays in sync with the
/// genesis FT deploy parameters.
///
/// This cap is enforced client-side on a best-effort basis: it only
/// catches requests routed through [`crate::GenClient::faucet`]. Until
/// the faucet is moved behind an external service that can enforce the
/// limit server-side, anyone signing an activation against the faucet
/// entity through another path can still drain more than this amount.
pub const FAUCET_MAX_REQUEST_SUBUNITS: u128 =
    FAUCET_MAX_REQUEST_GEN * 10u128.pow(fungible_token::DECIMALS as u32);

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

/// Reserved faucet entity ID.
pub fn entity_id() -> EntityId {
    faucet::entity_id()
}

/// Constructs a [`GenSigner`] backed by the faucet's private key.
pub fn signer() -> Result<GenSigner, SignerError> {
    let private_key_bytes = zeroize::Zeroizing::new(private_key().to_bytes());
    GenSigner::from_private_key_bytes(&private_key_bytes)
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
    fn signer_matches_faucet_public_key() {
        let signer = signer().expect("should derive faucet signer");
        assert_eq!(
            signer.public_key().to_bytes().as_slice(),
            public_key().to_bytes().as_slice(),
            "derived signer's public key must match the faucet's public key",
        );
    }
}
