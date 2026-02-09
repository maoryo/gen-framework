# JSON Section Embedding and Reading Macros

This crate provides one out of two complementary macros for embedding JSON data in custom rodata sections in RISC-V ELF binaries. The other macro defined in gen-macro-runtime is used for reading said embedded json. The two are separated because reading the json requires std.

**Important**: This macro (`embed_json_in_section!`) embeds the JSON data into the binary as a static array. You can read the embedded JSON directly from the static array at runtime, or use the `read_json_from_riscv_section!` macro from the `gen-macro-runtime` crate for more complex parsing scenarios.

## Overview

- **`embed_json_in_section!`** - Embeds JSON strings in custom rodata sections

## Usage

### Embedding JSON in Sections

Use `embed_json_in_section!` to embed JSON data in a custom rodata section:

```rust
use gen_macros::embed_json_in_section;

// Embed JSON data in the "metadata" section
embed_json_in_section!(
    "metadata",
    r#"{"version": "1.0", "type": "application", "components": ["auth", "storage"]}"#
);
```

## Generated Code

### For `embed_json_in_section!("section_name", "json_data")`

The macro generates:
- A custom rodata section `.rodata.section_name` (ELF) or `__DATA,__rd_sect` (macOS)
- A header with version and JSON length (24 bytes total)
- The JSON string data stored as static bytes

### Static Const Name Generation

The static array name is generated using this pattern:

```rust
__{SANITIZED_SECTION_NAME}__JSON_DATA
```

**Name Sanitization Rules:**
1. **Alphanumeric characters**: Converted to uppercase
2. **Non-alphanumeric characters**: Replaced with underscores (`_`)
3. **Leading digits**: Prefixed with underscore to create valid identifier

**Examples:**
- `"config"` → `__CONFIG__JSON_DATA`
- `"app-data"` → `__APP_DATA__JSON_DATA`
- `"123section"` → `__123SECTION__JSON_DATA`
- `"my.section"` → `__MY_SECTION__JSON_DATA`

## Complete Workflow Example

### Embed JSON in a RISC-V Program

```rust
// src/main.rs (RISC-V target)
#![no_std]
#![no_main]

use gen_macros::embed_json_in_section;

// Embed application data
embed_json_in_section!(
    "app_data",
    r#"{"name": "risc_app", "version": "2.1.0", "type": "embedded_system"}"#
);

#[no_mangle]
pub extern "C" fn _start() -> ! {
    // The JSON data is embedded in the binary as a static array
    // You can read it directly from the static array at runtime
    // The static array contains: [magic, version, length, json_bytes...]
    // ... use data ...
    loop {}
}
```

## Features

### No-std Compatible

- The embedding macro works in `#![no_std]` environments
- Perfect for embedded and RISC-V targets
- No heap allocations required for accessing embedded JSON

### Safe API

- Runtime JSON access is safe (no unsafe blocks needed)
- UTF-8 validation on extraction
- Comprehensive error handling

### Cross-Platform Section Names

- Automatically handles ELF format (Linux, RISC-V)

### Version Compatibility

- Header includes version information for compatibility checks
- Future-proof format that can detect version mismatches
## Binary Format

Each embedded json (in it's own section) contains:

```text
Offset | Size | Description
-------|------|------------
0      | 8    | Magic number (u64, little-endian) - 0x47454E4A52444154
8      | 8    | Version (u64, little-endian)
16     | 8    | JSON length (u64, little-endian)
24     | N    | JSON string data (UTF-8)
```

## Error Handling

The reader functions provide detailed error messages:
- ELF parsing failures
- Architecture validation (ensures RISC-V)
- Section not found
- Version mismatches
- Invalid UTF-8 data
- JSON format validation (basic structure check)

## Limitations

- JSON content must be string literals (no runtime JSON generation)
- Each section can contain only one JSON string
