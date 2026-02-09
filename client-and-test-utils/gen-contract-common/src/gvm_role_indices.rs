//! Common utilities for contract module handling
//!
//! This crate provides shared functionality for both the `#[contract]` macro
//! and the `cargo-genie` build tool to ensure consistent role index assignment.

/// Name of the root module that always gets role index 0
pub const ROOT_MODULE_NAME: &str = "root";

/// Information about a contract module and its assigned role index
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ModuleRoleAssignment {
    pub name: String,
    pub component_type_index: u32,
}

/// Assigns role indices to contract modules following the canonical ordering:
/// - Root module always gets index 0
/// - Other modules are assigned indices 1, 2, 3... in the order they appear
///
/// # Arguments
/// * `module_names` - List of module names in the order they appear in source code
///
/// # Returns
/// Vector of module assignments with their role indices
///
/// # Panics
/// Panics if no root module is found in the list
pub fn assign_role_indices(module_names: &[String]) -> Vec<ModuleRoleAssignment> {
    let root_idx = module_names
        .iter()
        .position(|m| m == ROOT_MODULE_NAME)
        .expect("No root module found in contract");

    let mut assignments = Vec::new();

    assignments.push(ModuleRoleAssignment {
        name: ROOT_MODULE_NAME.to_string(),
        component_type_index: 0,
    });

    let mut component_type_index = 1;
    for (idx, module_name) in module_names.iter().enumerate() {
        if idx != root_idx {
            assignments.push(ModuleRoleAssignment {
                name: module_name.clone(),
                component_type_index,
            });
            component_type_index = component_type_index
                .checked_add(1)
                .expect("Component type index overflow");
        }
    }

    assignments
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_assign_role_indices_root_first() {
        let modules = vec![
            "root".to_string(),
            "issuer".to_string(),
            "holder".to_string(),
        ];

        let assignments = assign_role_indices(&modules);

        assert_eq!(assignments.len(), 3);
        assert_eq!(assignments[0].name, "root");
        assert_eq!(assignments[0].component_type_index, 0);
        assert_eq!(assignments[1].name, "issuer");
        assert_eq!(assignments[1].component_type_index, 1);
        assert_eq!(assignments[2].name, "holder");
        assert_eq!(assignments[2].component_type_index, 2);
    }

    #[test]
    fn test_assign_role_indices_root_middle() {
        let modules = vec![
            "issuer".to_string(),
            "root".to_string(),
            "holder".to_string(),
        ];

        let assignments = assign_role_indices(&modules);

        assert_eq!(assignments.len(), 3);
        assert_eq!(assignments[0].name, "root");
        assert_eq!(assignments[0].component_type_index, 0);
        assert_eq!(assignments[1].name, "issuer");
        assert_eq!(assignments[1].component_type_index, 1);
        assert_eq!(assignments[2].name, "holder");
        assert_eq!(assignments[2].component_type_index, 2);
    }

    #[test]
    fn test_assign_role_indices_root_last() {
        let modules = vec![
            "issuer".to_string(),
            "holder".to_string(),
            "root".to_string(),
        ];

        let assignments = assign_role_indices(&modules);

        assert_eq!(assignments.len(), 3);
        assert_eq!(assignments[0].name, "root");
        assert_eq!(assignments[0].component_type_index, 0);
        assert_eq!(assignments[1].name, "issuer");
        assert_eq!(assignments[1].component_type_index, 1);
        assert_eq!(assignments[2].name, "holder");
        assert_eq!(assignments[2].component_type_index, 2);
    }

    #[test]
    #[should_panic(expected = "No root module found")]
    fn test_assign_role_indices_no_root() {
        let modules = vec!["issuer".to_string(), "holder".to_string()];
        assign_role_indices(&modules);
    }

    #[test]
    fn test_assign_role_indices_only_root() {
        let modules = vec!["root".to_string()];

        let assignments = assign_role_indices(&modules);

        assert_eq!(assignments.len(), 1);
        assert_eq!(assignments[0].name, "root");
        assert_eq!(assignments[0].component_type_index, 0);
    }
}
