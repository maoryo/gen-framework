# dynamic-codecs

Dynamic ABI-driven encoding and decoding based on ABI v1 metadata. Borsh is the
first supported codec; the crate is structured to add more encodings later. Use
the top-level API (`encode_args` / `decode_result`) for most use cases.

## Overview

This crate enables runtime encoding and decoding of values according to contract ABI
specifications, without requiring compile-time knowledge of the types. It is designed
to be consumed by CLI tooling that needs to make contract calls dynamically.

## Usage

```rust
use dynamic_codecs::{encode_args, decode_result, DynamicValue};
use gen_contract_metadata::abi::abi_v1::AbiContract;
use serde_json::json;

// Parse ABI from JSON (typically loaded from contract metadata)
let abi: AbiContract = serde_json::from_str(abi_json)?;

// Encode arguments for a method call
let args = vec![json!(42), json!("hello")];
let encoded = encode_args(&abi, "set_value", &args)?;

// Decode result from a view call
let result = decode_result(&abi, "get_value", &response_bytes)?;

// Convert to JSON for display
println!("{}", serde_json::to_string_pretty(&result.to_json())?);
```

## Supported Types

All ABI v1 types are supported:

| Type Category | Supported Types |
|---------------|-----------------|
| Primitives | `bool`, `u8`-`u128`, `i8`-`i128`, `String` |
| Collections | `[T; N]` (fixed arrays), `Vec<T>` (vectors) |
| Composites | tuples, structs, enums |
| Optional | `Option<T>` |
| Named types | Resolved via ABI `types` array |
| Imported types | Uses embedded layout |

## JSON Input Format

Arguments are provided as JSON values. The mapping from ABI types to JSON:

### Primitives

```json
// Booleans
true, false

// Integers (within JSON number range)
42, -100, 255

// Large integers (u128/i128) - use strings to preserve precision
"340282366920938463463374607431768211455"

// Strings
"hello world"
```

### Collections

```json
// Arrays and Vectors
[1, 2, 3, 4, 5]

// Tuples
[42, "hello", true]

// Options
null        // None
42          // Some(42)
"hello"     // Some("hello")
```

### Structs

```json
{
  "field1": "value1",
  "field2": 42,
  "nested": {
    "inner_field": true
  }
}
```

### Enums

```json
// Unit variant
"Active"

// Tuple variant
{"WithData": [123, "hello"]}

// Named variant
{"Config": {"enabled": true, "timeout": 30}}
```

## Error Handling

The library provides detailed error messages for common issues:

- **MethodNotFound**: Method name doesn't exist in the ABI
- **TypeNotFound**: Named type not found in ABI types array
- **ArgumentCountMismatch**: Wrong number of arguments provided
- **TypeMismatch**: JSON value doesn't match expected ABI type
- **JsonError**: JSON parsing/conversion error
- **Codec**: Error from the underlying codec implementation
- **ArrayLengthMismatch**: Fixed array has wrong number of elements
- **InvalidEnumVariant**: Unknown enum variant name
- **EnumVariantIndexOutOfRange**: Enum variant index out of valid range
- **IntegerOverflow**: Number too large for target type
- **UnexpectedEndOfInput**: Truncated/malformed bytes during decode
- **TrailingBytes**: Extra bytes remain after decoding completes
- **VectorTooLarge**: Vector length exceeds maximum allowed limit
- **RecursionDepthExceeded**: Recursion depth exceeds maximum allowed limit
- **StringTooLong**: String length exceeds maximum allowed limit
- **UnknownImportedType**: Unknown imported/system type
- **UnresolvedEmbeddedType**: Named/Imported type not resolved before processing
- **UnsupportedEncoding**: ABI encoding not supported by this crate

## DynamicValue

The `DynamicValue` enum represents any decoded value at runtime:

```rust
pub enum DynamicValue {
    Bool(bool),
    U8(u8), U16(u16), U32(u32), U64(u64), U128(u128),
    I8(i8), I16(i16), I32(i32), I64(i64), I128(i128),
    String(String),
    Array(Vec<DynamicValue>),
    Vector(Vec<DynamicValue>),
    Tuple(Vec<DynamicValue>),
    Option(Option<Box<DynamicValue>>),
    Struct { type_name: String, fields: Vec<(String, DynamicValue)> },
    Enum { type_name: String, variant: String, variant_index: u8, fields: EnumFields },
}

pub enum EnumFields {
    Unit,
    Tuple(Vec<DynamicValue>),
    Named(Vec<(String, DynamicValue)>),
}
```

Convert to JSON with `.to_json()` for serialization or display.

## API Reference

### `encode_args`

```rust
pub fn encode_args(
    abi: &AbiContract,
    method_name: &str,
    args: &[JsonValue]
) -> Result<Vec<u8>>
```

Encodes method arguments to Borsh bytes. The `args` slice must contain one JSON value
per method parameter, in declaration order.

### `encode_args_with_config`

```rust
pub fn encode_args_with_config(
    abi: &AbiContract,
    method_name: &str,
    args: &[JsonValue],
    config: &EncodeConfig,
) -> Result<Vec<u8>>
```

Encodes method arguments with custom configuration (e.g., recursion depth limits).

### `decode_result`

```rust
pub fn decode_result(
    abi: &AbiContract,
    method_name: &str,
    bytes: &[u8]
) -> Result<DynamicValue>
```

Decodes Borsh bytes to a `DynamicValue` based on the method's return type. For methods
with no return value, returns an empty tuple. For single return values, returns the
value directly.

### `decode_result_with_config`

```rust
pub fn decode_result_with_config(
    abi: &AbiContract,
    method_name: &str,
    bytes: &[u8],
    config: &DecodeConfig,
) -> Result<DynamicValue>
```

Decodes Borsh bytes with custom configuration (e.g., vector length limits, recursion depth, string length limits).

### Configuration Types

```rust
use std::num::NonZeroU32;

// All config values are guaranteed to be non-zero
let encode_config = EncodeConfig::with_limits(NonZeroU32::new(64).unwrap());
let decode_config = DecodeConfig::with_limits(
    NonZeroU32::new(10 * 1024 * 1024).unwrap(), // max_vector_length
    NonZeroU32::new(64).unwrap(),                // max_recursion_depth
    NonZeroU32::new(10 * 1024 * 1024).unwrap(), // max_string_length
);

// Access values via getters
let depth: u32 = encode_config.max_recursion_depth();
let vec_len: u32 = decode_config.max_vector_length();
```

Both config types implement `Default` and provide `new()` and `with_limits()` constructors.
All configuration values use `NonZeroU32` to prevent invalid configurations and match Borsh's u32 length prefixes.

## Integration Example

Typical CLI usage pattern:

```rust
use dynamic_codecs::{decode_result, encode_args};
use gen_contract_metadata::abi::abi_v1::AbiContract;
use serde_json::{json, Value};

fn call_contract(
    abi_json: &str,
    method: &str,
    args: Vec<Value>,
) -> Result<Value, Box<dyn std::error::Error>> {
    // Parse ABI
    let abi: AbiContract = serde_json::from_str(abi_json)?;

    // Encode arguments
    let encoded = encode_args(&abi, method, &args)?;

    // Send to contract (implementation depends on transport layer)
    let response_bytes = send_to_contract(&encoded)?;

    // Decode response
    let result = decode_result(&abi, method, &response_bytes)?;

    // Return as JSON
    Ok(result.to_json())
}
```
