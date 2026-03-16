//! RPC types shared between validator and RPC layers.
//!
//! This crate contains request and response types for RPC operations.
//! It can be imported by both the validator (gvm-engine) and RPC (gen-rpc-common)
//! layers, ensuring type consistency across the codebase.
//!
//! Wire-format primitives (`U128String`, `Base64Bytes`, etc.) also live here so
//! that both request types and downstream crates share a single definition.

mod base64_bytes;
mod entity_faucet;
mod fund_account;
mod get_abi;
mod get_activation;
mod get_block;
mod get_component;
mod get_contract;
mod get_current_block_index;
mod get_entity;
mod get_storage_at;
mod get_trace;
mod simulate;
mod submit_activation;
mod u128_string;
mod view;

pub use base64_bytes::{Base64Bytes, Base64ValidationError};
pub use entity_faucet::EntityFaucetRequest;
pub use fund_account::FundAccountRequest;
pub use get_abi::{
    GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse, GetAbiByContractIdRequest,
    GetAbiByContractIdResponse,
};
pub use get_activation::GetActivationRequest;
pub use get_block::GetBlockRequest;
pub use get_component::{GetComponentRequest, GetComponentResponse};
pub use get_contract::{ContractDetails, GetContractRequest, GetContractResponse};
pub use get_current_block_index::{GetCurrentBlockIndexRequest, GetCurrentBlockIndexResponse};
pub use get_entity::{GetEntityRequest, GetEntityResponse};
pub use get_storage_at::GetStorageAtRequest;
pub use get_trace::GetTraceRequest;
pub use simulate::SimulateActivationRequest;
pub use submit_activation::SubmitActivationRequest;
pub use u128_string::{Amount, BlockIndex, U128String};
pub use view::ViewRequest;
