//! Genesis fungible token entity (the platform's GEN token).

use vm_primitives::gvm::{
    ContractVersion, GvmComponentCodeId, GvmComponentHeader, GvmComponentId, GvmComponentIndex,
    GvmContract, GvmContractCodeId, GvmPushIndex,
};
use vm_primitives::{EntityId, VmComponentIndex};

use crate::faucet;

pub const ENTITY_ID_LABEL: &[u8] = b"gen_fungible_token";

/// Decimal places used by the genesis GEN token. One whole GEN equals
/// `10^DECIMALS` subunits. This is the single source of truth shared by
/// the genesis migration's deploy parameters and any client-side helper
/// that needs to convert between whole GEN and subunits.
pub const DECIMALS: u8 = 9;

/// Issuer slot (2). Slot 1 is the root, which becomes the account's default
/// route, so the issuer must be addressed at its actual slot.
const FT_ISSUER_COMPONENT_INDEX: VmComponentIndex = VmComponentIndex::new(2);

pub const HOLDER_COMPONENT_TYPE_INDEX: u32 = 2;

/// Low 8 bytes match [`faucet::ENTITY_ID_LOW_U64`] (shared shard pin); high
/// 24 bytes carry [`ENTITY_ID_LABEL`].
//
// TODO(GVM-936): Ensure this ID uses a canonical derived address if it will hold permissions.
pub fn entity_id() -> EntityId {
    let low_u64 = faucet::ENTITY_ID_LOW_U64.to_le_bytes();
    let label = ENTITY_ID_LABEL;
    let mut bytes = [0u8; 32];
    let (shard_pin, label_region) = bytes.split_at_mut(low_u64.len());
    shard_pin.copy_from_slice(&low_u64);
    label_region[..label.len()].copy_from_slice(label);
    EntityId::from_bytes(bytes)
}

pub fn code_id() -> GvmContractCodeId {
    GvmContractCodeId::new(entity_id(), GvmPushIndex::FIRST)
}

pub fn contract() -> GvmContract {
    GvmContract::new(entity_id(), GvmComponentIndex::FIRST_USER_COMPONENT_INDEX)
}

pub fn issuer_component_id() -> GvmComponentId {
    let header = GvmComponentHeader::builder()
        .version(ContractVersion::LATEST)
        .index(GvmComponentIndex::specified(FT_ISSUER_COMPONENT_INDEX))
        .contract(contract())
        .component_code_id(GvmComponentCodeId::default())
        .build();
    GvmComponentId::new(entity_id(), header)
}

#[cfg(test)]
mod tests {
    use std::num::NonZeroU64;

    use super::*;

    #[test]
    fn entity_id_is_deterministic() {
        assert_eq!(entity_id(), entity_id());
    }

    #[test]
    fn faucet_and_ft_low_u64_match() {
        assert_eq!(entity_id().low_u64(), faucet::entity_id().low_u64());
    }

    #[test]
    fn shares_a_shard_with_faucet_for_various_counts() {
        for count in [1u64, 3, 7, 16, 1024, 8192, 16384, 100_000] {
            let n = NonZeroU64::new(count).expect("counts above are non-zero");
            assert_eq!(
                entity_id().shard_with_count(n),
                faucet::entity_id().shard_with_count(n),
                "FT and faucet should share a shard at count={count}",
            );
        }
    }
}
