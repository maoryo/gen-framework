import {
  ArtifactFrame,
  type EntryPointConfig,
  EntryPointConfig as EntryPointConfigSchema,
} from '@gen/schemas';
import {
  cloneBytes,
  compareBytesLexicographic,
  concatBytes,
  serialize,
  sha256,
  utf8Bytes,
} from '@gen/wire-internal';

export type AccessModifier =
  | 'public'
  | 'view'
  | 'owner'
  | 'private'
  | 'runtime_only';

export interface AbiMethod {
  readonly name: string;
  readonly access_modifier: AccessModifier;
  readonly is_async: boolean;
  readonly min_gas?: string | number | null;
  readonly max_gas?: string | number | null;
}

export interface AbiContract {
  readonly contract_name: string;
  readonly methods: readonly AbiMethod[];
}

interface EntryPointAbiConfig {
  readonly accessModifier: AccessModifier;
  readonly isAsync: boolean;
  readonly minGas: bigint | undefined;
  readonly maxGas: bigint | undefined;
}

const ACCESS_MODIFIER_DISCRIMINANTS: Record<AccessModifier, number> = {
  public: 0,
  view: 1,
  owner: 2,
  private: 3,
  runtime_only: 4,
};

function compareUtf8(left: string, right: string): number {
  return compareBytesLexicographic(utf8Bytes(left), utf8Bytes(right));
}

function asBigInt(
  value: string | number | null | undefined,
): bigint | undefined {
  if (value === undefined || value === null) {
    return undefined;
  }
  return BigInt(value);
}

function entryPointConfigData(config: EntryPointAbiConfig): EntryPointConfig {
  return {
    accessModifier: ACCESS_MODIFIER_DISCRIMINANTS[config.accessModifier],
    minGas: config.minGas ?? null,
    maxGas: config.maxGas ?? null,
    isAsync: config.isAsync,
  };
}

function sortedEntryPointsMap(
  entryPoints: Map<string, EntryPointAbiConfig>,
): Map<string, EntryPointConfig> {
  const sorted = Array.from(entryPoints.entries()).sort(([left], [right]) =>
    compareUtf8(left, right),
  );
  return new Map(
    sorted.map(([name, config]) => [name, entryPointConfigData(config)]),
  );
}

function buildEntryPoints(abi: AbiContract): Map<string, EntryPointAbiConfig> {
  return new Map(
    abi.methods.map(method => [
      method.name,
      {
        accessModifier: method.access_modifier,
        isAsync: method.is_async,
        minGas: asBigInt(method.min_gas),
        maxGas: asBigInt(method.max_gas),
      },
    ]),
  );
}

// Mirrors RiscvCodeArtifact::compute_digest in
// gen-framework/client-and-test-utils/gen-riscv-artifact/src/lib.rs.
// Uses the HashDigest trait protocol (u64 LE lengths + raw bytes), NOT Borsh.
function computeDigest(
  elfBytes: Uint8Array,
  entryPoints: Map<string, EntryPointAbiConfig>,
): Uint8Array {
  const sortedEntryPoints = Array.from(entryPoints.entries()).sort(
    ([left], [right]) => compareUtf8(left, right),
  );
  const chunks: Uint8Array[] = [];

  chunks.push(serialize('u64', BigInt(elfBytes.length)), elfBytes);
  chunks.push(serialize('u64', BigInt(sortedEntryPoints.length)));

  for (const [name, config] of sortedEntryPoints) {
    const nameBytes = utf8Bytes(name);
    chunks.push(serialize('u64', BigInt(nameBytes.length)), nameBytes);
    chunks.push(EntryPointConfigSchema.serialize(entryPointConfigData(config)));
  }

  return sha256(concatBytes(...chunks));
}

export class RiscvCodeArtifact {
  private constructor(private readonly frameBytesValue: Uint8Array) {}

  static fromElfAndAbi(
    elfBytes: Uint8Array,
    abi: AbiContract,
  ): RiscvCodeArtifact {
    const entryPoints = buildEntryPoints(abi);
    const digest = computeDigest(elfBytes, entryPoints);
    return new RiscvCodeArtifact(
      ArtifactFrame.serialize({
        elfBytes,
        metadata: {
          name: abi.contract_name,
          entryPoints: sortedEntryPointsMap(entryPoints),
          digest,
        },
      }),
    );
  }

  toBytes(): Uint8Array {
    return cloneBytes(this.frameBytesValue);
  }
}
