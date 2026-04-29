use ecalls::types::ACCOUNT_CREATE_ENTITY_WITH_ID_FUNC;
use gen_crypto::eddsa::{EddsaPrivateKey, EddsaPublicKey};
use vm_primitives::EntityId;
use vm_primitives::gvm::GvmComponentId;

use crate::gen_client::ActivationPayload;

/// Ed25519 public key of the faucet entity.
pub fn public_key() -> EddsaPublicKey {
    EddsaPublicKey::from_private_key(&private_key())
}

/// Ed25519 private key of the faucet entity, for signing activations.
pub fn private_key() -> EddsaPrivateKey {
    let identity = gen_reserved_entities::faucet::identity();
    EddsaPrivateKey::from_bytes(&identity.private_key().to_bytes())
        .expect("round-tripping private key bytes always succeeds")
}

/// Builds an `ActivationPayload` that calls `Account::create_entity_with_id`
/// on the faucet entity to create a canonically owned entity at `new_entity_id`.
///
/// # Errors
///
/// Returns an error if borsh serialization of the entity_id fails or if
/// the payload builder is missing required fields.
pub fn build_create_entity_payload(new_entity_id: EntityId) -> Result<ActivationPayload, String> {
    let faucet = gen_reserved_entities::faucet::entity_id();
    let account_component = GvmComponentId::account_for(faucet);
    let input =
        borsh::to_vec(&new_entity_id).map_err(|e| format!("Failed to serialize entity_id: {e}"))?;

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
    fn build_create_entity_payload_targets_faucet() {
        let target = EntityId::from_str_id("test-entity");
        let payload = build_create_entity_payload(target).expect("should build");
        assert_eq!(
            payload.target_entity_id(),
            gen_reserved_entities::faucet::entity_id()
        );
        assert_eq!(payload.func(), ACCOUNT_CREATE_ENTITY_WITH_ID_FUNC);
    }
}
