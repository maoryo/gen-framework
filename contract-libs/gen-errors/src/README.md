# Gen Error Handling Architecture

This document describes the error handling system used throughout the Gen codebase.

## Overview

The Gen error handling system provides a flexible, hierarchical approach to error management that works across both standard and `no_std` environments. It enables type-safe error propagation while maintaining compatibility with serialization boundaries and foreign function interfaces.

## Core Concepts

### 1. GvmErrorDetails: Universal Error Representation

`GvmErrorDetails` is the foundational error type used throughout the system:

```rust
pub struct GvmErrorDetails {
    /// Numeric error code scoped to a "product" unit (Contract, UserCodeSystem, Kernel, etc.)
    /// Different modules use different code ranges to avoid conflicts
    pub code: u16,

    /// Short name of the error (typically the enum variant name)
    /// Examples: "InsufficientFunds", "OutOfGas", "SerializationError"
    pub name: String,

    /// Human-readable error message with specific details for this error instance
    /// Example: "Insufficient funds (available: 100, required: 150)"
    pub msg: String,

    /// Optional serialized representation of the original error for perfect reconstruction
    /// Enables round-trip conversion: Error → GvmErrorDetails → Error
    pub serialized_data: Option<Vec<u8>>,
}
```

**Why `GvmErrorDetails`?**
- **Serializable**: Can cross boundaries that require serialization (FFI, network, storage)
- **Type-erased**: Holds errors from unknown modules without requiring `dyn Trait`
- **ABI-compatible**: Works across different compilation units without ABI concerns
- **Uniform**: Provides a consistent representation for all error types in the system
- **Perfect Reconstruction**: Can reconstruct the original typed error via `TryFrom`

### 2. Hierarchical Error Architecture

The system uses a layered error hierarchy where each module defines its own error enum using the `thiserror` crate:

```mermaid
graph TD
    A[GvmError<br/>Top-level error<br/>Storage & RPC] --> B[ExecutionError<br/>VM execution layer]
    A --> C[KernelError<br/>OS kernel layer]
    B --> D[GenieError<br/>Contract framework]
    B --> E[LoaderError<br/>Binary loading]
    D --> F[FungibleTokenError<br/>Application logic]
    D --> G[YourContractError<br/>Application logic]

    style A fill:#ff6b6b
    style B fill:#feca57
    style C fill:#feca57
    style D fill:#48dbfb
    style E fill:#48dbfb
    style F fill:#1dd1a1
    style G fill:#1dd1a1
```

**Color Key:**
- 🔴 **Red** (GvmError): System-wide top-level error
- 🟡 **Yellow** (Execution/Kernel): Infrastructure layer errors
- 🔵 **Blue** (Genie/Loader): Framework layer errors
- 🟢 **Green** (Application): Application-specific errors

## Error Conversion Pattern

### The `From` Trait Implementation

Each error type in the system implements two key conversions:

1. **Conversion to parent error type** (up the call stack)
2. **Conversion to `GvmErrorDetails`** (universal representation)

```mermaid
graph LR
    A[FungibleTokenError] -->|From trait| B[GenieError]
    B -->|From trait| C[ExecutionError]
    C -->|From trait| D[GvmError]

    A -.->|Direct conversion| E[GvmErrorDetails]
    B -.->|Direct conversion| E
    C -.->|Direct conversion| E
    D -.->|Contains| E

    style E fill:#dfe6e9,stroke:#2d3436,stroke-width:3px
```

### Implementation Example

Here's how errors are defined using the `GvmErrorType` macro:

```rust
use borsh::{BorshSerialize, BorshDeserialize};
use gen_types_macros::GvmErrorType;
use genie::error_type;
use thiserror::Error;

// Application-level error with automatic code generation
#[error_type]  // Generates GenieError conversions
#[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
pub enum FungibleTokenError {
    // Struct variant with named fields for rich context
    #[error("Insufficient funds (available: {available}, required: {required})")]
    InsufficientFunds {
        available: AmountInSubunits,
        required: AmountInSubunits,
    },

    // Tuple variant with unnamed fields
    #[error("Amount must be greater than 0 (got: {0})")]
    AmountMustBeGreaterThanZero(AmountInSubunits),

    // Unit variant with no data
    #[error("Minting is disabled")]
    MintingDisabled,
}

// The GvmErrorType macro automatically generates:
// - pub fn code(&self) -> u16           // Auto-incremented: 1000, 1001, 1002, ...
// - pub fn name(&self) -> &str           // Returns variant name as string
// - impl From<FungibleTokenError> for GvmErrorDetails  // With serialized_data for reconstruction
// - impl TryFrom<GvmErrorDetails> for FungibleTokenError  // Perfect reconstruction

// The #[error_type] macro automatically generates:
// - impl From<FungibleTokenError> for GenieError
// - impl TryFrom<GenieError> for FungibleTokenError
```

**Key Benefits of the Macro Approach:**
- ✅ **No boilerplate**: All conversion code is generated automatically
- ✅ **Auto-incremented codes**: Codes start at 1000 and increment for each variant
- ✅ **Perfect reconstruction**: `serialized_data` enables full round-trip conversion
- ✅ **Type safety**: Compile-time verification of all conversions
- ✅ **Support for all variant types**: Unit, tuple, and struct variants (named fields)

### Parent Error Definition

Parent error types like `GenieError` embed child errors as `GvmErrorDetails`:

```rust
use borsh::{BorshSerialize, BorshDeserialize};
use gen_types_macros::GvmErrorType;
use thiserror::Error;

#[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
pub enum GenieError {
    /// Application-defined errors wrapped as GvmErrorDetails
    /// The #[error_type] macro converts your error to this variant
    #[error("Application error: {0}")]
    Custom(GvmErrorDetails),

    /// Framework-specific errors
    #[error("Component call error: {0}")]
    ComponentCallError(String),

    #[error("Storage error: {0}")]
    StorageError(String),

    // ... other framework errors
}

// With #[error_type] on your error:
// impl From<YourError> for GenieError {
//     fn from(err: YourError) -> Self {
//         GenieError::Custom(err.into())  // Auto-generated
//     }
// }
```

The `Custom(GvmErrorDetails)` variant acts as a universal container for all application-defined errors, with the `serialized_data` field enabling perfect reconstruction of the original typed error.

## Error Flow Example

Here's how an error propagates through the system:

```mermaid
sequenceDiagram
    participant App as Application<br/>(FungibleToken)
    participant Fw as Framework<br/>(Genie)
    participant VM as VM<br/>(Execution)
    participant Sys as System<br/>(GvmError)

    App->>App: transfer() fails
    Note over App: InsufficientBalance
    App->>Fw: Err(FungibleTokenError)
    Note over Fw: Auto-converts via From trait
    Fw->>Fw: GenieError::Custom(GvmErrorDetails)
    Fw->>VM: Err(GenieError)
    Note over VM: Auto-converts via From trait
    VM->>VM: ExecutionError::ApplicationError(GvmErrorDetails)
    VM->>Sys: Err(ExecutionError)
    Note over Sys: Auto-converts via From trait
    Sys->>Sys: GvmError::Execution(GvmErrorDetails)
    Note over Sys: Stored and returned to caller
```

## Error Code Ranges

Error codes are automatically assigned by the `GvmErrorType` macro, starting from 1000 and incrementing for each variant:

```rust
#[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
pub enum MyError {
    #[error("Error one")]
    ErrorOne,      // code = 1000

    #[error("Error two")]
    ErrorTwo,      // code = 1001

    #[error("Error three")]
    ErrorThree,    // code = 1002
}
```

Different error types will have overlapping codes, but this is fine because errors are distinguished by their type, not just their code. The code is primarily used for logging and debugging within a specific error type.

## Perfect Error Reconstruction

One of the key features of the system is **perfect error reconstruction**. When an error is converted to `GvmErrorDetails`, the original error is serialized into the `serialized_data` field:

```rust
// Original typed error with all its data
let original = FungibleTokenError::InsufficientFunds {
    available: AmountInSubunits(100),
    required: AmountInSubunits(150),
};

// Convert to type-erased GvmErrorDetails
let gvm_error: GvmErrorDetails = original.clone().into();
// gvm_error.serialized_data contains the Borsh-serialized original error

// Perfectly reconstruct the original error with all its data!
let reconstructed: FungibleTokenError = gvm_error.try_into().unwrap();

assert_eq!(reconstructed, original);
```

This enables:
- **Error forwarding**: Errors can be serialized, sent across boundaries, and reconstructed
- **Type recovery**: Even after type erasure, the original typed error can be recovered
- **Data preservation**: All contextual data (amounts, addresses, etc.) is preserved
- **Pattern matching**: Reconstructed errors can be pattern-matched like the original

## Macro System

The Gen error handling system uses two macros:

### 1. `#[derive(GvmErrorType)]` - GVM-Level Error Handling

This macro generates the core error handling infrastructure:

```rust
use gen_types_macros::GvmErrorType;

#[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
pub enum MyError {
    // ... variants
}
```

**Generates:**
- `pub fn code(&self) -> u16` - Auto-incremented codes starting at 1000
- `pub fn name(&self) -> &str` - Returns variant name as string
- `impl From<MyError> for GvmErrorDetails` - Converts with serialization
- `impl TryFrom<GvmErrorDetails> for MyError` - Reconstructs from serialized data

### 2. `#[error_type]` - Genie Framework Integration

For errors in Genie contracts, add this attribute to also generate GenieError conversions:

```rust
use genie::error_type;

#[error_type]  // Add this line
#[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
pub enum MyContractError {
    // ... variants
}
```

**Additionally Generates:**
- `impl From<MyContractError> for GenieError` - Wraps in `GenieError::Custom`
- `impl TryFrom<GenieError> for MyContractError` - Extracts from `GenieError::Custom`

**Validation**: The `#[contract]` macro enforces that at most one error type per component has the `#[error_type]` attribute, ensuring well-defined error handling for component calls.

## Best Practices

### 1. Define Errors at Module Boundaries

Each module should define its own error enum using the `GvmErrorType` macro:

```rust
use borsh::{BorshSerialize, BorshDeserialize};
use gen_types_macros::GvmErrorType;
use thiserror::Error;

#[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
pub enum MyModuleError {
    // Use struct variants for rich contextual information
    #[error("Operation failed: {details}")]
    OperationFailed { details: String },

    // Tuple variants work too
    #[error("Invalid input: {0}")]
    InvalidInput(String),

    // Unit variants for simple errors
    #[error("Resource not found")]
    NotFound,

    // Wrap lower-level errors as GvmErrorDetails
    #[error("Database error: {0}")]
    DatabaseError(GvmErrorDetails),
}

// For Genie contracts, also add #[error_type]:
// #[error_type]
// #[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
// pub enum MyContractError { ... }
```

### 2. Use the `GvmErrorType` Macro

The `GvmErrorType` derive macro automatically generates all required methods and conversions:

```rust
use borsh::{BorshSerialize, BorshDeserialize};
use gen_types_macros::GvmErrorType;
use thiserror::Error;

#[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
pub enum MyModuleError {
    #[error("Operation failed: {details}")]
    OperationFailed { details: String },

    #[error("Invalid input: {0}")]
    InvalidInput(String),

    // Wrap lower-level errors by delegating to their GvmErrorDetails
    #[error("Database error: {0}")]
    DatabaseError(GvmErrorDetails),
}

// The macro generates:
// - code() method with auto-incremented codes (1000, 1001, 1002)
// - name() method returning variant names
// - From<MyModuleError> for GvmErrorDetails with serialized_data
// - TryFrom<GvmErrorDetails> for MyModuleError for perfect reconstruction
```

**For Genie Framework Errors**, add the `#[error_type]` attribute to also generate GenieError conversions:

```rust
use genie::error_type;

#[error_type]  // Generates From/TryFrom for GenieError
#[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
pub enum MyContractError {
    // ... variants
}
```

### 3. Use the `?` Operator with Macro-Generated Conversions

The `?` operator automatically converts errors using the `From` implementations generated by the macros:

```rust
pub fn my_function() -> Result<Data, GenieError> {
    // The #[error_type] macro generated From<FungibleTokenError> for GenieError
    // So this automatically converts FungibleTokenError to GenieError
    let balance = token_contract.get_balance()?;

    // GenieError has a From<borsh::io::Error> implementation
    let serialized = borsh::to_vec(&balance)?;

    Ok(Data { serialized })
}

// You can also pattern match on reconstructed errors
pub fn handle_error(err: GenieError) {
    // Try to extract the specific error type
    if let Ok(token_err) = TryInto::<FungibleTokenError>::try_into(err.clone()) {
        match token_err {
            FungibleTokenError::InsufficientFunds { available, required } => {
                println!("Need {required}, but only have {available}");
            }
            _ => {}
        }
    }
}
```

### 4. Provide Rich Context with Struct Variants

Use struct variants (named fields) to provide rich contextual information:

```rust
use borsh::{BorshSerialize, BorshDeserialize};
use gen_types_macros::GvmErrorType;
use genie::error_type;
use thiserror::Error;

#[error_type]
#[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
pub enum TransferError {
    // Struct variant with named fields - best for rich context
    #[error("Insufficient balance (required: {required}, available: {available})")]
    InsufficientBalance { required: u64, available: u64 },

    // Multiple contextual fields
    #[error("Transfer to {recipient} failed: {reason}")]
    TransferFailed { recipient: String, reason: String },

    // Tuple variant - good for single values
    #[error("Invalid amount: {0}")]
    InvalidAmount(u64),

    // Unit variant - simple errors
    #[error("Transfer limit exceeded")]
    LimitExceeded,
}
```

**Benefits of struct variants:**
- Self-documenting field names
- Better IDE autocomplete
- Easier pattern matching
- More readable error construction
- All data preserved in `serialized_data` for perfect reconstruction

## Architecture Advantages

### ✅ **Type Safety**
- Strong typing at module boundaries
- Compile-time verification of error handling
- No runtime type checking needed

### ✅ **Flexibility**
- Supports both flat and hierarchical error structures
- Can mix specific error variants with generic `GvmErrorDetails` variants
- Easy to add new error types

### ✅ **Serialization**
- `GvmErrorDetails` is fully serializable (derives `BorshSerialize`)
- Works across FFI boundaries
- Can be stored in databases and sent over networks

### ✅ **Ergonomics**
- Works seamlessly with the `?` operator
- `thiserror` generates `Display` implementations
- Clear error messages with context

### ✅ **no_std Compatible**
- Uses `alloc::string::String` instead of `std::string::String`
- Works in embedded and WebAssembly environments
- No dependency on standard library

## Example: Complete Error Implementation

Here's a complete example showing all the pieces working together:

```rust
use borsh::{BorshSerialize, BorshDeserialize};
use gen_types_macros::GvmErrorType;
use genie::error_type;
use thiserror::Error;

// 1. Define the error enum with macros - no manual boilerplate needed!
#[error_type]  // For Genie contracts: generates From/TryFrom for GenieError
#[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
pub enum WalletError {
    // Struct variant with named fields for rich context
    #[error("Insufficient funds (required: {required}, available: {available})")]
    InsufficientFunds { required: u64, available: u64 },

    // Tuple variant
    #[error("Invalid address: {0}")]
    InvalidAddress(String),

    // Wraps another error as GvmErrorDetails - special handling by macro
    #[error("Transaction failed: {0}")]
    TransactionError(GvmErrorDetails),
}

// That's it! The macros automatically generate:
// ✅ code() method (returns 1000, 1001, 1002 for the variants)
// ✅ name() method (returns "InsufficientFunds", "InvalidAddress", etc.)
// ✅ From<WalletError> for GvmErrorDetails (with serialized_data)
// ✅ TryFrom<GvmErrorDetails> for WalletError (perfect reconstruction)
// ✅ From<WalletError> for GenieError (via #[error_type])
// ✅ TryFrom<GenieError> for WalletError (via #[error_type])

// 2. Use in functions with ? operator
pub fn send_funds(to: &str, amount: u64) -> Result<(), WalletError> {
    let balance = get_balance()?; // Auto-converts errors

    if amount > balance {
        return Err(WalletError::InsufficientFunds {
            required: amount,
            available: balance,
        });
    }

    transfer(to, amount)?; // Auto-converts errors
    Ok(())
}

// 3. Perfect error reconstruction example
pub fn reconstruct_error_example(gvm_error: GvmErrorDetails) -> Result<(), &'static str> {
    // Can perfectly reconstruct the original typed error
    let wallet_error: WalletError = gvm_error.try_into()?;

    // Now we have the full typed error with all its data!
    match wallet_error {
        WalletError::InsufficientFunds { required, available } => {
            println!("Need {required}, have {available}");
        },
        _ => {}
    }
    Ok(())
}
```

## Summary

The Gen error handling system provides:

- **Unified representation** via `GvmErrorDetails` for all errors
- **Zero-boilerplate** error definitions using `#[derive(GvmErrorType)]`
- **Perfect reconstruction** via `TryFrom` and `serialized_data`
- **Type-safe propagation** through hierarchical error enums
- **Automatic conversion** using Rust's `From` trait and macros
- **Rich context** in error messages with struct variants (named fields)
- **Serialization support** for crossing boundaries (Borsh)
- **no_std compatibility** for embedded environments
- **Framework integration** via `#[error_type]` for Genie contracts

### Macro-Generated Code

For every error enum with `#[derive(GvmErrorType)]`, you automatically get:

✅ **`code()`** - Auto-incremented error codes
✅ **`name()`** - Variant names as strings
✅ **`From<Error> for GvmErrorDetails`** - Type erasure with serialization
✅ **`TryFrom<GvmErrorDetails> for Error`** - Perfect reconstruction

And with `#[error_type]`:

✅ **`From<Error> for GenieError`** - Framework integration
✅ **`TryFrom<GenieError> for Error`** - Type recovery

This architecture allows the system to maintain both type safety and flexibility while working across diverse compilation units and execution environments, all with minimal boilerplate.
