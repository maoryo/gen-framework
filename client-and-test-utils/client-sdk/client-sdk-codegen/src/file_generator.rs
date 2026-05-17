//! High-level API for generating client SDK files from ABI manifests.
//!
//! This module provides the entry point used by `cargo-genie` to produce a standalone
//! `.rs` file that contains the same code as the `#[generate_contract_client]` macro.

use std::path::Path;

use proc_macro2::Span;
use quote::quote;
use syn::LitStr;

use crate::generator::{self, ModuleConfig};

/// Errors that can occur during client SDK file generation.
#[derive(Debug, thiserror::Error)]
pub enum GenerationError {
    #[error("invalid manifest path: {0}")]
    InvalidPath(String),

    #[error("failed to parse module config: {0}")]
    ParseError(#[from] syn::Error),

    #[error("code generation failed: {0}")]
    CodeGeneration(String),
}

/// Generate a complete SDK client module from a manifest path on disk, returning
/// formatted Rust source code or a [`GenerationError`].
pub fn generate_contract_client_file(
    manifest_path: &Path,
    module_name: &str,
) -> Result<String, GenerationError> {
    let manifest_rel = manifest_path.file_name().ok_or_else(|| {
        GenerationError::InvalidPath("manifest path has no file name".to_string())
    })?;
    let base_dir = manifest_path.parent().ok_or_else(|| {
        GenerationError::InvalidPath("manifest path has no parent directory".to_string())
    })?;

    generate_contract_client_file_with_base_dir(base_dir, Path::new(manifest_rel), module_name)
}

/// Generate a complete SDK client module using an explicit base directory and
/// manifest path literal for emitted `CARGO_MANIFEST_DIR`-relative references.
pub fn generate_contract_client_file_with_base_dir(
    base_dir: &Path,
    manifest_path: &Path,
    module_name: &str,
) -> Result<String, GenerationError> {
    let manifest_rel = manifest_path.to_str().ok_or_else(|| {
        GenerationError::InvalidPath(format!(
            "manifest path is not valid UTF-8: {}",
            manifest_path.display()
        ))
    })?;
    let manifest_lit = LitStr::new(manifest_rel, Span::call_site());
    let module_ident: syn::Ident = syn::parse_str(module_name).map_err(|e| {
        GenerationError::InvalidPath(format!("invalid module name `{module_name}`: {e}"))
    })?;
    let module: ModuleConfig = syn::parse2(quote!(pub mod #module_ident {}))?;

    let tokens = generator::expand_generate_contract_client(manifest_lit, module, base_dir)
        .map_err(|e| GenerationError::CodeGeneration(e.to_string()))?;

    Ok(generator::render_tokens(&tokens))
}

#[cfg(test)]
mod tests {
    use super::*;
    use googletest::prelude::*;

    #[test]
    fn generate_fungible_token_client_file() {
        let manifest_path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../../contract-libs/genesis-framework/fungible-token/artifacts/fungible_token_modules.json");
        let result = generate_contract_client_file(&manifest_path, "fungible_token");
        assert_that!(result, ok(anything()));
        let source = result.expect("should have produced source");
        assert_that!(source, contains_substring("fungible_token"));
        assert_that!(source, contains_substring("pub mod root"));
    }

    #[test]
    fn generate_contract_client_file_with_base_dir_emits_manifest_relative_to_custom_root() {
        let crate_root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../client-sdk");
        let manifest_rel = Path::new(
            "../../../contract-libs/genesis-framework/fungible-token/artifacts/fungible_token_modules.json",
        );

        let result = generate_contract_client_file_with_base_dir(
            &crate_root,
            manifest_rel,
            "fungible_token",
        );

        assert_that!(result, ok(anything()));
        let source = result.expect("should have produced source");
        assert_that!(
            source,
            contains_substring(
                "pub const MANIFEST_PATH: &str = \"../../../contract-libs/genesis-framework/fungible-token/artifacts/fungible_token_modules.json\";"
            )
        );
        assert_that!(
            source,
            contains_substring(
                "../../../contract-libs/genesis-framework/fungible-token/artifacts/fungible_token_0_root.abi.json"
            )
        );
    }
}
