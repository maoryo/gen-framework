use ecalls::types::NewComponent;
use gen_rpc_client::types::ActivationInfo;
use vm_primitives::EntityId;
use vm_primitives::gvm::{ContractVersion, GvmComponentHeader, GvmComponentId, GvmContract};

use crate::activation_result::{TraceReceipt, TracedComponent};
use crate::contract::Contract;
use crate::entity_manager::EntityManagerClient;
use crate::errors::Result;
use crate::from_contract::FromContract;
use crate::transport::Transport;

/// Build a `GvmComponentId` from an entity name, root contract id, and entity-manager `NewComponent`.
///
/// This is a small convenience for the common pattern:
/// - call entity-manager (deploy/install)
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

/// Build a `GvmComponentId` from an `EntityId`, root contract id, and entity-manager `NewComponent`.
///
/// Uses `Latest` as the version since `GvmComponentId::eq` treats `Latest` as a wildcard
/// that matches any version, making this suitable for lookups and comparisons.
pub fn component_id_from_new_component_entity_id(
    entity_id: EntityId,
    root: GvmContract,
    new_component: &NewComponent,
) -> GvmComponentId {
    let header = GvmComponentHeader::builder()
        .version(ContractVersion::Latest)
        .index(new_component.new_component_index)
        .contract(root)
        .component_code_id(new_component.component_code_id)
        .build();
    GvmComponentId::new(entity_id, header)
}

/// Wait for a deploy receipt, and return both a typed root client and the activation trace.
///
/// This function preserves the full activation trace, allowing access to events emitted
/// during deployment while still providing the typed root client.
///
/// # Returns
///
/// A [`TracedComponent`] containing the typed root client and the full activation trace.
///
/// # Example
///
/// ```ignore
/// let receipt = my_protocol::root::MyProtocolRoot::<T>::deploy(&entity_manager, push_id /*, ... */).await?;
/// let result = client_sdk::entity_manager::traced_root_from_deploy_receipt(&entity_manager, receipt).await?;
///
/// // Access deployment events if needed
/// for info in result.trace() {
///     // process events...
/// }
///
/// // Get the root client for subsequent calls
/// let root = result.into_component();
/// ```
pub async fn traced_root_from_deploy_receipt<T: Transport, RootClient: FromContract<T>>(
    entity_manager: &EntityManagerClient<T>,
    receipt: TraceReceipt<T, NewComponent>,
) -> Result<TracedComponent<RootClient>> {
    let client = receipt.activation_receipt().client().clone();
    let outcome = receipt.wait_for_outcome().await?;
    let (new_component, trace) = outcome.into_parts();

    let deployer_entity = *entity_manager.component_id().component_entity_id();
    let contract = GvmContract::new(deployer_entity, new_component.new_component_index);
    let root_component_id =
        component_id_from_new_component_entity_id(deployer_entity, contract, &new_component);

    let root_contract = Contract::new(root_component_id, client);
    Ok(TracedComponent::new(
        RootClient::from_contract(root_contract),
        trace,
    ))
}

/// Wait for a deploy receipt, and return both a [`Contract`] and the activation trace.
///
/// This function preserves the full activation trace, allowing access to events emitted
/// during deployment.
///
/// # Returns
///
/// A tuple of the deployed [`Contract`] and the full activation trace.
pub async fn traced_contract_from_deploy_receipt<T: Transport>(
    entity_manager: &EntityManagerClient<T>,
    receipt: TraceReceipt<T, NewComponent>,
) -> Result<(Contract<T>, Vec<ActivationInfo>)> {
    let client = receipt.activation_receipt().client().clone();
    let outcome = receipt.wait_for_outcome().await?;
    let (new_component, trace) = outcome.into_parts();

    let deployer_entity = *entity_manager.component_id().component_entity_id();
    let contract = GvmContract::new(deployer_entity, new_component.new_component_index);
    let root_component_id =
        component_id_from_new_component_entity_id(deployer_entity, contract, &new_component);

    Ok((Contract::new(root_component_id, client), trace))
}

/// Wait for an install receipt, and return both the installed component id and activation trace.
///
/// This function preserves the full activation trace, allowing access to events emitted
/// during installation.
///
/// # Returns
///
/// A tuple of the installed [`GvmComponentId`] and the full activation trace.
///
/// # Example
///
/// ```ignore
/// let receipt = my_protocol::issuer::Issuer::<T>::install(&entity_manager, root /*, ... */).await?;
/// let (component_id, trace) = client_sdk::entity_manager::component_id_from_install_receipt(&entity_manager, root, receipt).await?;
///
/// // Access installation events if needed
/// for info in &trace {
///     // process events...
/// }
/// ```
pub async fn component_id_from_install_receipt<T: Transport>(
    entity_manager: &EntityManagerClient<T>,
    root: GvmContract,
    receipt: TraceReceipt<T, NewComponent>,
) -> Result<(GvmComponentId, Vec<ActivationInfo>)> {
    let outcome = receipt.wait_for_outcome().await?;
    let (new_component, trace) = outcome.into_parts();
    let component_id = component_id_from_new_component_entity_id(
        *entity_manager.component_id().component_entity_id(),
        root,
        &new_component,
    );
    Ok((component_id, trace))
}
