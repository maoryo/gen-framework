//! OpenRPC specification generation backed by the canonical proto descriptor set.
//!
//! The method surface is read from `gen.rpc.v1.GenRpc` so proto remains the
//! structural source of truth. JSON-RPC request/result schemas are mapped to the
//! existing Rust wire types to preserve backward-compatible OpenRPC output.

use crate::proto::FILE_DESCRIPTOR_SET;
use crate::types::{
    ActivationId, Base64Bytes, GetActivationResponse, GetBlockResponse, GetTraceResponse,
    SimulateActivationResponse, ViewResult,
};
use bon::Builder;
use open_rpc::{
    MethodConfig, Module, OpenRpcModuleProvider, Project, ProjectInfo, RpcModuleDocBuilder,
    generate_openrpc_spec,
};
use prost::Message;
use prost_types::FileDescriptorSet;
use rpc_types::{
    Amount, GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse,
    GetAbiByContractIdRequest, GetAbiByContractIdResponse, GetAccountRequest, GetAccountResponse,
    GetActivationRequest, GetBalanceRequest, GetBalancesRequest, GetBalancesResponse,
    GetBlockRequest, GetComponentRequest, GetComponentResponse, GetContractRequest,
    GetContractResponse, GetCurrentBlockIndexRequest, GetCurrentBlockIndexResponse,
    GetStorageAtRequest, GetTraceRequest, GetVersionRequest, GetVersionResponse,
    SimulateActivationRequest, SubmitActivationRequest, ViewRequest,
};
use schemars::JsonSchema;

// Kept as a compatibility type for existing imports, even though OpenRPC
// generation now uses the proto-backed provider below.
pub struct GenRpcApiOpenRpc;

const GEN_RPC_SERVICE_NAME: &str = "GenRpc";

struct GenRpcProtoOpenRpc;

impl OpenRpcModuleProvider for GenRpcProtoOpenRpc {
    fn build_openrpc_module() -> Module {
        let descriptor = FileDescriptorSet::decode(FILE_DESCRIPTOR_SET)
            .expect("validator RPC descriptor set should decode");
        let service = descriptor
            .file
            .iter()
            .flat_map(|file| file.service.iter())
            .find(|service| service.name.as_deref() == Some(GEN_RPC_SERVICE_NAME))
            .unwrap_or_else(|| panic!("service {GEN_RPC_SERVICE_NAME} not found"));
        let mut builder = RpcModuleDocBuilder::default();

        for method in &service.method {
            let method_name = method.name.as_deref().unwrap_or_else(|| {
                panic!("service {GEN_RPC_SERVICE_NAME} contains unnamed method")
            });
            add_public_method_from_proto(&mut builder, method_name);
        }

        builder.build()
    }
}

/// Project metadata for the GenRpcApi OpenRPC specification.
pub struct GenRpcApiProjectMetadata;

impl GenRpcApiProjectMetadata {
    /// Generates the complete OpenRPC Project specification.
    pub fn generate_openrpc_spec(version: &str) -> Project {
        let info = ProjectInfo::builder()
            .version(version.to_owned())
            .title("Gen Validator RPC API".to_owned())
            .description("JSON-RPC API for the Gen blockchain validator. Provides methods for sending activations, querying blockchain state, and managing entities.\n\n## Protocol Version Header\n\nClients may include an `X-Gen-Protocol-Version` HTTP header with their RPC protocol version (e.g. `0.1.0`). When present, the server validates it against its own protocol version and rejects mismatches with error code `-32001`. When absent, no validation occurs.".to_owned())
            .contact_name("Gen Team".to_owned())
            .contact_url("https://github.com/gen-bc".to_owned())
            .contact_email("support@genlabs.co".to_owned())
            .license("Apache-2.0".to_owned())
            .license_url("https://www.apache.org/licenses/LICENSE-2.0".to_owned())
            .build();
        generate_openrpc_spec::<GenRpcProtoOpenRpc>(&info)
    }
}

fn add_public_method_from_proto(builder: &mut RpcModuleDocBuilder, proto_method_name: &str) {
    match proto_method_name {
        "SubmitActivation" => add_method::<SubmitActivationRequest, ActivationId>(
            builder,
            MethodDoc::builder()
                .name("gen_submitActivation")
                .description("Sends a signed activation to the network.")
                .request_description("SubmitActivationRequest containing the base64-encoded activation payload")
                .result_description("Activation ID assigned to the submitted activation")
                .build(),
        ),
        "View" => add_method::<ViewRequest, ViewResult>(
            builder,
            MethodDoc::builder()
                .name("gen_view")
                .description("Executes a read-only activation payload. No state changes occur.")
                .request_description("ViewRequest containing the base64-encoded read-only activation payload")
                .result_description("opaque bytes, encoded as base64 on the wire")
                .build(),
        ),
        "GetBalance" => add_method::<GetBalanceRequest, Amount>(
            builder,
            MethodDoc::builder()
                .name("gen_getBalance")
                .description("Returns the routed fungible balance for an account.")
                .request_description("GetBalanceRequest containing the account and an optional contract override")
                .result_description("Balance amount for the requested contract, or the configured GEN contract when omitted")
                .build(),
        ),
        "GetBalances" => add_method::<GetBalancesRequest, GetBalancesResponse>(
            builder,
            MethodDoc::builder()
                .name("gen_getBalances")
                .description("Returns all configured fungible balances for an account.")
                .request_description("GetBalancesRequest containing the account")
                .result_description("GetBalancesResponse containing balances keyed by contract")
                .build(),
        ),
        "GetComponent" => add_method::<GetComponentRequest, GetComponentResponse>(
            builder,
            MethodDoc::builder()
                .name("gen_getComponent")
                .description("Returns component metadata and ABI.")
                .request_description("GetComponentRequest containing the GVM component identifier")
                .result_description("Component metadata and ABI")
                .build(),
        ),
        "GetStorageAt" => add_nullable_method::<GetStorageAtRequest, Base64Bytes>(
            builder,
            MethodDoc::builder()
                .name("gen_getStorageAt")
                .description("Returns the raw storage value for a component at a given key.")
                .request_description("GetStorageAtRequest containing the component ID and storage key")
                .result_description("Base64Bytes or `null` if the key is missing")
                .build(),
        ),
        "GetBlock" => add_method::<GetBlockRequest, GetBlockResponse>(
            builder,
            MethodDoc::builder()
                .name("gen_getBlock")
                .description("Returns an aggregated closed block for a given block index.")
                .request_description("GetBlockRequest containing the block index")
                .result_description("GetBlockResponse containing the aggregated closed block fields")
                .build(),
        ),
        "GetCurrentBlockIndex" => {
            add_method::<GetCurrentBlockIndexRequest, GetCurrentBlockIndexResponse>(
                builder,
                MethodDoc::builder()
                    .name("gen_getCurrentBlockIndex")
                    .description("Returns the latest finalized block index known to this RPC unit.")
                    .request_description("GetCurrentBlockIndexRequest")
                    .result_description("GetCurrentBlockIndexResponse containing the current finalized block index")
                    .build(),
            )
        }
        "GetContract" => add_method::<GetContractRequest, GetContractResponse>(
            builder,
            MethodDoc::builder()
                .name("gen_getContract")
                .description("Returns contract metadata and ABI.")
                .request_description("GetContractRequest containing the GVM contract root identifier")
                .result_description("Contract metadata and ABI")
                .build(),
        ),
        "GetAbiByContractId" => {
            add_method::<GetAbiByContractIdRequest, GetAbiByContractIdResponse>(
                builder,
                MethodDoc::builder()
                    .name("gen_getAbiByContractId")
                    .description("Returns contract ABIs by contract ID.")
                    .request_description("GetAbiByContractIdRequest containing the GVM contract root identifier")
                    .result_description("GetAbiByContractIdResponse containing the ABIs for all contract components")
                    .build(),
            )
        }
        "GetAbiByContractCodeId" => {
            add_method::<GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse>(
                builder,
                MethodDoc::builder()
                    .name("gen_getAbiByContractCodeId")
                    .description("Returns contract ABIs by contract code ID.")
                    .request_description("GetAbiByContractCodeIdRequest containing the GVM contract code identifier")
                    .result_description("GetAbiByContractCodeIdResponse containing the ABIs for all contract components")
                    .build(),
            )
        }
        "GetTrace" => add_method::<GetTraceRequest, GetTraceResponse>(
            builder,
            MethodDoc::builder()
                .name("gen_getTrace")
                .description("Returns trace details by id.")
                .request_description("GetTraceRequest containing the trace/transaction ID")
                .result_description("GetTraceResponse containing activation IDs")
                .build(),
        ),
        "GetAccount" => add_method::<GetAccountRequest, GetAccountResponse>(
            builder,
            MethodDoc::builder()
                .name("gen_getAccount")
                .description("Returns account details by address.")
                .request_description("GetAccountRequest containing the account")
                .result_description("Account details including owner and components")
                .build(),
        ),
        "GetActivation" => add_method::<GetActivationRequest, GetActivationResponse>(
            builder,
            MethodDoc::builder()
                .name("gen_getActivation")
                .description("Returns activation details by id. Returns JSON-RPC NOT_FOUND if the activation does not exist.")
                .request_description("GetActivationRequest containing the activation ID")
                .result_description("GetActivationResponse containing activation details.")
                .build(),
        ),
        "SimulateActivation" => {
            add_method::<SimulateActivationRequest, SimulateActivationResponse>(
                builder,
                MethodDoc::builder()
                    .name("gen_simulateActivation")
                    .description("Simulates an activation without submitting it to the network.  The activation is executed locally and all continuations are followed BFS-style. State queries are resolved against the specified block height (if provided).")
                    .request_description("SimulateActivationRequest containing the base64-encoded activation payload and optional block height")
                    .result_description(
                        "Simulation results for the root activation and any continuations it spawns during local execution; repeated because one simulated activation can expand into multiple executed activations"
                    )
                                        .build(),
            )
        }
        "GetVersion" => add_method::<GetVersionRequest, GetVersionResponse>(
            builder,
            MethodDoc::builder()
                .name("gen_getVersion")
                .description("Returns the artifact release version and developer-owned RPC protocol version.")
                .request_description("GetVersionRequest")
                .result_description(
                    "GetVersionResponse containing the running artifact release version and RPC protocol version"
                )
                .build(),
        ),
        other => panic!("proto method {other} is missing OpenRPC JSON-RPC mapping"),
    }
}

fn add_method<Request, Result>(builder: &mut RpcModuleDocBuilder, docs: MethodDoc)
where
    Request: JsonSchema,
    Result: JsonSchema,
{
    let params = vec![builder.create_content_descriptor::<Request>(
        "request",
        None,
        Some(docs.request_description.to_owned()),
        true,
    )];
    let result = builder.create_content_descriptor::<Result>(
        "result",
        None,
        Some(docs.result_description.to_owned()),
        true,
    );

    builder.add_method(
        MethodConfig::builder()
            .name(docs.name.to_owned())
            .doc(docs.description.to_owned())
            .params(params)
            .result(result)
            .deprecated(false)
            .build(),
    );
}

fn add_nullable_method<Request, Result>(builder: &mut RpcModuleDocBuilder, docs: MethodDoc)
where
    Request: JsonSchema,
    Result: JsonSchema,
{
    let params = vec![builder.create_content_descriptor::<Request>(
        "request",
        None,
        Some(docs.request_description.to_owned()),
        true,
    )];
    let result = builder.create_content_descriptor::<Option<Result>>(
        "result",
        None,
        Some(docs.result_description.to_owned()),
        true,
    );

    builder.add_method(
        MethodConfig::builder()
            .name(docs.name.to_owned())
            .doc(docs.description.to_owned())
            .params(params)
            .result(result)
            .deprecated(false)
            .build(),
    );
}

#[derive(Builder)]
struct MethodDoc {
    name: &'static str,
    description: &'static str,
    request_description: &'static str,
    result_description: &'static str,
}
