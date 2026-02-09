# ABI v1.0: Architecture & Binary Specification

## 1\. Overview

This specification defines the interface between the Gen Virtual Machine and external consumers (SDKs, Indexers, Wallets).

The ABI describes the **Logical Type System** of the contract. The actual wire format is determined by the `encoding` header.

* **Current Version:** v1.0
* **Supported Encoding:** **Borsh** (Binary Object Representation Serializer for Hashing).
* **Future Support:** JSON, etc.

**Core Principles:**

* **Platform Agnostic:** We explicitly ban architecture-dependent types (`usize`, `char`) to ensure safety across WASM (32-bit) and x86 (64-bit) environments.
* **Semantic Richness:** The ABI preserves high-level concepts (`System Types`, structured collections) to enable rich SDK generation, even if the wire format is raw bytes.
* **Forward Compatibility:** The schema is designed to support multiple serialization formats via the `encoding` flag.

-----

## 2\. The Contract Structure

Every ABI file starts with a header defining the contract version and the **Encoding Strategy**.

```rust
pub struct AbiContract {
    /// Name of the contract
    pub contract_name: ContractName,

    /// Defines how to serialize/deserialize all data in this contract.
    /// CURRENTLY SUPPORTED: "borsh"
    pub encoding: AbiEncoding,

    /// Name of the module (e.g., "system", "issuer", "holder")
    pub module_name: ModuleName,

    /// Role index assigned to this module
    pub component_type_index: ComponentTypeIndex,

    /// Contract version string
    pub contract_version: ContractVersion,

    pub methods: Vec<AbiMethod>,
    pub types: Vec<AbiTypeDefinition>,
}
```

### 2.1. Methods & Returns

Each method in the contract is described by an `AbiMethod`:

```rust
pub struct AbiMethod {
    pub name: MethodName,
    pub access_modifier: AccessModifier,
    pub params: Vec<AbiParam>,
    pub returns: Vec<AbiParam>,
    pub is_async: bool,
    /// Minimum gas limit for this method (optional, omitted from JSON if None)
    pub min_gas: Option<GasLimit>,
    /// Maximum gas limit for this method (optional, omitted from JSON if None)
    pub max_gas: Option<GasLimit>,
}
```

#### Gas Limits

Methods may optionally specify gas bounds via `min_gas` and `max_gas`. These are `u128` values serialized as strings in JSON for precision. When both are provided, `min_gas` must not exceed `max_gas`.

* If omitted, the fields are not serialized to JSON.
* SDKs can use these hints for transaction estimation or validation.

#### Type Processing

* **Parameters:** Each function parameter becomes an entry in the `params` array with its name and type.
* **Returns:** The return value is always `Result<T, E>` in Rust, but only the success type `T` is captured in the ABI:
  * `Result<()>` → empty `returns` array `[]`
  * `Result<T>` → single entry `[{ "name": "return", "type": <T> }]`
  * `Result<(A, B, ...)>` → multiple entries `[{ "name": "return_0", "type": <A> }, { "name": "return_1", "type": <B> }, ...]`

#### Example JSON

```json
{
  "name": "transfer",
  "access_modifier": "public",
  "params": [
    { "name": "to", "type": { "imported": { "path": "sys::Address", "layout": { "array": { "element_type": { "primitive": "u8" }, "length": 32 } } } } },
    { "name": "amount", "type": { "imported": { "path": "sys::Amount", "layout": { "primitive": "u128" } } } }
  ],
  "returns": [
    { "name": "return", "type": { "primitive": "bool" } }
  ],
  "is_async": false
}
```

#### 2.1.1 Method Type Restrictions

Method parameters and return values are encoded with `AbiMethodValueType`, a restricted subset of `AbiValueType`. Only the following variants are accepted inside the `params`/`returns` arrays:

* `primitive`
* `named`
* `array`
* `vector`
* `tuple`
* `option`
* `imported`

Inline `struct` or `enum` definitions are rejected at this level. Complex shapes must be described once under the global `types` section and referenced from methods via `{"named": "TypeName"}`. This keeps method signatures lightweight and guarantees that every structured payload has a canonical definition.

For a method returning multiple values `Result<(u64, String)>`:

```json
{
  "name": "get_info",
  "access_modifier": "view",
  "params": [],
  "returns": [
    { "name": "return_0", "type": { "primitive": "u64" } },
    { "name": "return_1", "type": { "primitive": "string" } }
  ],
  "is_async": false
}
```

For a method returning unit `Result<()>`:

```json
{
  "name": "initialize",
  "access_modifier": "public",
  "params": [],
  "returns": [],
  "is_async": false
}
```

-----

## 3\. The Logical Type System

The ABI defines types logically. SDKs must map these logical types to the specific wire format rules defined in **Section 4**.

### 3.1. Primitives (Sanitized)

We support fixed-width integers only to prevent serialization mismatches.

* **Unsigned integers:** `u8`, `u16`, `u32`, `u64`, `u128`
* **Signed integers:** `i8`, `i16`, `i32`, `i64`, `i128`
* **Other:** `bool`, `String` (UTF-8)
* **Banned:** `usize`, `isize`, `char` (platform-dependent)

### 3.2. System Types (The "Imported" Pattern)

System types like `Address` and `Amount` are defined via the **`Imported`** variant.

**Definition:** `Imported { path: "sys::Address", layout: [u8; 32] }`

#### Design Rationale

We define imports by their **System Path** and **Logical Layout**, not as Primitives.

1. **Contract Versioning:** If `Address` changes from 20 to 32 bytes, we update the logical `layout`. SDKs update automatically without parser code changes. Another option is for the SDK to fail with an indicative error, so that the developer knows they need to fetch a new ABI.
2. **Smart SDKs:** Can intercept `sys::Address` and use a `PublicKey` class (e.g., handling Base58 encoding).
3. **Dumb Clients:** Can fall back to the `layout` and treat it as a generic byte array.

-----

## 4\. Wire Format: Borsh (Active)

When `encoding: "borsh"` is set, the following strict physical rules apply.

### 4.1. Structs & Field Ordering

**Warning:** Field order is fatal.
Borsh does not write field keys to the stream. Swapping fields changes the meaning of the bytes.

* **Rule:** SDKs must serialize struct fields in the **exact order** defined in the ABI `fields` array.
* **Padding:** There is **no memory alignment padding**. `u8` followed by `u64` occupies exactly 9 bytes.

### 4.2. Enums & Discriminants

Enums are serialized as a discriminant (tag) followed by optional payload data.

#### Enum Definition Structure

```rust
pub struct AbiEnumDef {
    /// Ordered variants, preserving source order.
    pub variants: Vec<AbiVariant>,
}

pub struct AbiVariant {
    pub name: VariantName,
    pub fields: Option<AbiVariantFields>,
    pub docs: Vec<String>,
}
```

#### Discriminant Values

**The wire format discriminant is the variant's position in the `variants` vector (0, 1, 2, ...).** This matches Borsh's default serialization behavior, which writes the variant index as a `u8` byte.

**Important:** Explicit Rust discriminant values do **not** affect the ABI. A Rust enum like:

```rust
enum Status {
    Pending = 100,
    Approved = 200,
    Rejected = 300,
}
```

Will have wire format discriminants `0`, `1`, `2` (the position indices), not `100`, `200`, `300`. The explicit Rust values are for internal use only and do not affect the wire format.

#### Validation Rules

When an enum is constructed or deserialized, the following invariants are enforced:

1. **Variant count** – At most 256 variants (Borsh uses `u8` for the index)
2. **Unique variant names** – No two variants may share the same name

#### Variant Fields

Variants can carry additional payload data:

* **Unit variant:** No fields (e.g., `None`, `Empty`)
* **Tuple variant:** Positional fields serialized in order (e.g., `Some(T)`, `Pair(A, B)`)
* **Named variant:** Struct-like fields with names, serialized in declaration order (e.g., `Point { x: u32, y: u32 }`)

```json
{
  "variants": [
    { "name": "None" },
    { "name": "Some", "fields": { "tuple": [{ "primitive": "u64" }] } },
    { "name": "Complex", "fields": { "named": [
      { "name": "id", "type": { "primitive": "u32" }, "docs": [] },
      { "name": "active", "type": { "primitive": "bool" }, "docs": [] }
    ] } }
  ]
}
```

#### Wire Format

The discriminant is written first as a single `u8` byte (the variant's position index), followed immediately by the payload fields if present.

-----

## 5\. Protocol Mechanics

### 5.1. The "Implicit Result" Handshake

To standardize error handling, **all external methods return `Result<T, Error>`**, even though the ABI only captures the success type `T` in the `returns` array (see Section 2.1).

**The Wire Protocol:** The VM always prepends a **Status Byte** to the response.

#### Scenario A: Success

* **ABI Returns:** `[{ "name": "return", "type": { "primitive": "u64" } }]`
* **Raw Bytes:** `[0x00] [0x64 0x00 ...]`
  * `0x00`: **Ok** Status.
  * Rest: Payload deserialized as `u64`.

#### Scenario B: Failure

* **ABI Returns:** `[{ "name": "return", "type": { "primitive": "u64" } }]`
* **Raw Bytes:** `[0x01] [0x05 0x00 ...]`
  * `0x01`: **Err** Status.
  * Rest: Payload deserialized using the contract's registered `error_type` (e.g., `ContractError` Enum).

-----

## 6\. Rosetta Stone: Example

This example demonstrates how a logical Rust struct translates to the ABI and the final Borsh Byte Stream.

### 1. Rust Source

```rust
struct User {
    id: u64,
    active: bool,
    // System type import
    balance: Amount,
}
```

### 2. ABI Definition

```json
{
  "name": "User",
  "def": {
    "struct": {
      "fields": [
        { "name": "id", "type": { "primitive": "u64" } },
        { "name": "active", "type": { "primitive": "bool" } },
        {
          "name": "balance",
          "type": {
            "imported": {
              "path": "sys::Amount",
              // Logical fallback: Amount is physically a u128
              "layout": { "primitive": "u128" }
            }
          }
        }
      ]
    }
  }
}
```

### 3. Wire Output (Borsh)

* `id` = 1
* `active` = true
* `balance` = 100

<!-- end list -->

```text
| ID (u64)                | Active | Balance (u128)                                  |
| 01 00 00 00 00 00 00 00 | 01     | 64 00 00 00 00 00 00 00 00 00 00 00 00 00 00 00 |
```

-----

## 7\. Implementation Status

* **Current Phase:** AST-based generation.
* **Known Limitation:** Complex constant evaluation for Enum discriminants (e.g., `Variant = MY_CONST`) is not supported in the AST phase. Contracts must use integer literals (e.g., `Variant = 10`) until the migration to `BorshSchema` is complete.
* **Known Limitation:** Types defined in external crates are not yet supported. ABIs must only reference types defined inside the contract crate itself (or system-provided imports) until cross-crate resolution lands.
