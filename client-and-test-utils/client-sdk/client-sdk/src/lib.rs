//! Gen client SDK runtime crate.
//! Provides `GenClient`, `GenSigner`, shared payload types, and related helpers.

// Allow `::client_sdk::` paths to work when compiling from within this crate.
// This is needed for macros that generate code with absolute paths.
pub use ecalls;
extern crate self as client_sdk;

pub mod abi_encoding;
pub mod abi_verification;
pub mod account;
mod activation_info_polling;
mod activation_options;
pub mod activation_result;
pub mod activation_tree;
pub mod contract_clients;
pub mod errors;
pub mod events;
pub mod faucet;
pub mod gen_client;
pub mod gen_signer;
pub mod payload;
pub mod payload_runtime;
pub mod push;
#[cfg(any(test, feature = "test-utils"))]
pub mod test_utils;
pub mod transfer;
pub mod types;
pub mod validation;
pub mod wait_strategy;

pub use crate::abi_encoding::{PreEncodedArgs, encode_args_from_object};
pub use crate::account::Account;
pub use crate::activation_info_polling::ActivationInfoPollConfig;
pub use crate::activation_options::ActivationOptions;
pub use crate::activation_result::{ActivationResultError, TraceOutcome};
pub use crate::activation_tree::ActivationTree;
pub use crate::errors::SdkError;
pub use crate::gen_client::{
    GenClient, GenClientConfig, GenGrpcClient, GenJsonRpcClient, GrpcTransport, JsonRpcTransport,
    connect_grpc_gen_client, connect_jsonrpc_gen_client,
};
pub use crate::gen_signer::{
    Bip44Account, Bip44AddressIndex, Bip44Change, Bip44CoinType, Bip44Path, Bip44Purpose,
    DEFAULT_BIP44_DERIVATION_PATH, EddsaSigner, EddsaSignerOpError, GenPublicKey, GenSigner,
    SignerError,
};
pub use crate::payload_runtime::{ActivationRuntime, PayloadRuntime, ViewRuntime};
pub use crate::push::{
    PushError, PushResult, code_artifacts_from_manifest_with_reader, push_payload_from_manifest,
};
pub use crate::wait_strategy::{NoWaitStrategy, WaitStrategy};
pub use gen_rpc_client::types::ActivationStatus;

pub use dynamic_codecs::{DynamicValue, decode_result};
pub use gen_contract_metadata::abi::Abi;
pub use gen_rpc_client::ClientConfig;
pub use gen_rpc_client::types::{ActivationId, ActivationInfo};
pub use gen_rpc_wire::{
    ActivationTag, ExternalActivationHeader, ExternalActivationSignableBuffer,
    GenExternalActivation, SignableGenExternalActivation,
};
pub use rpc_types::BlockIndex as RpcBlockIndex;
pub use vm_primitives::EddsaSignature;

pub use crate::wait_strategy::TokioSleepStrategy;
