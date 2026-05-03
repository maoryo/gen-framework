# Contract Macro User Guide

This guide explains what the `#[contract]` macro does "behind the scenes" and how to use
the generated infrastructure in your smart contracts.

## Table of Contents

1. [Overview](#overview)
2. [Contract Structure](#contract-structure)
3. [Entry Point Attributes](#entry-point-attributes)
4. [Generated Infrastructure](#generated-infrastructure)
5. [Cross-Component Communication](#cross-component-communication)
6. [Callbacks](#callbacks)
7. [Storage Management](#storage-management)
8. [Error Handling](#error-handling)

## Overview

The `#[contract]` macro transforms a Rust module containing component definitions into a
fully-functional GVM smart contract. It automatically generates:

- **Entry points** - FFI wrappers that the GVM runtime calls
- **Routers** - Type-safe method invocation for cross-component calls
- **Clients** - Convenient access to component methods
- **Installers** - Infrastructure for deploying and installing components
- **ABI** - JSON metadata for external interaction

## Contract Structure

A contract consists of a root module with one or more component modules:

```rust
use gen_macros::contract;

#[contract]
pub mod fungible_token {
    pub mod root {
        // Root component - manages contract state
    }

    pub mod issuer {
        // Non-root component - can mint tokens
    }

    pub mod holder {
        // Non-root component - holds token balances
    }
}
```

### Component Types

| Type     | Module Name | Lifecycle Method | Role Index |
|----------|-------------|------------------|------------|
| Root     | `root`      | `#[deploy]`      | 0          |
| Non-root | Any other   | `#[install]`     | 1, 2, 3... |

## Entry Point Attributes

### `#[deploy]` - Root Deployment

Used only in the root module. Called once when the contract is first deployed.

```rust
pub mod root {
    pub struct FungibleTokenRoot {
        total_supply: u64,
        name: String,
    }

    impl FungibleTokenRoot {
        #[deploy]
        pub async fn deploy(name: String, initial_supply: u64) -> Result<Self> {
            Ok(Self {
                total_supply: initial_supply,
                name,
            })
        }
    }
}
```

**Requirements:**
- Must return `Result<Self>`
- Struct fields are automatically saved to storage after deployment

### `#[installation_request]` - Root Installation Request

Used only in the root module. Called when a non-root component is installed.

```rust
impl FungibleTokenRoot {
    #[installation_request]
    pub async fn installation_request(
        &mut self,
        component_type: FungibleTokenComponents,
    ) -> Result<Metadata> {
        // Validate request, return installation config
    }
}
```

**Note:** If a contract has no non-root components, `#[installation_request]` is unnecessary and its entry point is not generated.

**Requirements:**
- Must be `async`
- First parameter must be `&mut self`
- Second parameter must be the contract's `Components` enum
- Must return `Result<T>` where `T` is chosen by the contract author and can be any concrete type (e.g., `Result<Metadata>` or `Result<()>`); `Result<T>` is a placeholder—see the examples above for concrete usage.

### `#[install]` - Component Installation

Used in non-root modules. Called when installing a new instance of the component.

```rust
pub mod holder {
    pub struct FungibleTokenHolder {
        balance: u64,
    }

    impl FungibleTokenHolder {
        #[install]
        pub async fn install(
            _irv: Metadata,
            initial_balance: u64,
        ) -> Result<Self> {
            Ok(Self { balance: initial_balance })
        }
    }
}
```

**Requirements:**
- First parameter must match the inner success type `T` of the root `#[installation_request]` return type `Result<T, E>` (not the `Result<T, E>` itself); the `#[install]` function still returns `Result<Self, E>` (or `Result<Self>`), so the parameter corresponds to `T`.
- Must return `Result<Self>`

### `#[view]` - Read-Only Methods

Public methods that don't modify state.

```rust
#[view]
pub fn get_balance(&self) -> Result<u64> {
    Ok(self.balance)
}
```

### `#[owner]` - Owner-Only Methods

Restricted to calls from the component owner.

```rust
#[owner]
pub async fn configure(&mut self, setting: bool) -> Result<()> {
    self.enabled = setting;
    Ok(())
}
```

### `#[public]` - Public Methods

Public methods that may modify state.

```rust
#[public]
pub async fn transfer(&mut self, to: GvmComponentId, amount: u64) -> Result<()> {
    // Transfer logic...
    Ok(())
}
```

Inside component `impl` blocks, plain `pub` methods are not treated as ABI entrypoints.
Every public-facing contract method must be explicitly marked with one of
`#[view]`, `#[public]`, `#[private]`, `#[owner]`, `#[deploy]`, `#[install]`, or
`#[installation_request]`. If you intentionally want a public Rust helper that is
not a contract entrypoint, annotate it with `#[genie::allow_pub_on_non_entrypoint]`.

Conversely, any method marked with an entrypoint attribute must also be declared `pub`.
Non-`pub` methods are treated as internal Rust helpers and should not carry entrypoint attributes.

### `#[private]` - Internal Methods

Only callable by other components in the same contract. Used for callbacks.

```rust
#[private]
pub async fn on_transfer_complete(
    &mut self,
    result: CallbackResult<()>,
    amount: u64,
) -> Result<()> {
    // Handle callback...
    Ok(())
}
```

### `#[gas]` - Gas Configuration

Set gas limits on any entry point:

```rust
// Inline style
#[view(min_gas = 1000, max_gas = 10000)]
pub fn get_data(&self) -> Result<Data> { ... }

// Separate attribute
#[gas(min_gas = 1000, max_gas = 10000)]
#[public]
pub async fn process(&mut self) -> Result<()> { ... }
```

## Generated Infrastructure

### Client Methods Overview

The contract macro generates three client methods for cross-component communication:

| Method | Returns | Use Case |
|--------|---------|----------|
| `Self::client(dest)` | Component's `EntryRouter` | Call same component type |
| `Self::contract_client(dest)` | Full contract client | Call any component type |
| `Self::root_client()` | Root's `EntryRouter` | Call root component (convenience) |

### Self::client(destination)

Creates a **component-scoped client** for calling the same component type at the destination.

```rust
impl FungibleTokenHolder {
    #[public]
    pub async fn transfer_to_holder(&self, target_holder: GvmComponentId, amount: u64) -> Result<()> {
        // Call the same component type (holder)
        Self::client(target_holder)
            .remote  // Use remote router for async calls
            .receive(amount)
            .await?;

        Ok(())
    }
}
```

This returns only the router for the current component type (e.g., `HolderEntryRouter` when called from a `Holder` component), providing a focused API for same-component-type communication.

### Self::contract_client(destination)

Creates a **full contract client** for calling any component type at the destination.

```rust
impl FungibleTokenRoot {
    #[public]
    pub async fn call_holder(&self) -> Result<u64> {
        // Get holder's component ID
        let holder_id = /* ... */;

        // Create contract client and call method on different component type
        let balance = Self::contract_client(holder_id)
            .holder  // Access holder's router
            .remote  // Use remote router for async calls
            .get_balance()
            .await?;

        Ok(balance)
    }
}
```

**Contract Client Structure:**

```rust
// Generated contract client type
FungibleTokenClient {
    root: RootEntryRouter,    // Root component router
    holder: HolderEntryRouter, // Holder component router
    issuer: IssuerEntryRouter, // Issuer component router
}

// Each router has:
router.local   // Sync calls (same entity only)
router.remote  // Async calls (any entity)
router.callbacks // Typed callbacks for private methods

// Builder methods on local/remote routers return configured router wrappers:
router.local.with_options(...)
router.remote.with_delegated_owner(...)
```

### Self::callbacks()

Access typed callbacks for registering with async operations.

```rust
impl FungibleTokenHolder {
    #[public]
    pub async fn transfer_with_callback(&mut self, amount: u64) -> Result<()> {
        let remote_holder = /* ... */;

        // Initiate call with callback (same component type, use Self::client)
        Self::client(remote_holder)
            .remote
            .transfer(amount)
            .on_result(Self::callbacks().on_transfer_result, amount)
            .await?;

        Ok(())
    }

    #[private]
    pub async fn on_transfer_result(
        &mut self,
        result: CallbackResult<()>,
        amount: u64,
    ) -> Result<()> {
        match result {
            Ok(()) => { /* Success */ }
            Err(e) => { /* Handle error */ }
        }
        Ok(())
    }
}
```

### Self::context()

Access the current operation context. Returns a `CurrentOperationContext` with these fields:

| Field | Type | Description |
|-------|------|-------------|
| `from` | `CallerIdentity` | The caller - either a `Signer` (external account) or `Component` |
| `to` | `GvmComponentId` | The component being called (this component) |

```rust
#[view]
pub fn who_called_me(&self) -> Result<CallerIdentity> {
    let ctx = Self::context();
    Ok(ctx.from) // The caller identity
}
```

### Self::root_component() / Self::root_client()

Access the root component from non-root components.

- `Self::root_component()` - Returns the `GvmComponentId` of the root component
- `Self::root_client()` - Returns a router for calling root component methods (infallible)

```rust
impl FungibleTokenHolder {
    #[view]
    pub fn get_total_supply(&self) -> Result<u64> {
        // root_client() returns the router directly (not a Result)
        let root_client = Self::root_client();
        root_client
            .local
            .get_total_supply()
    }
}
```

## Cross-Component Communication

### Same Component Type Calls

When calling the same component type, use `Self::client()`:

```rust
// In a Holder component, call another Holder
let result = Self::client(other_holder_id)
    .remote  // No need to specify .holder - client is already holder-scoped
    .transfer(amount)
    .await?;
```

### Cross Component Type Calls

When calling a different component type, use `Self::contract_client()`:

```rust
// In Root component, call a Holder component
let result = Self::contract_client(holder_id)
    .holder  // Specify which component type
    .remote
    .get_balance()
    .await?;
```

### Local vs Remote Calls

```rust
// Use .local for synchronous same-entity calls
let result = Self::contract_client(component_id)
    .holder
    .local
    .get_balance()?;

// Use .remote for asynchronous calls (any entity)
let result = Self::contract_client(component_id)
    .holder
    .remote
    .transfer(amount)
    .await?;
```

### Router-Scoped Call Configuration

Generated `.local` and `.remote` routers also expose a builder layer for attaching per-call configuration without changing the method signatures themselves.

```rust
let result = Self::contract_client(component_id)
    .holder
    .remote
    .with_delegated_owner(holder_ref)
    .transfer(amount)
    .await?;
```

Available builder methods:

- `.with_options(CallOptions)` for attaching a pre-built `CallOptions` value or composing several router-scoped settings before the call is made, including the raw `UserOperationMetadata::into()` escape hatch.
- `.with_delegated_access(UserDelegatedAccessModifierContainer)` for attaching an explicit delegated-access container directly.
- `.with_delegated_owner(scope)` for the common shorthand that grants Owner authority scoped to one target component.

These methods return configured router wrappers such as `HolderEntryLocalRouterConfigured` and `HolderEntryRemoteRouterConfigured`.

### Delegated Access Scope Targets

This section is relevant specifically to `.with_delegated_owner(scope)`. The
`.with_delegated_access(...)` builder takes an explicit
`UserDelegatedAccessModifierContainer`, so it does not use
`DelegatedAccessScopeTarget`.

For `.with_delegated_owner(scope)`, the macro-generated type system supports
strongly-typed scope values instead of forcing every caller to pass a raw
component ID.

You can pass:

- raw `GvmComponentId`
- generated self-ref types
- generated component-level contract ref types

That works because the macro generates `DelegatedAccessScopeTarget` impls for those wrapper types.

## Callbacks

Callbacks allow handling the result of asynchronous operations.

### Callback Types

| Callback Type   | First Parameter      | When Called                |
|-----------------|----------------------|----------------------------|
| `on_result`     | `CallbackResult<T>`  | Always (success or error)  |
| `on_success`    | `T` (success value)  | Only on success            |
| `on_error`      | `GvmError`           | Only on error              |

### Registering Callbacks

```rust
// Register callback when making async call to different component type
let future = Self::contract_client(target)
    .holder
    .remote
    .process(data)
    .on_result(Self::callbacks().on_process_complete, extra_data);

future.await?;

// Or for same component type calls
let future = Self::client(target)
    .remote
    .process(data)
    .on_result(Self::callbacks().on_process_complete, extra_data);

future.await?;
```

### Callback Signature

```rust
#[private]
pub async fn on_process_complete(
    &mut self,
    result: CallbackResult<ProcessOutput>,  // Result type
    extra_data: ExtraData,                   // Additional args
) -> Result<()> {
    // Handle result...
    Ok(())
}
```

## Storage Management

The macro automatically manages component storage:

### For `&self` Methods

Storage is loaded before execution. No save after.

### For `&mut self` Methods

Storage is loaded before execution and saved after.

### For `#[deploy]` / `#[install]`

The returned `Self` is automatically saved to storage.

### Manual Storage Access

```rust
use genie::prelude::Storage;

// Load component state (uses default key based on type)
let state: MyComponent = Storage::load_self()?;

// Save component state (uses default key based on type)
Storage::save_self(&state)?;
```

### Custom Key Storage

For storing additional data beyond the component's main state, use key-based storage:

```rust
use genie::prelude::{Storage, StorageKey};

// Create a storage key from bytes
let user_key = StorageKey::new(user_id.to_le_bytes().to_vec());

// Save data with a custom key
let user_balance = UserBalance { amount: 1000 };
Storage::save_by_key(user_key.clone(), user_balance)?;

// Load data by key
let loaded: UserBalance = Storage::load_by_key(user_key.clone())?;

// Check if key exists
let exists: bool = Storage::exists_by_key::<UserBalance>(user_key.clone())?;

// Delete by key
Storage::delete_by_key::<UserBalance>(user_key)?;
```

### Storage Methods Summary

| Method | Description |
|--------|-------------|
| `Storage::load_self::<T>()` | Load component state (auto-keyed by type) |
| `Storage::save_self(&obj)` | Save component state (auto-keyed by type) |
| `Storage::load::<T>()` | Load any type using default key |
| `Storage::save(&obj)` | Save any type using default key |
| `Storage::load_by_key::<T>(key)` | Load by custom `StorageKey` |
| `Storage::save_by_key(key, obj)` | Save with custom `StorageKey` |
| `Storage::exists_by_key::<T>(key)` | Check if key exists |
| `Storage::delete_by_key::<T>(key)` | Delete by key |

### Automatic Storage Behavior

The macro automatically manages loading and saving your component struct based on method signatures:

| Method Type | Before Execution | After Execution |
|-------------|------------------|-----------------|
| `&self` methods | Component struct loaded from storage | No save (read-only) |
| `&mut self` methods | Component struct loaded from storage | Component struct saved to storage |
| `#[deploy]` / `#[install]` | N/A (struct is being created) | Returned `Self` saved to storage |

**Async/Await Behavior:** For async methods, storage is automatically saved before each `.await` point (yielding execution) and re-loaded to the latest state when execution resumes. This ensures your component sees the most up-to-date state after awaiting, as other activations may have modified the storage while your method was suspended.

## Error Handling

### Component Error Types

Define custom errors with `#[error_type]`:

```rust
#[error_type]
#[derive(Error, Debug, Clone, BorshSerialize, BorshDeserialize, GvmErrorType)]
pub enum HolderError {
    #[error("Insufficient balance: have {have}, need {need}")]
    InsufficientBalance { have: u64, need: u64 },

    #[error("Transfer failed")]
    TransferFailed,
}
```

### Using Custom Errors

```rust
#[public]
pub fn transfer(&mut self, amount: u64) -> Result<()> {
    if self.balance < amount {
        return Err(HolderError::InsufficientBalance {
            have: self.balance,
            need: amount,
        }.into());
    }
    // ...
    Ok(())
}
```

### Parsing Errors in Callbacks

When handling errors in callbacks, use `try_as()` to convert `GvmError` back to the
original error type:

```rust
use genie::{CallbackResult, GvmError};

#[private]
pub fn on_transfer_result(
    &mut self,
    result: CallbackResult<()>,
    amount: u64,
) -> Result<()> {
    match result {
        Ok(()) => {
            // Transfer succeeded
            Debug::log("Transfer completed successfully");
        }
        Err(err) => {
            // Use try_as() to extract the original error type
            match err.try_as() {
                Some(HolderError::InsufficientBalance { have, need }) => {
                    Debug::log(format!("Insufficient funds: have {have}, need {need}"));
                    // Handle insufficient balance...
                }
                _ => {
                    Debug::log(format!("Transfer failed with error: {err:?}"));
                }
            }
        }
    }
    Ok(())
}
```

### Error-Only Callbacks

For callbacks that only handle errors, use `GvmError` directly:

```rust
#[private]
pub fn on_transfer_error(err: GvmError, amount: u64) -> Result<()> {
    // Match on specific error variants using try_as()
    match err.try_as() {
        Some(FungibleTokenError::InsufficientFunds { available, required }) => {
            Debug::log(format!(
                "Insufficient funds: available={available}, required={required}"
            ));
            // Return your own error type
            Err(MyError::TransferFailed { available, required }.into())
        }
        Some(FungibleTokenError::Unauthorized) => {
            Debug::log("Unauthorized transfer attempt");
            Err(MyError::Unauthorized.into())
        }
        None => {
            // Unknown error type - log and propagate
            Debug::log(format!("Unknown error: {err:?}"));
            Err(err.into())
        }
    }
}
```

### Error Type Checking

Use `is::<T>()` to check if an error is of a specific type without extracting it:

```rust
if err.is::<HolderError>() {
    // Handle holder-specific errors
} else if err.is::<FungibleTokenError>() {
    // Handle token-specific errors
}
```

## Complete Example

```rust
use gen_macros::contract;
use genie::prelude::*;

#[contract]
pub mod token {
    pub mod root {
        use super::*;

        pub struct TokenRoot {
            name: String,
            total_supply: u64,
        }

        impl TokenRoot {
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: TokenComponents,
            ) -> Result<()> {
                Ok(())
            }

            #[deploy]
            pub async fn deploy(name: String) -> Result<Self> {
                Ok(Self {
                    name,
                    total_supply: 0,
                })
            }

            #[view]
            pub fn get_name(&self) -> Result<String> {
                Ok(self.name.clone())
            }

            #[owner]
            pub async fn mint(&mut self, amount: u64) -> Result<()> {
                self.total_supply = self.total_supply
                    .checked_add(amount)
                    .ok_or(GenieError::Overflow)?;
                Ok(())
            }
        }
    }

    pub mod holder {
        use super::*;

        pub struct TokenHolder {
            balance: u64,
        }

        impl TokenHolder {
            #[install]
            pub async fn install(
                _: (),
            ) -> Result<Self> {
                Ok(Self { balance: 0 })
            }

            #[view]
            pub fn get_balance(&self) -> Result<u64> {
                Ok(self.balance)
            }

            #[public]
            pub async fn receive(&mut self, amount: u64) -> Result<()> {
                self.balance = self.balance
                    .checked_add(amount)
                    .ok_or(GenieError::Overflow)?;
                Ok(())
            }
        }
    }
}
```
