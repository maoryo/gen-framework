//! Account SDK module.
//!
//! - [`AccountClient`]: typed client for `push` / `deploy` / `install`
//! - helper utilities for reconstructing deployed/installed component identifiers
//! - [`ACCOUNT_ABI_JSON`]: embedded ABI JSON for the Account interface
//!
//! ## Tree-Walking Receipt Handling
//!
//! Account operations may produce continuations (e.g., deploy spawns install,
//! install spawns validation). The SDK uses tree-walking (`TraceReceipt`) to handle
//! variable activation counts automatically.

pub use ecalls::types::NewComponent;

mod helpers;

#[cfg(test)]
mod tests;

pub use helpers::{
    component_id_from_install_receipt, component_id_from_new_component,
    component_id_from_new_component_entity_id, traced_contract_from_deploy_receipt,
    traced_root_from_deploy_receipt,
};

// Generate the AccountClient from the ABI.
// The custom impl block adds the convenience constructor `new_for_entity`.
#[client_sdk_macros::generate_builtin_client("src/account/abi/account.abi.json")]
mod generated {
    use crate::types::GvmComponentId;
    use vm_primitives::EntityId;

    impl<T: crate::Transport> Account<T> {
        /// Create a new account client for the given entity.
        ///
        /// This targets the account builtin component for `entity_id`.
        pub fn new_for_entity(entity_id: EntityId, client: crate::Client<T>) -> Self {
            Self::new(GvmComponentId::account_for(entity_id), client)
        }
    }
}

pub use generated::Account as AccountClient;
