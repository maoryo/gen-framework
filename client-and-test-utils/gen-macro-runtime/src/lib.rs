//! # Gen Macro Runtime
//!
//! This crate provides macros with lots of dependencies for the Gen Framework that depend on
//! external crates like `object` for binary parsing. These macros are separated
//! from the lightweight `gen-macros` crate which is no-std to avoid unnecessary dependencies.

use proc_macro::TokenStream;

mod riscv_payload_reader_macro;

/// Generates a function to read JSON data from a specific rodata section in a RISC-V ELF binary.
///
/// This procedural macro creates a function that can parse RISC-V ELF binaries and extract
/// JSON data that was embedded with ABI headers (e.g., by cargo-genie during contract builds).
///
/// # Usage
///
/// ```rust,ignore
/// use gen_macro_runtime::read_json_from_riscv_section;
///
/// // Generate a function to read JSON from the "config" section (with validation)
/// read_json_from_riscv_section!("config");
///
/// // Generate a function that skips JSON validation for better performance
/// read_json_from_riscv_section!("config", true);
///
/// // Explicitly enable JSON validation (same as default)
/// read_json_from_riscv_section!("config", false);
///
/// // Now you can use the generated function
/// let binary_data = std::fs::read("path/to/riscv_binary.elf")?;
/// let json_data = read_config_json_from_riscv(&binary_data)?;
/// ```
///
/// # Arguments
///
/// * `section_name` - The name of the section to read from (used as `.gen.{section_name}`, e.g., `.gen.abi`)
/// * `skip_validation` - Optional boolean to skip JSON validation (defaults to `false`)
///
/// # Generated Function
///
/// The macro generates a function named `read_{section_name}_json_from_riscv` that:
/// - Takes a `&[u8]` slice containing the RISC-V ELF binary data
/// - Returns `Result<String, String>` with the JSON data or an error message
/// - Validates the binary is RISC-V architecture
/// - Extracts the JSON data from the specified section
/// - Optionally validates the JSON format using `serde_json` (enabled by default)
#[proc_macro]
pub fn read_json_from_riscv_section(input: TokenStream) -> TokenStream {
    riscv_payload_reader_macro::riscv_payload_reader_impl(input)
}
