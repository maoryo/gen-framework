# open-rpc

OpenRPC documentation generator for Gen Validator RPC API.

This crate generates OpenRPC specification files from the `ValidatorRpcApi` trait, following the [OpenRPC specification](https://spec.open-rpc.org).

## How It Works

The OpenRPC spec is **automatically generated** from the RPC trait definition using the `#[open_rpc]` proc macro. This eliminates duplication between the API code and the documentation.

### Architecture

```text
ValidatorRpcApi trait (api.rs)
        │
        ├── #[open_rpc]           ← Macro parses trait
        ├── #[rpc(server, client)] ← jsonrpsee generates server/client
        │
        ▼
Generated: ValidatorRpcApiOpenRpc::build_openrpc_module()
        │
        ▼
Types derive JsonSchema → schemars generates schemas automatically
        │
        ▼
generate-json-rpc-spec aggregates all modules → openrpc.json
        │
        ▼
CI test compares generated spec with committed spec → breaks if out of sync
```

### What triggers a spec update?

When a developer:
- Adds a new RPC method
- Changes parameter types
- Updates doc comments
- Modifies return types

The spec is automatically regenerated from the code, and CI will fail if the committed `openrpc.json` doesn't match.

## Usage

### Using the `#[open_rpc]` Macro

Apply the macro to your RPC trait:

```rust
use open_rpc::open_rpc;
use jsonrpsee::proc_macros::rpc;

#[cfg_attr(feature = "openrpc", open_rpc)]
#[rpc(server, client)]
pub trait MyRpcApi {
    /// Returns entity details by id.
    ///
    /// # Arguments
    /// - entity_id (Entity ID): Entity ID (`0x<64_hex_chars>`)
    ///
    /// # Returns
    /// - EntityInfo (Entity details including owner, balance, and components)
    #[method(name = "get_entity")]
    async fn get_entity(&self, entity_id: EntityId) -> RpcResult<EntityInfo>;
}
```

The macro extracts:
- **Method description** from the first doc comment line
- **Parameter summary** from `(Summary)` in the Arguments section
- **Parameter description** from the text after the colon
- **Result summary/description** from `Summary (Description)` format in Returns
- **Tags** from `[Tag]` prefix in the description (e.g., `/// [Test] Method description`)

### Manual Generation

To regenerate the spec after changing the API:

```bash
cargo run -p gen-rpc --features openrpc --example generate-json-rpc-spec -- record
```

### Validate the Spec

To verify the committed spec matches the generated output:

```bash
cargo run -p gen-rpc --features openrpc --example generate-json-rpc-spec -- test
```

This compares the generated spec against the committed file and fails if they differ. This is what CI runs internally.

Alternatively, run the integration test directly:

```bash
cargo test -p gen-rpc spec_freshness
```

### Print Without Writing

To preview the generated spec:

```bash
cargo run -p gen-rpc --features openrpc --example generate-json-rpc-spec -- print
```

## Output

The generated OpenRPC specification is written to `spec/openrpc.json` within the `gen-rpc` crate (full path from workspace root: `metacomputer/network/gen-rpc/spec/openrpc.json`).
