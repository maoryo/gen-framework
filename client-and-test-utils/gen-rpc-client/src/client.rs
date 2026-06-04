//! Client constructors for the validator management JSON-RPC API.
//!
//! These helpers create ready-to-use `jsonrpsee` clients which implement
//! the generated `GenRpcApiClient` trait.
//!
//! Examples:
//! ```ignore
//! use gen_rpc_client::{client::{new_json_rpc_client, ClientConfig}, GenRpcApiClient};
//! # async fn run() -> Result<(), Box<dyn std::error::Error>>{
//! let client = new_json_rpc_client(
//!     ClientConfig::builder()
//!         .server_url("http://127.0.0.1:8080".to_owned())
//!         .build(),
//! )?;
//! // client.submit_activation(...).await?;
//! # Ok(())}
//! ```
use jsonrpsee::http_client::{HeaderMap, HeaderValue, HttpClient, HttpClientBuilder};
use jsonrpsee::ws_client::{WsClient, WsClientBuilder};
use std::collections::BTreeMap;
use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use crate::errors::GenJsonRpcError;
use http::HeaderName;
use http::header::AUTHORIZATION;
use serde::{Deserialize, Serialize};

const DEFAULT_MAX_CONCURRENT_REQUESTS: usize = 1024;
pub const DEFAULT_RPC_SERVER_URL: &str = "http://127.0.0.1:30001";
const REDACTED_VALUE: &str = "<redacted>";
const DEFAULT_MAX_REQUEST_SIZE: u32 = 20_000_000; // 20 MB
const DEFAULT_MAX_RESPONSE_SIZE: u32 = 1_000_000_000; // 1000 MB
const DEFAULT_REQUEST_TIMEOUT_SECS: u64 = 29; // Under 30 seconds
const DEFAULT_GRPC_HTTP2_KEEP_ALIVE_INTERVAL_SECS: u64 = 30;
const DEFAULT_GRPC_KEEP_ALIVE_TIMEOUT_SECS: u64 = 5;
const DEFAULT_GRPC_KEEP_ALIVE_WHILE_IDLE: bool = true;

/// Transport used to communicate with the validator RPC endpoint.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RpcTransport {
    /// JSON-RPC over HTTP.
    #[default]
    JsonRpc,
    /// gRPC over HTTP/2.
    Grpc,
}

impl RpcTransport {
    pub fn to_cli_value(self) -> &'static str {
        match self {
            Self::Grpc => "grpc",
            Self::JsonRpc => "jsonrpc",
        }
    }

    pub fn from_cli_value(input: &str) -> Result<Self, String> {
        let normalized = input.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "grpc" => Ok(Self::Grpc),
            "jsonrpc" | "json_rpc" => Ok(Self::JsonRpc),
            _ => Err(format!(
                "unsupported RPC transport `{input}`; expected `grpc` or `jsonrpc`"
            )),
        }
    }
}

impl FromStr for RpcTransport {
    type Err = String;

    fn from_str(input: &str) -> Result<Self, Self::Err> {
        Self::from_cli_value(input)
    }
}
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

fn default_grpc_http2_keep_alive_interval_secs() -> u64 {
    DEFAULT_GRPC_HTTP2_KEEP_ALIVE_INTERVAL_SECS
}

fn default_grpc_keep_alive_timeout_secs() -> u64 {
    DEFAULT_GRPC_KEEP_ALIVE_TIMEOUT_SECS
}

fn default_grpc_keep_alive_while_idle() -> bool {
    DEFAULT_GRPC_KEEP_ALIVE_WHILE_IDLE
}

fn default_server_url() -> String {
    DEFAULT_RPC_SERVER_URL.to_owned()
}

fn default_headers() -> BTreeMap<String, String> {
    BTreeMap::from([(
        rpc_types::RPC_PROTOCOL_VERSION_HEADER_NAME.to_string(),
        rpc_types::RPC_PROTOCOL_VERSION.to_string(),
    )])
}

/// Configuration for the WebSocket client.
#[derive(bon::Builder, Clone, Serialize, Deserialize, PartialEq)]
pub struct ClientConfig {
    /// The JSON-RPC endpoint URL.
    #[serde(default = "default_server_url")]
    #[builder(default = default_server_url())]
    server_url: String,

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

    /// The gRPC HTTP/2 keepalive ping interval in seconds.
    #[serde(default = "default_grpc_http2_keep_alive_interval_secs")]
    #[builder(default = DEFAULT_GRPC_HTTP2_KEEP_ALIVE_INTERVAL_SECS)]
    grpc_http2_keep_alive_interval_secs: u64,

    /// The gRPC keepalive timeout in seconds.
    #[serde(default = "default_grpc_keep_alive_timeout_secs")]
    #[builder(default = DEFAULT_GRPC_KEEP_ALIVE_TIMEOUT_SECS)]
    grpc_keep_alive_timeout_secs: u64,

    /// Whether gRPC should send keepalive pings while idle.
    #[serde(default = "default_grpc_keep_alive_while_idle")]
    #[builder(default = DEFAULT_GRPC_KEEP_ALIVE_WHILE_IDLE)]
    grpc_keep_alive_while_idle: bool,

    /// Default HTTP headers attached to every RPC request.
    ///
    /// Defaults include the shipped RPC protocol version header so callers
    /// negotiate against the current transport contract unless they
    /// intentionally override it.
    #[serde(default = "default_headers")]
    #[builder(default = default_headers())]
    headers: BTreeMap<String, String>,
}

impl Default for ClientConfig {
    fn default() -> Self {
        Self {
            server_url: default_server_url(),
            max_concurrent_requests: DEFAULT_MAX_CONCURRENT_REQUESTS,
            max_request_size: DEFAULT_MAX_REQUEST_SIZE,
            max_response_size: DEFAULT_MAX_RESPONSE_SIZE,
            request_timeout_secs: DEFAULT_REQUEST_TIMEOUT_SECS,
            grpc_http2_keep_alive_interval_secs: DEFAULT_GRPC_HTTP2_KEEP_ALIVE_INTERVAL_SECS,
            grpc_keep_alive_timeout_secs: DEFAULT_GRPC_KEEP_ALIVE_TIMEOUT_SECS,
            grpc_keep_alive_while_idle: DEFAULT_GRPC_KEEP_ALIVE_WHILE_IDLE,
            headers: default_headers(),
        }
    }
}

impl fmt::Debug for ClientConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let header_names: Vec<_> = self.headers.keys().collect();
        f.debug_struct("ClientConfig")
            .field("server_url", &REDACTED_VALUE)
            .field("max_concurrent_requests", &self.max_concurrent_requests)
            .field("max_request_size", &self.max_request_size)
            .field("max_response_size", &self.max_response_size)
            .field("request_timeout_secs", &self.request_timeout_secs)
            .field(
                "grpc_http2_keep_alive_interval_secs",
                &self.grpc_http2_keep_alive_interval_secs,
            )
            .field(
                "grpc_keep_alive_timeout_secs",
                &self.grpc_keep_alive_timeout_secs,
            )
            .field(
                "grpc_keep_alive_while_idle",
                &self.grpc_keep_alive_while_idle,
            )
            .field("header_names", &header_names)
            .finish()
    }
}

impl ClientConfig {
    pub fn server_url(&self) -> &str {
        &self.server_url
    }

    pub fn headers(&self) -> &BTreeMap<String, String> {
        &self.headers
    }

    /// Sets the RPC endpoint URL.
    pub fn with_server_url(mut self, server_url: impl Into<String>) -> Self {
        self.server_url = server_url.into();
        self
    }

    /// Adds or replaces a default request header.
    pub fn with_header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        set_case_insensitive_header(&mut self.headers, name, value);
        self
    }

    /// Adds a default request header only when it is not already configured.
    pub fn with_header_if_absent(self, name: impl Into<String>, value: impl Into<String>) -> Self {
        let header_name = normalize_header_name(name);
        if self
            .headers
            .keys()
            .any(|existing| existing.eq_ignore_ascii_case(&header_name))
        {
            return self;
        }
        self.with_header(header_name, value)
    }

    /// Sets `Authorization: Bearer <token>` as a default request header.
    pub fn with_authorization_bearer(self, bearer_token: impl AsRef<str>) -> Self {
        let token = bearer_token.as_ref();
        self.with_header(AUTHORIZATION.as_str(), format!("Bearer {token}"))
    }

    /// Sets the current RPC protocol version header if it is not already present.
    pub fn with_rpc_protocol_version_header(self) -> Self {
        self.with_header_if_absent(
            rpc_types::RPC_PROTOCOL_VERSION_HEADER_NAME,
            rpc_types::RPC_PROTOCOL_VERSION,
        )
    }
    /// Sets the current RPC protocol version header, overwriting any existing value.
    pub fn with_rpc_protocol_version_header_enforced(self) -> Self {
        self.with_header(
            rpc_types::RPC_PROTOCOL_VERSION_HEADER_NAME,
            rpc_types::RPC_PROTOCOL_VERSION,
        )
    }

    pub(crate) fn max_request_size(&self) -> u32 {
        self.max_request_size
    }

    pub(crate) fn max_response_size(&self) -> u32 {
        self.max_response_size
    }

    pub(crate) fn request_timeout_secs(&self) -> u64 {
        self.request_timeout_secs
    }

    pub(crate) fn grpc_http2_keep_alive_interval_secs(&self) -> u64 {
        self.grpc_http2_keep_alive_interval_secs
    }

    pub(crate) fn grpc_keep_alive_timeout_secs(&self) -> u64 {
        self.grpc_keep_alive_timeout_secs
    }

    pub(crate) fn grpc_keep_alive_while_idle(&self) -> bool {
        self.grpc_keep_alive_while_idle
    }
}

fn normalize_header_name(name: impl Into<String>) -> String {
    name.into().to_ascii_lowercase()
}

/// Sets a header entry using case-insensitive replacement semantics.
pub fn set_case_insensitive_header(
    headers: &mut BTreeMap<String, String>,
    name: impl Into<String>,
    value: impl Into<String>,
) {
    let header_name = normalize_header_name(name);
    remove_case_insensitive_header(headers, &header_name);
    let previous = headers.insert(header_name, value.into());
    let _unused = previous;
}

/// Removes a header entry using case-insensitive matching semantics.
pub fn remove_case_insensitive_header(headers: &mut BTreeMap<String, String>, header_name: &str) {
    let matching_keys: Vec<_> = headers
        .keys()
        .filter(|existing| existing.eq_ignore_ascii_case(header_name))
        .cloned()
        .collect();

    for existing in matching_keys {
        let removed = headers.remove(&existing);
        let _unused = removed;
    }
}

fn build_headers(
    config: &ClientConfig,
    error_kind: HeaderErrorKind,
) -> Result<HeaderMap, GenJsonRpcError> {
    let mut headers = HeaderMap::with_capacity(config.headers.len());
    for (name, value) in &config.headers {
        let header_name = name.parse::<HeaderName>().map_err(|_| {
            header_error(
                error_kind,
                format!("invalid header name `{name}` in RPC client configuration"),
            )
        })?;
        let header_value = HeaderValue::from_str(value).map_err(|_| {
            header_error(
                error_kind,
                format!("invalid value for header `{name}` in RPC client configuration"),
            )
        })?;
        headers.insert(header_name, header_value);
    }
    Ok(headers)
}

#[derive(Copy, Clone)]
enum HeaderErrorKind {
    JsonRpcHttp,
    JsonRpcWs,
}

fn header_error(kind: HeaderErrorKind, message: String) -> GenJsonRpcError {
    match kind {
        HeaderErrorKind::JsonRpcHttp => GenJsonRpcError::JsonRpcHttpClient(message),
        HeaderErrorKind::JsonRpcWs => GenJsonRpcError::JsonRpcWsClient(message),
    }
}

fn websocket_server_url(server_url: &str) -> String {
    if let Some((scheme, rest)) = server_url.split_once("://") {
        if scheme.eq_ignore_ascii_case("http") {
            return format!("ws://{rest}");
        }

        if scheme.eq_ignore_ascii_case("https") {
            return format!("wss://{rest}");
        }
    }

    server_url.to_owned()
}

/// Create a new JSON-RPC WebSocket client using the URL stored in the configuration.
pub async fn new_json_rpc_ws_client(config: ClientConfig) -> Result<WsClient, GenJsonRpcError> {
    let headers = build_headers(&config, HeaderErrorKind::JsonRpcWs)?;
    let server_url = websocket_server_url(config.server_url());
    WsClientBuilder::default()
        .max_concurrent_requests(config.max_concurrent_requests)
        .max_response_size(config.max_response_size)
        .set_headers(headers)
        .build(server_url.as_str())
        .await
        .map_err(|e| GenJsonRpcError::JsonRpcWsClient(e.to_string()))
}

/// Create a new JSON-RPC client (jsonrpsee HTTP transport) using the URL stored in the configuration.
pub fn new_json_rpc_client(config: ClientConfig) -> Result<HttpClient, GenJsonRpcError> {
    let headers = build_headers(&config, HeaderErrorKind::JsonRpcHttp)?;
    HttpClientBuilder::default()
        .max_concurrent_requests(config.max_concurrent_requests)
        .max_request_size(config.max_request_size)
        .max_response_size(config.max_response_size)
        .request_timeout(Duration::from_secs(config.request_timeout_secs))
        .set_headers(headers)
        .build(config.server_url())
        .map_err(|e| GenJsonRpcError::JsonRpcHttpClient(e.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn client_config_defaults_include_protocol_version_header() {
        let config = ClientConfig::builder().build();

        assert_eq!(config.server_url(), DEFAULT_RPC_SERVER_URL);
        assert_eq!(
            config
                .headers()
                .get(rpc_types::RPC_PROTOCOL_VERSION_HEADER_NAME),
            Some(&rpc_types::RPC_PROTOCOL_VERSION.to_string())
        );
    }

    #[test]
    fn with_server_url_overrides_default_server_url() {
        let config = ClientConfig::default().with_server_url("https://devnet.example");

        assert_eq!(config.server_url(), "https://devnet.example");
    }

    #[test]
    fn client_config_debug_redacts_server_url() {
        let config =
            ClientConfig::default().with_server_url("https://user:password@devnet.example/rpc");
        let debug_output = format!("{config:?}");

        assert!(debug_output.contains("server_url"));
        assert!(debug_output.contains(REDACTED_VALUE));
        assert!(!debug_output.contains("user"));
        assert!(!debug_output.contains("password"));
    }

    #[test]
    fn with_authorization_bearer_sets_authorization_header() {
        let config = ClientConfig::default().with_authorization_bearer("secret-token");

        assert_eq!(
            config.headers().get(AUTHORIZATION.as_str()),
            Some(&"Bearer secret-token".to_string())
        );
    }

    #[test]
    fn with_header_if_absent_preserves_existing_case_insensitive_header() {
        let config = ClientConfig::default()
            .with_header("X-Gen-Protocol-Version", "0.9.0")
            .with_header_if_absent(
                rpc_types::RPC_PROTOCOL_VERSION_HEADER_NAME,
                rpc_types::RPC_PROTOCOL_VERSION,
            );

        assert_eq!(config.headers().len(), 1);
        assert_eq!(
            config
                .headers()
                .get(rpc_types::RPC_PROTOCOL_VERSION_HEADER_NAME),
            Some(&"0.9.0".to_string())
        );
    }

    #[test]
    fn with_header_overwrites_case_insensitive_duplicates() {
        let config = ClientConfig::default()
            .with_header("Authorization", "Bearer first")
            .with_header("authorization", "Bearer second");

        assert_eq!(config.headers().len(), 2);
        assert_eq!(
            config.headers().get(AUTHORIZATION.as_str()),
            Some(&"Bearer second".to_string())
        );
    }

    #[test]
    fn build_headers_rejects_invalid_header_name() {
        let config = ClientConfig::default().with_header("bad header", "value");

        let error =
            build_headers(&config, HeaderErrorKind::JsonRpcHttp).expect_err("invalid header");

        match error {
            GenJsonRpcError::JsonRpcHttpClient(message) => {
                assert!(message.contains("invalid header name"));
            }
            other => panic!("expected JsonRpcHttpClient error, got {other:?}"),
        }
    }

    #[test]
    fn websocket_server_url_translates_http_schemes() {
        assert_eq!(
            websocket_server_url("http://127.0.0.1:30001").as_str(),
            "ws://127.0.0.1:30001"
        );
        assert_eq!(
            websocket_server_url("https://devnet.example/rpc").as_str(),
            "wss://devnet.example/rpc"
        );
        assert_eq!(
            websocket_server_url("HTTP://127.0.0.1:30001").as_str(),
            "ws://127.0.0.1:30001"
        );
    }

    #[test]
    fn websocket_server_url_preserves_websocket_schemes() {
        assert_eq!(
            websocket_server_url("ws://127.0.0.1:30001").as_str(),
            "ws://127.0.0.1:30001"
        );
        assert_eq!(
            websocket_server_url("wss://devnet.example/rpc").as_str(),
            "wss://devnet.example/rpc"
        );
    }

    #[test]
    fn with_rpc_protocol_version_header_sets_current_protocol_version() {
        let config = ClientConfig::default().with_rpc_protocol_version_header();

        assert_eq!(
            config
                .headers()
                .get(rpc_types::RPC_PROTOCOL_VERSION_HEADER_NAME),
            Some(&rpc_types::RPC_PROTOCOL_VERSION.to_string())
        );
    }

    #[test]
    fn rpc_transport_to_cli_value_matches_cli_variants() {
        assert_eq!(RpcTransport::Grpc.to_cli_value(), "grpc");
        assert_eq!(RpcTransport::JsonRpc.to_cli_value(), "jsonrpc");
    }

    #[test]
    fn rpc_transport_from_str_accepts_case_insensitive_cli_variants() {
        assert_eq!(
            RpcTransport::from_str("gRpc").expect("gRpc should parse"),
            RpcTransport::Grpc
        );
        assert_eq!(
            RpcTransport::from_str("JSONRPC").expect("JSONRPC should parse"),
            RpcTransport::JsonRpc
        );
    }

    #[test]
    fn rpc_transport_from_str_accepts_json_rpc_alias() {
        assert_eq!(
            RpcTransport::from_str("json_rpc").expect("json_rpc should parse"),
            RpcTransport::JsonRpc
        );
    }

    #[test]
    fn rpc_transport_from_str_rejects_unknown_value() {
        let error = RpcTransport::from_str("invalid-transport")
            .expect_err("invalid transport should fail to parse");
        assert!(error.contains("unsupported RPC transport"));
    }

    #[test]
    fn rpc_transport_default_is_jsonrpc() {
        assert_eq!(RpcTransport::default(), RpcTransport::JsonRpc);
    }
}
