pub mod abi_writer;
pub mod gvm_role_indices;

pub use abi_writer::{AbiWriteError, UnresolvedAbiType, write_abi_json, write_json_file};
pub use gvm_role_indices::assign_role_indices;

/// Environment variable name for specifying the ABI output directory.
/// cargo-genie sets this to tell gen-macros where to write the ABI files.
pub const GENIE_ABI_DIR_ENV: &str = "GENIE_ABI_DIR";

/// Environment variable name for builtin component ABI output directory.
/// The gvm-engine build.rs sets this for builtin component ABI generation.
pub const BUILTIN_COMPONENT_ABI_DIR_ENV: &str = "BUILTIN_COMPONENT_ABI_DIR";

/// Environment variable name for specifying the errors manifest file
/// cargo-genie sets this to tell gen-macros which error types to include in the ABI
pub const GENIE_ERRORS_FILE_ENV: &str = "GENIE_ERRORS_FILE";

/// Environment variable name for specifying the events manifest file
/// cargo-genie sets this to tell gen-macros which event types to include in the ABI
pub const GENIE_EVENTS_FILE_ENV: &str = "GENIE_EVENTS_FILE";
