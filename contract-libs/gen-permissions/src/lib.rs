#![no_std]
//! Permissions and JSON embedding utilities for the Gen Virtual Machine (GVM) framework.
//!
//! This crate provides permission types and JSON embedding utilities used throughout
//! the GVM ecosystem for component and activation development and management.

extern crate alloc;
use alloc::format;
use alloc::string::String;

use borsh::{BorshDeserialize, BorshSerialize};

pub mod json_embedding;

/// Permission roles for protocol components.
#[derive(
    Debug,
    Clone,
    PartialEq,
    Eq,
    BorshSerialize,
    BorshDeserialize,
    Hash,
    PartialOrd,
    Ord,
    strum_macros::Display,
    strum_macros::VariantNames,
    gen_types_macros::StandardPermissions,
)]
pub enum Permissions {
    /// Special - default for any role that is not set - if set #[entry(None)] anyone can access this function
    None,
    /// Special - allows this role to access all other roles except unique System role.
    All,
    /// Special - reserved for the system role - this role is set implicitly during installation
    System,
    /// Special - by default the permission component allows anyone assigned this role to:
    ///  - change User role permissions (assign, revoke)
    ///  - change Admin role permissions (assign, revoke)
    ///  - delete the component
    Owner,
    /// Administrative role with elevated privileges defined by the component (does not imply universal access).
    Admin,
    /// Standard user role with limited, application-defined permissions.
    User,
    /// Temporary role with activation-bounded privileges.
    Temporary,
    /// Custom permission with a specific permission level
    Custom(CustomPermissionId),
}

#[derive(
    Debug, Clone, Copy, PartialEq, Eq, Hash, BorshSerialize, BorshDeserialize, PartialOrd, Ord,
)]
pub struct CustomPermissionId(u32);

impl CustomPermissionId {
    pub const fn new(value: u32) -> Self {
        CustomPermissionId(value)
    }

    pub fn get(&self) -> u32 {
        self.0
    }
}

impl core::str::FromStr for Permissions {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let trimmed = s.trim();

        // First try to parse as a custom permission (case-insensitive)
        if let Some(result) = Self::try_parse_custom_permission(trimmed) {
            return result;
        }

        // Use the helper enum to parse standard variants
        // The From trait is generated automatically by the macro
        trimmed
            .parse::<StandardPermissions>()
            .map(|standard_perm| standard_perm.into())
            .map_err(|_| {
                format!(
                    "Unknown permission: '{trimmed}'. Valid permissions are: {} (case-insensitive)",
                    Self::get_valid_permissions_list()
                )
            })
    }
}

/// Parse a custom permission value from a string in the format "custom(value)" (case-insensitive).
/// Returns the parsed u32 value or an error message.
pub fn parse_custom_permission_value(s: &str) -> Option<Result<u32, String>> {
    let trimmed = s.trim();
    let custom_prefix = "custom(";
    let suffix = ")";

    if trimmed.len() < custom_prefix.len() + suffix.len() {
        return None;
    }

    // Check if it starts with "custom(" (case-insensitive) and ends with ")"
    if trimmed[..custom_prefix.len()].eq_ignore_ascii_case(custom_prefix)
        && trimmed.ends_with(suffix)
    {
        let inner = &trimmed[custom_prefix.len()..trimmed.len() - suffix.len()];
        let trimmed_inner = inner.trim();
        match trimmed_inner.parse::<u32>() {
            Ok(value) => Some(Ok(value)),
            Err(_) => Some(Err(format!(
                "Invalid custom permission value: '{trimmed_inner}'"
            ))),
        }
    } else {
        None
    }
}

impl Permissions {
    /// Base value for custom permissions in u64 representation.
    /// Custom permissions are mapped to values starting from u8::MAX + 1.
    const CUSTOM_BASE: u64 = u8::MAX as u64;

    /// Try to parse a custom permission in the format "custom(value)" (case-insensitive)
    fn try_parse_custom_permission(s: &str) -> Option<Result<Self, String>> {
        match parse_custom_permission_value(s) {
            Some(Ok(value)) => Some(Ok(Permissions::Custom(CustomPermissionId::new(value)))),
            Some(Err(err)) => Some(Err(err)),
            None => None,
        }
    }

    /// Get a formatted list of valid permissions for error messages
    fn get_valid_permissions_list() -> String {
        // Use the exported standard permission variants constant
        let variants_str = STANDARD_PERMISSION_VARIANTS.join(", ");
        format!("{variants_str}, Custom(value)")
    }

    /// Converts the permission to a u64 value using stable discriminants.
    /// For Custom permissions, uses a base discriminant (u8::MAX) plus the custom value.
    pub fn to_u64(&self) -> u64 {
        match self {
            Permissions::Custom(custom_id) => Self::CUSTOM_BASE + custom_id.get() as u64,
            Permissions::None => 0,
            Permissions::All => 1,
            Permissions::System => 2,
            Permissions::Owner => 3,
            Permissions::Admin => 4,
            Permissions::User => 5,
            Permissions::Temporary => 6,
        }
    }

    /// Converts a u64 value back to a Permission using stable discriminants.
    /// Returns an error if the value doesn't correspond to a valid permission.
    pub fn from_u64(value: u64) -> Result<Self, String> {
        match value {
            0 => Ok(Permissions::None),
            1 => Ok(Permissions::All),
            2 => Ok(Permissions::System),
            3 => Ok(Permissions::Owner),
            4 => Ok(Permissions::Admin),
            5 => Ok(Permissions::User),
            6 => Ok(Permissions::Temporary),
            v if v >= Self::CUSTOM_BASE && v <= Self::CUSTOM_BASE + u32::MAX as u64 => {
                let custom_value = (v - Self::CUSTOM_BASE) as u32;
                Ok(Permissions::Custom(CustomPermissionId::new(custom_value)))
            }
            _ => Err(format!("Invalid permission value: {value}")),
        }
    }
}
