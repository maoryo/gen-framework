//! Tests for contract client and infrastructure generation

#[cfg(test)]
mod tests {
    use crate::contract_macro::generation::contract::{
        generate_contract_client, generate_contract_infrastructure,
        generate_contract_interface_traits,
    };
    use crate::contract_macro::types::{ComponentInfo, FunctionInfo, SelfKind};
    use crate::tests::custom_matchers::contains_patterns;
    use googletest::prelude::*;
    use std::collections::HashMap;
    use syn::parse_str;

    /// Test client generation with multiple components
    #[test]
    fn unified_protocol_client_generation() {
        let component_infos = vec![
            ComponentInfo {
                name: "root".to_string(),
                is_root: true,
                struct_name: "Root".to_string(),
                entry_functions: vec![],
                private_functions: vec![
                    FunctionInfo::builder()
                        .name(
                            parse_str("system_call")
                                .expect("Failed to parse system_call identifier"),
                        )
                        .inputs(vec![])
                        .output(parse_str("-> bool").expect("Failed to parse bool return type"))
                        .is_async(false)
                        .attribute_kind("private".to_string())
                        .self_kind(SelfKind::None)
                        .build(),
                ],
                install_functions: vec![],
                deploy_functions: vec![],
                installation_request_function: None,
                root_role_type: None,
                root_installation_return_type: None,
                error_type_name: None,
                struct_definitions: HashMap::new(),
                enum_definitions: HashMap::new(),
                type_alias_definitions: HashMap::new(),
                imports: vec![],
                struct_fields: vec![],
                is_unit_struct: true,
            },
            ComponentInfo {
                name: "worker".to_string(),
                is_root: false,
                struct_name: "Worker".to_string(),
                entry_functions: vec![
                    FunctionInfo::builder()
                        .name(parse_str("work").expect("Failed to parse work identifier"))
                        .inputs(vec![])
                        .output(parse_str("-> String").expect("Failed to parse String return type"))
                        .is_async(false)
                        .attribute_kind("entry".to_string())
                        .self_kind(SelfKind::None)
                        .build(),
                ],
                private_functions: vec![],
                install_functions: vec![],
                deploy_functions: vec![],
                installation_request_function: None,
                root_role_type: None,
                root_installation_return_type: None,
                error_type_name: None,
                struct_definitions: HashMap::new(),
                enum_definitions: HashMap::new(),
                type_alias_definitions: HashMap::new(),
                imports: vec![],
                struct_fields: vec![],
                is_unit_struct: true,
            },
        ];

        let client_result = generate_contract_client("test", &component_infos);
        let client_code = client_result.expect("Failed to generate contract client");
        let output_str = client_code.to_string();

        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub struct TestClient",
                "root :: RootEntryRouter",
                "worker :: WorkerEntryRouter",
            ])
        );
    }

    /// Test contract infrastructure generation
    #[test]
    fn contract_infrastructure_generation() {
        let component_infos = vec![
            ComponentInfo {
                name: "root".to_string(),
                is_root: true,
                struct_name: "Root".to_string(),
                entry_functions: vec![],
                private_functions: vec![],
                install_functions: vec![],
                deploy_functions: vec![],
                installation_request_function: None,
                root_role_type: None,
                root_installation_return_type: None,
                error_type_name: None,
                struct_definitions: HashMap::new(),
                enum_definitions: HashMap::new(),
                type_alias_definitions: HashMap::new(),
                imports: vec![],
                struct_fields: vec![],
                is_unit_struct: true,
            },
            ComponentInfo {
                name: "module_a".to_string(),
                is_root: false,
                struct_name: "ModuleA".to_string(),
                entry_functions: vec![],
                private_functions: vec![],
                install_functions: vec![],
                deploy_functions: vec![],
                installation_request_function: None,
                root_role_type: None,
                root_installation_return_type: None,
                error_type_name: None,
                struct_definitions: HashMap::new(),
                enum_definitions: HashMap::new(),
                type_alias_definitions: HashMap::new(),
                imports: vec![],
                struct_fields: vec![],
                is_unit_struct: true,
            },
        ];

        let infrastructure_result = generate_contract_infrastructure("test", &component_infos);
        assert_that!(infrastructure_result, ok(anything()));

        let infrastructure_code =
            infrastructure_result.expect("Failed to generate contract infrastructure");
        let output_str = infrastructure_code.to_string();

        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub struct TestClient",
                "pub struct TestInstaller",
                "pub enum TestProtocol",
            ])
        );
    }

    /// Test contract interface trait generation
    #[test]
    fn contract_interface_trait_generation() {
        let component_infos = vec![
            ComponentInfo {
                name: "root".to_string(),
                is_root: true,
                struct_name: "Root".to_string(),
                entry_functions: vec![
                    FunctionInfo::builder()
                        .name(parse_str("install").expect("Failed to parse install identifier"))
                        .inputs(vec![])
                        .output(
                            parse_str("-> genie::Result<()>")
                                .expect("Failed to parse Result return type"),
                        )
                        .is_async(true)
                        .attribute_kind("entry".to_string())
                        .self_kind(SelfKind::None)
                        .build(),
                ],
                private_functions: vec![],
                install_functions: vec![],
                deploy_functions: vec![],
                installation_request_function: None,
                root_role_type: None,
                root_installation_return_type: None,
                error_type_name: None,
                struct_definitions: HashMap::new(),
                enum_definitions: HashMap::new(),
                type_alias_definitions: HashMap::new(),
                imports: vec![],
                struct_fields: vec![],
                is_unit_struct: true,
            },
            ComponentInfo {
                name: "worker".to_string(),
                is_root: false,
                struct_name: "Worker".to_string(),
                entry_functions: vec![
                    FunctionInfo::builder()
                        .name(parse_str("work").expect("Failed to parse work identifier"))
                        .inputs(vec![])
                        .output(parse_str("-> String").expect("Failed to parse String return type"))
                        .is_async(false)
                        .attribute_kind("entry".to_string())
                        .self_kind(SelfKind::None)
                        .build(),
                ],
                private_functions: vec![],
                install_functions: vec![],
                deploy_functions: vec![],
                installation_request_function: None,
                root_role_type: None,
                root_installation_return_type: None,
                error_type_name: None,
                struct_definitions: HashMap::new(),
                enum_definitions: HashMap::new(),
                type_alias_definitions: HashMap::new(),
                imports: vec![],
                struct_fields: vec![],
                is_unit_struct: true,
            },
        ];

        let interface_traits =
            generate_contract_interface_traits("test_protocol", &component_infos);
        let output_str = interface_traits.to_string();

        assert_that!(
            output_str.as_str(),
            contains_patterns(&[
                "pub enum TestProtocolProtocol",
                "RootComponentProtocol",
                "WorkerComponentProtocol",
            ])
        );
    }
}
