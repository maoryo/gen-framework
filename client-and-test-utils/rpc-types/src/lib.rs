//! RPC types shared between validator and RPC layers.
//!
//! This crate contains request and response types for RPC operations.
//! It can be imported by both the validator (gvm-engine) and RPC (gen-rpc-common)
//! layers, ensuring type consistency across the codebase.
//!
//! Wire-format primitives (`U128String`, `Base64Bytes`, etc.) also live here so
//! that both request types and downstream crates share a single definition.

mod amount;
mod base64_bytes;
mod block_index;
mod get_abi;
mod get_account;
mod get_activation;
mod get_balance;
mod get_balances;
mod get_block;
mod get_component;
mod get_contract;
mod get_current_block_index;
mod get_storage_at;
mod get_trace;
mod simulate;
mod submit_activation;
mod u128_string;
mod u64_string;
mod version;
mod view;

pub use amount::Amount;
pub use base64_bytes::{Base64Bytes, Base64ValidationError};
pub use block_index::BlockIndex;
pub use get_abi::{
    GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse, GetAbiByContractIdRequest,
    GetAbiByContractIdResponse,
};
pub use get_account::{GetAccountRequest, GetAccountResponse};
pub use get_activation::GetActivationRequest;
pub use get_balance::GetBalanceRequest;
pub use get_balances::{GetBalancesRequest, GetBalancesResponse};
pub use get_block::GetBlockRequest;
pub use get_component::{GetComponentRequest, GetComponentResponse};
pub use get_contract::{ContractDetails, GetContractRequest, GetContractResponse};
pub use get_current_block_index::{GetCurrentBlockIndexRequest, GetCurrentBlockIndexResponse};
pub use get_storage_at::GetStorageAtRequest;
pub use get_trace::GetTraceRequest;
pub use simulate::SimulateActivationRequest;
pub use submit_activation::SubmitActivationRequest;
pub use u64_string::U64String;
pub use u128_string::U128String;
pub use version::{
    GetVersionRequest, GetVersionResponse, RPC_PROTOCOL_VERSION, RPC_PROTOCOL_VERSION_HEADER_NAME,
};
pub use view::ViewRequest;
