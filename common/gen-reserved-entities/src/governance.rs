//! Genesis governance entity. Self-owned; owns genesis-deployed contracts.

use vm_primitives::EntityId;

pub const ENTITY_ID_LABEL: &str = "gen_governance";

pub fn entity_id() -> EntityId {
    EntityId::from_str_id(ENTITY_ID_LABEL)
}
