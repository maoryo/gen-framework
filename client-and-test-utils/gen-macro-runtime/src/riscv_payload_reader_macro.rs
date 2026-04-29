//! # RISC-V Payload Reader Macro
//!
//! This macro generates functions to extract JSON data from RISC-V ELF binaries
//! that contain embedded ABI sections (e.g., created by genie during contract builds).
//!
//! ## Usage
//!
//! ```rust,ignore
//! use gen_macro_runtime::read_json_from_riscv_section;
//!
//! // Generate a reader function for the "config" section
//! read_json_from_riscv_section!("config");
//!
//! // This creates: fn read_config_json_from_riscv(payload: &[u8]) -> Result<String, String>
//! ```
//!
//! ## Generated Function
//!
//! The macro generates a function that:
//! - Parses RISC-V ELF binary format
//! - Locates the custom section (e.g., `.gen.abi`, `.gen.config`)
//! - Validates the header (magic, version, JSON length)
//! - Extracts and returns the JSON string

use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as TokenStream2};
use quote::{format_ident, quote};
use syn::{
    Error, LitStr, Result, Token,
    parse::{Parse, ParseStream},
    parse_macro_input,
};

/// Import shared constants
use gen_contract_metadata::abi::abi_v1::{ABI_HEADER_SIZE, ABI_MAGIC, ABI_VERSION};

/// Input structure for the riscv_payload_reader macro
pub(crate) struct RiscvPayloadReaderInput {
    /// The section name to read from the payload
    pub section_name: String,
    /// Whether to skip JSON validation (optional, defaults to false)
    pub skip_validation: bool,
}

impl Parse for RiscvPayloadReaderInput {
    fn parse(input: ParseStream<'_>) -> Result<Self> {
        // Parse the section name (string literal)
        let section_lit: LitStr = input.parse()?;
        let section_name = section_lit.value();
        if section_name.is_empty() {
            return Err(Error::new_spanned(
                &section_lit,
                "section name cannot be empty",
            ));
        }

        // Check for optional skip_validation parameter
        let skip_validation = if input.is_empty() {
            false // Default to false if not provided
        } else {
            // Expect comma
            input.parse::<Token![,]>()?;

            // Parse the boolean literal
            let bool_lit: syn::LitBool = input.parse()?;
            bool_lit.value
        };

        // Ensure there's no extra input
        if !input.is_empty() {
            return Err(Error::new(
                input.span(),
                "Unexpected extra input after parameters",
            ));
        }

        Ok(RiscvPayloadReaderInput {
            section_name,
            skip_validation,
        })
    }
}

pub(crate) fn riscv_payload_reader_impl(input: TokenStream) -> TokenStream {
    let parsed_input = parse_macro_input!(input as RiscvPayloadReaderInput);

    match generate_riscv_payload_reader(&parsed_input) {
        Ok(tokens) => tokens.into(),
        Err(err) => err.to_compile_error().into(),
    }
}

fn generate_riscv_payload_reader(input: &RiscvPayloadReaderInput) -> Result<TokenStream2> {
    let section_name = &input.section_name;
    let skip_validation = input.skip_validation;

    // Validate section name using shared validation from gen-types
    if let Err(error_msg) = gen_permissions::json_embedding::validate_section_name(section_name) {
        return Err(Error::new(Span::call_site(), error_msg));
    }

    // Convert section name to valid function identifier using shared utility from gen-types
    let function_identifier =
        gen_permissions::json_embedding::section_name_to_identifier(section_name, false);

    let function_name = format_ident!("read_{}_json_from_riscv", function_identifier);
    let elf_section_name = format!(".gen.{section_name}");
    let header_size = ABI_HEADER_SIZE;

    // Generate conditional JSON validation code
    let validation_code = if !skip_validation {
        {
            quote! {
                // Strong JSON validation using serde_json
                serde_json::from_str::<serde_json::Value>(json_str)
                    .map_err(|e| format!("Invalid JSON data in section '{}': {}", #elf_section_name, e))?;
            }
        }
    } else {
        Default::default()
    };

    Ok(quote! {
        /// Reads embedded ABI data from a RISC-V ELF binary payload
        ///
        /// This function parses a RISC-V ELF binary and extracts ABI data from
        /// the custom rodata section that was embedded using the `embed_json_in_section!` macro.
        ///
        /// # Arguments
        /// * `payload` - The RISC-V ELF binary data
        ///
        /// # Returns
        /// * `Ok(Abi)` - The parsed ABI as a strongly-typed enum
        /// * `Err(String)` - Error message if parsing fails, section not found, or data invalid
        ///
        /// # Requirements
        /// This generated function uses the `object` crate. Ensure your Cargo.toml includes it.
        ///
        /// # Format
        /// The function expects the rodata section to contain:
        /// - 8 bytes: magic number (u64, little-endian) - ABI_MAGIC
        /// - 8 bytes: version (u64, little-endian) - ABI_VERSION
        /// - 8 bytes: JSON length (u64, little-endian)
        /// - N bytes: JSON string data (UTF-8)
        ///
        /// # Version Compatibility
        /// The reader supports ABI version 1. Future versions will be handled based on their compatibility.
        /// The version from the header determines which ABI variant is returned.
        pub fn #function_name(payload: &[u8]) -> Result<gen_contract_metadata::abi::Abi, String> {
            use object::{Object, ObjectSection};

            // Parse the RISC-V ELF binary
            let obj = object::File::parse(payload)
                .map_err(|e| format!("Failed to parse RISC-V ELF binary (section '{}'): {}", #elf_section_name, e))?;

            // Verify this is a RISC-V binary
            match obj.architecture() {
                object::Architecture::Riscv32 | object::Architecture::Riscv64 => {},
                other => return Err(format!("Expected RISC-V binary for section '{}', found {:?}", #elf_section_name, other)),
            }

            // Find the custom rodata section
            let section = obj.section_by_name(#elf_section_name)
                .ok_or_else(|| format!(
                    "Section '{}' not found in RISC-V binary",
                    #elf_section_name,
                ))?;

            // Get the section data
            let section_data = section.data()
                .map_err(|e| format!("Failed to read section data for '{}': {}", #elf_section_name, e))?;

            // Validate minimum size for header
            if section_data.len() < #header_size {
                return Err(format!(
                    "Section '{}' too short: {} bytes (minimum {} bytes for header)",
                    #elf_section_name, section_data.len(), #header_size
                ));
            }

            // Read the header (three u64 values: magic, version, json_len)
            const FIELD_SIZE: usize = 8; // u64 = 8 bytes
            let magic_bytes = &section_data[0..FIELD_SIZE];
            let version_bytes = &section_data[FIELD_SIZE..FIELD_SIZE * 2];
            let json_len_bytes = &section_data[FIELD_SIZE * 2..#header_size];

            // Helper function to read u64 from bytes
            let read_u64 = |bytes: &[u8], field_name: &str| -> Result<u64, String> {
                Ok(u64::from_le_bytes(
                    bytes.try_into()
                        .map_err(|_| format!("Failed to read {} from header in section '{}'", field_name, #elf_section_name))?
                ))
            };

            let magic = read_u64(magic_bytes, "magic number")?;
            let version = read_u64(version_bytes, "version")?;
            let json_len = read_u64(json_len_bytes, "JSON length")?;

            // Verify magic number
            const EXPECTED_MAGIC: u64 = #ABI_MAGIC;
            if magic != EXPECTED_MAGIC {
                return Err(format!("Invalid magic number in section '{}': got 0x{:016x}, expected 0x{:016x}", #elf_section_name, magic, EXPECTED_MAGIC));
            }

            // Check version compatibility
            // Version 1 is the current supported version
            // Future versions will need backward compatibility logic here
            const SUPPORTED_VERSION: u64 = #ABI_VERSION;
            match version {
                v if v == SUPPORTED_VERSION => {
                    // Version 1 is fully supported
                }
                v if v > SUPPORTED_VERSION => {
                    return Err(format!(
                        "Unsupported ABI version in section '{}': binary uses version {}, but this reader only supports up to version {}. Please update your tools.",
                        #elf_section_name, v, SUPPORTED_VERSION
                    ));
                }
                v => {
                    return Err(format!(
                        "Invalid ABI version in section '{}': got version {}, expected version {}",
                        #elf_section_name, v, SUPPORTED_VERSION
                    ));
                }
            }

            // Validate JSON length
            if json_len == 0 {
                return Err(format!("JSON length cannot be zero in section '{}'", #elf_section_name));
            }

            // Convert JSON length to usize and avoid overflow/cast pitfalls
            let json_len_usize: usize = usize::try_from(json_len)
                .map_err(|_| format!("JSON length {} does not fit in usize for section '{}'", json_len, #elf_section_name))?;
            if json_len_usize > section_data.len().saturating_sub(#header_size) {
                return Err(format!(
                    "JSON length {} exceeds available data {} bytes in section '{}'",
                    json_len_usize, section_data.len() - #header_size, #elf_section_name
                ));
            }

            // Extract the JSON string
            let data_offset = #header_size; // After the header (magic + version + json_len)
            let json_end = data_offset + json_len_usize;

            if json_end > section_data.len() {
                return Err(format!("Section '{}' too short to contain complete JSON data", #elf_section_name));
            }

            let json_bytes = &section_data[data_offset..json_end];
            let json_str = core::str::from_utf8(json_bytes)
                .map_err(|e| format!("Invalid UTF-8 in JSON data for section '{}': {}", #elf_section_name, e))?;

            #validation_code

            // Deserialize into the appropriate ABI version based on the header version
            const ABI_V1: u64 = #ABI_VERSION;
            match version {
                ABI_V1 => {
                    let abi_contract: gen_contract_metadata::abi::abi_v1::AbiContract = serde_json::from_str(json_str)
                        .map_err(|e| format!("Failed to deserialize ABI v1 from section '{}': {}", #elf_section_name, e))?;
                    Ok(gen_contract_metadata::abi::Abi::V1(abi_contract))
                }
                _ => {
                    // This should have been caught by version validation above, but handle it anyway
                    Err(format!("Unsupported ABI version {} in section '{}'", version, #elf_section_name))
                }
            }
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use proc_macro2::TokenStream as TokenStream2;
    use quote::quote;

    #[test]
    fn test_parse_riscv_payload_reader_input() {
        let input: TokenStream2 = quote! { "test_section" };
        let parsed: RiscvPayloadReaderInput = syn::parse2(input).expect("Should parse valid input");
        assert_eq!(parsed.section_name, "test_section");
        assert!(!parsed.skip_validation); // Default should be false
    }

    #[test]
    fn test_parse_riscv_payload_reader_input_with_skip_validation() {
        let input: TokenStream2 = quote! { "test_section", true };
        let parsed: RiscvPayloadReaderInput = syn::parse2(input).expect("Should parse valid input");
        assert_eq!(parsed.section_name, "test_section");
        assert!(parsed.skip_validation);
    }

    #[test]
    fn test_parse_empty_input() {
        let input: TokenStream2 = quote! {};
        let result: Result<RiscvPayloadReaderInput> = syn::parse2(input);
        assert!(result.is_err());
    }

    #[test]
    fn test_parse_extra_input() {
        let input: TokenStream2 = quote! { "test_section", "extra" };
        let result: Result<RiscvPayloadReaderInput> = syn::parse2(input);
        assert!(result.is_err());
    }

    #[test]
    fn test_generate_riscv_payload_reader() {
        let input = RiscvPayloadReaderInput {
            section_name: "data".to_string(),
            skip_validation: false,
        };

        let result = generate_riscv_payload_reader(&input);
        assert!(result.is_ok());

        let tokens = result.expect("Generation should succeed");
        let code = tokens.to_string();

        // Check that the generated code contains expected elements using constants
        assert!(code.contains("read_data_json_from_riscv"));
        assert!(code.contains(".gen.data"));
        assert!(code.contains("Riscv32")); // Architecture check

        // Check for proper constant usage (using actual constant values)
        let magic_str = format!("{ABI_MAGIC}u64");
        let version_str = format!("{ABI_VERSION}u64");
        let header_size_str = format!("{ABI_HEADER_SIZE}usize");
        assert!(code.contains(&magic_str));
        assert!(code.contains(&version_str));
        assert!(code.contains(&header_size_str));
    }
}
