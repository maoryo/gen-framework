//! Attribute name constants
//!
//! This module contains all the attribute names used by the macro system
//! for consistent reference throughout the codebase.

// Re-export access modifier constants from gen-permissions for consistency
pub(crate) use ecalls::types::{
    DEPLOY_FUNC as DEPLOY, INSTALL_FUNC as INSTALL,
    INSTALLATION_REQUEST_FUNC as INSTALLATION_REQUEST,
};
pub(crate) use gen_contract_metadata::access_modifiers::{OWNER, PRIVATE, PUBLIC, VIEW};

pub(crate) const ENTRY: &str = "entry";
pub(crate) const READ_ONLY: &str = "read_only";
pub(crate) const ROOT_MODULE_NAME: &str = "root";

// Generated module names for component references
pub(crate) const SELF_REFS_MODULE_NAME: &str = "self_refs";

// Gas configuration parameter names
pub(crate) const MIN_GAS: &str = "min_gas";
pub(crate) const MAX_GAS: &str = "max_gas";
pub(crate) const GAS: &str = "gas";
pub(crate) const ALLOW_PUB_ON_NON_ENTRYPOINT: &str = "allow_pub_on_non_entrypoint";

// Generated type name suffixes
pub(crate) const CLIENT_SUFFIX: &str = "Client";
pub(crate) const ENTRY_ROUTER_SUFFIX: &str = "EntryRouter";
pub(crate) const ENTRY_CALLBACKS_ROUTER_SUFFIX: &str = "EntryCallbacksRouter";

// Default fallback ABI type names (used when associated types are not found)
pub(crate) const DEFAULT_ROLE_ABI_TYPE: &str = "ComponentTypeIndex";

// Contract reference address separator (used in compact syntax: "entity::index")
// Re-exported from gen-contract-metadata for consistency across crates
pub(crate) use gen_contract_metadata::abi::abi_v1::CONTRACT_REF_SEPARATOR;

// macro attributes list for filtering
pub(crate) const FILTERED_MACRO_ATTRIBUTES: &[&str] =
    &[VIEW, INSTALL, DEPLOY, INSTALLATION_REQUEST, READ_ONLY];

// Callback type detection identifiers - re-exported from gen-types to stay in sync with actual type names
pub(crate) use gen_types::{
    CALLBACK_RESULT_TYPE_NAME as CALLBACK_RESULT_TYPE_IDENT,
    GVM_ERROR_TYPE_NAME as GVM_ERROR_TYPE_IDENT, RESULT_TYPE_NAME as RESULT_TYPE_IDENT,
};
