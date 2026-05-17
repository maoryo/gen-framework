// This file is auto-generated from the OpenRPC spec. Do not edit.
// Regenerate with: yarn generate

/**
 * Versioned ABI enum that can represent different ABI versions. The version is determined from the binary header, not from the JSON itself.
 * */
export type Abi = {
  V1: AbiContract;
};
/**
 * Component type index (unsigned 32-bit integer).
 * */
export type AbiComponentTypeIndex = number & { readonly __brand: "AbiComponentTypeIndex" };
/**
 * Human-readable contract name.
 * */
export type ContractName = string & { readonly __brand: "ContractName" };
/**
 * Encoding scheme used by the contract.
 * */
export type AbiEncoding = "Borsh";
/**
 * Structured representation for any value type used by ABI elements or type definitions.
 *
 * Named-field structs are represented as Struct variants with AbiStructDef fields. Unnamed-field (tuple) structs are represented as Tuple variants, one entry per field.
 *
 * A single-field tuple struct (newtype) is **not** ABI-transparent: it appears as a 1-element tuple, distinct from its inner type. Borsh may serialize it identically to the inner field on the wire, but the ABI type remains a 1-element tuple.
 * */
export type AbiValueType =
  | {
      primitive: PrimitiveType;
    }
  | {
      named: TypeName;
    }
  | {
      array: {
        /**
         * Element type of the array
         */
        inner: AbiValueType;
        /**
         * Fixed compile-time length
         */
        length: number;
      };
    }
  | {
      vector: AbiValueType;
    }
  | {
      tuple: AbiValueType[];
    }
  | {
      option: AbiValueType;
    }
  | {
      map: {
        /**
         * Key type of the map
         */
        key: AbiValueType;
        /**
         * Value type of the map
         */
        value: AbiValueType;
      };
    }
  | {
      set: AbiValueType;
    }
  | {
      imported: AbiImportedDef;
    }
  | {
      struct: AbiStructDef;
    }
  | {
      enum: AbiEnumDef;
    }
  | {
      contract_ref: AbiContractRefDef;
    };
/**
 * Canonical primitive Rust types supported by ABI generation
 * */
export type PrimitiveType =
  | "bool"
  | "string"
  | "u8"
  | "u16"
  | "u32"
  | "u64"
  | "u128"
  | "i8"
  | "i16"
  | "i32"
  | "i64"
  | "i128";
/**
 * Type name string.
 * */
export type TypeName = string & { readonly __brand: "TypeName" };
/**
 * Fully-qualified path for imported system types (e.g., "sys::Address").
 * */
export type SystemPath = string & { readonly __brand: "SystemPath" };
/**
 * Restricted type tree for method parameters and return values.
 * */
export type AbiMethodValueType =
  | {
      primitive: PrimitiveType;
    }
  | {
      named: TypeName;
    }
  | {
      array: {
        /**
         * Element type of the array
         */
        inner: AbiMethodValueType;
        /**
         * Fixed compile-time length
         */
        length: number;
      };
    }
  | {
      vector: AbiMethodValueType;
    }
  | {
      tuple: AbiMethodValueType[];
    }
  | {
      option: AbiMethodValueType;
    }
  | {
      map: {
        /**
         * Key type of the map
         */
        key: AbiMethodValueType;
        /**
         * Value type of the map
         */
        value: AbiMethodValueType;
      };
    }
  | {
      set: AbiMethodValueType;
    }
  | {
      imported: AbiImportedDef;
    }
  | {
      contract_ref: AbiContractRefDef;
    };
/**
 * Contract reference definition with validation metadata.
 *
 * This enum captures the validation parameters for contract reference types, enabling ABI consumers to understand what address or code ID a reference type validates against.
 *
 * Uses compact addressing: - Instance: `contract` field with format "deployer_entity::component_index" - Implementation: `code_id` field with format "pusher_entity::push_index"
 *
 * ## JSON Format
 *
 * Instance references serialize as: ```json { "instance": { "component_code_name": "token-mock", "contract_instance_name": "alpha", "contract": "656e746974795f30...::1" } } ```
 *
 * Implementation references serialize as: ```json { "implementation": { "component_code_name": "token-mock", "code_id": "656e746974795f30...::1" } } ```
 * */
export type AbiContractRefDef =
  | {
      instance: {
        /**
         * Component code name (e.g., "token-mock")
         */
        component_code_name: ComponentCodeName;
        /**
         * Component type index for component-level references. When present, validates both contract address AND component type index.
         */
        component_type_index?: number | null;
        /**
         * Compact contract address "deployer_entity::component_index"
         */
        contract?: string | null;
        /**
         * Contract instance name (e.g., "alpha", "beta", or "alpha::root" for component refs)
         */
        contract_instance_name: ContractInstanceName;
      };
    }
  | {
      implementation: {
        /**
         * Compact code ID "pusher_entity::push_index"
         */
        code_id?: string | null;
        /**
         * Component code name (e.g., "token-mock")
         */
        component_code_name: ComponentCodeName;
        /**
         * Component type index for component-level references. When present, validates both code ID AND component type index.
         */
        component_type_index?: number | null;
      };
    }
  | {
      self_ref: {
        /**
         * Component name (e.g., "holder", "root")
         */
        component_name: ComponentName;
        /**
         * Component type index for runtime validation
         */
        component_type_index: number;
      };
    };
/**
 * Component code name for contract references (e.g., "token-mock").
 * */
export type ComponentCodeName = string & { readonly __brand: "ComponentCodeName" };
/**
 * Contract instance name (e.g., "alpha", "beta").
 * */
export type ContractInstanceName = string & { readonly __brand: "ContractInstanceName" };
/**
 * Component name within a contract (e.g., "root", "holder", "issuer").
 * */
export type ComponentName = string & { readonly __brand: "ComponentName" };
/**
 * Struct field name.
 * */
export type FieldName = string & { readonly __brand: "FieldName" };
/**
 * Enum variant payload layout.
 *
 * Represents the data carried by an enum variant beyond its discriminant. Unit variants have no fields. Named variants use named fields. Tuple variants list positional field types.
 * */
export type AbiVariantFields =
  | {
      tuple: AbiValueType[];
    }
  | {
      named: AbiStructField[];
    };
/**
 * Enum variant name.
 * */
export type VariantName = string & { readonly __brand: "VariantName" };
/**
 * Visibility level for a contract method: public, view, owner, private, or runtime_only.
 * */
export type AccessModifier = "public" | "view" | "owner" | "private" | "runtime_only";
/**
 * Gas limit. Serialized as a string to preserve u128 precision in JSON.
 * */
export type GasLimit = string & { readonly __brand: "GasLimit" };
/**
 * Method name string.
 * */
export type MethodName = string & { readonly __brand: "MethodName" };
/**
 * Parameter name string.
 * */
export type ParamName = string & { readonly __brand: "ParamName" };
/**
 * Module name (e.g., "root", "issuer", "holder").
 * */
export type ModuleName = string & { readonly __brand: "ModuleName" };
/**
 * 256-bit hash value. Encoded as a 0x-prefixed, 64-character hex string.
 * */
export type H256 = string & { readonly __brand: "H256" };
/**
 * Arbitrary binary data encoded as a base64 string.
 * */
export type Base64Bytes = string & { readonly __brand: "Base64Bytes" };
/** */
export type ActivationId = string & { readonly __brand: "ActivationId" };
/** */
export type ComponentId = string & { readonly __brand: "ComponentId" };
/**
 * Coarse execution outcome of an activation, including a message on failure.
 * */
export type ExecutionOutcome =
  | "Success"
  | {
      Failure: {
        /**
         * Human-readable failure message.
         */
        message: string;
      };
    };
/**
 * A u64 value serialized as a decimal string to preserve precision.
 * */
export type U64String = string & { readonly __brand: "U64String" };
/**
 * Unique 256-bit identifier for an entity in the Gen VM.
 *
 * Encoded as a 0x-prefixed, 64-character hex string on the JSON-RPC wire.
 * */
export type EntityId = H256;
/**
 * A u128 value serialized as a decimal string to preserve precision.
 * */
export type U128String = string & { readonly __brand: "U128String" };
/**
 * Typed execution status for an activation.
 *
 * Canonical wire values are lowercase: `"pending"`, `"running"`, `"success"`, `"failed"`. Deserialization also accepts the aliases `"succeeded"` and `"failure"` for backward compatibility with older status strings.
 * */
export type ActivationStatus = "pending" | "running" | "success" | "failed";
/**
 * An amount value serialized as a decimal string to preserve precision.
 * */
export type Amount = string & { readonly __brand: "Amount" };
/**
 * Block order event kind, with a payload depending on whether the activation started or ended.
 * */
export type BlockOrderEventKind =
  | {
      ActivationStart: ActivationStart;
    }
  | {
      ActivationEnd: ActivationEnd;
    };
/**
 * The owner of a component in GVM context.
 * */
export type ComponentOwner =
  | "Canonical"
  | {
      Signer: EntityIdSigner;
    }
  | {
      Component: GvmComponentId;
    };
/**
 * A signer identified by its entity ID.
 * */
export type EntityIdSigner = EntityId;
/**
 * Index of a role within a GVM system.
 * */
export type ComponentTypeIndex = number & { readonly __brand: "ComponentTypeIndex" };
/** */
export type GvmContractCodeId = string & { readonly __brand: "GvmContractCodeId" };
/** */
export type GvmContract = string & { readonly __brand: "GvmContract" };
/**
 * Index of a component within a GVM system.
 *
 * `0` is reserved for the account component, while values greater than `0` represent explicit user component indices.
 * */
export type GvmComponentIndex = number & { readonly __brand: "GvmComponentIndex" };
/**
 * Version of a GVM system implementation.
 * */
export type ContractVersion = number & { readonly __brand: "ContractVersion" };
/**
 * Bech32m-encoded GvmAccount: HRP grd@ over 36 bytes (entity_id || 0u32_LE).
 * */
export type GvmAccount = string & { readonly __brand: "GvmAccount" };
/** */
export type TransactionId = string & { readonly __brand: "TransactionId" };

/**
 * ABI representation of a complete contract module.
 * */
export interface AbiContract {
  /**
   * Role index assigned to this module
   */
  component_type_index: AbiComponentTypeIndex;
  /**
   * Name of the contract
   */
  contract_name: ContractName;
  encoding: AbiEncoding;
  /**
   * List of error types that can be returned by this contract
   */
  errors?: AbiTypeDefinition[];
  /**
   * List of event types that can be emitted by this contract
   */
  events?: AbiTypeDefinition[];
  /**
   * List of all methods in this module
   */
  methods: AbiMethod[];
  /**
   * Name of the module (e.g., "root", "issuer", "holder")
   */
  module_name: ModuleName;
  /**
   * Self-storage schema for this component. Describes the layout of the component struct stored under the self-storage key. Null for components with no fields.
   */
  storage?: AbiSelfStorageSchema | null;
  /**
   * List of user-defined or imported types referenced by entry points.
   */
  types?: AbiTypeDefinition[];
}
/**
 * A user-defined or imported type definition referenced by ABI methods.
 * */
export interface AbiTypeDefinition {
  /**
   * The concrete representation for the type
   */
  def: AbiValueType;
  /**
   * Doc comments extracted from the source type declaration
   */
  docs?: string[];
  /**
   * Public name of the type, as referenced in entry points
   */
  name: TypeName;
}
/**
 * Imported type definition metadata.
 * */
export interface AbiImportedDef {
  /**
   * Canonical fallback describing the physical layout of the import.
   */
  layout: AbiValueType;
  /**
   * Fully-qualified path that can be resolved by downstream tooling.
   */
  path: SystemPath;
  /**
   * Generic type arguments, empty for non-generic types.
   *
   * For generic system types like `CallbackResult<T>`, this contains the concrete type arguments (e.g., `[Primitive(Bool)]` for `CallbackResult<bool>`).
   */
  type_args?: AbiMethodValueType[];
}
/**
 * Named struct definition.
 *
 * Tuple structs (unnamed-field structs) are represented as Tuple value types rather than AbiStructDef, because there are no stable field names to carry in the ABI.
 * */
export interface AbiStructDef {
  /**
   * Struct fields, must preserve the original AST order
   */
  fields: AbiStructField[];
}
/**
 * Field within a named struct definition
 * */
export interface AbiStructField {
  /**
   * Doc comments extracted from the field
   */
  docs?: string[];
  /**
   * Field name
   */
  name: FieldName;
  /**
   * Field value type
   */
  type: AbiValueType;
}
/**
 * Named enum definition with strongly typed variants.
 *
 * The wire-format discriminant is derived from the variant's position in the variants array (0, 1, 2, ...). This matches Borsh's default wire format, which writes the variant's position as a u8 byte.
 *
 * Explicit discriminant values do not affect the ABI; only the declaration order matters. Maximum 256 variants (Borsh uses u8 for the index).
 * */
export interface AbiEnumDef {
  /**
   * Ordered variants, preserving source order.
   */
  variants: AbiVariant[];
}
/**
 * Physical representation of a single enum variant.
 *
 * The wire-format discriminant is derived from the variant's position in the parent variants array (0, 1, 2, ...). This matches Borsh's default serialization, which writes the variant index as a u8 byte.
 * */
export interface AbiVariant {
  /**
   * Doc comments captured from source
   */
  docs?: string[];
  /**
   * Optional tuple or named fields encoded alongside the discriminant.
   */
  fields?: AbiVariantFields | null;
  /**
   * Variant identifier
   */
  name: VariantName;
}
/**
 * ABI representation of a single method.
 * */
export interface AbiMethod {
  /**
   * Access modifier for this method (Public, View, Owner, Private, RuntimeOnly)
   */
  access_modifier: AccessModifier;
  /**
   * Whether the method is async
   */
  is_async: boolean;
  /**
   * Maximum gas limit for this method, or null if unset.
   */
  max_gas?: GasLimit | null;
  /**
   * Minimum gas limit for this method, or null if unset.
   */
  min_gas?: GasLimit | null;
  /**
   * Method name (entry point name)
   */
  name: MethodName;
  /**
   * Method parameters
   */
  params: AbiParam[];
  /**
   * Return values
   */
  returns: AbiParam[];
}
/**
 * ABI representation of a parameter.
 * */
export interface AbiParam {
  /**
   * Parameter name
   */
  name: ParamName;
  /**
   * Parameter value type tree
   */
  type: AbiMethodValueType;
}
/**
 * Self-storage schema for component struct serialization.
 *
 * This schema describes the structure of a component's self-storage, allowing client code to deserialize the component's state from storage reads.
 * */
export interface AbiSelfStorageSchema {
  /**
   * Fields of the component struct in declaration order. Used for Borsh deserialization of the stored blob.
   */
  fields: AbiStructField[];
  /**
   * The storage key used for self-storage (human-readable string). At runtime, this is hashed with SHA256 to produce the actual storage key bytes.
   */
  key: string;
  /**
   * The name of the component struct in the contract source code. Used to generate a matching struct name in client code for storage deserialization.
   */
  struct_name: string;
}
/**
 * Activation end event payload.
 * */
export interface ActivationEnd {
  /**
   * Ordered list of operation results produced by executing the activation.
   */
  operation_results: OperationResult[];
  /**
   * The outcome of the activation execution.
   */
  outcome: ExecutionOutcome;
  /**
   * Root-level storage changes (outside of individual operations).
   */
  root_changes: StorageChange[];
}
/**
 * Result of a single operation execution within an activation.
 *
 * This corresponds to an executed operation inside an activation, including: - continuations (internal activations) produced by the operation - events emitted by the operation - storage changes performed by the operation
 * */
export interface OperationResult {
  /**
   * Storage changes made by this operation.
   */
  changes: StorageChange[];
  /**
   * Continuations (internal activation IDs) created by this operation.
   */
  continuations: ActivationId[];
  /**
   * Events emitted by this operation.
   */
  events: Event[];
  /**
   * The component that was the target of this operation.
   */
  target_component: ComponentId;
}
/**
 * A single storage key/value write.
 * */
export interface StorageChange {
  /**
   * Global storage key (32 bytes), serialized as a `0x`-prefixed hex string.
   */
  key: H256;
  /**
   * Storage value as base64 bytes.
   */
  value: Base64Bytes;
}
/**
 * Domain-specific event emitted during activation execution.
 *
 * The `payload` field contains base64-encoded Borsh bytes whose concrete type depends on `event_type`: "Gvm"/"GvmKernel" events carry a GvmEventPayload, and "Gss" events carry a GssCodeData.
 *
 * # Example ```ignore let event: Event = ...; // from RPC match event.event_type.as_str() { "Gvm" | "GvmKernel" => { let payload: GvmEventPayload = borsh::from_slice(event.payload.as_ref())?; // handle payload } "Gss" => { let payload: GssCodeData = borsh::from_slice(event.payload.as_ref())?; // handle payload } other => anyhow::bail!("unsupported event_type {other}"), } ```
 * */
export interface Event {
  /**
   * Human-readable name describing the payload.
   */
  event_name: string;
  /**
   * Logical subsystem that emitted the event (e.g., `"Gvm"`).
   */
  event_type: string;
  /**
   * Operation index that produced this event.
   */
  operation_index: number;
  /**
   * Raw payload bytes of the event payload (base64 on the wire).
   */
  payload: Base64Bytes;
  /**
   * RFC3339 timestamp describing when the event was emitted.
   */
  timestamp: string;
  /**
   * Event schema version.
   */
  version: number;
}
/**
 * Activation details returned by the API.
 * */
export interface ActivationInfo {
  /**
   * Activation body/details (schema depends on activation type).
   */
  activation: {
    [k: string]: unknown;
  };
  /**
   * Activation type discriminator (e.g., `"GVM"`).
   */
  activation_type: string;
  /**
   * Continuation activation IDs, if any.
   */
  continuations: ActivationId[];
  /**
   * Block index where the activation ended.
   */
  end_block: U64String;
  /**
   * Domain-specific events emitted during execution.
   */
  events: Event[];
  /**
   * Sender entity.
   */
  from: EntityId;
  /**
   * Gas consumed by this activation, broken down by resource type.
   */
  gas_used: ConsumedGas;
  /**
   * Parent activation ID, if any.
   */
  parent_activation?: ActivationId | null;
  /**
   * Block index where the activation started.
   */
  start_block: U64String;
  /**
   * Typed execution status.
   */
  status: ActivationStatus;
  /**
   * Target entity.
   */
  to: EntityId;
}
/**
 * Breakdown of consumed gas by resource type.
 * */
export interface ConsumedGas {
  cpu: U128String;
  network: U128String;
  storage_io: U128String;
}
/**
 * Activation start event payload.
 * */
export interface ActivationStart {
  /**
   * The activation that started (internal or external), encoded as base64 bytes.
   */
  activation: Base64Bytes;
  /**
   * Entity sequence number for ordering within the entity.
   */
  entity_sequence_number: U64String;
}
/**
 * A block-level order event including its activation ID, entity ID, timestamp, and payload.
 * */
export interface BlockOrderEvent {
  /**
   * Activation ID for which this event is recorded.
   */
  activation_id: ActivationId;
  /**
   * Entity ID on which this activation was executed.
   */
  entity: EntityId;
  /**
   * Event payload (start or end).
   */
  kind: BlockOrderEventKind;
  /**
   * Lamport timestamp associated with this event.
   */
  timestamp: U64String;
}
/**
 * Identifies a specific applicative GVM component instance (component entity + header). Contains the storage key plus applicative information for validations and orientation in the GVM.
 *
 * Serde/JSON uses the structured `component_entity_id` + `header` representation of this type.
 *
 * For human-readable CLI input/output, [`fmt::Display`] and [`FromStr`] use two or four comma-separated bech32m parts (HRP `grd@`), not a single bech32m string.
 *
 * # Equality and Hashing Semantics
 *
 * `GvmComponentId` uses custom equality, hashing, and ordering: if either component has `ContractVersion::LATEST`, the version comparison is skipped. This allows latest-version matching to act as a wildcard that matches any version, which is useful for checks where the exact version shouldn't matter.
 *
 * **Important**: The version field is NOT included in hashing or equality comparisons when `Latest` is involved, ensuring consistent behavior with HashMap/HashSet lookups.
 * */
export interface GvmComponentId {
  component_entity_id: EntityId;
  header: GvmComponentHeader;
}
/**
 * Shared header for GVM component metadata.
 *
 * This header is used both on the host and in the VM as the canonical representation of GVM component identity.
 * */
export interface GvmComponentHeader {
  component_code_id: GvmComponentCodeId;
  contract: GvmContract;
  index: GvmComponentIndex;
  version: ContractVersion;
}
/**
 * Uniquely represents a single code artifact.
 *
 * A code artifact is identified by the push that uploaded it and the role index within that push. This is used to identify executable code in the GVM.
 * */
export interface GvmComponentCodeId {
  component_type_index: ComponentTypeIndex;
  contract_code_id: GvmContractCodeId;
}
/**
 * Contract details returned by GetContract.
 *
 * Contains metadata about a deployed contract. Designed to be forward-compatible for future fields like balance, name, or metadata.
 * */
export interface ContractDetails {
  /**
   * The contract code identifier.
   */
  contract_code_id: GvmContractCodeId;
  /**
   * The owner of the contract.
   */
  owner: ComponentOwner;
}
/**
 * Request for the GetAbiByContractCodeId RPC.
 *
 * Contains the contract code identifier to query ABIs for.
 * */
export interface GetAbiByContractCodeIdRequest {
  contract_code_id: GvmContractCodeId;
}
/**
 * Response payload returned by the GetAbiByContractCodeId RPC.
 *
 * Contains all component ABIs for the contract code.
 * */
export interface GetAbiByContractCodeIdResponse {
  /**
   * ABIs for all components in the contract code.
   */
  abis: Abi[];
}
/**
 * Request for the GetAbiByContractId RPC.
 *
 * Contains the contract identifier to query ABIs for.
 * */
export interface GetAbiByContractIdRequest {
  contract: GvmContract;
}
/**
 * Response payload returned by the GetAbiByContractId RPC.
 *
 * Contains all component ABIs for the contract.
 * */
export interface GetAbiByContractIdResponse {
  /**
   * ABIs for all components in the contract.
   */
  abis: Abi[];
}
/**
 * Request for the GetAccount RPC.
 *
 * Contains the account to query.
 * */
export interface GetAccountRequest {
  account: GvmAccount;
}
/**
 * Response payload returned by the GetAccount RPC.
 *
 * Contains the account owner and installed components.
 * */
export interface GetAccountResponse {
  /**
   * Components installed on the account.
   */
  components: GvmComponentId[];
  /**
   * Owner of the account.
   */
  owner: ComponentOwner;
}
/**
 * Request for the GetActivation RPC.
 *
 * Contains the activation identifier to query.
 * */
export interface GetActivationRequest {
  activation_id: ActivationId;
}
/**
 * Transport response returned by `gen_getActivation`.
 * */
export interface GetActivationResponse {
  activation: ActivationInfo;
}
/**
 * Request for the GetBalance RPC.
 *
 * Contains the account being queried and an optional contract override.
 * */
export interface GetBalanceRequest {
  account: GvmAccount;
  gvm_contract?: GvmContract | null;
}
/**
 * Request for the GetBalances RPC.
 *
 * Contains the account whose balances are being queried.
 * */
export interface GetBalancesRequest {
  account: GvmAccount;
}
/**
 * Response payload returned by the GetBalances RPC.
 *
 * Contains the balances keyed by contract.
 *
 * A `BTreeMap` is used so responses have a stable key order across runs and serialization formats.
 * */
export interface GetBalancesResponse {
  balances: {
    [k: string]: Amount;
  };
}
/**
 * Request for the GetBlock RPC.
 *
 * Contains the block index to query.
 * */
export interface GetBlockRequest {
  block_index: U64String;
}
/**
 * Transport response returned by `gen_getBlock`.
 * */
export interface GetBlockResponse {
  block_index: U64String;
  order_events: BlockOrderEvent[];
}
/**
 * Request for the GetComponent RPC.
 *
 * Contains the component identifier to query. When the component index is 0 (account), the handler resolves via the default route table.
 * */
export interface GetComponentRequest {
  component_id: GvmComponentId;
}
/**
 * Response payload returned by the GetComponent RPC.
 *
 * Contains the component ABI, resolved component id, and owner.
 * */
export interface GetComponentResponse {
  /**
   * ABI for the component.
   */
  abi: Abi;
  /**
   * Resolved component identifier (includes index when resolved via default route).
   */
  component_id: GvmComponentId;
  /**
   * Owner of the component.
   */
  owner: ComponentOwner;
}
/**
 * Request for the GetContract RPC.
 *
 * Contains the contract identifier to query.
 * */
export interface GetContractRequest {
  contract: GvmContract;
}
/**
 * Response payload returned by the GetContract RPC.
 *
 * Contains all component ABIs and contract details.
 * */
export interface GetContractResponse {
  /**
   * ABIs for all components in the contract.
   */
  abis: Abi[];
  /**
   * Contract details (code ID, owner).
   */
  details: ContractDetails;
}
/**
 * Request for the GetCurrentBlockIndex RPC.
 * */
export interface GetCurrentBlockIndexRequest {}
/**
 * Response payload returned by the GetCurrentBlockIndex RPC.
 * */
export interface GetCurrentBlockIndexResponse {
  block_index: U64String;
}
/**
 * Request for the GetStorageAt RPC.
 *
 * Contains the component identifier and storage key to query.
 * */
export interface GetStorageAtRequest {
  component_id: ComponentId;
  key: H256;
}
/**
 * Request for the GetTrace RPC.
 *
 * Contains the trace (transaction) identifier to query.
 * */
export interface GetTraceRequest {
  trace_id: TransactionId;
}
/**
 * Transport response returned by `gen_getTrace`.
 * */
export interface GetTraceResponse {
  activations: ActivationId[];
}
/**
 * Request for the GetVersion RPC.
 * */
export interface GetVersionRequest {}
/**
 * Response payload returned by the GetVersion RPC.
 * */
export interface GetVersionResponse {
  release_version: string;
  rpc_protocol_version: string;
}
/**
 * Request for the SimulateActivation RPC.
 *
 * Contains the activation payload to dry-run (encoded as base64) and an optional block height for point-in-time state reads. When `block_index` is omitted, the server uses the latest finalized block.
 * */
export interface SimulateActivationRequest {
  block_index?: U64String | null;
  payload: Base64Bytes;
}
/**
 * Response from a `simulate_activation` call.
 * */
export interface SimulateActivationResponse {
  /**
   * Per-activation results in BFS execution order.
   */
  activation_results: SimulationActivationResult[];
}
/**
 * Per-activation result from activation simulation.
 * */
export interface SimulationActivationResult {
  /**
   * Borsh-serialized activation envelope.
   */
  activation: Base64Bytes;
  /**
   * ID of the activation that was executed.
   */
  activation_id: ActivationId;
  /**
   * Entity targeted by this activation.
   */
  entity_id: EntityId;
  /**
   * Per-operation results (changes, events, continuations).
   */
  operation_results: OperationResult[];
  /**
   * Execution outcome (success or failure with message).
   */
  outcome: ExecutionOutcome;
}
/**
 * Request for the SubmitActivation RPC.
 *
 * Contains the signed activation payload encoded as base64.
 * */
export interface SubmitActivationRequest {
  payload: Base64Bytes;
}
/**
 * Request for the View RPC.
 *
 * Contains the read-only activation payload encoded as base64.
 * */
export interface ViewRequest {
  payload: Base64Bytes;
}
/**
 * Result wrapper for `gen_view`.
 *
 * The underlying execution layer returns opaque bytes (often borsh-serialized values). On the JSON-RPC wire, these bytes are encoded as base64.
 * */
export interface ViewResult {
  /**
   * Opaque result bytes encoded as base64 on the wire.
   */
  bytes: Base64Bytes;
}
