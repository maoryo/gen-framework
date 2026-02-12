//! Procedural macros for the Gen client SDK.
//!
//! The `generate_component_client` attribute turns an ABI JSON file into a fully typed module that embeds the
//! original ABI, a strongly-typed contract wrapper, and async helpers for every method. The macro
//! reads the ABI at compile time (see [Limitations](#limitations)) to keep generated code in sync
//! with the checked-in schema.
//!
//! ## Testing & Snapshotting
//! Snapshot coverage is implemented with [`insta`](https://docs.rs/insta).
//! Run `INSTA_UPDATE=always cargo test -p client-sdk-macros --lib` (or `cargo run --bin regenerate-snapshots`)
//! whenever generator output changes.
//! Compile-time diagnostics are guarded by [`trybuild`](https://docs.rs/trybuild) tests in `tests/ui`.
//! Run `TRYBUILD=overwrite cargo test -p client-sdk-macros --lib ui` to update the `.stderr` snapshot files.
//!
//! ## Limitations
//! - ABI paths must be resolvable relative to the consuming crate's `CARGO_MANIFEST_DIR`. The
//!   macro performs a plain `std::fs::read_to_string` during expansion, so keep ABI files checked
//!   into source control to preserve deterministic builds.
//! - Modules using the attribute cannot include inline bodies; the macro owns the full module body.
//! - Because ABI files are read with `std::fs` at compile time, builds require access to the source
//!   files and remain deterministic as long as the ABI JSON is checked into version control.

// Re-export codegen modules so that `tests.rs` can use `super::generator`, etc.
pub(crate) use client_sdk_codegen::generator;
#[cfg(test)]
pub(crate) use client_sdk_codegen::type_conversion;

use client_sdk_codegen::generator::ModuleConfig;
use proc_macro::TokenStream;
use std::path::PathBuf;
use syn::{LitStr, parse_macro_input};

/// Resolve `CARGO_MANIFEST_DIR` for proc-macro path resolution.
fn manifest_dir() -> Result<PathBuf, String> {
    std::env::var("CARGO_MANIFEST_DIR")
        .map(PathBuf::from)
        .map_err(|err| format!("missing CARGO_MANIFEST_DIR env var: {err}"))
}

/// Shared expansion helper: resolves `CARGO_MANIFEST_DIR`, invokes the expansion
/// function, and converts the result into a `TokenStream`.
fn expand_with_manifest_dir(
    span: proc_macro2::Span,
    expand_fn: impl FnOnce(&PathBuf) -> syn::Result<proc_macro2::TokenStream>,
) -> TokenStream {
    let base_dir = match manifest_dir() {
        Ok(dir) => dir,
        Err(msg) => return syn::Error::new(span, msg).to_compile_error().into(),
    };
    match expand_fn(&base_dir) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

/// Generates a typed client module from an ABI JSON file produced by the Gen CLI.
///
/// # Syntax
/// ```ignore
/// use client_sdk_macros::generate_component_client;
///
/// #[generate_component_client("path/to/artifacts/counter.abi.json")]
/// pub mod counter {}
/// ```
///
/// - The attribute expects a string literal path that is resolved relative to the
///   invoking crate's `CARGO_MANIFEST_DIR`.
/// - The module must be an **inline module with an empty body** (`mod name {}`).
///   The macro expands the entire module including the embedded ABI JSON, typed client struct,
///   and all method wrappers.
/// - The generated module exposes an `ABI_JSON` constant, the typed client struct, and
///   async wrappers for every ABI method using `client_sdk`.
///
/// # Example
/// ```ignore
/// use client_sdk_macros::generate_component_client;
///
/// #[generate_component_client("artifacts/counter.abi.json")]
/// pub mod counter {}
///
/// async fn query_value(client: &counter::Counter<impl ::client_sdk::Transport>) -> u64 {
///     client.get_value().await.unwrap()
/// }
/// ```
///
/// # Limitations
/// - The ABI file is read at compile time. Ensure the literal path points at a file that
///   exists within your workspace and is checked into source control.
/// - Generated modules depend on the `client_sdk` crate. Make sure it is available to the
///   crate invoking the macro.
///
/// # Snapshot Testing
/// Run `INSTA_UPDATE=always cargo test -p client-sdk-macros --lib` or
/// `cargo run --bin regenerate-snapshots` to refresh the snapshot files after changing the
/// generator.
#[proc_macro_attribute]
pub fn generate_component_client(attr: TokenStream, item: TokenStream) -> TokenStream {
    let abi_path = parse_macro_input!(attr as LitStr);
    let module = parse_macro_input!(item as ModuleConfig);
    let span = abi_path.span();
    expand_with_manifest_dir(span, |base_dir| {
        generator::expand_generate_component_client(abi_path, module, base_dir)
    })
}

/// Generates a typed client for a builtin component from an ABI JSON file.
///
/// Similar to `generate_component_client`, but:
/// - Allows additional items in the module body (for custom impl blocks, helper functions, etc.)
/// - Intended for builtin components like EntityManager that need custom constructors
///
/// # Syntax
/// ```ignore
/// use client_sdk_macros::generate_builtin_client;
///
/// #[generate_builtin_client("path/to/entity_manager.abi.json")]
/// pub mod entity_manager {
///     // Custom items are preserved and included after the generated code
///     impl<T: ::client_sdk::Transport> EntityManager<T> {
///         pub fn new_for_entity(entity_id: ::client_sdk::types::EntityId, client: ::client_sdk::Client<T>) -> Self {
///             Self::new(::client_sdk::types::GvmComponentId::entity_manager_for(entity_id), client)
///         }
///     }
/// }
/// ```
#[proc_macro_attribute]
pub fn generate_builtin_client(attr: TokenStream, item: TokenStream) -> TokenStream {
    let abi_path = parse_macro_input!(attr as LitStr);
    let module = parse_macro_input!(item as ModuleConfig);
    let span = abi_path.span();
    expand_with_manifest_dir(span, |base_dir| {
        generator::expand_generate_builtin_client(abi_path, module, base_dir)
    })
}

/// Generates typed clients for all protocol modules described in a cargo-genie artifacts manifest.
///
/// The manifest format matches `ContractArtifactsManifest` produced by `cargo genie build`:
/// `*_modules.json` files under the contract's `artifacts/` directory.
///
/// # Syntax
/// ```ignore
/// use client_sdk_macros::generate_contract_client;
///
/// #[generate_contract_client("path/to/fungible_token_modules.json")]
/// pub mod fungible_token {}
/// ```
///
/// # Generated API
///
/// The expanded module contains:
/// - **One submodule per manifest module** (by role index), each generated using `#[generate_component_client]`.
/// - `ROLE_COUNT`: number of roles/modules found in the manifest.
/// - `MANIFEST_PATH` and `MANIFEST_PATH_ABS` constants.
/// - `push_contract(...)`: runtime-agnostic helper to push all module artifacts via entity-manager.
/// - Optional lifecycle helpers (depending on ABI):
///   - `deploy_contract(...)` when role `0` contains a `deploy` method (returns the typed role-0 client).
///   - `install_<role>(...)` for each role that contains an `install` method (returns the typed role client).
///
/// # Example
///
/// Push artifacts using a runtime-provided file reader (Tokio / MonoIO / custom):
///
/// ```ignore
/// use client_sdk::EntityManagerClient;
/// use client_sdk_macros::generate_contract_client;
///
/// #[generate_contract_client("path/to/contract/artifacts/fungible_token_modules.json")]
/// pub mod fungible_token {}
///
/// async fn push_all<T: client_sdk::Transport>(
///     entity_manager: &EntityManagerClient<T>,
/// ) -> client_sdk::errors::Result<client_sdk::types::PushId> {
///     fungible_token::push_contract(entity_manager, monoio::fs::read).await
/// }
/// ```
///
/// # Notes
/// - The attribute expects a string literal path resolved relative to `CARGO_MANIFEST_DIR`.
/// - The module must be an **inline module with an empty body** (`mod name {}`).
/// - The macro reads the manifest and referenced ABI JSON files at compile time.
#[proc_macro_attribute]
pub fn generate_contract_client(attr: TokenStream, item: TokenStream) -> TokenStream {
    let manifest_path = parse_macro_input!(attr as LitStr);
    let module = parse_macro_input!(item as ModuleConfig);
    let span = manifest_path.span();
    expand_with_manifest_dir(span, |base_dir| {
        generator::expand_generate_contract_client(manifest_path, module, base_dir)
    })
}

#[cfg(test)]
mod tests;
