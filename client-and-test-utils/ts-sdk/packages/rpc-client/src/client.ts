// This file is auto-generated from the OpenRPC spec. Do not edit.
// Regenerate with: yarn generate

import type {JsonRpcTransport} from './transport.js';
import type {
  ActivationId,
  Amount,
  Base64Bytes,
  GetAbiByContractCodeIdRequest,
  GetAbiByContractCodeIdResponse,
  GetAbiByContractIdRequest,
  GetAbiByContractIdResponse,
  GetAccountRequest,
  GetAccountResponse,
  GetActivationRequest,
  GetActivationResponse,
  GetBalanceRequest,
  GetBalancesRequest,
  GetBalancesResponse,
  GetBlockRequest,
  GetBlockResponse,
  GetComponentRequest,
  GetComponentResponse,
  GetContractRequest,
  GetContractResponse,
  GetCurrentBlockIndexRequest,
  GetCurrentBlockIndexResponse,
  GetStorageAtRequest,
  GetTraceRequest,
  GetTraceResponse,
  GetVersionRequest,
  GetVersionResponse,
  SimulateActivationRequest,
  SimulateActivationResponse,
  SubmitActivationRequest,
  ViewRequest,
  ViewResult,
} from '@gen/rpc-types';

export class GenRpcClient {
  constructor(private readonly transport: JsonRpcTransport) {}

  /** Returns contract ABIs by contract code ID. */
  async getAbiByContractCodeId(
    request: GetAbiByContractCodeIdRequest,
  ): Promise<GetAbiByContractCodeIdResponse> {
    return this.transport.request('gen_getAbiByContractCodeId', [request]);
  }

  /** Returns contract ABIs by contract ID. */
  async getAbiByContractId(
    request: GetAbiByContractIdRequest,
  ): Promise<GetAbiByContractIdResponse> {
    return this.transport.request('gen_getAbiByContractId', [request]);
  }

  /** Returns account details by address. */
  async getAccount(request: GetAccountRequest): Promise<GetAccountResponse> {
    return this.transport.request('gen_getAccount', [request]);
  }

  /** Returns activation details by id. Returns JSON-RPC NOT_FOUND if the activation does not exist. */
  async getActivation(
    request: GetActivationRequest,
  ): Promise<GetActivationResponse> {
    return this.transport.request('gen_getActivation', [request]);
  }

  /** Returns the routed fungible balance for an account. */
  async getBalance(request: GetBalanceRequest): Promise<Amount> {
    return this.transport.request('gen_getBalance', [request]);
  }

  /** Returns all configured fungible balances for an account. */
  async getBalances(request: GetBalancesRequest): Promise<GetBalancesResponse> {
    return this.transport.request('gen_getBalances', [request]);
  }

  /** Returns an aggregated closed block for a given block index. */
  async getBlock(request: GetBlockRequest): Promise<GetBlockResponse> {
    return this.transport.request('gen_getBlock', [request]);
  }

  /** Returns component metadata and ABI. */
  async getComponent(
    request: GetComponentRequest,
  ): Promise<GetComponentResponse> {
    return this.transport.request('gen_getComponent', [request]);
  }

  /** Returns contract metadata and ABI. */
  async getContract(request: GetContractRequest): Promise<GetContractResponse> {
    return this.transport.request('gen_getContract', [request]);
  }

  /** Returns the latest finalized block index known to this RPC unit. */
  async getCurrentBlockIndex(
    request: GetCurrentBlockIndexRequest,
  ): Promise<GetCurrentBlockIndexResponse> {
    return this.transport.request('gen_getCurrentBlockIndex', [request]);
  }

  /** Returns the raw storage value for a component at a given key. */
  async getStorageAt(
    request: GetStorageAtRequest,
  ): Promise<Base64Bytes | null> {
    return this.transport.request('gen_getStorageAt', [request]);
  }

  /** Returns trace details by id. */
  async getTrace(request: GetTraceRequest): Promise<GetTraceResponse> {
    return this.transport.request('gen_getTrace', [request]);
  }

  /** Returns the artifact release version and developer-owned RPC protocol version. */
  async getVersion(request: GetVersionRequest): Promise<GetVersionResponse> {
    return this.transport.request('gen_getVersion', [request]);
  }

  /** Simulates an activation without submitting it to the network.  The activation is executed locally and all continuations are followed BFS-style. State queries are resolved against the specified block height (if provided). */
  async simulateActivation(
    request: SimulateActivationRequest,
  ): Promise<SimulateActivationResponse> {
    return this.transport.request('gen_simulateActivation', [request]);
  }

  /** Sends a signed activation to the network. */
  async submitActivation(
    request: SubmitActivationRequest,
  ): Promise<ActivationId> {
    return this.transport.request('gen_submitActivation', [request]);
  }

  /** Executes a read-only activation payload. No state changes occur. */
  async view(request: ViewRequest): Promise<ViewResult> {
    return this.transport.request('gen_view', [request]);
  }
}

export class GenRpcTestClient {
  constructor(private readonly transport: JsonRpcTransport) {}
}
