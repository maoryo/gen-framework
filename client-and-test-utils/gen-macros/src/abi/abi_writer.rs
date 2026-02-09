use std::env;
use std::path::PathBuf;

use gen_contract_common::{GENIE_ABI_DIR_ENV, write_abi_json};
use gen_contract_metadata::abi::abi_v1::AbiContract;
use proc_macro2::Span;

const ABI_FILE_EXTENSION: &str = ".abi.json";
const ABI_FILENAME_SEPARATOR: &str = "_";

/// Writes the ABI contract to a JSON file in the target directory.
///
/// # Path Resolution
/// The output directory is determined by the `GENIE_ABI_DIR` env var (set by cargo-genie).
/// If not set, ABI generation is skipped (allows cargo check/clippy/build without cargo-genie).
///
/// # Errors
/// Returns `syn::Error` if directory creation, serialization, or file writing fails.
pub(crate) fn write_abi_to_target(
    abi_contract: &AbiContract,
    contract_name: &str,
    module_name: &str,
) -> Result<(), syn::Error> {
    // Only generate ABI files when GENIE_ABI_DIR is set (i.e., when building via cargo-genie)
    // This allows cargo check/clippy/build to work without cargo-genie
    let abi_dir = if let Ok(genie_abi_dir) = env::var(GENIE_ABI_DIR_ENV) {
        PathBuf::from(genie_abi_dir)
    } else {
        // GENIE_ABI_DIR not set - skip ABI generation
        // This is normal for cargo check/clippy/fmt operations
        return Ok(());
    };

    let filename =
        format!("{contract_name}{ABI_FILENAME_SEPARATOR}{module_name}{ABI_FILE_EXTENSION}");

    write_abi_json(abi_contract, &filename, &abi_dir)
        .map_err(|e| syn::Error::new(Span::call_site(), e.to_string()))
}
