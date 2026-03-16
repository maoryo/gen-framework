// This file is auto-generated from the OpenRPC spec. Do not edit.
// Regenerate with: yarn generate

import type { JsonRpcTransport } from "./transport.js";
import type { ActivationId, ActivationInfo, Base64Bytes, ClosedBlock, EntityFaucetRequest, FundAccountRequest, GetAbiByContractCodeIdRequest, GetAbiByContractCodeIdResponse, GetAbiByContractIdRequest, GetAbiByContractIdResponse, GetActivationRequest, GetBlockRequest, GetComponentRequest, GetComponentResponse, GetContractRequest, GetContractResponse, GetCurrentBlockIndexRequest, GetCurrentBlockIndexResponse, GetEntityRequest, GetEntityResponse, GetStorageAtRequest, GetTraceRequest, SimulateActivationRequest, SimulateActivationResponse, SubmitActivationRequest, TraceInfo, ViewRequest, ViewResult } from "@gen/rpc-types";

export class GenRpcClient {
  constructor(private readonly transport: JsonRpcTransport) {}

  /** Create an entity which eventually, will have an initialized balance to test your smart contracts, apps, and blockchain integrations. */
  async entityFaucet(request: EntityFaucetRequest): Promise<ActivationId> {
    return this.transport.request("gen_entityFaucet", [request]);
  }

  /** Returns contract ABIs by contract code ID. */
  async getAbiByContractCodeId(request: GetAbiByContractCodeIdRequest): Promise<GetAbiByContractCodeIdResponse> {
    return this.transport.request("gen_getAbiByContractCodeId", [request]);
  }

  /** Returns contract ABIs by contract ID. */
  async getAbiByContractId(request: GetAbiByContractIdRequest): Promise<GetAbiByContractIdResponse> {
    return this.transport.request("gen_getAbiByContractId", [request]);
  }

  /** Returns activation details by id. */
  async getActivation(request: GetActivationRequest): Promise<ActivationInfo | null> {
    return this.transport.request("gen_getActivation", [request]);
  }

  /** Returns an aggregated closed block for a given block index. */
  async getBlock(request: GetBlockRequest): Promise<ClosedBlock> {
    return this.transport.request("gen_getBlock", [request]);
  }

  /** Returns component metadata and ABI. */
  async getComponent(request: GetComponentRequest): Promise<GetComponentResponse> {
    return this.transport.request("gen_getComponent", [request]);
  }

  /** Returns contract metadata and ABI. */
  async getContract(request: GetContractRequest): Promise<GetContractResponse> {
    return this.transport.request("gen_getContract", [request]);
  }

  /** Returns the latest finalized block index known to this RPC unit. */
  async getCurrentBlockIndex(request: GetCurrentBlockIndexRequest): Promise<GetCurrentBlockIndexResponse> {
    return this.transport.request("gen_getCurrentBlockIndex", [request]);
  }

  /** Returns entity details by id. */
  async getEntity(request: GetEntityRequest): Promise<GetEntityResponse> {
    return this.transport.request("gen_getEntity", [request]);
  }

  /** Returns the raw storage value for a component at a given key. */
  async getStorageAt(request: GetStorageAtRequest): Promise<Base64Bytes | null> {
    return this.transport.request("gen_getStorageAt", [request]);
  }

  /** Returns trace details by id. */
  async getTrace(request: GetTraceRequest): Promise<TraceInfo> {
    return this.transport.request("gen_getTrace", [request]);
  }

  /** Simulates an activation without submitting it to the network.  The activation is executed locally and all continuations are followed BFS-style. State queries are resolved against the specified block height (if provided). */
  async simulateActivation(request: SimulateActivationRequest): Promise<SimulateActivationResponse> {
    return this.transport.request("gen_simulateActivation", [request]);
  }

  /** Sends a signed activation to the network. */
  async submitActivation(request: SubmitActivationRequest): Promise<ActivationId> {
    return this.transport.request("gen_submitActivation", [request]);
  }

  /** Executes a read-only activation payload. No state changes occur. */
  async view(request: ViewRequest): Promise<ViewResult> {
    return this.transport.request("gen_view", [request]);
  }
}

export class GenRpcTestClient {
  constructor(private readonly transport: JsonRpcTransport) {}

  /** [Test] Funds an account with a specific amount. */
  async fundAccount(request: FundAccountRequest): Promise<boolean> {
    return this.transport.request("gen_fundAccount", [request]);
  }

  /** [Test] Resets the blockchain state to genesis. */
  async resetState(): Promise<boolean> {
    return this.transport.request("gen_resetState", []);
  }
}
