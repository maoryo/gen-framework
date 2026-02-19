//! RPC types shared between validator and RPC layers.
//!
//! This crate contains request and response types for RPC operations.
//! It can be imported by both the validator (gvm-engine) and RPC (gen-rpc-common)
//! layers, ensuring type consistency across the codebase.

mod get_abi;
mod get_component;
mod get_contract;
mod get_entity;

pub use get_abi::{
    GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse, GetAbiByContractIdRequest,
    GetAbiByContractIdResponse,
};
pub use get_component::{GetComponentRequest, GetComponentResponse};
pub use get_contract::{ContractDetails, GetContractRequest, GetContractResponse};
pub use get_entity::{GetEntityRequest, GetEntityResponse};
