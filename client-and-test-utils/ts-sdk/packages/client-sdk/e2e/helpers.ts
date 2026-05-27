import assert from 'node:assert/strict';
import {spawn} from 'node:child_process';
import {randomBytes} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {resolve} from 'node:path';
import {setTimeout as delay} from 'node:timers/promises';
import {fileURLToPath} from 'node:url';

import {ActivationPayload, ViewPayload} from '@gen/payloads';
import type {
  ActivationId,
  ActivationInfo,
  ComponentId,
  EntityId,
  GvmAccount,
  GvmContract,
  GvmContractCodeId,
  GvmComponentId,
  GetBlockResponse,
  H256,
  U64String,
} from '@gen/rpc-types';
import {
  FungibleTokenDeployParams as FungibleTokenDeployParamsSchema,
  MintArgs,
} from '@gen/schemas';
import {
  GenSigner,
  bytesToHex,
  bytesToPrefixedHex,
  decodeBech32m,
} from '@gen/signer';
import {componentIdData} from '@gen/payloads';

import {
  accountFromEntityId,
  buildDeployPayload,
  buildInstallPayload,
  GenClient,
  type TraceOutcome,
} from '../src/index.js';
import {pushPayloadFromManifest} from '../src/node.js';
import {isActivationNotFoundError} from '../src/errors.js';

// TODO(GVM-1307): Replace manual payload construction with generated typed client
const VALIDATOR_URL = 'http://127.0.0.1:30001';
const REPO_ROOT = resolve(
  fileURLToPath(new URL('../../../../../../..', import.meta.url)),
);
const METACOMPUTER_ROOT = resolve(REPO_ROOT, 'metacomputer');
const FUNGIBLE_TOKEN_MANIFEST_PATH = resolve(
  fileURLToPath(
    new URL(
      '../../../../../contract-libs/genesis-framework/fungible-token/artifacts/fungible_token_modules.json',
      import.meta.url,
    ),
  ),
);
const DEFAULT_POLL_ATTEMPTS = 40;
const DEFAULT_POLL_DELAY_MS = 250;
const GET_BLOCK_MISSING_INDEX_ERROR = 'missing block_index';
const ZERO_H256 =
  '0x0000000000000000000000000000000000000000000000000000000000000000' as H256;

interface ContractManifest {
  readonly modules: Array<{
    readonly name: string;
    readonly component_type_index: number;
  }>;
}

export interface RpcComponentCodeId {
  readonly contract_code_id: string;
  readonly component_type_index: number;
}

export interface RpcComponentHeader {
  readonly version: number;
  readonly index: number;
  readonly contract: string;
  readonly component_code_id: RpcComponentCodeId;
}

export interface RpcComponentIdShape {
  readonly component_entity_id: string;
  readonly header: RpcComponentHeader;
}

export interface TsSdkTestAccount {
  readonly signer: GenSigner;
  readonly entityId: EntityId;
  readonly account: GvmAccount;
}

export interface TsSdkTestContext {
  readonly client: GenClient;
  readonly rpcUrl: string;
  createSigner(init?: {readonly privateKeyHex?: string}): TsSdkTestAccount;
  createAccounts(accounts: readonly GvmAccount[]): Promise<void>;
  createAccount(account: GvmAccount): Promise<ActivationId>;
  createAccountAndWait(account: GvmAccount): Promise<void>;
  faucet(
    account: GvmAccount,
    amount: bigint,
    init?: {readonly withConfirmation?: boolean; readonly tag?: number},
  ): Promise<ActivationId>;
  faucetAndWait(
    account: GvmAccount,
    amount: bigint,
    init?: {readonly withConfirmation?: boolean; readonly tag?: number},
  ): Promise<TraceOutcome>;
}

export interface E2eSuite {
  readonly testContext: TsSdkTestContext;
  readonly client: GenClient;
  readonly contract: GvmContract;
  readonly contractCodeId: GvmContractCodeId;
  readonly contractRpcId: GvmContract;
  readonly contractCodeRpcId: GvmContractCodeId;
  readonly issuerComponentId: GvmComponentId;
  readonly holderComponentId: GvmComponentId;
  readonly simulationHolderComponentId: GvmComponentId;
  readonly holderRpcComponentId: RpcComponentIdShape;
  readonly holderStorageComponentId: ComponentId;
  readonly holderAccount: GvmAccount;
  readonly holderEntityId: EntityId;
  readonly simulationAccount: GvmAccount;
  readonly simulationHolderEntityId: EntityId;
  readonly deployerSigner: GenSigner;
  readonly holderSigner: GenSigner;
  readonly simulationSigner: GenSigner;
  readonly decimals: bigint;
  readonly bootstrapBlockIndex: bigint;
}

export interface SubmittedMint {
  readonly activationId: ActivationId;
  readonly activationInfo: ActivationInfo;
  readonly expectedActivationId: ActivationId;
  readonly mintAmount: bigint;
  readonly outcome: TraceOutcome;
}

let suitePromise: Promise<E2eSuite> | undefined;
let mintedPromise: Promise<SubmittedMint> | undefined;
let testContextPromise: Promise<TsSdkTestContext> | undefined;
let validatorProcess: ReturnType<typeof spawn> | undefined;
let validatorStdout = '';
let validatorStderr = '';

interface LocalTestSigner {
  readonly signer: GenSigner;
}

interface FungibleTokenDeployParams {
  readonly name: string;
  readonly symbol: string;
  readonly decimals: number;
  readonly iconUri?: string;
  readonly websiteUri?: string;
  readonly maxSupply?: bigint;
}

function amountToSubunits(tokens: bigint, decimals: bigint): bigint {
  return tokens * 10n ** decimals;
}

function decodeRootBech32mToHex(value: string): string {
  return bytesToPrefixedHex(decodeBech32m(value));
}

function readLeU32(bytes: Uint8Array): number {
  return new DataView(bytes.buffer, bytes.byteOffset, 4).getUint32(0, true);
}

function parseGvmComponentIdForRpc(componentId: GvmComponentId): {
  readonly componentId: RpcComponentIdShape;
  readonly storageComponentId: ComponentId;
} {
  const rawComponentId = componentId as unknown as string;
  const parts = rawComponentId.split(',');
  assert.equal(
    parts.length,
    4,
    'GVM component id must contain four bech32m parts',
  );

  const entityAndIndexBytes = decodeBech32m(parts[0]);
  assert.equal(
    entityAndIndexBytes.length,
    36,
    'first GVM component id part must decode to 36 bytes',
  );
  const entityBytes = entityAndIndexBytes.subarray(0, 32);
  const headerIndex = readLeU32(entityAndIndexBytes.subarray(32, 36));
  const contractHex = decodeRootBech32mToHex(parts[1]);
  const contractCodeIdHex = decodeRootBech32mToHex(parts[2]);
  const componentTypeIndexBytes = decodeBech32m(parts[3]);
  assert.equal(
    componentTypeIndexBytes.length,
    4,
    'component type index part must decode to 4 bytes',
  );
  const componentTypeIndex = readLeU32(componentTypeIndexBytes);

  const storageBytes = new Uint8Array(37);
  storageBytes.set(entityBytes, 0);
  new DataView(storageBytes.buffer).setUint32(32, headerIndex, true);
  storageBytes[36] = 3;

  return {
    componentId: {
      component_entity_id: bytesToPrefixedHex(entityBytes),
      header: {
        version: 0,
        index: headerIndex,
        contract: contractHex,
        component_code_id: {
          contract_code_id: contractCodeIdHex,
          component_type_index: componentTypeIndex,
        },
      },
    },
    storageComponentId: bytesToPrefixedHex(storageBytes) as ComponentId,
  };
}

function encodeMintArgs(
  destinationComponentId: GvmComponentId,
  amount: bigint,
): Uint8Array {
  return MintArgs.serialize({
    recipientHolder: componentIdData(destinationComponentId),
    amount,
  });
}

function encodeFungibleTokenDeployParams(
  params: FungibleTokenDeployParams,
): Uint8Array {
  return FungibleTokenDeployParamsSchema.serialize({
    name: params.name,
    symbol: params.symbol,
    decimals: params.decimals,
    iconUri: params.iconUri ?? null,
    websiteUri: params.websiteUri ?? null,
    maxSupply: params.maxSupply ?? null,
    issuerComponentId: null,
  });
}

export function decodeU128(bytes: Uint8Array): bigint {
  assert.equal(bytes.length, 16, 'u128 Borsh payload must be 16 bytes');
  let value = 0n;
  for (let index = 0; index < 16; index += 1) {
    value |= BigInt(bytes[index]) << (8n * BigInt(index));
  }
  return value;
}

function tail(text: string, maxChars = 4000): string {
  return text.length <= maxChars ? text : text.slice(-maxChars);
}

function componentTypeIndex(manifest: ContractManifest, name: string): number {
  const module = manifest.modules.find(entry => entry.name === name);
  assert.ok(module, `component ${name} must exist in manifest`);
  return module.component_type_index;
}

async function waitForValidatorReady(
  child: ReturnType<typeof spawn>,
  getSpawnError: () => Error | undefined,
): Promise<void> {
  for (let attempt = 0; attempt < 60; attempt += 1) {
    const spawnError = getSpawnError();
    if (spawnError !== undefined) {
      throw new Error(
        `failed to start validator: ${spawnError.message}\nstdout:\n${tail(validatorStdout)}\nstderr:\n${tail(validatorStderr)}`,
        {cause: spawnError},
      );
    }

    if (child.exitCode !== null) {
      throw new Error(
        `validator exited early with code ${child.exitCode}\nstdout:\n${tail(validatorStdout)}\nstderr:\n${tail(validatorStderr)}`,
      );
    }

    try {
      await fetch(VALIDATOR_URL);
      await delay(100);
      if (child.exitCode !== null) {
        throw new Error(
          `spawned validator exited while endpoint became ready: ${String(child.exitCode)}`,
        );
      }
      return;
    } catch {
      await delay(1000);
    }
  }

  throw new Error('validator did not become ready within 60 seconds');
}

async function readCurrentBlockIndex(client: GenClient): Promise<bigint> {
  const response = await client.rpc().getCurrentBlockIndex({});
  return BigInt(response.block_index);
}

async function pollCurrentBlockIndex(client: GenClient): Promise<bigint> {
  for (let attempt = 0; attempt < DEFAULT_POLL_ATTEMPTS; attempt += 1) {
    const index = await readCurrentBlockIndex(client);
    if (index > 0n) {
      return index;
    }

    if (attempt + 1 < DEFAULT_POLL_ATTEMPTS) {
      await delay(DEFAULT_POLL_DELAY_MS);
    }
  }

  throw new Error('current block index did not advance above zero');
}

function createLocalTestSigner(): LocalTestSigner {
  const privateKeyBytes = randomBytes(32);
  return {
    signer: GenSigner.fromPrivateKeyBytes(privateKeyBytes),
  };
}

async function createAccountAndWait(
  client: GenClient,
  account: GvmAccount,
): Promise<void> {
  await client.wait(await client.createAccount(account));
}

function createSignerAccount(
  init: {readonly privateKeyHex?: string} = {},
): TsSdkTestAccount {
  const signer =
    init.privateKeyHex === undefined
      ? createLocalTestSigner().signer
      : GenSigner.fromPrivateKeyHex(init.privateKeyHex);
  const entityId = signer.entityId() as EntityId;
  return {
    signer,
    entityId,
    account: accountFromEntityId(entityId),
  };
}

export async function getTestContext(): Promise<TsSdkTestContext> {
  if (testContextPromise === undefined) {
    testContextPromise = createTestContext();
  }

  return testContextPromise;
}

async function createTestContext(): Promise<TsSdkTestContext> {
  const cliPath = process.env.GEN_CLI_PATH;
  assert.ok(cliPath, 'GEN_CLI_PATH must be set for TS SDK e2e tests');

  validatorStdout = '';
  validatorStderr = '';
  validatorProcess = spawn(
    cliPath,
    ['service', 'validator', 'local', '--embedded-config'],
    {
      cwd: METACOMPUTER_ROOT,
      stdio: ['ignore', 'pipe', 'pipe'],
    },
  );
  let validatorSpawnError: Error | undefined;
  const onValidatorError = (error: Error) => {
    validatorSpawnError = error;
  };
  validatorProcess.once('error', onValidatorError);
  validatorProcess.stdout?.setEncoding('utf8');
  validatorProcess.stderr?.setEncoding('utf8');
  validatorProcess.stdout?.on('data', chunk => {
    validatorStdout += chunk;
  });
  validatorProcess.stderr?.on('data', chunk => {
    validatorStderr += chunk;
  });

  try {
    await waitForValidatorReady(validatorProcess, () => validatorSpawnError);
  } finally {
    validatorProcess.off('error', onValidatorError);
  }

  const client = GenClient.newHttp(VALIDATOR_URL, {
    pollIntervalMs: 250,
    maxAttempts: 80,
  });

  return {
    client,
    rpcUrl: VALIDATOR_URL,
    createSigner(init = {}) {
      return createSignerAccount(init);
    },
    async createAccounts(accounts) {
      for (const account of accounts) {
        await createAccountAndWait(client, account);
      }
    },
    createAccount(account) {
      return client.createAccount(account);
    },
    createAccountAndWait(account) {
      return createAccountAndWait(client, account);
    },
    faucet(account, amount, init = {}) {
      return client.faucet(account, amount, init);
    },
    async faucetAndWait(account, amount, init = {}) {
      return client.wait(await client.faucet(account, amount, init));
    },
  };
}

export async function getE2eSuite(): Promise<E2eSuite> {
  if (suitePromise === undefined) {
    suitePromise = createE2eSuite();
  }

  return suitePromise;
}

async function createE2eSuite(): Promise<E2eSuite> {
  try {
    const manifest = JSON.parse(
      readFileSync(FUNGIBLE_TOKEN_MANIFEST_PATH, 'utf8'),
    ) as ContractManifest;
    const issuerIndex = componentTypeIndex(manifest, 'issuer');
    const holderIndex = componentTypeIndex(manifest, 'holder');

    const testContext = await getTestContext();
    const client = testContext.client;
    const deployer = testContext.createSigner();
    const holder = testContext.createSigner();
    const simulation = testContext.createSigner();

    await testContext.createAccounts([
      deployer.account,
      holder.account,
      simulation.account,
    ]);

    const pushResult = await (
      await pushPayloadFromManifest(
        FUNGIBLE_TOKEN_MANIFEST_PATH,
        deployer.entityId,
      )
    ).execute(client, deployer.signer);

    const deployParams = encodeFungibleTokenDeployParams({
      name: 'Gen Token',
      symbol: 'GEN',
      decimals: 9,
      iconUri: 'https://gen.com/icon.png',
      websiteUri: 'https://gen.com',
      maxSupply: 1_000_000_000_000_000_000n,
    });
    const deployResult = await buildDeployPayload(
      deployer.account,
      pushResult.contractCodeId,
      deployParams,
    ).execute(client, deployer.signer);

    const emptyInstallArgs = new Uint8Array();
    const issuerInstall = await buildInstallPayload(
      deployer.account,
      deployResult.root,
      issuerIndex,
      emptyInstallArgs,
    ).execute(client, deployer.signer);
    const holderInstall = await buildInstallPayload(
      holder.account,
      deployResult.root,
      holderIndex,
      emptyInstallArgs,
    ).execute(client, holder.signer);
    const simulationHolderInstall = await buildInstallPayload(
      simulation.account,
      deployResult.root,
      holderIndex,
      emptyInstallArgs,
    ).execute(client, simulation.signer);
    const parsedHolderComponent = parseGvmComponentIdForRpc(
      holderInstall.componentId,
    );

    const bootstrapBlockIndex = await pollCurrentBlockIndex(client);

    return {
      testContext,
      client,
      contract: deployResult.root,
      contractCodeId: pushResult.contractCodeId,
      contractRpcId: decodeRootBech32mToHex(deployResult.root) as GvmContract,
      contractCodeRpcId: decodeRootBech32mToHex(
        pushResult.contractCodeId,
      ) as GvmContractCodeId,
      issuerComponentId: issuerInstall.componentId,
      holderComponentId: holderInstall.componentId,
      simulationHolderComponentId: simulationHolderInstall.componentId,
      holderRpcComponentId: parsedHolderComponent.componentId,
      holderStorageComponentId: parsedHolderComponent.storageComponentId,
      holderAccount: holder.account,
      holderEntityId: holder.entityId,
      simulationAccount: simulation.account,
      simulationHolderEntityId: simulation.entityId,
      deployerSigner: deployer.signer,
      holderSigner: holder.signer,
      simulationSigner: simulation.signer,
      decimals: 9n,
      bootstrapBlockIndex,
    };
  } catch (error) {
    await shutdownE2eSuite();
    throw error;
  }
}

export async function getSubmittedMint(): Promise<SubmittedMint> {
  if (mintedPromise === undefined) {
    mintedPromise = submitMintOnce();
  }

  return mintedPromise;
}

async function submitMintOnce(): Promise<SubmittedMint> {
  const suite = await getE2eSuite();
  const mintAmount = amountToSubunits(500n, suite.decimals);
  const payload = new ActivationPayload({
    componentId: suite.issuerComponentId as unknown as string,
    function: 'mint',
    argsBytes: encodeMintArgs(suite.holderComponentId, mintAmount),
  });
  const signable = suite.client.buildSignableActivation(
    suite.deployerSigner.publicKey(),
    payload,
  );
  const activationId = await suite.client.submitActivation(
    suite.deployerSigner.sign(signable),
  );
  const outcome = await suite.client.wait(activationId);
  const activationInfo = await pollActivationInfo(suite.client, activationId);

  return {
    activationId,
    activationInfo,
    expectedActivationId: signable.activationId() as ActivationId,
    mintAmount,
    outcome,
  };
}

export async function viewHolderBalance(
  client: GenClient,
  componentId: GvmComponentId,
  senderAccount: GvmAccount,
): Promise<bigint> {
  const balanceBytes = await client.view(
    new ViewPayload({
      componentId: componentId as unknown as string,
      function: 'balance',
      senderAccount,
    }),
  );
  return decodeU128(balanceBytes);
}

export function buildSimulationPayload(
  suite: E2eSuite,
  amount: bigint,
): ActivationPayload {
  return new ActivationPayload({
    componentId: suite.issuerComponentId as unknown as string,
    function: 'mint',
    argsBytes: encodeMintArgs(suite.simulationHolderComponentId, amount),
  });
}

export async function pollActivationInfo(
  client: GenClient,
  activationId: ActivationId,
): Promise<ActivationInfo> {
  for (let attempt = 0; attempt < DEFAULT_POLL_ATTEMPTS; attempt += 1) {
    try {
      const response = await client
        .rpc()
        .getActivation({activation_id: activationId});
      if (response !== null) {
        return 'activation' in response ? response.activation : response;
      }
    } catch (error) {
      if (!isActivationNotFoundError(error)) {
        throw error;
      }
    }

    if (attempt + 1 < DEFAULT_POLL_ATTEMPTS) {
      await delay(DEFAULT_POLL_DELAY_MS);
    }
  }

  throw new Error(`activation ${activationId} did not become visible`);
}

export async function pollBlock(
  client: GenClient,
  blockIndex: bigint,
): Promise<GetBlockResponse> {
  for (let attempt = 0; attempt < DEFAULT_POLL_ATTEMPTS; attempt += 1) {
    try {
      return await client.rpc().getBlock({
        block_index: blockIndex.toString() as U64String,
      });
    } catch (error) {
      const message = String(error);
      if (
        message.includes(GET_BLOCK_MISSING_INDEX_ERROR) &&
        attempt + 1 < DEFAULT_POLL_ATTEMPTS
      ) {
        await delay(DEFAULT_POLL_DELAY_MS);
        continue;
      }

      throw error;
    }
  }

  throw new Error(`block ${blockIndex} did not become available`);
}

export function zeroStorageKey(): H256 {
  return ZERO_H256;
}

export async function shutdownE2eSuite(): Promise<void> {
  mintedPromise = undefined;
  suitePromise = undefined;
  testContextPromise = undefined;

  if (validatorProcess === undefined) {
    return;
  }

  const processToStop = validatorProcess;
  validatorProcess = undefined;

  if (processToStop.exitCode !== null) {
    return;
  }

  processToStop.kill('SIGTERM');

  for (let attempt = 0; attempt < 20; attempt += 1) {
    if (processToStop.exitCode !== null) {
      return;
    }
    await delay(100);
  }

  processToStop.kill('SIGKILL');
}

export function debugOutcomeBytes(outcome: TraceOutcome): string {
  return bytesToHex(outcome.resultBytes);
}
