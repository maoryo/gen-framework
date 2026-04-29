# gen-macros

Procedural macros for the Genie smart contract framework.

## Overview

This crate provides the `#[contract]` procedural macro and associated attribute macros
that transform annotated Rust modules into fully-functional GVM smart contracts with
automatically generated infrastructure.

## Architecture

The contract macro operates in three phases:

```text
┌─────────────────┐     ┌─────────────────┐     ┌─────────────────┐
│   Phase 1       │     │   Phase 2       │     │   Phase 3       │
│   PARSING       │ ──> │   VALIDATION    │ ──> │   GENERATION    │
│                 │     │                 │     │                 │
│ - Extract AST   │     │ - Check root    │     │ - Entry points  │
│ - Find modules  │     │ - Validate sigs │     │ - Routers       │
│ - Collect info  │     │ - Check limits  │     │ - Installers    │
└─────────────────┘     └─────────────────┘     │ - Clients       │
                                                │ - ABI           │
                                                └─────────────────┘
```

### Phase 1: Parsing (`parsing.rs`)

Extracts structured information from the Rust AST:
- Identifies component modules (those with lifecycle methods)
- Extracts function metadata (attributes, parameters, return types)
- Collects type definitions for ABI generation
- Produces `ParsedContract` containing all `ComponentInfo`

### Phase 2: Validation (`validation.rs`)

Validates the contract structure:
- Ensures root component exists with `#[deploy]` method
- Validates install function signatures (first param must match installation_request return type)
- Checks return types (`Result<Self>` for deploy/install)
- Validates gas configuration (min ≤ max, no conflicts)
- Enforces component count limits (max 255 non-root)

### Phase 3: Generation (`generation/`)

Generates all contract infrastructure:

| Submodule        | Generated Items                               |
|------------------|-----------------------------------------------|
| `components`     | Per-component orchestration and entry points  |
| `entry_points`   | FFI `extern "C"` wrappers for each method     |
| `routers`        | Local, Remote, Configured, and Callbacks routers |
| `contract_refs`  | Self-ref and provider contract-ref wrappers, adapter routers |
| `installers`     | Component installation infrastructure         |
| `contract`       | Contract client, traits, Components enum      |
| `helpers`        | Naming utilities, serialization code          |

## Module Structure

```text
gen-macros/src/
├── lib.rs                    # Macro entry points
├── contract_macro/           # Modular implementation
│   ├── mod.rs                # Module declarations and re-exports
│   ├── types.rs              # Shared data types
│   ├── parsing.rs            # Phase 1: AST extraction
│   ├── validation.rs         # Phase 2: Validation rules
│   ├── orchestration.rs      # Pipeline coordination
│   └── generation/           # Phase 3: Code generation
│       ├── mod.rs
│       ├── helpers.rs        # Naming, serialization utilities
│       ├── entry_points.rs   # FFI wrapper generation
│       ├── routers.rs        # Router structure generation
│       ├── contract_refs.rs  # Self-refs, provider refs, adapter routers
│       ├── installers.rs     # Installer generation
│       ├── contract.rs       # Contract-level infrastructure
│       └── components.rs     # Component-level generation
├── abi_generation.rs         # ABI JSON generation
├── async_generation.rs       # Async method handling
└── utils.rs                  # Shared utilities
```

## Entry Point Attributes

| Attribute    | Description                                      |
|--------------|--------------------------------------------------|
| `#[deploy]`  | Root component deployment (exactly one per root) |
| `#[installation_request]` | Root component installation request handler |
| `#[install]` | Non-root component installation (one per module) |
| `#[view]`    | Read-only public method                          |
| `#[owner]`   | Restricted to component owner                    |
| `#[public]`  | Public method (may mutate state)                 |
| `#[private]` | Internal contract calls only (callbacks)         |
| `#[gas]`     | Gas limit configuration                          |

## Generated Infrastructure

For a contract with `root` and `holder` modules, the macro generates:

### Per-Component

- `{Component}EntryRouter` - Combined router with local/remote/callbacks
- `{Component}EntryLocalRouter` - Sync same-entity calls
- `{Component}EntryLocalRouterConfigured` - Sync same-entity calls with attached call options
- `{Component}EntryRemoteRouter` - Async cross-entity calls
- `{Component}EntryRemoteRouterConfigured` - Async cross-entity calls with attached call options
- `{Component}EntryCallbacksRouter` - Typed callback registration
- `{Component}Installer` - Installation infrastructure (non-root only)

### Contract-Level

- `{Contract}Client` - Unified client with all component routers
- `{Contract}Installer` - Deploy and component install methods
- `{Contract}Components` - Enum of non-root components
- `{Contract}Protocol` - Enum defining component interfaces

### Router-Scoped Call Configuration

Generated local and remote routers expose builder methods for per-call configuration:

- `.with_options(...)`
- `.with_delegated_access(...)`
- `.with_delegated_owner(...)`

These return configured router wrappers that preserve the usual method surface while attaching `CallOptions` to each generated call.

Builder chaining composes through `CallOptions::merge`, so chaining order matters.

- `.with_options(...)` merges the provided `CallOptions` into the router's existing configuration.
- Today `CallOptions` carries only `UserOperationMetadata`, so repeated `.with_options(...)`, `.with_delegated_access(...)`, and `.with_delegated_owner(...)` calls all merge metadata instead of replacing it.
- Repeated delegated-access helpers accumulate grants for the same call, so a later builder extends the authorization set rather than clearing earlier scopes.
- A future-level `.with_options(...)` on the returned `ComponentCallFuture` also merges with router-seeded metadata before submission.
- Self-refs and component refs passed to `.with_delegated_owner(...)` are converted to `GvmComponentId` via `DelegatedAccessScopeTarget` before the grant is added, and then compose under the same merge rules.
- The names `with_options`, `with_delegated_access`, and `with_delegated_owner` are reserved on generated routers and cannot be used as entry or private method names.

For example, router builders seed the call options before the method is invoked, and future builders can extend that same metadata after the method is selected:

```rust
Self::contract_client(target_id)
    .holder
    .remote
    .with_options(base_metadata.into())
    .with_delegated_owner(holder_ref)
    .transfer_with_confirmation(amount, recipient)
    .with_options(extra_metadata.into())
    .await?;
```

In that chain, `base_metadata`, the delegated-owner grant, and `extra_metadata` all contribute to the final `UserOperationMetadata` that is sent with `transfer_with_confirmation(...)`.

The macro also generates `DelegatedAccessScopeTarget` impls for self-refs and component-level contract refs, so router-scoped delegated access can take strongly-typed component references directly rather than raw `GvmComponentId`s.

## Key Types

### `ComponentInfo`

Contains all metadata for a single component:
- Module/struct name
- Entry/private/install/deploy functions
- Storage fields (for auto load/save)
- Root installation_request component/return types

### `FunctionInfo`

Contains function metadata:
- Name and signature
- Attribute kind (view, owner, public, private, deploy, install)
- Gas limits (optional min/max)
- Self kind (&self, &mut self, or none)

### `SelfKind`

Determines storage management:
- `None` - Static method, no storage load/save
- `Ref` - Load only, no save after
- `RefMut` - Load before, save after

## Testing

The macro is tested through:
1. **Unit tests** (`tests/contract_macro_tests/`) - Direct function testing
2. **Snapshot tests** (`insta`) - Verify generated code matches expected
3. **Integration tests** (`gvm-integration-tests/`) - Runtime behavior

To run tests:

```bash
cargo test -p gen-macros
```

To update snapshots:

```bash
cargo insta review
```

## Adding New Features

1. **Parsing changes**: Update `parsing.rs` to extract new AST info
2. **New validation rules**: Add to `validation.rs` with descriptive errors
3. **New generated code**: Add to appropriate `generation/` submodule
4. **Test**: Add unit tests and update snapshots

## Debugging

Use `cargo expand` to see macro output:

```bash
cargo expand -p your-contract
```

Or for a specific module:

```bash
cargo expand -p your-contract -- root
```
