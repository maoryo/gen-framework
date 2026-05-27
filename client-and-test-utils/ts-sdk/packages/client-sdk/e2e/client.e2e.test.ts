import assert from 'node:assert/strict';
import {after, test} from 'node:test';

import type {
  Abi,
  ComponentOwner,
  GetComponentResponse,
  U64String,
} from '@gen/rpc-types';

import {genesisFungibleTokenHolderComponentId} from '../src/index.js';

import {
  buildSimulationPayload,
  debugOutcomeBytes,
  getE2eSuite,
  getSubmittedMint,
  getTestContext,
  pollBlock,
  type RpcComponentIdShape,
  shutdownE2eSuite,
  viewHolderBalance,
  zeroStorageKey,
} from './helpers.js';

interface RpcGetComponentResponse extends Omit<
  GetComponentResponse,
  'component_id' | 'abi' | 'owner'
> {
  readonly component_id: RpcComponentIdShape;
  readonly abi: Abi;
  readonly owner: ComponentOwner;
}

interface RpcClientWithStructuredComponent {
  getComponent(request: {
    readonly component_id: RpcComponentIdShape;
  }): Promise<RpcGetComponentResponse>;
}

interface RpcClosedBlockShape {
  readonly block_index: U64String;
  readonly order_events: readonly unknown[];
}

after(async () => {
  await shutdownE2eSuite();
});

void test('submitActivation + wait + view validate a real mint on-chain', async () => {
  const suite = await getE2eSuite();
  const balanceBeforeMint = await viewHolderBalance(
    suite.client,
    suite.holderComponentId,
    suite.holderAccount,
  );
  assert.equal(balanceBeforeMint, 0n, 'holder should start with zero balance');

  const submitted = await getSubmittedMint();

  assert.equal(
    submitted.activationId,
    submitted.expectedActivationId,
    'returned activation id should match the canonical signable activation id',
  );
  assert.equal(
    debugOutcomeBytes(submitted.outcome),
    '',
    'mint should return Borsh unit bytes',
  );
  assert.ok(
    submitted.outcome.trace.length > 0,
    'wait should return a non-empty trace',
  );

  const balanceAfterMint = await viewHolderBalance(
    suite.client,
    suite.holderComponentId,
    suite.holderAccount,
  );
  assert.equal(
    balanceAfterMint,
    submitted.mintAmount,
    'holder balance should reflect the submitted mint',
  );
});

void test('simulateActivation runs against an isolated holder without mutating chain state', async () => {
  const suite = await getE2eSuite();
  const simulationAmount = 100n * 10n ** suite.decimals;
  const payload = buildSimulationPayload(suite, simulationAmount);

  const balanceBeforeSimulation = await viewHolderBalance(
    suite.client,
    suite.simulationHolderComponentId,
    suite.simulationAccount,
  );
  assert.equal(
    balanceBeforeSimulation,
    0n,
    'simulation holder should start with zero balance',
  );

  const simulation = await suite.client.simulateActivation(
    payload,
    suite.deployerSigner.publicKey(),
    suite.bootstrapBlockIndex,
  );

  assert.ok(
    simulation.activation_results.length > 0,
    'simulation should return at least one activation result',
  );
  assert.equal(
    simulation.activation_results[0].entity_id,
    suite.deployerSigner.entityId(),
    'simulated root activation should be attributed to the deployer entity',
  );

  const balanceAfterSimulation = await viewHolderBalance(
    suite.client,
    suite.simulationHolderComponentId,
    suite.simulationAccount,
  );
  assert.equal(
    balanceAfterSimulation,
    0n,
    'simulation must not commit state changes',
  );
});

void test('rpc getActivation exposes the submitted activation', async () => {
  const suite = await getE2eSuite();
  const submitted = await getSubmittedMint();

  const activationResponse = await suite.client.rpc().getActivation({
    activation_id: submitted.activationId,
  });
  assert.ok(
    activationResponse,
    'submitted activation should be queryable via getActivation',
  );
  const activationInfo =
    'activation' in activationResponse
      ? activationResponse.activation
      : activationResponse;
  assert.equal(activationInfo.status, submitted.activationInfo.status);
  assert.equal(activationInfo.to, submitted.activationInfo.to);
  assert.equal(activationInfo.end_block, submitted.activationInfo.end_block);
});

void test('rpc block queries return sane finalized blockchain data', async () => {
  const suite = await getE2eSuite();
  const submitted = await getSubmittedMint();
  const endBlock = BigInt(submitted.activationInfo.end_block);

  const closedBlock = (await pollBlock(
    suite.client,
    endBlock,
  )) as RpcClosedBlockShape;
  assert.equal(
    closedBlock.block_index,
    submitted.activationInfo.end_block,
    'getBlock should return the requested block index',
  );
  assert.ok(
    closedBlock.order_events.length > 0,
    'finalized block should contain at least one order event',
  );

  const currentBlock = await suite.client.rpc().getCurrentBlockIndex({});
  assert.ok(
    BigInt(currentBlock.block_index) >= endBlock,
    'current block index should be at or beyond the mint block',
  );
});

void test('contract query apis return ABI, contract, and storage data', async () => {
  const suite = await getE2eSuite();
  const structuredRpc =
    suite.client.rpc() as unknown as RpcClientWithStructuredComponent;

  const component = await structuredRpc.getComponent({
    component_id: suite.holderRpcComponentId,
  });
  const resolvedComponentId = component.component_id;
  assert.equal(
    resolvedComponentId.component_entity_id,
    suite.holderRpcComponentId.component_entity_id,
    'getComponent should resolve the requested holder component entity',
  );
  assert.equal(
    resolvedComponentId.header.contract.toLowerCase(),
    suite.contractRpcId.toLowerCase(),
    'getComponent should resolve to the deployed contract',
  );
  assert.ok('V1' in component.abi, 'component ABI should include a V1 payload');
  assert.ok(
    component.abi.V1.methods.length > 0,
    'component ABI should contain entry points',
  );

  const contract = await suite.client.rpc().getContract({
    contract: suite.contractRpcId,
  });
  assert.equal(
    contract.details.contract_code_id.toLowerCase(),
    suite.contractCodeRpcId.toLowerCase(),
    'getContract should report the deployed contract code id',
  );
  assert.ok(contract.abis.length > 0, 'contract should expose ABIs');

  const abiByContractId = await suite.client.rpc().getAbiByContractId({
    contract: suite.contractRpcId,
  });
  assert.ok(
    abiByContractId.abis.length > 0,
    'contract id lookup should return ABIs',
  );

  const abiByContractCodeId = await suite.client.rpc().getAbiByContractCodeId({
    contract_code_id: suite.contractCodeRpcId,
  });
  assert.ok(
    abiByContractCodeId.abis.length > 0,
    'contract code lookup should return ABIs',
  );
  assert.equal(
    abiByContractCodeId.abis.length,
    contract.abis.length,
    'ABI lookups by contract and contract code should agree on ABI count',
  );

  const storage = await suite.client.rpc().getStorageAt({
    component_id: suite.holderStorageComponentId,
    key: zeroStorageKey(),
  });
  assert.notEqual(
    storage,
    undefined,
    'getStorageAt should resolve successfully',
  );
});

void test('entity and lightweight client apis return expected runtime metadata', async () => {
  const suite = await getE2eSuite();
  const rpcClient = suite.client.rpc();

  assert.equal(
    rpcClient,
    suite.client.rpc(),
    'rpc() should expose the underlying rpc client',
  );
  assert.equal(
    suite.client.config().chainId,
    1,
    'default chain id should be 1',
  );
  assert.equal(
    suite.client.config().externalActivationHeader().chainId().asNumber(),
    1,
    'external activation header should reflect the configured chain id',
  );

  const account = await rpcClient.getAccount({
    account: suite.holderAccount,
  });
  assert.ok(
    account.components.length > 0,
    'holder account should expose at least one installed component',
  );

  const currentBlock = await rpcClient.getCurrentBlockIndex({});
  assert.ok(
    BigInt(currentBlock.block_index) > 0n,
    'current block index should be greater than zero after suite bootstrap',
  );
});

void test('createAccount and faucet convenience methods work against the real validator', async () => {
  const suite = await getE2eSuite();
  const testContext = await getTestContext();
  const recipient = testContext.createSigner({privateKeyHex: '55'.repeat(32)});
  const recipientEntityId = recipient.entityId;
  const recipientAccount = recipient.account;
  const recipientHolderComponentId =
    genesisFungibleTokenHolderComponentId(recipientEntityId);
  const faucetAmount = 77n * 10n ** suite.decimals;

  await testContext.createAccountAndWait(recipientAccount);

  const createdAccount = await suite.client.rpc().getAccount({
    account: recipientAccount,
  });
  assert.ok(
    createdAccount.components.length > 0,
    'createAccount should create an addressable account on-chain',
  );

  await testContext.faucetAndWait(recipientAccount, faucetAmount, {
    withConfirmation: true,
    tag: 7,
  });

  const fundedBalance = await viewHolderBalance(
    suite.client,
    recipientHolderComponentId,
    recipientAccount,
  );
  assert.equal(
    fundedBalance,
    faucetAmount,
    'faucet should fund the recipient holder balance',
  );
});
