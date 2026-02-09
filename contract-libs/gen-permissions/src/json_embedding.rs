use alloc::format;
use alloc::string::String;

/// Validates that a section name contains only allowed characters.
///
/// This function is used by both embed and reader macros to ensure consistent
/// validation. Returns an error message if the section name is invalid.
///
/// # Arguments
/// * `section_name` - The section name to validate
///
/// # Returns
/// * `Ok(())` if the section name is valid
/// * `Err(String)` with error message if invalid
///
/// # Examples
/// ```
/// use gen_permissions::json_embedding::validate_section_name;
///
/// assert!(validate_section_name("my-config").is_ok());
/// assert!(validate_section_name("app.data").is_ok());
/// assert!(validate_section_name("my_section").is_ok());
/// assert!(validate_section_name("invalid@name").is_err());
/// assert!(validate_section_name("123data").is_err());
/// ```
pub fn validate_section_name(section_name: &str) -> Result<(), String> {
    // Reject empty section names
    if section_name.is_empty() {
        return Err(String::from(
            "Section name cannot be empty. Please provide a non-empty name.",
        ));
    }

    // Check for allowed characters
    if !section_name
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-' || c == '.')
    {
        return Err(format!(
            "Section name '{section_name}' contains invalid characters. Only ASCII alphanumeric characters, '_', '-', and '.' are allowed."
        ));
    }

    // Check for leading digits
    if let Some(first_char) = section_name.chars().next()
        && first_char.is_ascii_digit()
    {
        return Err(format!(
            "Section name '{section_name}' cannot start with a digit. Please use a name that starts with a letter or underscore."
        ));
    }

    Ok(())
}

/// Converts a section name to a valid Rust identifier.
///
/// This function is used by both embed and reader macros to ensure consistent
/// identifier generation:
/// - Replaces '-' and '.' with '_' (since identifiers can't contain these)
/// - Keeps alphanumeric and '_' characters as-is
/// - Prepends '_' if the name starts with a digit
///
/// # Arguments
/// * `section_name` - The section name to convert
/// * `uppercase` - Whether to convert to uppercase (for embed macro static identifiers)
///
/// # Returns
/// A valid Rust identifier string
///
/// # Examples
/// ```
/// use gen_permissions::json_embedding::section_name_to_identifier;
///
/// assert_eq!(section_name_to_identifier("my-config", false), "my_config");
/// assert_eq!(section_name_to_identifier("my-config", true), "MY_CONFIG");
/// assert_eq!(section_name_to_identifier("123data", false), "_123data");
/// ```
pub fn section_name_to_identifier(section_name: &str, uppercase: bool) -> String {
    let mut identifier: String = section_name
        .chars()
        .map(|c| {
            if c == '-' || c == '.' {
                '_'
            } else if uppercase && c.is_ascii_alphabetic() {
                c.to_ascii_uppercase()
            } else {
                c // Keep alphanumeric and '_' as-is
            }
        })
        .collect();

    // Handle leading digits for identifiers
    if identifier
        .chars()
        .next()
        .map(|c| c.is_ascii_digit())
        .unwrap_or(false)
    {
        identifier.insert(0, '_');
    }

    identifier
}
