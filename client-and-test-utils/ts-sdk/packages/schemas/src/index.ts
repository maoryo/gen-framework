// TODO(GVM-1316): auto-generate this file from Rust BorshSchema derives.
//
// Every schema here mirrors a Rust struct/enum that derives BorshSerialize.
// When the codegen pipeline lands, it replaces this package wholesale.
//
// Pattern: each type is an interface (data shape) + const (schema + serialize).
// Consumers construct plain objects matching the interface, then call
// TypeName.serialize(data) to get canonical Borsh bytes.

import {
  type Schema,
  concatBytes,
  fixedBytes,
  serialize,
  vecBytes,
} from '@gen/wire-internal';

export {type Schema} from '@gen/wire-internal';

// ---------------------------------------------------------------------------
// GVM primitives
// ---------------------------------------------------------------------------

export interface GvmRoot {
  readonly entityId: Uint8Array;
  readonly index: number;
}

export const GvmRoot = {
  schema: {struct: {entityId: fixedBytes(32), index: 'u32'}} as Schema,
  serialize(data: GvmRoot): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface SerializedComponentId {
  readonly componentEntityId: Uint8Array;
  readonly contractVersion: number;
  readonly headerIndex: number;
  readonly contract: GvmRoot;
  readonly contractCodeId: GvmRoot;
  readonly componentTypeIndex: number;
}

export const SerializedComponentId = {
  schema: {
    struct: {
      componentEntityId: fixedBytes(32),
      contractVersion: 'u32',
      headerIndex: 'u32',
      contract: GvmRoot.schema,
      contractCodeId: GvmRoot.schema,
      componentTypeIndex: 'u32',
    },
  } as Schema,
  serialize(data: SerializedComponentId): Uint8Array {
    return serialize(this.schema, data);
  },
};

export type DefaultGvmOrigin =
  | {readonly Signer: Uint8Array}
  | {readonly Component: SerializedComponentId};

export const DefaultGvmOrigin = {
  schema: {
    enum: [
      {struct: {Signer: fixedBytes(32)}},
      {struct: {Component: SerializedComponentId.schema}},
    ],
  } as Schema,
  serialize(data: DefaultGvmOrigin): Uint8Array {
    return serialize(this.schema, data);
  },
};

// ---------------------------------------------------------------------------
// Wire / activation
// ---------------------------------------------------------------------------

export interface FunctionCall {
  readonly entryPoint: string;
  readonly input: Uint8Array;
}

export const FunctionCall = {
  schema: {struct: {entryPoint: 'string', input: vecBytes()}} as Schema,
  serialize(data: FunctionCall): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface GvmExternalPayload {
  readonly functionCall: FunctionCall;
  readonly metadata: null;
}

export const GvmExternalPayload = {
  schema: {
    struct: {
      functionCall: FunctionCall.schema,
      metadata: {option: {struct: {}}},
    },
  } as Schema,
  serialize(data: GvmExternalPayload): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface GvmComponentHeader {
  readonly version: number;
  readonly index: number;
  readonly contract: {
    readonly deployer: Uint8Array;
    readonly componentIndex: number;
  };
  readonly componentCodeId: {
    readonly contractCodeId: {
      readonly pusherEntity: Uint8Array;
      readonly pushIndex: number;
    };
    readonly componentTypeIndex: number;
  };
}

export const GvmComponentHeader = {
  schema: {
    struct: {
      version: 'u32',
      index: 'u32',
      contract: {struct: {deployer: fixedBytes(32), componentIndex: 'u32'}},
      componentCodeId: {
        struct: {
          contractCodeId: {
            struct: {pusherEntity: fixedBytes(32), pushIndex: 'u32'},
          },
          componentTypeIndex: 'u32',
        },
      },
    },
  } as Schema,
  serialize(data: GvmComponentHeader): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface SerializedOperation {
  readonly vmId: number;
  readonly operationBytes: Uint8Array;
}

export const SerializedOperation = {
  schema: {struct: {vmId: 'u8', operationBytes: vecBytes()}} as Schema,
  serialize(data: SerializedOperation): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface GvmWireExternalOperation {
  readonly GvmOperation: {
    readonly payload: GvmExternalPayload;
    readonly targetHeader: GvmComponentHeader;
  };
}

export const GvmWireExternalOperation = {
  schema: {
    enum: [
      {
        struct: {
          GvmOperation: {
            struct: {
              payload: GvmExternalPayload.schema,
              targetHeader: GvmComponentHeader.schema,
            },
          },
        },
      },
    ],
  } as Schema,
  serialize(data: GvmWireExternalOperation): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface GvmWireReadOnlyOperation {
  readonly GvmOperation: {
    readonly payload: GvmExternalPayload;
    readonly targetHeader: GvmComponentHeader;
  };
}

export const GvmWireReadOnlyOperation = {
  schema: {
    enum: [
      {
        struct: {
          GvmOperation: {
            struct: {
              payload: GvmExternalPayload.schema,
              targetHeader: GvmComponentHeader.schema,
            },
          },
        },
      },
    ],
  } as Schema,
  serialize(data: GvmWireReadOnlyOperation): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface ExternalActivationHeader {
  readonly version: number;
  readonly chainId: number;
  readonly validUntilBlock: bigint;
  readonly payloadEncodingVersion: number;
}

export const ExternalActivationHeader = {
  schema: {
    struct: {
      version: 'u8',
      chainId: 'u32',
      validUntilBlock: 'u64',
      payloadEncodingVersion: 'u8',
    },
  } as Schema,
  serialize(data: ExternalActivationHeader): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface SignableBuffer {
  readonly version: number;
  readonly chainId: number;
  readonly to: Uint8Array;
  readonly validUntilBlock: bigint;
  readonly payloadEncodingVersion: number;
  readonly tag: number;
  readonly payloadHash: Uint8Array;
}

export const SignableBuffer = {
  schema: {
    struct: {
      version: 'u8',
      chainId: 'u32',
      to: fixedBytes(32),
      validUntilBlock: 'u64',
      payloadEncodingVersion: 'u8',
      tag: 'u32',
      payloadHash: fixedBytes(32),
    },
  } as Schema,
  serialize(data: SignableBuffer): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface GenExternalActivation {
  readonly header: ExternalActivationHeader;
  readonly tag: number;
  readonly to: Uint8Array | null;
  readonly signer: Uint8Array;
  readonly signature: Uint8Array;
  readonly operationsPayload: Uint8Array;
}

export const GenExternalActivation = {
  schema: {
    struct: {
      header: ExternalActivationHeader.schema,
      tag: 'u32',
      to: {option: fixedBytes(32)},
      signer: fixedBytes(32),
      signature: fixedBytes(64),
      operationsPayload: vecBytes(),
    },
  } as Schema,
  serialize(data: GenExternalActivation): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface GenReadOnlyActivation {
  readonly to: Uint8Array;
  readonly operationsPayload: Uint8Array;
}

export const GenReadOnlyActivation = {
  schema: {
    struct: {
      to: fixedBytes(32),
      operationsPayload: vecBytes(),
    },
  } as Schema,
  serialize(data: GenReadOnlyActivation): Uint8Array {
    return serialize(this.schema, data);
  },
};

// Signer-internal: flattened component-id used in serializeGvmComponentId
export interface SerializedGvmComponentId {
  readonly componentEntityId: Uint8Array;
  readonly contractVersion: number;
  readonly headerIndex: number;
  readonly deployer: Uint8Array;
  readonly componentIndex: number;
  readonly pusherEntity: Uint8Array;
  readonly pushIndex: number;
  readonly componentTypeIndex: number;
}

export const SerializedGvmComponentId = {
  schema: {
    struct: {
      componentEntityId: fixedBytes(32),
      contractVersion: 'u32',
      headerIndex: 'u32',
      deployer: fixedBytes(32),
      componentIndex: 'u32',
      pusherEntity: fixedBytes(32),
      pushIndex: 'u32',
      componentTypeIndex: 'u32',
    },
  } as Schema,
  serialize(data: SerializedGvmComponentId): Uint8Array {
    return serialize(this.schema, data);
  },
};

// ---------------------------------------------------------------------------
// Lifecycle (push / deploy / install)
// ---------------------------------------------------------------------------

export interface DeployArgs {
  readonly contractCodeId: GvmRoot;
  readonly origin: DefaultGvmOrigin | null;
  readonly deployInput: Uint8Array;
  readonly contractVersion: number;
}

export const DeployArgs = {
  schema: {
    struct: {
      contractCodeId: GvmRoot.schema,
      origin: {option: DefaultGvmOrigin.schema},
      deployInput: vecBytes(),
      contractVersion: 'u32',
    },
  } as Schema,
  serialize(data: DeployArgs): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface InstallArgs {
  readonly root: GvmRoot;
  readonly componentTypeIndex: number;
  readonly origin: DefaultGvmOrigin | null;
  readonly installInput: Uint8Array;
}

export const InstallArgs = {
  schema: {
    struct: {
      root: GvmRoot.schema,
      componentTypeIndex: 'u32',
      origin: {option: DefaultGvmOrigin.schema},
      installInput: vecBytes(),
    },
  } as Schema,
  serialize(data: InstallArgs): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface MintArgs {
  readonly recipientHolder: SerializedComponentId;
  readonly amount: bigint;
}

export const MintArgs = {
  schema: {
    struct: {
      recipientHolder: SerializedComponentId.schema,
      amount: 'u128',
    },
  } as Schema,
  serialize(data: MintArgs): Uint8Array {
    return serialize(this.schema, data);
  },
};

// ---------------------------------------------------------------------------
// Artifacts
// ---------------------------------------------------------------------------

export interface EntryPointConfig {
  readonly accessModifier: number;
  readonly minGas: bigint | null;
  readonly maxGas: bigint | null;
  readonly isAsync: boolean;
}

export const EntryPointConfig = {
  schema: {
    struct: {
      accessModifier: 'u8',
      minGas: {option: 'u128'},
      maxGas: {option: 'u128'},
      isAsync: 'bool',
    },
  } as Schema,
  serialize(data: EntryPointConfig): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface ArtifactMetadata {
  readonly name: string;
  readonly entryPoints: Map<string, EntryPointConfig>;
  readonly digest: Uint8Array | null;
}

export const ArtifactMetadata = {
  schema: {
    struct: {
      name: 'string',
      entryPoints: {map: {key: 'string', value: EntryPointConfig.schema}},
      digest: {option: fixedBytes(32)},
    },
  } as Schema,
  serialize(data: ArtifactMetadata): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface ArtifactWireHeader {
  readonly payloadSize: number;
  readonly elfLen: number;
}

export const ArtifactWireHeader = {
  schema: {struct: {payloadSize: 'u32', elfLen: 'u32'}} as Schema,
  serialize(data: ArtifactWireHeader): Uint8Array {
    return serialize(this.schema, data);
  },
};

// Custom wire format (not a single Borsh struct): the elf bytes are raw
// (length in header, no Borsh Vec prefix). Mirrors gen-riscv-artifact/src/lib.rs.
export interface ArtifactFrame {
  readonly elfBytes: Uint8Array;
  readonly metadata: ArtifactMetadata;
}

export const ArtifactFrame = {
  serialize(data: ArtifactFrame): Uint8Array {
    const metadataBytes = ArtifactMetadata.serialize(data.metadata);
    const payloadSize = 8 + data.elfBytes.length + metadataBytes.length;
    return concatBytes(
      ArtifactWireHeader.serialize({
        payloadSize,
        elfLen: data.elfBytes.length,
      }),
      data.elfBytes,
      metadataBytes,
    );
  },
};

// ---------------------------------------------------------------------------
// Client-SDK
// ---------------------------------------------------------------------------

export interface FaucetTransferArgs {
  readonly amount: bigint;
  readonly recipientHolder: SerializedComponentId;
}

export const FaucetTransferArgs = {
  schema: {
    struct: {amount: 'u128', recipientHolder: SerializedComponentId.schema},
  } as Schema,
  serialize(data: FaucetTransferArgs): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface FungibleTokenDeployParams {
  readonly name: string;
  readonly symbol: string;
  readonly decimals: number;
  readonly iconUri: string | null;
  readonly websiteUri: string | null;
  readonly maxSupply: bigint | null;
  readonly issuerComponentId: number | null;
}

export const FungibleTokenDeployParams = {
  schema: {
    struct: {
      name: 'string',
      symbol: 'string',
      decimals: 'u8',
      iconUri: {option: 'string'},
      websiteUri: {option: 'string'},
      maxSupply: {option: 'u128'},
      issuerComponentId: {option: 'u8'},
    },
  } as Schema,
  serialize(data: FungibleTokenDeployParams): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface GvmErrorDetails {
  readonly code: number;
  readonly name: string;
  readonly msg: string;
}

export const GvmErrorDetails = {
  schema: {struct: {code: 'u16', name: 'string', msg: 'string'}} as Schema,
  serialize(data: GvmErrorDetails): Uint8Array {
    return serialize(this.schema, data);
  },
};

export type GvmError =
  | {readonly KernelError: GvmErrorDetails}
  | {readonly ExecutionError: GvmErrorDetails}
  | {readonly EcallError: GvmErrorDetails}
  | {readonly DeserializationError: GvmErrorDetails}
  | {readonly OutOfGas: GvmErrorDetails};

export const GvmError = {
  schema: {
    enum: [
      {struct: {KernelError: GvmErrorDetails.schema}},
      {struct: {ExecutionError: GvmErrorDetails.schema}},
      {struct: {EcallError: GvmErrorDetails.schema}},
      {struct: {DeserializationError: GvmErrorDetails.schema}},
      {struct: {OutOfGas: GvmErrorDetails.schema}},
    ],
  } as Schema,
  serialize(data: GvmError): Uint8Array {
    return serialize(this.schema, data);
  },
};

// Borsh Result<T, E>: Err=0, Ok=1 (borsh convention)
export type ComponentCallResult =
  | {readonly Err: GvmError}
  | {readonly Ok: Uint8Array};

export const ComponentCallResult = {
  schema: {
    enum: [{struct: {Err: GvmError.schema}}, {struct: {Ok: vecBytes()}}],
  } as Schema,
  serialize(data: ComponentCallResult): Uint8Array {
    return serialize(this.schema, data);
  },
};

export interface EntrypointCallResultData {
  readonly executionId: Uint8Array;
  readonly callResult: ComponentCallResult;
}

export const EntrypointCallResultData = {
  schema: {
    struct: {
      executionId: fixedBytes(32),
      callResult: ComponentCallResult.schema,
    },
  } as Schema,
  serialize(data: EntrypointCallResultData): Uint8Array {
    return serialize(this.schema, data);
  },
};

export type KernelEvent = {
  readonly AsyncEntrypointCallResult: EntrypointCallResultData;
};

export const KernelEvent = {
  schema: {
    enum: [
      {struct: {AsyncEntrypointCallResult: EntrypointCallResultData.schema}},
    ],
  } as Schema,
  serialize(data: KernelEvent): Uint8Array {
    return serialize(this.schema, data);
  },
};

export type GvmEventPayload =
  | {
      readonly UserEvent: {
        readonly name: string;
        readonly serializedData: Uint8Array;
      };
    }
  | {readonly KernelEvent: KernelEvent};

export const GvmEventPayload = {
  schema: {
    enum: [
      {
        struct: {
          UserEvent: {struct: {name: 'string', serializedData: vecBytes()}},
        },
      },
      {struct: {KernelEvent: KernelEvent.schema}},
    ],
  } as Schema,
  serialize(data: GvmEventPayload): Uint8Array {
    return serialize(this.schema, data);
  },
};

// ---------------------------------------------------------------------------
// Deserialization helpers (NewComponent, ComponentOwner)
// ---------------------------------------------------------------------------

export interface NewComponent {
  readonly newComponentIndex: number;
  readonly owner:
    | {readonly Signer: Uint8Array}
    | {readonly Component: SerializedComponentId}
    | {readonly Canonical: Record<string, never>};
  readonly installResult: Uint8Array;
  readonly pusherEntity: Uint8Array;
  readonly pushIndex: number;
  readonly componentTypeIndex: number;
}

export const NewComponent = {
  schema: {
    struct: {
      newComponentIndex: 'u32',
      owner: {
        enum: [
          {struct: {Signer: fixedBytes(32)}},
          {struct: {Component: SerializedComponentId.schema}},
          {struct: {Canonical: {struct: {}}}},
        ],
      },
      installResult: vecBytes(),
      pusherEntity: fixedBytes(32),
      pushIndex: 'u32',
      componentTypeIndex: 'u32',
    },
  } as Schema,
  serialize(data: NewComponent): Uint8Array {
    return serialize(this.schema, data);
  },
};
