import {ActivationPayload, ViewPayload} from '@gen/payloads';
import {GenRpcClient} from '@gen/rpc-client';
import type {
  ActivationId,
  ActivationInfo,
  Base64Bytes,
  GetActivationRequest,
  GvmAccount,
  SimulateActivationResponse,
  U64String,
  SubmitActivationRequest,
  ViewRequest,
} from '@gen/rpc-types';
import {
  ChainId,
  DEFAULT_EXTERNAL_ACTIVATION_CHAIN_ID,
  DEFAULT_EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION,
  DEFAULT_EXTERNAL_ACTIVATION_VERSION,
  type EddsaSigner,
  ExternalActivationHeader,
  ExternalActivationVersion,
  GenExternalActivation,
  GenPublicKey,
  GenReadOnlyActivation,
  PayloadEncodingVersion,
  SignableGenExternalActivation,
  base64ToBytes,
  bytesToBase64,
} from '@gen/signer';

import {
  ActivationPollingError,
  isActivationNotFoundError,
  TracePollingError,
  TransportError,
} from './errors.js';
import {
  ActivationOptions,
  type ActivationOptionsInit,
} from './activation-options.js';
import {
  buildCreateAccountPayload,
  buildFaucetTransferPayload,
  faucetSigner,
  type FaucetTransferOptionsInit,
} from './faucet.js';
import {extractActivationOkBytes, findActivationResultEvent} from './result.js';
import {TraceOutcome} from './trace-outcome.js';
import {FetchJsonRpcTransport} from './transport.js';

const DEFAULT_POLL_INTERVAL_MS = 500;
const DEFAULT_MAX_ATTEMPTS = 10;
const ACTIVATION_STATUS_PENDING = 'pending';
const ACTIVATION_STATUS_RUNNING = 'running';

function sleep(ms: number): Promise<void> {
  return new Promise(resolve => {
    setTimeout(resolve, ms);
  });
}

function toBase64Bytes(bytes: Uint8Array): Base64Bytes {
  return bytesToBase64(bytes) as Base64Bytes;
}

function toU64String(value: bigint | number | string): U64String {
  return value.toString() as U64String;
}

function isTerminalStatus(status: string): boolean {
  return (
    status !== ACTIVATION_STATUS_PENDING && status !== ACTIVATION_STATUS_RUNNING
  );
}

async function signActivationWithSigner(
  signer: EddsaSigner,
  signableActivation: SignableGenExternalActivation,
): Promise<GenExternalActivation> {
  if (signer.signActivation !== undefined) {
    return await signer.signActivation(signableActivation);
  }
  return signableActivation.intoSigned(
    await signer.signBytes(signableActivation.signableBuffer()),
  );
}

/** Optional overrides for client-wide activation header defaults and polling behavior. */
export interface GenClientConfigInit {
  readonly version?: number;
  readonly chainId?: number;
  readonly payloadEncodingVersion?: number;
  readonly pollIntervalMs?: number;
  readonly maxAttempts?: number;
}

/**
 * HTTP transport options for constructing a `GenClient` backed by `fetch`.
 */
export interface GenClientHttpOptions extends GenClientConfigInit {
  readonly fetch?: typeof fetch;
  readonly requestTimeoutMs?: number;
  readonly headers?: HeadersInit;
}

/**
 * Shared client configuration for activation header defaults and polling.
 */
export class GenClientConfig {
  private readonly versionValue: number;
  private readonly chainIdValue: number;
  private readonly payloadEncodingVersionValue: number;
  private readonly pollIntervalMsValue: number;
  private readonly maxAttemptsValue: number;

  constructor(init: GenClientConfigInit = {}) {
    this.versionValue = init.version ?? DEFAULT_EXTERNAL_ACTIVATION_VERSION;
    this.chainIdValue = init.chainId ?? DEFAULT_EXTERNAL_ACTIVATION_CHAIN_ID;
    this.payloadEncodingVersionValue =
      init.payloadEncodingVersion ??
      DEFAULT_EXTERNAL_ACTIVATION_PAYLOAD_ENCODING_VERSION;
    this.pollIntervalMsValue = init.pollIntervalMs ?? DEFAULT_POLL_INTERVAL_MS;
    this.maxAttemptsValue = init.maxAttempts ?? DEFAULT_MAX_ATTEMPTS;
  }

  /** External activation version used in wire headers. */
  get version(): number {
    return this.versionValue;
  }

  /** Chain ID included in every activation header. */
  get chainId(): number {
    return this.chainIdValue;
  }

  /** Payload encoding version included in every activation header. */
  get payloadEncodingVersion(): number {
    return this.payloadEncodingVersionValue;
  }

  /** Milliseconds between polling attempts when waiting for an activation trace. */
  get pollIntervalMs(): number {
    return this.pollIntervalMsValue;
  }

  /** Maximum polling attempts before throwing an `ActivationPollingError`. */
  get maxAttempts(): number {
    return this.maxAttemptsValue;
  }

  /**
   * Materializes the external activation header for one submission.
   */
  externalActivationHeader(
    options: ActivationOptions = ActivationOptions.default(),
  ): ExternalActivationHeader {
    return new ExternalActivationHeader(
      new ExternalActivationVersion(this.versionValue),
      new ChainId(this.chainIdValue),
      options.validUntilBlockOrDefault(),
      new PayloadEncodingVersion(this.payloadEncodingVersionValue),
    );
  }
}

/**
 * High-level TypeScript client for Gen JSON-RPC, activation submission, views,
 * simulation, and trace polling.
 */
export class GenClient {
  private readonly configValue: GenClientConfig;

  /** Creates a client wrapping an existing RPC transport with optional config overrides. */
  constructor(
    private readonly rpcClient: GenRpcClient,
    config: GenClientConfig | GenClientConfigInit = new GenClientConfig(),
  ) {
    this.configValue =
      config instanceof GenClientConfig ? config : new GenClientConfig(config);
  }

  /**
   * Creates an HTTP-backed client with the SDK's default JSON-RPC headers.
   */
  static newHttp(url: string, options: GenClientHttpOptions = {}): GenClient {
    return this.newHttpInternal(url, options, true);
  }

  /**
   * Creates an HTTP client without adding the SDK's default JSON-RPC headers.
   */
  static newHttpWithoutDefaultHeaders(
    url: string,
    options: GenClientHttpOptions = {},
  ): GenClient {
    return this.newHttpInternal(url, options, false);
  }

  private static newHttpInternal(
    url: string,
    options: GenClientHttpOptions,
    includeDefaultHeaders: boolean,
  ): GenClient {
    let parsedUrl: URL;
    try {
      parsedUrl = new URL(url);
    } catch (error) {
      throw TransportError.invalidUrl(url, error);
    }

    const {
      fetch: fetchImpl,
      requestTimeoutMs,
      headers,
      ...configInit
    } = options;
    return new GenClient(
      new GenRpcClient(
        new FetchJsonRpcTransport(
          parsedUrl,
          {fetchImpl, requestTimeoutMs, headers},
          includeDefaultHeaders,
        ),
      ),
      new GenClientConfig(configInit),
    );
  }

  /**
   * Returns the underlying generated JSON-RPC client.
   */
  rpc(): GenRpcClient {
    return this.rpcClient;
  }

  /**
   * Returns the resolved client configuration used for headers and polling.
   */
  config(): GenClientConfig {
    return this.configValue;
  }

  private headerFor(options: ActivationOptions): ExternalActivationHeader {
    return this.configValue.externalActivationHeader(options);
  }

  /**
   * Builds an unsigned activation using the client's default header options.
   */
  buildSignableActivation(
    signerPublicKey: GenPublicKey,
    payload: ActivationPayload,
  ): SignableGenExternalActivation {
    return this.buildSignableActivationWithOptions(
      signerPublicKey,
      payload,
      ActivationOptions.default(),
    );
  }

  /**
   * Builds an unsigned activation with explicit per-submission options.
   */
  buildSignableActivationWithOptions(
    signerPublicKey: GenPublicKey,
    payload: ActivationPayload,
    options: ActivationOptions | ActivationOptionsInit,
  ): SignableGenExternalActivation {
    const resolvedOptions =
      options instanceof ActivationOptions
        ? options
        : new ActivationOptions(options);
    return SignableGenExternalActivation.fromPayload(
      payload,
      this.headerFor(resolvedOptions),
      signerPublicKey,
      resolvedOptions.tagOrDefault().asNumber(),
    );
  }

  /**
   * Submits a pre-signed activation and returns its activation ID.
   */
  async submitActivation(
    activation: GenExternalActivation,
  ): Promise<ActivationId> {
    const request: SubmitActivationRequest = {
      payload: toBase64Bytes(activation.toBytes()),
    };
    return this.rpcClient.submitActivation(request);
  }

  /**
   * Signs an activation with the provided signer and submits it.
   */
  async signAndSubmitActivation(
    signer: EddsaSigner,
    payload: ActivationPayload,
  ): Promise<ActivationId> {
    return this.signAndSubmitActivationWithOptions(
      signer,
      payload,
      ActivationOptions.default(),
    );
  }

  /**
   * Waits for the activation trace and resolves the terminal result event.
   */
  async wait(activationId: ActivationId): Promise<TraceOutcome> {
    return this.waitForOutcome(activationId);
  }

  /**
   * Submits a pre-signed activation and waits for the terminal result event.
   */
  async submitActivationAndWait(
    activation: GenExternalActivation,
  ): Promise<TraceOutcome> {
    return this.wait(await this.submitActivation(activation));
  }

  /** Signs, submits, and waits for the terminal result event. */
  async signAndSubmitActivationAndWait(
    signer: EddsaSigner,
    payload: ActivationPayload,
  ): Promise<TraceOutcome> {
    return this.signAndSubmitActivationAndWaitWithOptions(
      signer,
      payload,
      ActivationOptions.default(),
    );
  }

  /**
   * Signs an activation with explicit per-submission options and submits it.
   */
  async signAndSubmitActivationWithOptions(
    signer: EddsaSigner,
    payload: ActivationPayload,
    options: ActivationOptions | ActivationOptionsInit,
  ): Promise<ActivationId> {
    const resolvedOptions =
      options instanceof ActivationOptions
        ? options
        : new ActivationOptions(options);
    const signableActivation = this.buildSignableActivationWithOptions(
      signer.publicKey(),
      payload,
      resolvedOptions,
    );
    return this.submitActivation(
      await signActivationWithSigner(signer, signableActivation),
    );
  }

  /** Signs, submits with explicit per-submission options, and waits for the terminal result event. */
  async signAndSubmitActivationAndWaitWithOptions(
    signer: EddsaSigner,
    payload: ActivationPayload,
    options: ActivationOptions | ActivationOptionsInit,
  ): Promise<TraceOutcome> {
    return this.wait(
      await this.signAndSubmitActivationWithOptions(signer, payload, options),
    );
  }

  /**
   * Submits the built-in account creation flow using the faucet signer.
   */
  async createAccount(account: GvmAccount): Promise<ActivationId> {
    return this.signAndSubmitActivationWithOptions(
      faucetSigner(),
      buildCreateAccountPayload(account),
      ActivationOptions.default(),
    );
  }

  /**
   * Submits the built-in faucet transfer flow using the faucet signer.
   */
  async faucet(
    account: GvmAccount,
    amount: bigint,
    options: FaucetTransferOptionsInit = {},
  ): Promise<ActivationId> {
    return this.signAndSubmitActivationWithOptions(
      faucetSigner(),
      buildFaucetTransferPayload(account, amount, options),
      new ActivationOptions({tag: options.tag}),
    );
  }

  /**
   * Executes a read-only activation and returns the raw response bytes.
   */
  async view(payload: ViewPayload): Promise<Uint8Array> {
    const request: ViewRequest = {
      payload: toBase64Bytes(
        GenReadOnlyActivation.fromPayload(payload).toBytes(),
      ),
    };
    const result = await this.rpcClient.view(request);
    return base64ToBytes(result.bytes);
  }

  /**
   * Simulates an activation without submitting it to the chain.
   */
  async simulateActivation(
    payload: ActivationPayload,
    signerPublicKey: GenPublicKey,
    blockIndex?: bigint | number | string,
  ): Promise<SimulateActivationResponse> {
    return this.simulateActivationWithOptions(
      payload,
      signerPublicKey,
      blockIndex,
      ActivationOptions.default(),
    );
  }

  /**
   * Simulates an activation with explicit per-submission options.
   */
  async simulateActivationWithOptions(
    payload: ActivationPayload,
    signerPublicKey: GenPublicKey,
    blockIndex: bigint | number | string | undefined,
    options: ActivationOptions | ActivationOptionsInit,
  ): Promise<SimulateActivationResponse> {
    const resolvedOptions =
      options instanceof ActivationOptions
        ? options
        : new ActivationOptions(options);
    const signableActivation = this.buildSignableActivationWithOptions(
      signerPublicKey,
      payload,
      resolvedOptions,
    );
    return this.rpcClient.simulateActivation({
      payload: toBase64Bytes(
        signableActivation.toSimulationActivation().toBytes(),
      ),
      block_index:
        blockIndex === undefined ? undefined : toU64String(blockIndex),
    });
  }

  private async getActivation(
    activationId: ActivationId,
  ): Promise<ActivationInfo | null> {
    const request: GetActivationRequest = {
      activation_id: activationId,
    };
    let response: {readonly activation: ActivationInfo} | ActivationInfo | null;

    try {
      response = await this.rpcClient.getActivation(request);
    } catch (error) {
      if (isActivationNotFoundError(error)) {
        return null;
      }
      throw error;
    }

    if (response === null) {
      return null;
    }

    return 'activation' in response ? response.activation : response;
  }

  private async pollUntilTerminal(
    activationId: ActivationId,
  ): Promise<ActivationInfo> {
    if (this.configValue.maxAttempts === 0) {
      throw ActivationPollingError.maxAttemptsZero();
    }

    let sawAnyInfo = false;

    for (
      let attempt = 0;
      attempt < this.configValue.maxAttempts;
      attempt += 1
    ) {
      const info = await this.getActivation(activationId);
      if (info !== null) {
        sawAnyInfo = true;
        if (isTerminalStatus(info.status)) {
          return info;
        }
      }

      if (attempt + 1 < this.configValue.maxAttempts) {
        await sleep(this.configValue.pollIntervalMs);
      }
    }

    if (!sawAnyInfo) {
      throw ActivationPollingError.activationInfoNotAvailable(
        activationId,
        this.configValue.maxAttempts,
      );
    }

    throw ActivationPollingError.activationNotTerminal(
      activationId,
      this.configValue.maxAttempts,
    );
  }

  private async collectAllActivations(
    rootActivationId: ActivationId,
  ): Promise<ActivationInfo[]> {
    const pending: ActivationId[] = [rootActivationId];
    const visited = new Set<ActivationId>();
    const activations: ActivationInfo[] = [];

    while (pending.length > 0) {
      const current = pending.shift() as ActivationId;
      if (visited.has(current)) {
        throw TracePollingError.activationCycleDetected(current);
      }
      visited.add(current);

      const info = await this.pollUntilTerminal(current);
      activations.push(info);
      pending.push(...info.continuations);
    }

    return activations;
  }

  private async waitForOutcome(
    activationId: ActivationId,
  ): Promise<TraceOutcome> {
    const trace = await this.collectAllActivations(activationId);
    const terminals = trace.filter(
      activation =>
        activation.continuations.length === 0 &&
        findActivationResultEvent(activation.events) !== undefined,
    );

    if (terminals.length === 0) {
      throw TracePollingError.noRootActivationResult();
    }

    if (terminals.length > 1) {
      throw TracePollingError.tooManyActivationResults(1, terminals);
    }

    const terminal = terminals[0];
    return new TraceOutcome(
      extractActivationOkBytes(terminal),
      trace,
      terminal,
    );
  }
}
