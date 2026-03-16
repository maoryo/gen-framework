//! Client constructors for the validator management JSON-RPC API.
//!
//! These helpers create ready-to-use `jsonrpsee` clients which implement
//! the generated `ValidatorRpcApiClient` trait.
//!
//! Examples:
//! ```ignore
//! use gen_rpc_client::{client::{new_http_client, ClientConfig}, ValidatorRpcApiClient};
//! # async fn run() -> Result<(), Box<dyn std::error::Error>>{
//! let client = new_http_client(
//!     "http://127.0.0.1:8080",
//!     ClientConfig::builder().build(),
//! )?;
//! // client.submit_activation(...).await?;
//! # Ok(())}
//! ```
use jsonrpsee::http_client::{HttpClient, HttpClientBuilder};
use jsonrpsee::ws_client::{WsClient, WsClientBuilder};
use std::time::Duration;

use crate::errors::GenJsonRpcError;
use serde::{Deserialize, Serialize};

const DEFAULT_MAX_CONCURRENT_REQUESTS: usize = 1024;

const DEFAULT_MAX_REQUEST_SIZE: u32 = 20_000_000; // 20 MB
const DEFAULT_MAX_RESPONSE_SIZE: u32 = 1_000_000_000; // 1000 MB
const DEFAULT_REQUEST_TIMEOUT_SECS: u64 = 29; // Under 30 seconds

fn default_max_concurrent_requests() -> usize {
    DEFAULT_MAX_CONCURRENT_REQUESTS
}

fn default_max_request_size() -> u32 {
    DEFAULT_MAX_REQUEST_SIZE
}

fn default_max_response_size() -> u32 {
    DEFAULT_MAX_RESPONSE_SIZE
}

fn default_request_timeout_secs() -> u64 {
    DEFAULT_REQUEST_TIMEOUT_SECS
}

/// Configuration for the WebSocket client.
#[derive(bon::Builder, Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct ClientConfig {
    /// The maximum number of concurrent requests to the server.
    #[serde(default = "default_max_concurrent_requests")]
    #[builder(default = DEFAULT_MAX_CONCURRENT_REQUESTS)]
    max_concurrent_requests: usize,

    /// The maximum size of a request to the server.
    #[serde(default = "default_max_request_size")]
    #[builder(default = DEFAULT_MAX_REQUEST_SIZE)]
    max_request_size: u32,

    /// The maximum size of a response from the server.
    ///
    /// This must be large enough for methods like `getBlock` which may return large payloads.
    #[serde(default = "default_max_response_size")]
    #[builder(default = DEFAULT_MAX_RESPONSE_SIZE)]
    max_response_size: u32,

    /// The request timeout in seconds.
    ///
    /// Default is 29 seconds (under 30 seconds to avoid common timeout thresholds).
    #[serde(default = "default_request_timeout_secs")]
    #[builder(default = DEFAULT_REQUEST_TIMEOUT_SECS)]
    request_timeout_secs: u64,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            max_concurrent_requests: DEFAULT_MAX_CONCURRENT_REQUESTS,
            max_request_size: DEFAULT_MAX_REQUEST_SIZE,
            max_response_size: DEFAULT_MAX_RESPONSE_SIZE,
            request_timeout_secs: DEFAULT_REQUEST_TIMEOUT_SECS,
        }
    }
}

/// Create a new JSON-RPC WebSocket client for the management API.
///
/// Arguments:
/// - url: WebSocket URL (e.g., `ws://127.0.0.1:8080`)
///
/// Returns:
/// - Connected WsClient
///
/// Errors:
/// - If the client cannot connect to the given URL
pub async fn new_ws_client(url: &str, config: ClientConfig) -> Result<WsClient, GenJsonRpcError> {
    WsClientBuilder::default()
        .max_concurrent_requests(config.max_concurrent_requests)
        .max_response_size(config.max_response_size)
        .build(url)
        .await
        .map_err(|e| GenJsonRpcError::WsClient(e.to_string()))
}

/// Create a new JSON-RPC HTTP client for the management API.
///
/// Arguments:
/// - url: HTTP URL (e.g., `http://127.0.0.1:8080`)
///
/// Returns:
/// - Configured HttpClient
///
/// Errors:
/// - If the client cannot be constructed for the given URL
pub fn new_http_client(url: &str, config: ClientConfig) -> Result<HttpClient, GenJsonRpcError> {
    HttpClientBuilder::default()
        .max_concurrent_requests(config.max_concurrent_requests)
        .max_request_size(config.max_request_size)
        .max_response_size(config.max_response_size)
        .request_timeout(Duration::from_secs(config.request_timeout_secs))
        .build(url)
        .map_err(|e| GenJsonRpcError::HttpClient(e.to_string()))
}
