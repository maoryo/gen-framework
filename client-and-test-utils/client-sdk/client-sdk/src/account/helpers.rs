use ecalls::types::NewComponent;
use vm_primitives::EntityId;
use vm_primitives::gvm::{ContractVersion, GvmComponentHeader, GvmComponentId, GvmContract};

/// Build a `GvmComponentId` from an entity name, root contract id, and account `NewComponent`.
///
/// This is a small convenience for the common pattern:
/// - call account (deploy/install)
/// - wait for `NewComponent`
/// - construct the concrete `GvmComponentId` for subsequent calls
pub fn component_id_from_new_component(
    entity: &str,
    root: GvmContract,
    new_component: &NewComponent,
) -> GvmComponentId {
    let entity_id = EntityId::from_str_id(entity);
    component_id_from_new_component_entity_id(entity_id, root, new_component)
}

/// Build a `GvmComponentId` from an `EntityId`, root contract id, and account `NewComponent`.
///
/// Uses `Latest` as the version since `GvmComponentId::eq` treats `Latest` as a wildcard
/// that matches any version, making this suitable for lookups and comparisons.
pub fn component_id_from_new_component_entity_id(
    entity_id: EntityId,
    root: GvmContract,
    new_component: &NewComponent,
) -> GvmComponentId {
    let header = GvmComponentHeader::builder()
        .version(ContractVersion::LATEST)
        .index(new_component.new_component_index)
        .contract(root)
        .component_code_id(new_component.component_code_id)
        .build();
    GvmComponentId::new(entity_id, header)
}
