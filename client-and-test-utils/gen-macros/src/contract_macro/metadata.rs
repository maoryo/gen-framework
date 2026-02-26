//! Cargo.toml metadata parsing for provider contract reference types.
//!
//! This module reads `[package.metadata.genie]` from Cargo.toml to generate
//! validated contract reference types (instances and implementations) on the
//! provider side.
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
}

/// Configuration for a named contract instance.
///
/// Supports two syntaxes:
/// - Compact: `{ contract = "deployer_entity::component_index" }`
/// - Explicit: `{ deployer_entity = "...", component_index = 1 }`
#[derive(Debug, Clone, Default, Deserialize)]
pub(crate) struct InstanceConfig {
    /// Compact: Contract address in format "deployer_entity_id::component_index".
    pub contract: Option<String>,
    /// Explicit: The deployer entity ID (hex string, with or without 0x prefix).
    pub deployer_entity: Option<String>,
    /// Explicit: The component index.
    pub component_index: Option<u64>,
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
    /// Whether this component has entry points (and therefore router types).
    /// When true, the component module contains `{PascalName}EntryLocalRouter`
    /// and `{PascalName}EntryRemoteRouter` types.
    pub(crate) has_routers: bool,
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

#[cfg(test)]
mod tests {
    use vm_primitives::VmComponentIndex;
    use vm_primitives::gvm::GvmPushIndex;

    use super::{ImplementationConfig, InstanceConfig, parse_entity_id};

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
}
