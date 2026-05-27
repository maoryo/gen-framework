import {ActivationPayload, ViewPayload} from '@gen/payloads';
import {
  type GvmComponentHeader,
  ExternalActivationHeader as ExternalActivationHeaderSchema,
  GenExternalActivation as GenExternalActivationSchema,
  GenReadOnlyActivation as GenReadOnlyActivationSchema,
  GvmWireExternalOperation,
  GvmWireReadOnlyOperation,
  SerializedOperation,
  SignableBuffer,
} from '@gen/schemas';
import {
  MAX_U32,
  bytesToHex,
  bytesToPrefixedHex,
  cloneBytes,
  concatBytes,
  expectByteLength,
  serialize,
  sha256,
  utf8Bytes,
} from '@gen/wire-internal';

import {SignerValidationError} from './errors.js';
import {parseEntityId, parseGvmComponentId} from './ids.js';

const VM_ID_GVM = 3;
const SIGNABLE_BUFFER_LEN_IN_BYTES = 82;
const GRID_ENTITY_ID_DOMAIN_SEPARATOR = utf8Bytes('Grid entity ID');
const MAX_U8 = 0xff;

function buildGvmComponentHeaderData(componentId: string): GvmComponentHeader {
  const parsed = parseGvmComponentId(componentId);
  return {
    version: 0,
    index: parsed.headerIndex,
    contract: {
      deployer: parsed.contract.deployerBytes,
      componentIndex: parsed.contract.componentIndex,
    },
    componentCodeId: {
      contractCodeId: {
        pusherEntity: parsed.contractCodeId.pusherEntityBytes,
        pushIndex: parsed.contractCodeId.pushIndex,
      },
      componentTypeIndex: parsed.componentTypeIndex,
    },
  };
}

function serializeGvmWireExternalOperation(
  payload: ActivationPayload,
): Uint8Array {
  return GvmWireExternalOperation.serialize({
    GvmOperation: {
      payload: {
        functionCall: {entryPoint: payload.function, input: payload.argsBytes},
        metadata: null,
      },
      targetHeader: buildGvmComponentHeaderData(payload.componentId),
    },
  });
}

function serializeGvmWireReadOnlyOperation(payload: ViewPayload): Uint8Array {
  return GvmWireReadOnlyOperation.serialize({
    GvmOperation: {
      payload: {
        functionCall: {entryPoint: payload.function, input: payload.argsBytes},
        metadata: null,
      },
      targetHeader: buildGvmComponentHeaderData(payload.componentId),
    },
  });
}

function targetEntityIdFromComponentId(componentId: string): string {
  return bytesToPrefixedHex(
    parseGvmComponentId(componentId).componentEntityBytes,
  );
}

function encodeOperationsPayload(operationBytes: Uint8Array[]): Uint8Array {
  if (operationBytes.length > 0xff) {
    throw new SignerValidationError(
      `operation count ${operationBytes.length} exceeds canonical u8 framing limit`,
    );
  }

  const parts: Uint8Array[] = [serialize('u8', operationBytes.length)];
  for (const bytes of operationBytes) {
    const encoded = SerializedOperation.serialize({
      vmId: VM_ID_GVM,
      operationBytes: bytes,
    });
    parts.push(serialize('u32', encoded.length), encoded);
  }
  return concatBytes(...parts);
}

export class ExternalActivationHeader {
  constructor(
    private readonly versionValue: ExternalActivationVersion,
    private readonly chainIdValue: ChainId,
    private readonly validUntilBlockValue: bigint,
    private readonly payloadEncodingVersionValue: PayloadEncodingVersion,
  ) {}

  version(): ExternalActivationVersion {
    return this.versionValue;
  }

  chainId(): ChainId {
    return this.chainIdValue;
  }

  validUntilBlock(): bigint {
    return this.validUntilBlockValue;
  }

  payloadEncodingVersion(): PayloadEncodingVersion {
    return this.payloadEncodingVersionValue;
  }

  toBytes(): Uint8Array {
    return ExternalActivationHeaderSchema.serialize({
      version: this.versionValue.asNumber(),
      chainId: this.chainIdValue.asNumber(),
      validUntilBlock: this.validUntilBlockValue,
      payloadEncodingVersion: this.payloadEncodingVersionValue.asNumber(),
    });
  }
}

export class ExternalActivationVersion {
  constructor(private readonly value: number) {
    if (!Number.isSafeInteger(value) || value < 0 || value > MAX_U8) {
      throw new SignerValidationError(
        `External activation version must be a u8, got ${value}`,
      );
    }
  }

  asNumber(): number {
    return this.value;
  }
}

export class ChainId {
  constructor(private readonly value: number) {
    if (!Number.isSafeInteger(value) || value < 0 || value > MAX_U32) {
      throw new SignerValidationError(`Chain id must be a u32, got ${value}`);
    }
  }

  asNumber(): number {
    return this.value;
  }
}

export class PayloadEncodingVersion {
  constructor(private readonly value: number) {
    if (!Number.isSafeInteger(value) || value < 0 || value > MAX_U8) {
      throw new SignerValidationError(
        `Payload encoding version must be a u8, got ${value}`,
      );
    }
  }

  asNumber(): number {
    return this.value;
  }
}

export class GenPublicKey {
  constructor(private readonly publicKeyBytes: Uint8Array) {
    expectByteLength(publicKeyBytes, 32, 'Ed25519 public key');
  }

  toBytes(): Uint8Array {
    return cloneBytes(this.publicKeyBytes);
  }

  toHex(): string {
    return bytesToHex(this.publicKeyBytes);
  }

  entityId(): string {
    return bytesToPrefixedHex(
      sha256(
        concatBytes(
          GRID_ENTITY_ID_DOMAIN_SEPARATOR,
          Uint8Array.of(0),
          this.publicKeyBytes,
        ),
      ),
    );
  }

  toEntityIdBytes(): Uint8Array {
    return parseEntityId(this.entityId());
  }
}

export class SignableGenExternalActivation {
  private constructor(
    private readonly headerValue: ExternalActivationHeader,
    private readonly tagValue: number,
    private readonly explicitToValue: string,
    private readonly signerValue: GenPublicKey,
    private readonly operationsPayloadValue: Uint8Array,
    private readonly payloadHashValue: Uint8Array,
    private readonly activationIdValue: string,
  ) {}

  static fromPayload(
    payload: ActivationPayload,
    header: ExternalActivationHeader,
    signer: GenPublicKey,
    tag = 0,
  ): SignableGenExternalActivation {
    const explicitTo = targetEntityIdFromComponentId(payload.componentId);
    const operationsPayload = encodeOperationsPayload([
      serializeGvmWireExternalOperation(payload),
    ]);
    const payloadHash = sha256(operationsPayload);
    const activationId = bytesToPrefixedHex(
      concatBytes(
        sha256(
          SignableGenExternalActivation.buildSignableBufferBytes(
            header,
            tag,
            explicitTo,
            payloadHash,
          ),
        ),
        parseEntityId(explicitTo),
      ),
    );
    return new SignableGenExternalActivation(
      header,
      tag,
      explicitTo,
      signer,
      operationsPayload,
      payloadHash,
      activationId,
    );
  }

  private static buildSignableBufferBytes(
    header: ExternalActivationHeader,
    tag: number,
    explicitTo: string,
    payloadHash: Uint8Array,
  ): Uint8Array {
    const bytes = SignableBuffer.serialize({
      version: header.version().asNumber(),
      chainId: header.chainId().asNumber(),
      to: parseEntityId(explicitTo),
      validUntilBlock: header.validUntilBlock(),
      payloadEncodingVersion: header.payloadEncodingVersion().asNumber(),
      tag,
      payloadHash,
    });
    expectByteLength(
      bytes,
      SIGNABLE_BUFFER_LEN_IN_BYTES,
      'signable activation buffer',
    );
    return bytes;
  }

  header(): ExternalActivationHeader {
    return this.headerValue;
  }

  tag(): number {
    return this.tagValue;
  }

  to(): string {
    return this.explicitToValue;
  }

  signer(): GenPublicKey {
    return this.signerValue;
  }

  operationsPayload(): Uint8Array {
    return cloneBytes(this.operationsPayloadValue);
  }

  payloadHash(): Uint8Array {
    return cloneBytes(this.payloadHashValue);
  }

  activationId(): string {
    return this.activationIdValue;
  }

  signableBuffer(): Uint8Array {
    return SignableGenExternalActivation.buildSignableBufferBytes(
      this.headerValue,
      this.tagValue,
      this.explicitToValue,
      this.payloadHashValue,
    );
  }

  intoSigned(signature: Uint8Array): GenExternalActivation {
    return new GenExternalActivation(this, signature);
  }

  toSimulationActivation(): GenExternalActivation {
    return new GenExternalActivation(this, new Uint8Array(64));
  }
}

export class GenExternalActivation {
  constructor(
    private readonly signableActivation: SignableGenExternalActivation,
    private readonly signatureBytes: Uint8Array,
  ) {
    expectByteLength(signatureBytes, 64, 'Ed25519 signature');
  }

  header(): ExternalActivationHeader {
    return this.signableActivation.header();
  }

  to(): string {
    return this.signableActivation.to();
  }

  signer(): GenPublicKey {
    return this.signableActivation.signer();
  }

  signature(): Uint8Array {
    return cloneBytes(this.signatureBytes);
  }

  signableBuffer(): Uint8Array {
    return this.signableActivation.signableBuffer();
  }

  activationId(): string {
    return this.signableActivation.activationId();
  }

  toBytes(): Uint8Array {
    return GenExternalActivationSchema.serialize({
      header: {
        version: this.signableActivation.header().version().asNumber(),
        chainId: this.signableActivation.header().chainId().asNumber(),
        validUntilBlock: this.signableActivation.header().validUntilBlock(),
        payloadEncodingVersion: this.signableActivation
          .header()
          .payloadEncodingVersion()
          .asNumber(),
      },
      tag: this.signableActivation.tag(),
      to: parseEntityId(this.signableActivation.to()),
      signer: this.signableActivation.signer().toBytes(),
      signature: this.signatureBytes,
      operationsPayload: this.signableActivation.operationsPayload(),
    });
  }
}

export class GenReadOnlyActivation {
  private constructor(
    private readonly toValue: string,
    private readonly operationsPayloadValue: Uint8Array,
  ) {}

  static fromPayload(payload: ViewPayload): GenReadOnlyActivation {
    const operationsPayload = encodeOperationsPayload([
      serializeGvmWireReadOnlyOperation(payload),
    ]);
    return new GenReadOnlyActivation(
      targetEntityIdFromComponentId(payload.componentId),
      operationsPayload,
    );
  }

  to(): string {
    return this.toValue;
  }

  operationsPayload(): Uint8Array {
    return cloneBytes(this.operationsPayloadValue);
  }

  toBytes(): Uint8Array {
    return GenReadOnlyActivationSchema.serialize({
      to: parseEntityId(this.toValue),
      operationsPayload: this.operationsPayloadValue,
    });
  }
}
