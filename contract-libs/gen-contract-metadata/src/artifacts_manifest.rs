#[cfg(not(feature = "std"))]
use alloc::{string::String, vec::Vec};
use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Current schema version for [`ContractArtifactsManifest`].
pub const ARTIFACTS_MANIFEST_SCHEMA_VERSION: &str = "1.0";

/// A toolchain-agnostic manifest describing the output artifacts for a Gen contract build.
///
/// Paths inside this manifest are **relative to the directory containing the manifest file**.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ContractArtifactsManifest {
    /// Schema version for forward compatibility.
    schema_version: String,
    /// Cargo/package-level contract name (used in output file naming).
    package_name: String,
    /// Contract name (from the `#[contract]` module).
    contract_name: String,
    /// Artifact information for each protocol module.
    modules: Vec<ModuleArtifacts>,
}

impl ContractArtifactsManifest {
    pub fn new(package_name: String, contract_name: String, modules: Vec<ModuleArtifacts>) -> Self {
        Self {
            schema_version: String::from(ARTIFACTS_MANIFEST_SCHEMA_VERSION),
            package_name,
            contract_name,
            modules,
        }
    }

    pub fn schema_version(&self) -> &str {
        &self.schema_version
    }

    pub fn package_name(&self) -> &str {
        &self.package_name
    }

    pub fn contract_name(&self) -> &str {
        &self.contract_name
    }

    pub fn modules(&self) -> &[ModuleArtifacts] {
        &self.modules
    }
}

/// Error returned when attempting to update module artifacts more than once.
#[derive(Clone, Debug, PartialEq, Eq, Error)]
pub enum ModuleArtifactsUpdateError {
    #[error("object_path can only be set once")]
    ObjectPathAlreadySet,
    #[error("abi_path can only be set once")]
    AbiPathAlreadySet,
}

/// Artifact outputs for a single protocol module.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModuleArtifacts {
    /// Module name as declared in the protocol (e.g. `system`, `issuer`).
    name: String,
    /// Component type index assigned to this module.
    component_type_index: u32,
    /// Relative path to the compiled ELF relocatable object (`.o`) for this module.
    ///
    /// `None` when linking was skipped.
    object_path: Option<String>,
    /// Relative path to the ABI JSON (`.abi.json`) for this module.
    ///
    /// `None` when linking was skipped or when no ABI was produced for the module.
    abi_path: Option<String>,
}

impl ModuleArtifacts {
    pub fn new(name: String, component_type_index: u32) -> Self {
        Self {
            name,
            component_type_index,
            object_path: None,
            abi_path: None,
        }
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn component_type_index(&self) -> u32 {
        self.component_type_index
    }

    pub fn object_path(&self) -> Option<&str> {
        self.object_path.as_deref()
    }

    pub fn abi_path(&self) -> Option<&str> {
        self.abi_path.as_deref()
    }

    pub fn update_object_path(
        &mut self,
        object_path: String,
    ) -> Result<(), ModuleArtifactsUpdateError> {
        if self.object_path.is_some() {
            return Err(ModuleArtifactsUpdateError::ObjectPathAlreadySet);
        }
        self.object_path = Some(object_path);
        Ok(())
    }

    pub fn update_abi_path(&mut self, abi_path: String) -> Result<(), ModuleArtifactsUpdateError> {
        if self.abi_path.is_some() {
            return Err(ModuleArtifactsUpdateError::AbiPathAlreadySet);
        }
        self.abi_path = Some(abi_path);
        Ok(())
    }
}

#[cfg(all(test, feature = "std"))]
mod tests {
    use super::*;
    use serde_json::json;

    /// This test guards **serde semantics** (the structs can be serialized/deserialized without
    /// losing information) and **ordering semantics** (module ordering is preserved).
    ///
    /// It is intentionally tolerant to cosmetic JSON changes (formatting, field ordering).
    #[test]
    fn manifest_round_trips_and_preserves_order() {
        let modules = vec![
            {
                let mut module = ModuleArtifacts::new("root".to_string(), 0);
                module
                    .update_object_path("my_token_0_root.o".to_string())
                    .expect("object_path should be set once");
                module
                    .update_abi_path("my_token_0_root.abi.json".to_string())
                    .expect("abi_path should be set once");
                module
            },
            {
                let mut module = ModuleArtifacts::new("issuer".to_string(), 1);
                module
                    .update_object_path("my_token_1_issuer.o".to_string())
                    .expect("object_path should be set once");
                module
                    .update_abi_path("my_token_1_issuer.abi.json".to_string())
                    .expect("abi_path should be set once");
                module
            },
        ];
        let manifest =
            ContractArtifactsManifest::new("my-token".to_string(), "my_token".to_string(), modules);

        let encoded = serde_json::to_string_pretty(&manifest).unwrap();
        let decoded: ContractArtifactsManifest = serde_json::from_str(&encoded).unwrap();

        assert_eq!(decoded.schema_version(), ARTIFACTS_MANIFEST_SCHEMA_VERSION);
        assert_eq!(decoded, manifest);
        assert_eq!(decoded.modules()[0].name(), "root");
        assert_eq!(decoded.modules()[1].name(), "issuer");
    }

    /// This test guards the **wire format** of the manifest.
    ///
    /// If this fails, it means we changed the JSON schema (field names/types/nesting) and any
    /// external consumer (e.g. future `client-sdk-macros` manifest reader) may break.
    #[test]
    fn manifest_json_shape_is_stable() {
        let mut module = ModuleArtifacts::new("root".to_string(), 0);
        module
            .update_object_path("my_token_0_root.o".to_string())
            .expect("object_path should be set once");
        module
            .update_abi_path("my_token_0_root.abi.json".to_string())
            .expect("abi_path should be set once");
        let manifest = ContractArtifactsManifest::new(
            "my-token".to_string(),
            "my_token".to_string(),
            vec![module],
        );

        let as_value = serde_json::to_value(&manifest).unwrap();
        let expected = json!({
            "schema_version": "1.0",
            "package_name": "my-token",
            "contract_name": "my_token",
            "modules": [{
                "name": "root",
                "component_type_index": 0,
                "object_path": "my_token_0_root.o",
                "abi_path": "my_token_0_root.abi.json",
            }]
        });

        assert_eq!(as_value, expected);
    }

    #[test]
    fn module_artifacts_updates_can_only_happen_once() {
        let mut module = ModuleArtifacts::new("root".to_string(), 0);
        module
            .update_object_path("my_token_0_root.o".to_string())
            .expect("object_path should be set once");
        let err = module
            .update_object_path("my_token_0_root_again.o".to_string())
            .unwrap_err();
        assert_eq!(err, ModuleArtifactsUpdateError::ObjectPathAlreadySet);
    }
}
