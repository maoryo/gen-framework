//! Cargo.toml metadata parsing for contract reference types.
//!
//! This module reads `[package.metadata.genie.contract-refs]` from Cargo.toml to generate
//! validated contract reference types (instances and implementations).
//!
//! # Consumer-Declared Contract References
//!
//! Contracts declare the external contract references they consume in their Cargo.toml.
//! This enables the macro to generate local wrapper types with validation metadata
//! that can be recognized by the ABI generator.
//!
//! ```toml
//! [package.metadata.genie.contract-refs.token-mock]
//! implementation = { pusher_entity = "0x1234...", push_index = 1 }
//!
//! [package.metadata.genie.contract-refs.token-mock.instances]
//! alpha = { deployer_entity = "0xabcd...", component_index = 1 }
//! beta = { deployer_entity = "0xefgh...", component_index = 2 }
//! ```
//!
//! # Supported Syntax
//!
//! Both compact and explicit syntaxes are supported:
//!
//! ## Explicit syntax (recommended for clarity)
//! ```toml
//! implementation = { pusher_entity = "0x1234...", push_index = 1 }
//! instances.alpha = { deployer_entity = "0xabcd...", component_index = 1 }
//! ```
//!
//! ## Compact syntax (using `::` separator)
//! ```toml
//! implementation = { code_id = "pusher_entity::push_index" }
//! instances.alpha = { contract = "deployer_entity::component_index" }
//! ```
//!
//! Entity IDs can optionally include the `0x` prefix.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::{env, fs};

use serde::Deserialize;
use vm_primitives::gvm::GvmPushIndex;
use vm_primitives::{EntityId, VmComponentIndex};

use crate::attribute_names::CONTRACT_REF_SEPARATOR;

/// Genie metadata from Cargo.toml `[package.metadata.genie]` section.
#[derive(Debug, Default, Deserialize)]
pub(crate) struct GenieMetadata {
    /// Implementation configuration for code ID validation.
    pub implementation: Option<ImplementationConfig>,
    /// Named instances (e.g., USDC, GEN) with their contract addresses.
    /// Uses BTreeMap to ensure deterministic iteration order (sorted by name) for reproducible ABI.
    #[serde(default)]
    pub instances: BTreeMap<String, InstanceConfig>,
}

/// Configuration for implementation validation.
///
/// Supports two syntaxes:
/// - Compact: `{ code_id = "pusher_entity::push_index" }`
/// - Explicit: `{ pusher_entity = "...", push_index = 1 }`
///
/// Optionally includes component type mappings for per-component validation:
/// ```toml
/// implementation = { code_id = "entity::1", components = { "0" = "root", "1" = "holder" } }
/// ```
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct ImplementationConfig {
    /// Compact: Contract code ID in format "pusher_entity_id::push_index".
    pub code_id: Option<String>,
    /// Explicit: The pusher entity ID (hex string, with or without 0x prefix).
    pub pusher_entity: Option<String>,
    /// Explicit: The push index.
    pub push_index: Option<u64>,
    /// Component type mappings: component_type_index (as string) -> component_type_name.
    /// Used to generate per-component wrapper types (e.g., `implementation::Root`).
    /// Keys are strings because TOML only supports string keys.
    #[serde(default)]
    pub components: BTreeMap<String, String>,
}

/// Configuration for a named contract instance.
///
/// Supports two syntaxes:
/// - Compact: `{ contract = "deployer_entity::component_index" }`
/// - Explicit: `{ deployer_entity = "...", component_index = 1 }`
///
/// Optionally includes component type mappings for per-component validation:
/// ```toml
/// alpha = { contract = "entity::1", components = { "0" = "root", "1" = "holder" } }
/// ```
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct InstanceConfig {
    /// Compact: Contract address in format "deployer_entity_id::component_index".
    pub contract: Option<String>,
    /// Explicit: The deployer entity ID (hex string, with or without 0x prefix).
    pub deployer_entity: Option<String>,
    /// Explicit: The component index.
    pub component_index: Option<u64>,
    /// Component type mappings: component_type_index (as string) -> component_type_name.
    /// Used to generate per-component wrapper types (e.g., `alpha::Root`).
    /// Keys are strings because TOML only supports string keys.
    #[serde(default)]
    pub components: BTreeMap<String, String>,
}

/// Parsed contract address components using actual vm-primitives types.
/// Using the real types ensures we catch any type changes at compile time.
#[derive(Debug, Clone)]
pub(crate) struct ParsedContractAddress {
    /// The deployer entity ID.
    pub(crate) deployer_entity: EntityId,
    /// The component index.
    pub(crate) component_index: VmComponentIndex,
}

/// Parsed code ID components using actual vm-primitives types.
/// Using the real types ensures we catch any type changes at compile time.
#[derive(Debug, Clone)]
pub(crate) struct ParsedCodeId {
    /// The pusher entity ID.
    pub(crate) pusher_entity: EntityId,
    /// The push index.
    pub(crate) push_index: GvmPushIndex,
}

/// Parse a compact address string in format "entity::index".
/// Returns the parsed EntityId and index as u32.
fn parse_compact_address(s: &str) -> Option<(EntityId, u32)> {
    let parts: Vec<&str> = s.split(CONTRACT_REF_SEPARATOR).collect();

    if parts.len() != 2 {
        return None;
    }

    let entity_id = parse_entity_id(parts[0])?;
    let index: u32 = parts[1].parse().ok()?;

    Some((entity_id, index))
}

/// Parse an entity ID from a hex string (with or without 0x prefix).
/// Short hex strings are left-padded with zeros to 64 characters.
fn parse_entity_id(s: &str) -> Option<EntityId> {
    // Strip 0x/0X prefix if present
    let hex = s
        .strip_prefix("0x")
        .or_else(|| s.strip_prefix("0X"))
        .unwrap_or(s);

    // Reject empty or overly long hex strings early
    if hex.is_empty() || hex.len() > 64 {
        return None;
    }

    // Pad to 64 characters (left-pad with zeros) and parse using EntityId::from_str
    let normalized = format!("0x{hex:0>64}");
    EntityId::from_str(&normalized).ok()
}

/// Parsed component type mapping with validated indices.
#[derive(Debug, Clone)]
pub(crate) struct ParsedComponentType {
    /// The component type index (0 for root, 1 for holder, etc.).
    pub(crate) type_index: u32,
    /// The component type name (e.g., "root", "holder").
    pub(crate) type_name: String,
}

/// Parse component type mappings from a string->string BTreeMap.
///
/// Converts string keys to u32 indices and returns parsed component types.
/// Returns an empty Vec if no components are specified or if parsing fails.
fn parse_components_map(components: &BTreeMap<String, String>) -> Vec<ParsedComponentType> {
    let mut result = Vec::new();
    for (key, name) in components {
        let Ok(type_index) = key.parse::<u32>() else {
            return Vec::new();
        };
        result.push(ParsedComponentType {
            type_index,
            type_name: name.clone(),
        });
    }
    result.sort_by_key(|c| c.type_index);
    result
}

impl InstanceConfig {
    /// Parse the instance configuration into components.
    ///
    /// Supports both compact and explicit syntaxes, but not both at once.
    ///
    /// # Returns
    ///
    /// Returns `Some(ParsedContractAddress)` if parsing succeeds, `None` otherwise.
    /// Returns `None` if both compact and explicit syntaxes are used (ambiguous).
    pub(crate) fn parse_contract(&self) -> Option<ParsedContractAddress> {
        let has_compact = self.contract.is_some();
        let has_explicit = self.deployer_entity.is_some() || self.component_index.is_some();

        // Reject ambiguous configuration: both compact and explicit provided
        if has_compact && has_explicit {
            return None;
        }

        // Try explicit syntax first
        if let (Some(deployer_entity_str), Some(component_index_u64)) =
            (&self.deployer_entity, self.component_index)
        {
            let deployer_entity = parse_entity_id(deployer_entity_str)?;
            let component_index_u32 = u32::try_from(component_index_u64).ok()?;
            let component_index = VmComponentIndex::new(component_index_u32);
            return Some(ParsedContractAddress {
                deployer_entity,
                component_index,
            });
        }

        // Fall back to compact syntax
        if let Some(contract) = &self.contract {
            let (deployer_entity, component_index_u32) = parse_compact_address(contract)?;
            let component_index = VmComponentIndex::new(component_index_u32);
            return Some(ParsedContractAddress {
                deployer_entity,
                component_index,
            });
        }

        None
    }

    /// Parse the component type mappings.
    ///
    /// Converts string keys to u32 indices and returns parsed component types.
    /// Returns an empty Vec if no components are specified or if any key fails to parse.
    pub(crate) fn parse_components(&self) -> Vec<ParsedComponentType> {
        parse_components_map(&self.components)
    }
}

impl ImplementationConfig {
    /// Parse the implementation configuration into components.
    ///
    /// Supports both compact and explicit syntaxes, but not both at once.
    ///
    /// # Returns
    ///
    /// Returns `Some(ParsedCodeId)` if parsing succeeds, `None` otherwise.
    /// Returns `None` if both compact and explicit syntaxes are used (ambiguous).
    pub(crate) fn parse_code_id(&self) -> Option<ParsedCodeId> {
        let has_compact = self.code_id.is_some();
        let has_explicit = self.pusher_entity.is_some() || self.push_index.is_some();

        // Reject ambiguous configuration: both compact and explicit provided
        if has_compact && has_explicit {
            return None;
        }

        // Try explicit syntax first
        if let (Some(pusher_entity_str), Some(push_index_u64)) =
            (&self.pusher_entity, self.push_index)
        {
            let pusher_entity = parse_entity_id(pusher_entity_str)?;
            let push_index_u32 = u32::try_from(push_index_u64).ok()?;
            let push_index = GvmPushIndex::new(push_index_u32);
            return Some(ParsedCodeId {
                pusher_entity,
                push_index,
            });
        }

        // Fall back to compact syntax
        if let Some(code_id) = &self.code_id {
            let (pusher_entity, push_index_u32) = parse_compact_address(code_id)?;
            let push_index = GvmPushIndex::new(push_index_u32);
            return Some(ParsedCodeId {
                pusher_entity,
                push_index,
            });
        }

        None
    }

    /// Parse the component type mappings.
    ///
    /// Converts string keys to u32 indices and returns parsed component types.
    /// Returns an empty Vec if no components are specified or if any key fails to parse.
    pub(crate) fn parse_components(&self) -> Vec<ParsedComponentType> {
        parse_components_map(&self.components)
    }
}

/// Read genie metadata from the current crate's Cargo.toml.
///
/// This function is called at macro expansion time to read the
/// `[package.metadata.genie]` section from Cargo.toml.
///
/// # Returns
///
/// Returns `Some(GenieMetadata)` if the section exists and can be parsed,
/// `None` otherwise (which is fine - contracts without metadata just don't
/// generate reference types).
pub(crate) fn read_genie_metadata() -> Option<GenieMetadata> {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").ok()?;
    let cargo_toml_path = format!("{manifest_dir}/Cargo.toml");
    let cargo_toml_content = fs::read_to_string(&cargo_toml_path).ok()?;

    let manifest: toml::Value = toml::from_str(&cargo_toml_content).ok()?;
    let genie_section = manifest.get("package")?.get("metadata")?.get("genie")?;

    // Convert back to string and parse as GenieMetadata
    let genie_toml = toml::to_string(genie_section).ok()?;
    toml::from_str(&genie_toml).ok()
}

// =============================================================================
// Consumer-declared contract references
// =============================================================================

/// Consumer-declared contract references from `[package.metadata.genie.contract-refs]`.
///
/// Consumers declare the external contract references they use, enabling local
/// type generation with validation metadata that the ABI generator can recognize.
///
/// # Example
///
/// ```toml
/// [package.metadata.genie.contract-refs.token-mock]
/// implementation = { pusher_entity = "0x1234...", push_index = 1 }
///
/// [package.metadata.genie.contract-refs.token-mock.instances]
/// alpha = { deployer_entity = "0xabcd...", component_index = 1 }
/// beta = { deployer_entity = "0xefgh...", component_index = 2 }
/// ```
#[derive(Debug, Default, Deserialize)]
pub(crate) struct ContractRefsMetadata {
    /// Map of contract crate name -> contract ref declaration.
    /// The crate name uses kebab-case (e.g., "token-mock").
    /// Uses BTreeMap to ensure deterministic iteration order (sorted by name) for reproducible ABI.
    #[serde(flatten)]
    pub refs: BTreeMap<String, ContractRefDeclaration>,
}

/// Declaration for a single external contract's references.
///
/// Contains all the instances and/or implementation for a specific
/// external contract that this consumer wants to use.
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct ContractRefDeclaration {
    /// Named instances (e.g., alpha, beta) from the external contract.
    /// Uses BTreeMap to ensure deterministic iteration order (sorted by name) for reproducible ABI.
    #[serde(default)]
    pub instances: BTreeMap<String, InstanceConfig>,
    /// Implementation configuration from the external contract.
    #[serde(default)]
    pub implementation: Option<ImplementationConfig>,
}

/// Read consumer-declared contract references from the current crate's Cargo.toml.
///
/// This function is called at macro expansion time to read the
/// `[package.metadata.genie.contract-refs]` section from Cargo.toml.
///
/// # Returns
///
/// Returns `Some(ContractRefsMetadata)` if the section exists and can be parsed,
/// `None` otherwise (which is fine - contracts that don't consume external
/// references don't need this section).
pub(crate) fn read_contract_refs_metadata() -> Option<ContractRefsMetadata> {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").ok()?;
    let cargo_toml_path = format!("{manifest_dir}/Cargo.toml");
    let cargo_toml_content = fs::read_to_string(&cargo_toml_path).ok()?;

    let manifest: toml::Value = toml::from_str(&cargo_toml_content).ok()?;
    let refs_section = manifest
        .get("package")?
        .get("metadata")?
        .get("genie")?
        .get("contract-refs")?
        .clone();

    refs_section.try_into().ok()
}

// =============================================================================
// Provider component auto-discovery
// =============================================================================

/// Module entry from a provider's `modules.json` artifact.
#[derive(Debug, Deserialize)]
struct ModulesJsonModule {
    name: String,
    component_type_index: u32,
}

/// Top-level structure of a provider's `modules.json` artifact.
#[derive(Debug, Deserialize)]
struct ModulesJson {
    modules: Vec<ModulesJsonModule>,
}

/// Resolve the filesystem path of a dependency crate.
///
/// Reads the consumer's Cargo.toml and looks up the named dependency's `path` field.
/// Only path dependencies are supported (not registry or git dependencies).
///
/// # Arguments
///
/// * `crate_name` - The dependency name in kebab-case (e.g., "token-mock").
///
/// # Returns
///
/// The resolved absolute path to the dependency's directory, or `None` if:
/// - The dependency doesn't exist
/// - The dependency is not a path dependency
/// - The path cannot be resolved
pub(crate) fn resolve_dependency_path(crate_name: &str) -> Option<PathBuf> {
    let manifest_dir = env::var("CARGO_MANIFEST_DIR").ok()?;
    let cargo_toml_path = format!("{manifest_dir}/Cargo.toml");
    let cargo_toml_content = fs::read_to_string(&cargo_toml_path).ok()?;

    let manifest: toml::Value = toml::from_str(&cargo_toml_content).ok()?;
    let deps = manifest.get("dependencies")?;

    let dep_entry = deps.get(crate_name)?;

    // Extract the `path` field from the dependency
    let dep_path_str = match dep_entry {
        toml::Value::Table(table) => table.get("path")?.as_str()?,
        toml::Value::String(_) => return None, // Version-only dependency, no path
        _ => return None,
    };

    // Resolve relative to the consumer's manifest directory
    let base = Path::new(&manifest_dir);
    let resolved = base.join(dep_path_str).canonicalize().ok()?;

    Some(resolved)
}

/// Discover provider components from a provider's `modules.json` artifact.
///
/// Searches for `artifacts/*_modules.json` in the provider's directory,
/// parses the first match, and returns the component list.
///
/// # Arguments
///
/// * `provider_path` - Absolute path to the provider crate's root directory.
///
/// # Returns
///
/// A list of parsed component types, or `None` if:
/// - The artifacts directory doesn't exist
/// - No modules.json file is found
/// - The file cannot be parsed
pub(crate) fn discover_provider_components(
    provider_path: &Path,
) -> Option<Vec<ParsedComponentType>> {
    let artifacts_dir = provider_path.join("artifacts");
    if !artifacts_dir.is_dir() {
        return None;
    }

    // Find the *_modules.json file
    // Proc macros run synchronously at compile time with no async runtime available.
    #[expect(clippy::disallowed_methods)]
    let entries = fs::read_dir(&artifacts_dir).ok()?;
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let name = file_name.to_string_lossy();
        if name.ends_with("_modules.json") {
            let content = fs::read_to_string(entry.path()).ok()?;
            let modules_json: ModulesJson = serde_json::from_str(&content).ok()?;

            let mut components: Vec<ParsedComponentType> = modules_json
                .modules
                .into_iter()
                .map(|m| ParsedComponentType {
                    type_index: m.component_type_index,
                    type_name: m.name,
                })
                .collect();
            components.sort_by_key(|c| c.type_index);

            return Some(components);
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use vm_primitives::VmComponentIndex;
    use vm_primitives::gvm::GvmPushIndex;

    use super::{
        ContractRefDeclaration, ContractRefsMetadata, ImplementationConfig, InstanceConfig,
        parse_entity_id,
    };

    // =========================================================================
    // Compact syntax tests (`::` separator, Rust-like)
    // =========================================================================

    #[test]
    fn compact_syntax_double_colon_instance() {
        let config = InstanceConfig {
            contract: Some("abc123::5".to_string()),
            ..Default::default()
        };
        let parsed = config.parse_contract().unwrap();
        assert_eq!(parsed.deployer_entity, parse_entity_id("abc123").unwrap());
        assert_eq!(parsed.component_index, VmComponentIndex::new(5));
    }

    #[test]
    fn compact_syntax_double_colon_with_0x_prefix() {
        let config = InstanceConfig {
            contract: Some("0xabc123::10".to_string()),
            ..Default::default()
        };
        let parsed = config.parse_contract().unwrap();
        assert_eq!(parsed.deployer_entity, parse_entity_id("abc123").unwrap());
        assert_eq!(parsed.component_index, VmComponentIndex::new(10));
    }

    #[test]
    fn compact_syntax_double_colon_implementation() {
        let config = ImplementationConfig {
            code_id: Some("def456::3".to_string()),
            ..Default::default()
        };
        let parsed = config.parse_code_id().unwrap();
        assert_eq!(parsed.pusher_entity, parse_entity_id("def456").unwrap());
        assert_eq!(parsed.push_index, GvmPushIndex::new(3));
    }

    // =========================================================================
    // Explicit syntax tests
    // =========================================================================

    #[test]
    fn explicit_syntax_instance() {
        let config = InstanceConfig {
            deployer_entity: Some("abc123".to_string()),
            component_index: Some(5),
            ..Default::default()
        };
        let parsed = config.parse_contract().unwrap();
        assert_eq!(parsed.deployer_entity, parse_entity_id("abc123").unwrap());
        assert_eq!(parsed.component_index, VmComponentIndex::new(5));
    }

    #[test]
    fn explicit_syntax_instance_with_0x_prefix() {
        let config = InstanceConfig {
            deployer_entity: Some("0xabc123".to_string()),
            component_index: Some(10),
            ..Default::default()
        };
        let parsed = config.parse_contract().unwrap();
        assert_eq!(parsed.deployer_entity, parse_entity_id("abc123").unwrap());
        assert_eq!(parsed.component_index, VmComponentIndex::new(10));
    }

    #[test]
    fn explicit_syntax_implementation() {
        let config = ImplementationConfig {
            pusher_entity: Some("def456".to_string()),
            push_index: Some(3),
            ..Default::default()
        };
        let parsed = config.parse_code_id().unwrap();
        assert_eq!(parsed.pusher_entity, parse_entity_id("def456").unwrap());
        assert_eq!(parsed.push_index, GvmPushIndex::new(3));
    }

    #[test]
    fn explicit_syntax_implementation_with_0x_prefix() {
        let config = ImplementationConfig {
            pusher_entity: Some("0xdef456".to_string()),
            push_index: Some(7),
            ..Default::default()
        };
        let parsed = config.parse_code_id().unwrap();
        assert_eq!(parsed.pusher_entity, parse_entity_id("def456").unwrap());
        assert_eq!(parsed.push_index, GvmPushIndex::new(7));
    }

    // =========================================================================
    // Explicit syntax takes precedence over compact
    // =========================================================================

    #[test]
    fn ambiguous_config_both_compact_and_explicit_rejected() {
        let config = InstanceConfig {
            contract: Some("compact::99".to_string()),
            deployer_entity: Some("explicit".to_string()),
            component_index: Some(1),
            ..Default::default()
        };
        assert!(
            config.parse_contract().is_none(),
            "Should reject config with both compact and explicit syntax"
        );
    }

    // =========================================================================
    // Invalid format tests
    // =========================================================================

    #[test]
    fn invalid_compact_format_no_separator() {
        let config = InstanceConfig {
            contract: Some("invalid".to_string()),
            ..Default::default()
        };
        assert!(config.parse_contract().is_none());
    }

    #[test]
    fn invalid_explicit_format_missing_index() {
        let config = InstanceConfig {
            deployer_entity: Some("abc123".to_string()),
            ..Default::default()
        };
        assert!(config.parse_contract().is_none());
    }

    #[test]
    fn invalid_explicit_format_missing_entity() {
        let config = InstanceConfig {
            component_index: Some(5),
            ..Default::default()
        };
        assert!(config.parse_contract().is_none());
    }

    #[test]
    fn empty_config_returns_none() {
        let config = InstanceConfig::default();
        assert!(config.parse_contract().is_none());
    }

    // =========================================================================
    // Consumer-declared contract refs tests
    // =========================================================================

    #[test]
    fn contract_refs_metadata_parses_from_toml() {
        // Sample TOML for consumer-declared contract refs
        let toml_str = r#"
            [token-mock]
            implementation = { pusher_entity = "0x1234", push_index = 1 }
            [token-mock.instances]
            alpha = { deployer_entity = "0xaaa", component_index = 1 }
            beta = { deployer_entity = "0xbbb", component_index = 2 }
        "#;

        let metadata: ContractRefsMetadata = toml::from_str(toml_str).expect("should parse TOML");

        assert!(metadata.refs.contains_key("token-mock"));
        let token_mock = metadata.refs.get("token-mock").unwrap();

        assert_eq!(token_mock.instances.len(), 2);
        assert!(token_mock.instances.contains_key("alpha"));
        assert!(token_mock.instances.contains_key("beta"));
        assert!(token_mock.implementation.is_some());
    }

    #[test]
    fn contract_ref_declaration_parses_instances_only() {
        let toml_str = r#"
            [instances]
            alpha = { deployer_entity = "0xaaa", component_index = 1 }
        "#;

        let declaration: ContractRefDeclaration =
            toml::from_str(toml_str).expect("should parse TOML");

        assert_eq!(declaration.instances.len(), 1);
        assert!(declaration.implementation.is_none());

        let alpha = declaration.instances.get("alpha").unwrap();
        let parsed = alpha.parse_contract().unwrap();
        assert_eq!(parsed.deployer_entity, parse_entity_id("aaa").unwrap());
        assert_eq!(parsed.component_index, VmComponentIndex::new(1));
    }

    #[test]
    fn contract_ref_declaration_parses_implementation_only() {
        let toml_str = r#"
            implementation = { pusher_entity = "0x1234", push_index = 5 }
        "#;

        let declaration: ContractRefDeclaration =
            toml::from_str(toml_str).expect("should parse TOML");

        assert!(declaration.instances.is_empty());
        assert!(declaration.implementation.is_some());

        let impl_config = declaration.implementation.unwrap();
        let parsed = impl_config.parse_code_id().unwrap();
        assert_eq!(parsed.pusher_entity, parse_entity_id("1234").unwrap());
        assert_eq!(parsed.push_index, GvmPushIndex::new(5));
    }

    #[test]
    fn contract_refs_metadata_multiple_contracts() {
        let toml_str = r#"
            [token-a]
            implementation = { pusher_entity = "0xaaaa", push_index = 1 }
            [token-a.instances]
            main = { deployer_entity = "0x111", component_index = 1 }

            [token-b]
            [token-b.instances]
            primary = { deployer_entity = "0x222", component_index = 1 }
            secondary = { deployer_entity = "0x333", component_index = 2 }
        "#;

        let metadata: ContractRefsMetadata = toml::from_str(toml_str).expect("should parse TOML");

        assert_eq!(metadata.refs.len(), 2);
        assert!(metadata.refs.contains_key("token-a"));
        assert!(metadata.refs.contains_key("token-b"));

        let token_a = metadata.refs.get("token-a").unwrap();
        assert_eq!(token_a.instances.len(), 1);
        assert!(token_a.implementation.is_some());

        let token_b = metadata.refs.get("token-b").unwrap();
        assert_eq!(token_b.instances.len(), 2);
        assert!(token_b.implementation.is_none());
    }

    #[test]
    fn empty_contract_refs_metadata() {
        let metadata = ContractRefsMetadata::default();
        assert!(metadata.refs.is_empty());
    }

    // =========================================================================
    // Component types tests
    // =========================================================================

    #[test]
    fn instance_config_with_components() {
        let toml_str = r#"
            contract = "abc123::1"
            [components]
            "0" = "root"
            "1" = "holder"
        "#;

        let config: InstanceConfig = toml::from_str(toml_str).expect("should parse TOML");
        assert_eq!(config.components.len(), 2);
        assert_eq!(config.components.get("0"), Some(&"root".to_string()));
        assert_eq!(config.components.get("1"), Some(&"holder".to_string()));
    }

    #[test]
    fn implementation_config_with_components() {
        let toml_str = r#"
            code_id = "def456::1"
            [components]
            "0" = "root"
            "1" = "holder"
        "#;

        let config: ImplementationConfig = toml::from_str(toml_str).expect("should parse TOML");
        assert_eq!(config.components.len(), 2);
        assert_eq!(config.components.get("0"), Some(&"root".to_string()));
        assert_eq!(config.components.get("1"), Some(&"holder".to_string()));
    }

    #[test]
    fn contract_refs_metadata_with_components() {
        let toml_str = r#"
            [token-mock]
            implementation = { code_id = "0x1234::1", components = { "0" = "root", "1" = "holder" } }
            [token-mock.instances]
            alpha = { contract = "0xaaa::1", components = { "0" = "root", "1" = "holder" } }
            beta = { contract = "0xbbb::2" }
        "#;

        let metadata: ContractRefsMetadata = toml::from_str(toml_str).expect("should parse TOML");
        let token_mock = metadata.refs.get("token-mock").unwrap();

        let alpha = token_mock.instances.get("alpha").unwrap();
        assert_eq!(alpha.components.len(), 2);
        assert_eq!(alpha.components.get("0"), Some(&"root".to_string()));
        assert_eq!(alpha.components.get("1"), Some(&"holder".to_string()));

        let beta = token_mock.instances.get("beta").unwrap();
        assert!(beta.components.is_empty());

        let impl_config = token_mock.implementation.as_ref().unwrap();
        assert_eq!(impl_config.components.len(), 2);
        assert_eq!(impl_config.components.get("0"), Some(&"root".to_string()));
    }

    // =========================================================================
    // parse_components() tests
    // =========================================================================

    #[test]
    fn parse_components_with_valid_keys() {
        let config = InstanceConfig {
            contract: Some("abc123::1".to_string()),
            components: [
                ("1".to_string(), "holder".to_string()),
                ("0".to_string(), "root".to_string()),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        let parsed = config.parse_components();
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].type_index, 0);
        assert_eq!(parsed[0].type_name, "root");
        assert_eq!(parsed[1].type_index, 1);
        assert_eq!(parsed[1].type_name, "holder");
    }

    #[test]
    fn parse_components_with_invalid_key_returns_empty() {
        let config = InstanceConfig {
            contract: Some("abc123::1".to_string()),
            components: [
                ("0".to_string(), "root".to_string()),
                ("invalid".to_string(), "holder".to_string()),
            ]
            .into_iter()
            .collect(),
            ..Default::default()
        };
        let parsed = config.parse_components();
        assert!(
            parsed.is_empty(),
            "Non-numeric key should cause short-circuit to empty Vec"
        );
    }

    #[test]
    fn parse_components_with_empty_map_returns_empty() {
        let config = InstanceConfig {
            contract: Some("abc123::1".to_string()),
            components: BTreeMap::new(),
            ..Default::default()
        };
        let parsed = config.parse_components();
        assert!(parsed.is_empty());
    }
}
