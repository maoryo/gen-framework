//! JSON-RPC client for the gen-validator
//!
//! This crate provides a client for the gen-validator RPC using
//! [`jsonrpsee`](https://docs.rs/jsonrpsee). It provides:
//! - JSON-RPC API types (`ValidatorRpcApi`) for client usage
//! - Convenience client constructors for HTTP/WS
//!
//! Quick start (client):
//! ```ignore
//! use gen_rpc_client::{new_http_client, ValidatorRpcApiClient};
//! # async fn run() -> Result<(), Box<dyn std::error::Error>> {
//! let client = new_http_client("http://127.0.0.1:8080", Default::default())?;
//! // `client` now implements `ValidatorRpcApiClient`
//! // e.g. client.send_activation(...).await?;
//! # Ok(())
//! # }
//! ```
mod api;
mod client;
pub mod conversions;
pub mod errors;
#[cfg(feature = "openrpc")]
pub mod openrpc;
pub mod types;
pub mod validations;

#[cfg(test)]
mod validations_tests;

pub use api::{ValidatorRpcApiClient, ValidatorRpcApiServer};
pub use client::{ClientConfig, new_http_client, new_ws_client};
pub use errors::{Base64ValidationError, GenJsonRpcError, HexValidationError};
pub use types::*;
pub use validations::{validate_base64, validate_hex_id_str};

pub use jsonrpsee::http_client::HttpClient;
