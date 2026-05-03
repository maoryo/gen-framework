//! Payload-first account helpers.

pub use ecalls::types::NewComponent;

mod helpers;

pub use helpers::{component_id_from_new_component, component_id_from_new_component_entity_id};

#[client_sdk_macros::generate_builtin_client("src/account/abi/account.abi.json")]
mod generated {
    use crate::types::GvmComponentId;
    use vm_primitives::EntityId;
    use vm_primitives::gvm::GvmAccount;

    impl Account {
        pub fn new_for_account(account: GvmAccount) -> Self {
            Self::new(GvmComponentId::from(account))
        }

        pub fn new_for_entity(entity_id: EntityId) -> Self {
            Self::new(GvmComponentId::account_for(entity_id))
        }
    }
}

pub use generated::Account;
