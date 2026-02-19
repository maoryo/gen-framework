# 🧱 Client SDK Architecture & Implementation Specification

Version: MVP 1.0
Target Languages: Rust (canonical) + TypeScript mirror
Wire Format: BORSH
RPC Endpoints: /call (state-changing), /view (read-only)
Source of Truth: ABI JSON (not contract source)

⸻

## 1. Overview

This SDK enables applications and tools to interact with on-chain smart
contracts in a type-safe, cross-language manner.

It provides:

| Layer | Responsibility |
| --- | --- |
| Runtime SDK | Core `Contract<T>` logic + transport abstraction |
| Procedural Macros | Generates typed Rust clients from ABI JSON (`#[generate_component_client]`) or a genie artifacts manifest (`#[generate_contract_client]`). |
| Codegen CLI (optional) | Generates TS bindings or Rust outside the compiler |
| CLI Tool (runtime) | Executes contracts dynamically via ABI fetches from RPC |

⸻

## 2. Core Goals

| Goal | Description |
| --- | --- |
| Cross-platform | Parity between Rust and TypeScript SDKs |
| Deterministic wire format | BORSH for all argument + return serialization |
| Separation of endpoints | `call()` → `/call`, `view()` → `/view` |
| Static generation | Rust procedural macro emits client bindings from ABI |
| Dynamic execution | CLI fetches ABI and decodes results at runtime |
| No runtime ABI parsing in SDK | All typing known at compile time |

⸻

## 3. System Architecture

```text
 ┌───────────────────────────────┐
 │        Procedural Macros       │
 │   #[generate_component_client("abi")]    │
 │   #[generate_protocol_from...  │
 │  └─ reads ABI/manifest JSON    │
 │  └─ emits typed Contract<T>    │
 │  └─ (manifest) emits helpers   │
 └──────────────┬────────────────┘
                │ compile time
                ▼
 ┌────────────────────────────────────┐
 │             Runtime SDK            │
 │ ├── Contract<T>                    │
 │ ├── Transport (send_call/view)     │
 │ ├── EntityManagerClient<T>         │
 │ ├── ActivationReceipt / Outcome    │
 │ ├── Borsh encoding                 │
 │ └── Errors                         │
 └──────────────┬─────────────────────┘
                │ runtime
                ▼
 ┌────────────────────────────────────┐
 │               RPC Node             │
 │  /call  → executes tx              │
 │  /view  → executes read-only fn    │
 └────────────────────────────────────┘
```

CLI Tool (dynamic):

- Fetches ABI from RPC
- Encodes args, decodes returns
- Displays JSON results

⸻

## 4. Wire Format

Request (JSON)

```json
{
  "contract_component_id_borsh": "<base64-encoded borsh GvmComponentId>",
  "function": "set",
  "args_borsh": "<base64-encoded bytes>"
}
```

Response

- `/call`: `{ "activation_id_borsh": "<base64-encoded borsh ActivationId>" }`
- `/view`: `{ "return_borsh": "<base64-encoded bytes>" }`

Only the function arguments and return values are BORSH-encoded.
`/call` returns an activation handle; waiting for the final result is intentionally deferred to a later iteration.

⸻

## 5. Runtime SDK Design (Rust)

### 5.1 Error Type

```rust
#[derive(Debug)]
pub enum SdkError {
    Transport(String),
    Encode(String),
    Decode(String),
    Server(String),
}
```

### 5.2 Transport Trait

```rust
#[async_trait::async_trait]
pub trait Transport {
    async fn send_call<A: borsh::BorshSerialize>(
        &self,
        contract: &vm_primitives::gvm::GvmComponentId,
        func: &str,
        args: A,
    ) -> Result<vm_primitives::ActivationId, SdkError>;

    async fn send_view<A: borsh::BorshSerialize>(
        &self,
        contract: &vm_primitives::gvm::GvmComponentId,
        func: &str,
        args: A,
    ) -> Result<Vec<u8>, SdkError>;
}
```

- Args: any type implementing `BorshSerialize`—supports tuples for
  multi-argument calls.
- Return: raw BORSH bytes to be decoded by `Contract<T>`.

### 5.3 HTTP Transport Example

```rust
pub struct HttpTransport {
    pub call_url: String,
    pub view_url: String,
}

#[async_trait::async_trait]
impl Transport for HttpTransport {
    async fn send_call<A: borsh::BorshSerialize>(
        &self, contract: &vm_primitives::gvm::GvmComponentId, func: &str, args: A
    ) -> Result<vm_primitives::ActivationId, SdkError> {
        let payload = serde_json::json!({
            "contract_component_id_borsh": base64::encode(contract.try_to_vec().map_err(|e| SdkError::Encode(e.to_string()))?),
            "function": func,
            "args_borsh": base64::encode(args.try_to_vec().map_err(|e| SdkError::Encode(e.to_string()))?)
        });
        let resp = reqwest::Client::new()
            .post(&self.call_url)
            .json(&payload)
            .send()
            .await
            .map_err(|e| SdkError::Transport(e.to_string()))?;
        let bytes = resp.bytes().await?.to_vec();
        Ok(borsh::from_slice(&bytes).map_err(|e| SdkError::Decode(e.to_string()))?)
    }

    async fn send_view<A: borsh::BorshSerialize>(
        &self, contract: &vm_primitives::gvm::GvmComponentId, func: &str, args: A
    ) -> Result<Vec<u8>, SdkError> {
        let payload = serde_json::json!({
            "contract_component_id_borsh": base64::encode(contract.try_to_vec().map_err(|e| SdkError::Encode(e.to_string()))?),
            "function": func,
            "args_borsh": base64::encode(args.try_to_vec().map_err(|e| SdkError::Encode(e.to_string()))?)
        });
        let resp = reqwest::Client::new()
            .post(&self.view_url)
            .json(&payload)
            .send()
            .await
            .map_err(|e| SdkError::Transport(e.to_string()))?;
        Ok(resp.bytes().await?.to_vec())
    }
}
```

### 5.4 Contract Runtime

```rust
pub struct Contract<T: Transport> {
    pub component_id: vm_primitives::gvm::GvmComponentId,
    pub client: client_sdk::Client<T>,
}

impl<T: Transport> Contract<T> {
    pub fn new(component_id: vm_primitives::gvm::GvmComponentId, client: client_sdk::Client<T>) -> Self {
        Self { component_id, client }
    }

    pub async fn call<A: borsh::BorshSerialize, R>(
        &self, func: &str, args: A,
    ) -> Result<client_sdk::ActivationReceipt<T, R>, client_sdk::SdkError> {
        let activation_id = self.client.transport().send_call(&self.component_id, func, args).await?;
        Ok(client_sdk::ActivationReceipt::new(self.client.clone(), activation_id.into()))
    }

    pub async fn view<A: borsh::BorshSerialize, R: borsh::BorshDeserialize>(
        &self, func: &str, args: A,
    ) -> Result<R, client_sdk::SdkError> {
        let resp_bytes = self.client.transport().send_view(&self.component_id, func, args).await?;
        Ok(R::try_from_slice(&resp_bytes).map_err(|e| client_sdk::SdkError::Decode(e.to_string()))?)
    }
}
```

⸻

## 6. Function Argument Encoding

- Function arguments are serialized as a BORSH tuple.
- BORSH implements `BorshSerialize`/`BorshDeserialize` for tuples up to 12 elements.
- Zero-argument functions use `()`.
- Single-argument functions can pass the value directly (`u64`, `String`, etc.) or `(value,)`.

Example Encodings

| Function | Call Form | Encoded As |
| --- | --- | --- |
| `fn get()` | `()` | empty tuple |
| `fn set(u64)` | `(42,)` | single 64-bit integer |
| `fn add(u64, bool)` | `(10, true)` | sequential bytes |

⸻

## 7. Procedural Macro (`#[generate_component_client]`)

Usage

```rust
#[generate_component_client("artifacts/counter.abi.json")]
pub mod counter {}
```

Behavior

At compile time, the macro:

1. Reads the ABI JSON from disk (relative to `CARGO_MANIFEST_DIR`).
2. Parses it into `AbiContract`.
3. Expands a Rust module containing:
   - A struct `<T: Transport>` implementing the contract.
   - Methods for each function (view/call).
   - Derived BORSH structs for complex types.

Example Expansion (simplified)

```rust
pub struct Counter<T: Transport> {
    contract: Contract<T>,
}

// The generated client implements `FromContract`, enabling id-first construction:
//
// let counter: Counter<_> = client.at(component_id);
impl<T: Transport> client_sdk::FromContract<T> for Counter<T> {
    fn from_contract(contract: Contract<T>) -> Self {
        Self { contract }
    }
}

impl<T: Transport> Counter<T> {

    pub async fn get(&self) -> Result<u64, client_sdk::SdkError> {
        self.contract.view::<(), u64>("get", ()).await
    }

    pub async fn set(&self, value: u64) -> Result<client_sdk::ActivationReceipt<T, ()>, client_sdk::SdkError> {
        self.contract.call("set", (value,)).await
    }
}
```

When the ABI changes, recompilation regenerates the client automatically.

⸻

## 8. Protocol Macro (`#[generate_contract_client]`)

This macro sits above `#[generate_component_client]` and targets multi-module protocols built with genie.
Given a `ContractArtifactsManifest` (`*_modules.json`), it generates:
- One typed client submodule per role/module (equivalent to repeated `#[generate_component_client]` invocations)
- A `push_contract` helper derived from the manifest (runtime-agnostic file reading)
- Optional lifecycle helpers derived from ABI (`deploy_contract`, `install_*`) when those ABI methods exist.
- Lifecycle helper return types: `deploy_contract` returns the typed root client, and `install_<role>` returns the typed role client.

This keeps integration tests and protocol bring-up code concise and reduces boilerplate around entity-manager flows.

## 9. CLI (Dynamic)

Purpose

Interact with any deployed contract dynamically (no recompilation).

Flow

1. Fetch ABI from RPC.
2. Parse ABI → `ContractAbi` schema.
3. Encode args (from JSON) via dynamic BORSH encoder.
4. Send to `/call` or `/view`.
5. Decode returned BORSH bytes to JSON using ABI metadata.

Example Output

```shell
$ gen genie view 0xabc... get
{
  "value": 42
}
```

⸻

## 10. TypeScript example (planned)

Contract Base

```typescript
import { serialize, deserialize } from "borsh"
import {GvmComponentId} from "gen_types"

export class Contract {
  constructor(componentId: GvmComponentId, transport: Transport) {
    this.componentId = componentId
    this.transport = transport
  }

  async call(func, argsStruct, argsSchema, resultSchema) {
    const argsBytes = serialize(argsSchema, argsStruct)
    const resp = await this.transport.sendCall(this.componentId, func, argsBytes)
    return deserialize(resultSchema, resp)
  }

  async view(func, argsStruct, argsSchema, resultSchema) {
    const argsBytes = serialize(argsSchema, argsStruct)
    const resp = await this.transport.sendView(this.componentId, func, argsBytes)
    return deserialize(resultSchema, resp)
  }
}
```

Transport Interface

```typescript
interface Transport {
  sendCall(contractComponentId: GvmComponentId, func: string, args: Uint8Array): Promise<Uint8Array>
  sendView(contractComponentId: GvmComponentId, func: string, args: Uint8Array): Promise<Uint8Array>
}
```

⸻

## 11. Project Layout

```text
client-sdk/
├── rust/
│   ├── src/
│   │   ├── contract.rs        // runtime core
│   │   ├── transport.rs       // interface + HTTP impl
│   │   ├── macros.rs          // #[generate_component_client]
│   │   ├── abi.rs             // ABI structs
│   │   ├── errors.rs
│   │   └── generated/         // (macro output, build artifacts)
│   └── Cargo.toml
└── ts/
    ├── src/
    │   ├── contract.ts
    │   ├── transport.ts
    │   ├── abi.ts
    │   └── generated/
    └── package.json
```

⸻

## 12. Testing

| Test | Goal |
| --- | --- |
| Cross-language parity | Serialize args in Rust & TS; verify identical bytes |
| Round-trip test | Mock transport returning encoded values; ensure decoding |
| Integration | Local node with `/call` + `/view` endpoints |
| Macro test | Compile a dummy ABI; confirm generated client works |

⸻

## 13. Future Extensions

| Area | Upgrade |
| --- | --- |
| Events / logs | Extend ABI to include event decoding |
| ABI versioning | Runtime checks for `abi_version` mismatches |
| Codegen CLI | Emit bindings for other languages |
| Error decoding | Typed contract errors via BORSH |
| Async streaming | WebSocket transport for receipts |

⸻

## 14. Design Choices (Summary)

| Topic | Decision | Rationale |
| --- | --- | --- |
| Wire format | BORSH (args + returns only) | Deterministic, cross-platform |
| Endpoints | `/call` & `/view` | Clear separation of semantics |
| Transport API | Generic + tuple-based args | Works for all arities; simple |
| Contracts vs Client | `Contract<T>` per address | Matches developer mental model |
| ABI Source | Compile-time (JSON) | Enables procedural macro |
| CLI ABI | Fetched at runtime | Dynamic contract inspection |
| Code generation | In-compiler macro | No manual steps; reproducible |
| Dynamic data display | CLI decodes BORSH → JSON | Human-readable output |

⸻

## 15. Example Developer Workflow

🦀 Rust Developer

```rust
#[generate_component_client("artifacts/counter.abi.json")]
pub mod counter {}

use counter::Counter;
use client_sdk::HttpTransport;

#[tokio::main]
async fn main() {
    let transport = HttpTransport {
        call_url: "http://localhost:8080/call".into(),
        view_url: "http://localhost:8080/view".into(),
    };
    // Obtain or construct the component_id for the deployed contract
    let component_id: vm_primitives::gvm::GvmComponentId = /* ... */;
    let client = client_sdk::Client::builder().transport(transport).build();
    let counter: Counter<_> = client.at(component_id);

    let receipt = counter.set(42).await.unwrap();
    receipt.wait_for_outcome().await.unwrap().into_result();
    println!("Counter value: {}", counter.get().await.unwrap());
}
```

💻 CLI User

```shell
$ gen genie view 0xabc... get
{
  "value": 42
}

$ gen genie call 0xabc... set '{"value":99}'
{
  "tx_hash": "0xdeadbeef..."
}
```

⸻

✅ TL;DR Summary

| Component | Purpose |
| --- | --- |
| Procedural Macro | Reads ABI JSON at compile time, emits typed client |
| Runtime SDK | Handles serialization and RPC transport |
| Transport | Abstracts `/call` and `/view` endpoints |
| CLI | Dynamic, schema-aware contract executor |
| Encoding | BORSH for arguments & return values |
| Args Passing | Tuple-based generics (`args: A: BorshSerialize`) |
| Result Display | Typed decoding (SDK) / JSON decoding (CLI) |

⸻

🚀 Deliverables for the Engineering Team

1. Core SDK (Rust)
   - `Contract<T>`, `Transport`, `HttpTransport`
   - `SdkError`, BORSH integration
2. Procedural Macro Crate
   - Attribute macro `#[generate_component_client("artifacts/abi.json")]`
   - Parses ABI, emits typed contract modules
3. Shared ABI Definition
   - `ContractAbi`, `AbiFunction`, `AbiType` (serde + borsh)
4. TypeScript Mirror
   - Minimal parity for web clients
5. CLI Tool
   - Loads ABI from RPC or local file
   - Dynamic BORSH → JSON decoder
6. Tests + Docs
   - Parity tests
   - Example usage
   - Integration with local node

⸻
