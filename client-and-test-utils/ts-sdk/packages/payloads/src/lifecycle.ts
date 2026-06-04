import {ActivationPayload, ViewPayload} from './payload.js';
import {DeployArgs, InstallArgs} from '@gen/schemas';
import {
  cloneBytes,
  concatBytes,
  hexToBytes,
  serialize,
} from '@gen/wire-internal';

import {PayloadValidationError} from './errors.js';
import {CONTRACT_VERSION_LATEST} from './generated-constants.js';
import type {
  ActivationId,
  EntityId,
  GvmAccount,
  GvmComponentCodeId,
  GvmComponentId,
  GvmContract,
  GvmContractCodeId,
} from '@gen/rpc-types';
import {RiscvCodeArtifact} from './artifacts.js';
import {
  accountComponentIdForEntity,
  componentIdFromNewComponentEntityId,
  decodeGvmComponentCodeIds,
  decodeNewComponent,
  entityIdFromAccount,
  formatGvmContract,
  type DefaultGvmOrigin,
  type ParsedNewComponent,
  defaultGvmOriginData,
  parseGvmComponentCodeId,
  parseGvmContract,
  parseGvmContractCodeId,
  readSerializedComponentId,
} from './gvm.js';

const ACCOUNT_PUSH_FUNC = 'push';
const ACCOUNT_DEPLOY_FUNC = 'deploy';
const ACCOUNT_INSTALL_FUNC = 'install';
export interface ActivationExecutionOutcome {
  readonly resultBytes: Uint8Array;
}

export interface ActivationRuntime<
  Signer = unknown,
  Outcome extends ActivationExecutionOutcome = ActivationExecutionOutcome,
> {
  signAndSubmitActivation(
    signer: Signer,
    payload: ActivationPayload,
  ): Promise<ActivationId>;
  signAndSubmitActivationAndWait(
    signer: Signer,
    payload: ActivationPayload,
  ): Promise<Outcome>;
}

export interface DecodedPushResult {
  readonly contractCodeId: GvmContractCodeId;
  readonly componentCodeIds: readonly GvmComponentCodeId[];
}

export interface DecodedDeployResult {
  readonly root: GvmContract;
  readonly componentId: GvmComponentId;
  readonly newComponent: ParsedNewComponent;
}

export interface DecodedInstallResult {
  readonly componentId: GvmComponentId;
  readonly newComponent: ParsedNewComponent;
}

function buildAccountActivationPayload(
  entityId: EntityId,
  func: string,
  argsBytes: Uint8Array,
): ActivationPayload {
  return buildActivationPayload(
    accountComponentIdForEntity(entityId),
    func,
    argsBytes,
  );
}

function ensureNonEmptyArtifacts(
  artifacts: readonly RiscvCodeArtifact[],
): void {
  if (artifacts.length === 0) {
    throw new PayloadValidationError(
      'push requires at least one code artifact',
    );
  }
}

function encodeCodeArtifacts(
  artifacts: readonly RiscvCodeArtifact[],
): Uint8Array {
  ensureNonEmptyArtifacts(artifacts);
  return concatBytes(
    serialize('u32', artifacts.length),
    ...artifacts.map(artifact => artifact.toBytes()),
  );
}

function decodeExpectedPushResult(
  resultBytes: Uint8Array,
  pusherEntityId: EntityId,
  expectedArtifacts: number,
): DecodedPushResult {
  const componentCodeIds = decodeGvmComponentCodeIds(resultBytes);
  if (componentCodeIds.length === 0) {
    throw new PayloadValidationError('push returned no component code ids');
  }
  if (componentCodeIds.length !== expectedArtifacts) {
    throw new PayloadValidationError(
      `wrong number of code ids returned: expected ${expectedArtifacts}, got ${componentCodeIds.length}`,
    );
  }

  const {contractCodeId} = parseGvmComponentCodeId(componentCodeIds[0]);
  const parsedContractCodeId = parseGvmContractCodeId(contractCodeId);
  if (parsedContractCodeId.pusherEntityId !== pusherEntityId) {
    throw new PayloadValidationError(
      `push returned contract code id for ${parsedContractCodeId.pusherEntityId}, expected ${pusherEntityId}`,
    );
  }
  return {
    contractCodeId,
    componentCodeIds,
  };
}

function encodeDeployArgs(
  contractCodeId: GvmContractCodeId,
  deployInputBytes: Uint8Array,
  origin?: DefaultGvmOrigin,
): Uint8Array {
  const parsed = parseGvmContractCodeId(contractCodeId);
  return DeployArgs.serialize({
    contractCodeId: {
      entityId: hexToBytes(parsed.pusherEntityId),
      index: parsed.pushIndex,
    },
    origin: origin ? defaultGvmOriginData(origin) : null,
    deployInput: deployInputBytes,
    contractVersion: CONTRACT_VERSION_LATEST,
  });
}

function encodeInstallArgs(
  root: GvmContract,
  componentTypeIndex: number,
  installInputBytes: Uint8Array,
  origin?: DefaultGvmOrigin,
): Uint8Array {
  const parsed = parseGvmContract(root);
  return InstallArgs.serialize({
    root: {
      entityId: hexToBytes(parsed.deployerEntityId),
      index: parsed.componentIndex,
    },
    componentTypeIndex,
    origin: origin ? defaultGvmOriginData(origin) : null,
    installInput: installInputBytes,
  });
}

export function buildActivationPayload(
  componentId: GvmComponentId,
  func: string,
  argsBytes: Uint8Array,
): ActivationPayload {
  const rawComponentId = componentId as unknown as string;
  return new ActivationPayload({
    componentId: rawComponentId,
    function: func,
    argsBytes,
  });
}

export function buildViewPayload(
  componentId: GvmComponentId,
  func: string,
  argsBytes: Uint8Array,
  senderAccount: GvmAccount,
): ViewPayload {
  const rawComponentId = componentId as unknown as string;
  return new ViewPayload({
    componentId: rawComponentId,
    function: func,
    argsBytes,
    senderAccount,
  });
}

export class PushPayload {
  private constructor(
    private readonly activationValue: ActivationPayload,
    private readonly pusherEntityIdValue: EntityId,
    private readonly expectedArtifactsValue: number,
  ) {}

  static fromCodeArtifacts(
    pusherEntityId: EntityId,
    codeArtifacts: readonly RiscvCodeArtifact[],
  ): PushPayload {
    const argsBytes = encodeCodeArtifacts(codeArtifacts);
    return new PushPayload(
      buildAccountActivationPayload(
        pusherEntityId,
        ACCOUNT_PUSH_FUNC,
        argsBytes,
      ),
      pusherEntityId,
      codeArtifacts.length,
    );
  }

  get activation(): ActivationPayload {
    return this.activationValue;
  }

  get pusherEntityId(): EntityId {
    return this.pusherEntityIdValue;
  }

  get expectedArtifacts(): number {
    return this.expectedArtifactsValue;
  }

  decode(outcome: ActivationExecutionOutcome): DecodedPushResult {
    return decodeExpectedPushResult(
      outcome.resultBytes,
      this.pusherEntityIdValue,
      this.expectedArtifactsValue,
    );
  }

  async submit<Signer>(
    client: ActivationRuntime<Signer>,
    signer: Signer,
  ): Promise<ActivationId> {
    return client.signAndSubmitActivation(signer, this.activationValue);
  }

  async execute<Signer, Outcome extends ActivationExecutionOutcome>(
    client: ActivationRuntime<Signer, Outcome>,
    signer: Signer,
  ): Promise<DecodedPushResult> {
    return this.decode(
      await client.signAndSubmitActivationAndWait(signer, this.activationValue),
    );
  }
}

export function buildPushPayload(
  pusherEntityId: EntityId,
  codeArtifacts: readonly RiscvCodeArtifact[],
): PushPayload {
  return PushPayload.fromCodeArtifacts(pusherEntityId, codeArtifacts);
}

export class DeployPayload {
  private constructor(
    private readonly activationValue: ActivationPayload,
    private readonly deployerEntityIdValue: EntityId,
  ) {}

  static fromAccount(
    account: GvmAccount,
    contractCodeId: GvmContractCodeId,
    deployInputBytes: Uint8Array,
    origin?: DefaultGvmOrigin,
  ): DeployPayload {
    const deployerEntityId = entityIdFromAccount(account);
    return new DeployPayload(
      buildAccountActivationPayload(
        deployerEntityId,
        ACCOUNT_DEPLOY_FUNC,
        encodeDeployArgs(contractCodeId, cloneBytes(deployInputBytes), origin),
      ),
      deployerEntityId,
    );
  }

  get activation(): ActivationPayload {
    return this.activationValue;
  }

  get deployerEntityId(): EntityId {
    return this.deployerEntityIdValue;
  }

  decode(outcome: ActivationExecutionOutcome): DecodedDeployResult {
    const newComponent = decodeNewComponent(outcome.resultBytes);
    const root = formatGvmContract(
      this.deployerEntityIdValue,
      newComponent.newComponentIndex,
    );
    return {
      root,
      componentId: componentIdFromNewComponentEntityId(
        this.deployerEntityIdValue,
        root,
        newComponent,
      ),
      newComponent,
    };
  }

  async submit<Signer>(
    client: ActivationRuntime<Signer>,
    signer: Signer,
  ): Promise<ActivationId> {
    return client.signAndSubmitActivation(signer, this.activationValue);
  }

  async execute<Signer, Outcome extends ActivationExecutionOutcome>(
    client: ActivationRuntime<Signer, Outcome>,
    signer: Signer,
  ): Promise<DecodedDeployResult> {
    return this.decode(
      await client.signAndSubmitActivationAndWait(signer, this.activationValue),
    );
  }
}

export class InstallPayload {
  private constructor(
    private readonly activationValue: ActivationPayload,
    private readonly entityIdValue: EntityId,
    private readonly rootValue: GvmContract,
  ) {}

  static fromAccount(
    account: GvmAccount,
    root: GvmContract,
    componentTypeIndex: number,
    installInputBytes: Uint8Array,
    origin?: DefaultGvmOrigin,
  ): InstallPayload {
    const entityId = entityIdFromAccount(account);
    return new InstallPayload(
      buildAccountActivationPayload(
        entityId,
        ACCOUNT_INSTALL_FUNC,
        encodeInstallArgs(
          root,
          componentTypeIndex,
          cloneBytes(installInputBytes),
          origin,
        ),
      ),
      entityId,
      root,
    );
  }

  get activation(): ActivationPayload {
    return this.activationValue;
  }

  get entityId(): EntityId {
    return this.entityIdValue;
  }

  get root(): GvmContract {
    return this.rootValue;
  }

  decode(outcome: ActivationExecutionOutcome): DecodedInstallResult {
    const newComponent = decodeNewComponent(outcome.resultBytes);
    return {
      componentId: componentIdFromNewComponentEntityId(
        this.entityIdValue,
        this.rootValue,
        newComponent,
      ),
      newComponent,
    };
  }

  async submit<Signer>(
    client: ActivationRuntime<Signer>,
    signer: Signer,
  ): Promise<ActivationId> {
    return client.signAndSubmitActivation(signer, this.activationValue);
  }

  async execute<Signer, Outcome extends ActivationExecutionOutcome>(
    client: ActivationRuntime<Signer, Outcome>,
    signer: Signer,
  ): Promise<DecodedInstallResult> {
    return this.decode(
      await client.signAndSubmitActivationAndWait(signer, this.activationValue),
    );
  }
}

export function buildDeployPayload(
  account: GvmAccount,
  contractCodeId: GvmContractCodeId,
  deployInputBytes: Uint8Array,
  origin?: DefaultGvmOrigin,
): DeployPayload {
  return DeployPayload.fromAccount(
    account,
    contractCodeId,
    deployInputBytes,
    origin,
  );
}

export function buildInstallPayload(
  account: GvmAccount,
  root: GvmContract,
  componentTypeIndex: number,
  installInputBytes: Uint8Array,
  origin?: DefaultGvmOrigin,
): InstallPayload {
  return InstallPayload.fromAccount(
    account,
    root,
    componentTypeIndex,
    installInputBytes,
    origin,
  );
}

export function serializeComponentId(componentId: GvmComponentId): Uint8Array {
  return readSerializedComponentId(componentId);
}
