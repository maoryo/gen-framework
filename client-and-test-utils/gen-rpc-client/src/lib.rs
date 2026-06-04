//! JSON-RPC client for the gen-validator
//!
//! This crate provides a client for the gen-validator RPC using
//! [`jsonrpsee`](https://docs.rs/jsonrpsee). It provides:
//! - JSON-RPC API types (`GenRpcApi`) for client usage
//! - Convenience client constructors for JSON-RPC over HTTP or WebSocket
//! - Canonical protobuf schema and tonic-generated types under [`proto`]
//!
//! Quick start (client):
//! ```ignore
//! use gen_rpc_client::{ClientConfig, GenRpcApiClient, new_json_rpc_client};
//! # async fn run() -> Result<(), Box<dyn std::error::Error>> {
//! let client = new_json_rpc_client(
//!     ClientConfig::builder()
//!         .server_url("http://127.0.0.1:8080".to_owned())
//!         .build(),
//! )?;
//! // `client` now implements `GenRpcApiClient`
//! // e.g. client.submit_activation(...).await?;
//! # Ok(())
//! # }
//! ```
mod api;
mod client;
pub mod errors;
mod grpc_client;
mod grpc_conversions;
pub mod internal_api;
#[cfg(feature = "openrpc")]
pub mod openrpc;
pub mod proto;
pub mod types;

pub use api::{GenRpcApiClient, GenRpcApiServer};
pub use client::{
    ClientConfig, DEFAULT_RPC_SERVER_URL, RpcTransport, new_json_rpc_client,
    new_json_rpc_ws_client, remove_case_insensitive_header, set_case_insensitive_header,
};
pub use errors::{
    Base64ValidationError, GenJsonRpcError, NOT_FOUND_CODE, ProtoDecodeError, RpcErrorData,
    RpcErrorKind, RpcErrorResource, activation_not_found_error_object,
    is_activation_not_found_error, rpc_error_data_from_error_object,
};
pub use grpc_client::{GrpcClient, new_grpc_client};
pub use internal_api::{InternalGenRpcApiClient, InternalGenRpcApiServer};
pub use types::*;

pub use jsonrpsee::core::client::Error as JsonRpseeClientError;
pub use jsonrpsee::http_client::HttpClient;
pub use jsonrpsee::types::ErrorObjectOwned;
