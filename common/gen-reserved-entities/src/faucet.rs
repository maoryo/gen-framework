//! Genesis faucet entity.

use gen_crypto::seed_identity::SeedIdentity;
use vm_primitives::EntityId;
use vm_primitives::gvm::{
    ComponentTypeIndex, ContractVersion, GvmComponentCodeId, GvmComponentHeader, GvmComponentId,
    GvmComponentIndex,
};

use crate::fungible_token;

pub const SEED: &[u8] = b"gen-faucet";

/// Low 8 bytes of [`entity_id`]. Exposed so the FT entity id can be
/// constructed with a matching `low_u64`, pinning both to the same shard
/// (`shard = low_u64 % shard_count`).
pub const ENTITY_ID_LOW_U64: u64 = 0xd198_c938_33ea_6bdf;

/// Seed-derived identity of the faucet entity. Callers that need to sign on
/// behalf of the faucet (typically test/dev tooling) read the private key
/// from this; production paths usually only need [`entity_id`].
pub fn identity() -> SeedIdentity {
    SeedIdentity::new(SEED).expect("SHA-256 output is always valid Ed25519 key bytes")
}

pub fn entity_id() -> EntityId {
    identity().entity_id()
}

/// Account-routed reference into the FT contract for the faucet's GEN holder.
pub fn ft_holder_account() -> GvmComponentId {
    let code = fungible_token::code_id();
    let header = GvmComponentHeader::builder()
        .version(ContractVersion::LATEST)
        .index(GvmComponentIndex::ACCOUNT)
        .contract(fungible_token::contract())
        .component_code_id(GvmComponentCodeId::new(
            code.pusher_entity,
            code.push_index,
            ComponentTypeIndex::new(fungible_token::HOLDER_COMPONENT_TYPE_INDEX),
        ))
        .build();
    GvmComponentId::new(entity_id(), header)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::governance;

    #[test]
    fn entity_id_is_not_default() {
        assert_ne!(entity_id(), EntityId::default());
    }

    #[test]
    fn entity_id_differs_from_governance() {
        assert_ne!(entity_id(), governance::entity_id());
    }

    #[test]
    fn low_u64_matches_live_derivation() {
        assert_eq!(ENTITY_ID_LOW_U64, entity_id().low_u64());
    }
}
