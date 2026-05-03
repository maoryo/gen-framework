//! Tests for component information extraction from protocol modules

#[cfg(test)]
mod tests {
    use crate::contract_macro::parsing::extract_component_info;
    use crate::contract_macro::types::SelfKind;
    use crate::tests::contract_macro_tests::{create_root_test_module, create_user_test_module};
    use googletest::prelude::*;
    use syn::{ItemMod, parse_quote};

    /// Test component info extraction functionality
    #[test]
    fn test_extract_component_info() {
        let component_module: ItemMod = parse_quote! {
            pub mod test_component {
                use genie::{
                    allow_pub_on_non_entrypoint, entry, install, private, view, Result,
                };

                pub struct TestStruct;

                impl TestStruct {
                    #[view]
                    pub fn view_method() -> Result<String> {
                        Ok("view".to_string())
                    }

                    #[private]
                    pub async fn private_method(param: u64) -> Result<bool> {
                        Ok(true)
                    }

                    #[public]
                    pub fn entry_method() -> Result<u32> {
                        Ok(42)
                    }

                    #[install]
                    pub async fn install(
                        _installation_return_value: super::root::InstallConfig,
                    ) -> Result<Self> {
                        Ok(Self)
                    }

                    #[allow_pub_on_non_entrypoint]
                    pub fn regular_method() -> i32 {
                        0
                    }
                }
            }
        };

        let component_info =
            extract_component_info(&component_module).expect("Failed to extract component info");

        // Should extract private methods
        assert_eq!(component_info.private_functions.len(), 1);
        assert_eq!(component_info.private_functions[0].name, "private_method");
        assert!(component_info.private_functions[0].is_async);

        // Should extract entry methods (view, entry) - install is now tracked separately
        assert_eq!(component_info.entry_functions.len(), 2);

        let entry_names: Vec<String> = component_info
            .entry_functions
            .iter()
            .map(|f| f.name.to_string())
            .collect();

        assert_that!(entry_names, contains(eq("view_method")));
        assert_that!(entry_names, contains(eq("entry_method")));

        // Should extract install methods separately
        assert_eq!(component_info.install_functions.len(), 1);
        assert_eq!(component_info.install_functions[0].name, "install");
    }

    #[test]
    fn test_root_component_extraction() {
        let root_module = create_root_test_module();
        let info =
            extract_component_info(&root_module).expect("Failed to extract root component info");

        assert_eq!(info.name, "root");
        assert!(info.is_root);
        assert_eq!(info.deploy_functions.len(), 1);
        assert_eq!(info.entry_functions.len(), 2);
        assert_eq!(info.private_functions.len(), 1);

        let deploy_func = &info.deploy_functions[0];
        assert_eq!(deploy_func.name, "deploy");
        assert_eq!(deploy_func.attribute_kind, Some("deploy".to_string()));
        assert!(deploy_func.is_async);
        assert_eq!(deploy_func.inputs.len(), 2);

        let view_func = info
            .entry_functions
            .iter()
            .find(|f| f.name == "get_balance")
            .expect("get_balance not found");
        assert_eq!(view_func.attribute_kind, Some("view".to_string()));
        assert!(!view_func.is_async);
        assert_eq!(view_func.inputs.len(), 0);

        let public_func = info
            .entry_functions
            .iter()
            .find(|f| f.name == "generic_entry")
            .expect("generic_entry not found");
        assert_eq!(public_func.attribute_kind, Some("public".to_string()));
        assert!(!public_func.is_async);

        let private_func = &info.private_functions[0];
        assert_eq!(private_func.name, "internal_call");
        assert_eq!(private_func.attribute_kind, Some("private".to_string()));
        assert!(private_func.is_async);
        assert_eq!(private_func.inputs.len(), 1);
    }

    #[test]
    fn test_user_component_extraction() {
        let user_module = create_user_test_module();
        let info =
            extract_component_info(&user_module).expect("Failed to extract user component info");

        assert_eq!(info.name, "user");
        assert!(!info.is_root);
        assert_eq!(info.install_functions.len(), 1);
        assert_eq!(info.entry_functions.len(), 3);

        let install_func = &info.install_functions[0];
        assert_eq!(install_func.name, "install");
        assert_eq!(install_func.attribute_kind, Some("install".to_string()));
        assert!(install_func.is_async);
        // First param is the installation_request return value
        assert_eq!(install_func.inputs.len(), 1);

        let owner_func = info
            .entry_functions
            .iter()
            .find(|f| f.name == "transfer")
            .expect("transfer not found");
        assert_eq!(owner_func.attribute_kind, Some("owner".to_string()));
        assert!(!owner_func.is_async);
        assert_eq!(owner_func.inputs.len(), 2);

        let public_func = info
            .entry_functions
            .iter()
            .find(|f| f.name == "public_action")
            .expect("public_action not found");
        assert_eq!(public_func.attribute_kind, Some("public".to_string()));
        assert!(public_func.is_async);
        assert_eq!(public_func.inputs.len(), 1);
    }

    #[test]
    fn test_struct_field_extraction_for_non_unit_struct() {
        let component_module: ItemMod = parse_quote! {
            pub mod holder {
                use genie::{view, owner, install, Result};

                pub struct HolderComponent {
                    balance: u64,
                    owner: String,
                }

                impl HolderComponent {
                    #[install]
                    pub async fn install(
                        _metadata: super::root::InstallConfig,
                    ) -> Result<Self> {
                        Ok(Self { balance: 0, owner: String::new() })
                    }

                    #[view]
                    pub fn get_balance(&self) -> Result<u64> {
                        Ok(self.balance)
                    }

                    #[owner]
                    pub fn transfer(&mut self, amount: u64) -> Result<()> {
                        self.balance = self.balance.saturating_sub(amount);
                        Ok(())
                    }
                }
            }
        };

        let info =
            extract_component_info(&component_module).expect("Failed to extract component info");

        assert!(!info.is_unit_struct);
        assert_eq!(info.struct_fields.len(), 2);

        let field_names: Vec<String> = info
            .struct_fields
            .iter()
            .map(|f| f.name.to_string())
            .collect();
        assert_that!(field_names, contains(eq("balance")));
        assert_that!(field_names, contains(eq("owner")));
    }

    #[test]
    fn test_struct_field_extraction_for_unit_struct() {
        let component_module: ItemMod = parse_quote! {
            pub mod issuer {
                use genie::{owner, install, Result};

                pub struct IssuerComponent;

                impl IssuerComponent {
                    #[install]
                    pub async fn install(
                        _metadata: super::root::InstallConfig,
                    ) -> Result<Self> {
                        Ok(Self)
                    }

                    #[owner]
                    pub fn mint(destination: u64, amount: u64) -> Result<()> {
                        Ok(())
                    }
                }
            }
        };

        let info =
            extract_component_info(&component_module).expect("Failed to extract component info");

        assert!(info.is_unit_struct);
        assert!(info.struct_fields.is_empty());
    }

    #[test]
    fn test_self_kind_detection() {
        let component_module: ItemMod = parse_quote! {
            pub mod holder {
                use genie::{view, owner, private, install, Result};

                pub struct HolderComponent {
                    balance: u64,
                }

                impl HolderComponent {
                    #[install]
                    pub async fn install(
                        _metadata: super::root::InstallConfig,
                    ) -> Result<Self> {
                        Ok(Self { balance: 0 })
                    }

                    #[view]
                    pub fn immutable_method(&self) -> Result<u64> {
                        Ok(self.balance)
                    }

                    #[owner]
                    pub fn mutable_method(&mut self, amount: u64) -> Result<()> {
                        self.balance = amount;
                        Ok(())
                    }

                    #[private]
                    pub fn static_method(amount: u64) -> Result<()> {
                        Ok(())
                    }
                }
            }
        };

        let info =
            extract_component_info(&component_module).expect("Failed to extract component info");

        let immutable_func = info
            .entry_functions
            .iter()
            .find(|f| f.name == "immutable_method")
            .expect("immutable_method not found");
        assert_eq!(immutable_func.self_kind, SelfKind::Ref);

        let mutable_func = info
            .entry_functions
            .iter()
            .find(|f| f.name == "mutable_method")
            .expect("mutable_method not found");
        assert_eq!(mutable_func.self_kind, SelfKind::RefMut);

        let static_func = info
            .private_functions
            .iter()
            .find(|f| f.name == "static_method")
            .expect("static_method not found");
        assert_eq!(static_func.self_kind, SelfKind::None);
    }
}
