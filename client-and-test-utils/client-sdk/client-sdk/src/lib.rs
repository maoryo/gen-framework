//! Gen client SDK runtime crate.
//! Provides transport abstractions, contract helpers, and type re-exports.

// Allow `::client_sdk::` paths to work when compiling from within this crate.
// This is needed for macros that generate code with absolute paths.
extern crate self as client_sdk;

pub mod abi_encoding;
pub mod abi_verification;
mod activation_info_polling;
pub mod activation_result;
pub mod client;
pub mod collect_activation_tree_ok_bytes;
pub mod contract;
pub mod entity_manager;
pub mod errors;
pub mod events;
pub mod from_contract;
pub mod push;
#[cfg(any(test, feature = "test-utils"))]
pub mod test_utils;
pub mod transport;
pub mod transports;
pub mod types;
pub mod validation;
pub mod wait_strategy;

pub use crate::abi_encoding::{PreEncodedArgs, encode_args_from_object};
pub use crate::activation_info_polling::ActivationInfoPollConfig;
pub use crate::activation_result::{ActivationReceipt, ActivationResultError, TraceOutcome};
pub use crate::client::Client;
pub use crate::contract::Contract;
pub use crate::entity_manager::EntityManagerClient;
pub use crate::errors::SdkError;
pub use crate::from_contract::FromContract;
pub use crate::push::{
    PushError, PushResult, code_artifacts_from_manifest_with_reader,
    push_from_manifest_with_reader, push_payload_from_manifest,
};
pub use crate::transport::Transport;
pub use crate::wait_strategy::{NoWaitStrategy, WaitStrategy};

pub use gen_rpc_client::types::{ActivationId as RpcActivationId, ActivationInfo};

pub use crate::wait_strategy::TokioSleepStrategy;

#[cfg(test)]
pub use crate::transports::MockTransport;

#[cfg(feature = "http")]
pub use crate::transports::HttpTransport;
