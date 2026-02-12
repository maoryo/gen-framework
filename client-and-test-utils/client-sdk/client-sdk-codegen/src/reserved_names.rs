//! Reserved module names that cannot be used as contract ref source names.
//!
//! These names are reserved because they are used by generated code modules.
//! Contract ref sources that would normalize to these names (after snake_case conversion)
//! are filtered out to prevent naming collisions.

/// Reserved module names that conflict with generated code modules.
///
/// Add new names here when introducing new generated submodules at the component level.
/// Names should be in snake_case (the normalized form after conversion).
pub(crate) const RESERVED_MODULE_NAMES: &[&str] = &[
    // Generated storage module for contract state
    "storage", // Generated events module for contract events (future)
    "events",  // Generated errors module for contract error types (future)
    "errors",
];

/// Check if a module name (in snake_case) is reserved.
pub(crate) fn is_reserved_module_name(name: &str) -> bool {
    RESERVED_MODULE_NAMES.contains(&name)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn storage_is_reserved() {
        assert!(is_reserved_module_name("storage"));
    }

    #[test]
    fn events_is_reserved() {
        assert!(is_reserved_module_name("events"));
    }

    #[test]
    fn errors_is_reserved() {
        assert!(is_reserved_module_name("errors"));
    }

    #[test]
    fn random_name_is_not_reserved() {
        assert!(!is_reserved_module_name("token_mock"));
        assert!(!is_reserved_module_name("my_contract"));
    }
}
