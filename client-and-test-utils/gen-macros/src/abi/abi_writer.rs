use std::env;
use std::path::PathBuf;

use gen_contract_common::{GENIE_ABI_DIR_ENV, UnresolvedAbiType, write_abi_json, write_json_file};
use gen_contract_metadata::abi::abi_v1::AbiContract;
use proc_macro2::Span;

const ABI_FILE_EXTENSION: &str = ".abi.json";
const ABI_UNRESOLVED_FILE_EXTENSION: &str = ".abi.unresolved.json";
const ABI_FILENAME_SEPARATOR: &str = "_";

/// Writes the ABI contract to a JSON file in the target directory.
/// If there are unresolved external types, also writes a sidecar
/// `.abi.unresolved.json` file for post-build resolution by cargo-genie.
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
    unresolved_types: &[UnresolvedAbiType],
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

    let base_name = format!("{contract_name}{ABI_FILENAME_SEPARATOR}{module_name}");
    let filename = format!("{base_name}{ABI_FILE_EXTENSION}");

    write_abi_json(abi_contract, &filename, &abi_dir)
        .map_err(|e| syn::Error::new(Span::call_site(), e.to_string()))?;

    if !unresolved_types.is_empty() {
        let unresolved_filename = format!("{base_name}{ABI_UNRESOLVED_FILE_EXTENSION}");
        write_json_file(unresolved_types, &unresolved_filename, &abi_dir)
            .map_err(|e| syn::Error::new(Span::call_site(), e.to_string()))?;
    }

    Ok(())
}
