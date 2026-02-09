//! OpenRPC documentation generator for Gen Validator RPC API.
//!
//! This crate generates OpenRPC specification files from the ValidatorRpcApi trait,
//! following the OpenRPC specification <https://spec.open-rpc.org>.
//!
//! ## Using the `#[open_rpc]` macro
//!
//! The easiest way to generate OpenRPC documentation is to use the `#[open_rpc]` macro
//! on your RPC trait definition:
//!
//! ```rust,ignore
//! use open_rpc::open_rpc;
//! use jsonrpsee::proc_macros::rpc;
//!
//! #[open_rpc]
//! #[rpc(server, client)]
//! pub trait MyRpcApi {
//!     /// Sends a greeting to the server.
//!     #[method(name = "greet")]
//!     async fn greet(&self, name: String) -> RpcResult<String>;
//! }
//! ```
//!
//! This generates a `MyRpcApiOpenRpc` struct that implements `OpenRpcModuleProvider`.

// Re-export the proc macro
pub use open_rpc_macros::open_rpc;

use std::collections::BTreeMap;

use bon::Builder;
use schemars::JsonSchema;
use schemars::r#gen::{SchemaGenerator, SchemaSettings};
use schemars::schema::SchemaObject;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Project metadata for generating an OpenRPC specification.
#[derive(Builder)]
pub struct ProjectInfo {
    version: String,
    title: String,
    description: String,
    contact_name: String,
    contact_url: String,
    contact_email: String,
    license: String,
    license_url: String,
}

/// OPEN-RPC documentation following the OpenRPC specification <https://spec.open-rpc.org>
/// The implementation is partial, only required fields and subset of optional fields
/// in the specification are implemented catered to Gen's needs.
#[derive(Serialize, Deserialize, Clone)]
pub struct Project {
    openrpc: String,
    info: Info,
    methods: Vec<Method>,
    components: Components,
}

impl Project {
    fn new(info: &ProjectInfo) -> Self {
        let openrpc = "1.2.6".to_string();
        Self {
            openrpc,
            info: Info {
                title: info.title.clone(),
                description: Some(info.description.clone()),
                terms_of_service: None,
                contact: Some(Contact {
                    name: info.contact_name.clone(),
                    url: Some(info.contact_url.clone()),
                    email: Some(info.contact_email.clone()),
                }),
                license: Some(License {
                    name: info.license.clone(),
                    url: Some(info.license_url.clone()),
                }),
                version: info.version.clone(),
            },
            methods: vec![],
            components: Components {
                content_descriptors: Default::default(),
                schemas: Default::default(),
            },
        }
    }

    pub fn add_module(&mut self, module: Module) {
        self.methods.extend(module.methods);
        self.methods.sort_by(|m, n| m.name.cmp(&n.name));
        self.components.schemas.extend(module.components.schemas);
        self.components
            .content_descriptors
            .extend(module.components.content_descriptors);
    }
}

pub struct Module {
    methods: Vec<Method>,
    components: Components,
}

/// Trait for RPC APIs to provide their OpenRPC module definition.
///
/// This allows each RPC API to define its own OpenRPC documentation
/// alongside its trait definition, eliminating duplication.
pub trait OpenRpcModuleProvider {
    /// Builds and returns the OpenRPC module for this RPC API.
    ///
    /// Implementations should use `RpcModuleDocBuilder` to construct
    /// the module with all methods, parameters, and result types.
    ///
    /// # Arguments
    ///
    /// This function takes no arguments.
    ///
    /// # Returns
    ///
    /// A `Module` containing the OpenRPC method definitions and component schemas
    /// for this RPC API.
    ///
    /// # Errors
    ///
    /// This function does not return a `Result` and does not report errors directly.
    ///
    /// # Panics
    ///
    /// Not expected to panic under normal conditions.
    fn build_openrpc_module() -> Module;
}

pub struct RpcModuleDocBuilder {
    schema_generator: SchemaGenerator,
    methods: BTreeMap<String, Method>,
    content_descriptors: BTreeMap<String, ContentDescriptor>,
}

impl Default for RpcModuleDocBuilder {
    fn default() -> Self {
        let schema_generator = SchemaSettings::default()
            .with(|s| {
                s.definitions_path = "#/components/schemas/".to_string();
            })
            .into_generator();

        Self {
            schema_generator,
            methods: BTreeMap::new(),
            content_descriptors: BTreeMap::new(),
        }
    }
}

/// Configuration for adding a method to the OpenRPC documentation.
#[derive(Builder)]
pub struct MethodConfig {
    name: String,
    params: Vec<ContentDescriptor>,
    result: Option<ContentDescriptor>,
    doc: String,
    tag: Option<String>,
    deprecated: bool,
}

impl RpcModuleDocBuilder {
    pub fn build(mut self) -> Module {
        Module {
            methods: self.methods.into_values().collect(),
            components: Components {
                content_descriptors: self.content_descriptors,
                // Extract all accumulated schema definitions. The type parameter
                // is arbitrary; we only need the definitions map.
                schemas: self
                    .schema_generator
                    .root_schema_for::<u8>()
                    .definitions
                    .into_iter()
                    .map(|(name, schema)| (name, schema.into_object()))
                    .collect::<BTreeMap<_, _>>(),
            },
        }
    }

    pub fn add_method(&mut self, config: MethodConfig) {
        let tags = config
            .tag
            .map(|t| Tag::new(&t))
            .into_iter()
            .collect::<Vec<_>>();
        let description = if config.doc.trim().is_empty() {
            None
        } else {
            Some(config.doc.trim().to_string())
        };
        self.methods.insert(
            config.name.clone(),
            Method {
                name: config.name,
                description,
                params: config.params,
                result: config.result,
                tags,
                examples: Vec::new(),
                deprecated: config.deprecated,
            },
        );
    }

    pub fn create_content_descriptor<T: JsonSchema>(
        &mut self,
        name: &str,
        summary: Option<String>,
        description: Option<String>,
        required: bool,
    ) -> ContentDescriptor {
        let schema = self.schema_generator.subschema_for::<T>().into_object();
        ContentDescriptor {
            name: name.replace(' ', ""),
            summary,
            description,
            required,
            schema,
            deprecated: false,
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct ContentDescriptor {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "is_false")]
    required: bool,
    schema: SchemaObject,
    #[serde(skip_serializing_if = "is_false")]
    deprecated: bool,
}

fn is_false(value: &bool) -> bool {
    !*value
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct Method {
    name: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    tags: Vec<Tag>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    params: Vec<ContentDescriptor>,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<ContentDescriptor>,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    examples: Vec<ExamplePairing>,
    #[serde(skip_serializing_if = "is_false")]
    deprecated: bool,
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct ExamplePairing {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    params: Vec<Example>,
    result: Example,
}

fn create_param_example((name, value): (&str, Value)) -> Example {
    Example {
        name: name.to_string(),
        summary: None,
        description: None,
        value,
    }
}

impl ExamplePairing {
    pub fn new(name: &str, params: Vec<(&str, Value)>, result: Value) -> Self {
        Self {
            name: name.to_string(),
            description: None,
            summary: None,
            params: params.into_iter().map(create_param_example).collect(),
            result: Example {
                name: "Result".to_string(),
                summary: None,
                description: None,
                value: result,
            },
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
pub struct Example {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    value: Value,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct Tag {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    summary: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
}

impl Tag {
    pub(crate) fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            summary: None,
            description: None,
        }
    }
}

#[derive(Serialize, Deserialize, Default, Clone)]
#[serde(rename_all = "camelCase")]
struct Info {
    title: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    terms_of_service: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    contact: Option<Contact>,
    #[serde(skip_serializing_if = "Option::is_none")]
    license: Option<License>,
    version: String,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct Contact {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<String>,
}

#[derive(Serialize, Deserialize, Default, Clone)]
struct License {
    name: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    url: Option<String>,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
struct Components {
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    content_descriptors: BTreeMap<String, ContentDescriptor>,
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    schemas: BTreeMap<String, SchemaObject>,
}

/// Generate the OpenRPC Project using a provider.
///
/// This is a generic function that works with any RPC API that implements
/// `OpenRpcModuleProvider`. The provider is responsible for building the
/// OpenRPC module definition.
pub fn generate_openrpc_spec<P: OpenRpcModuleProvider>(info: &ProjectInfo) -> Project {
    let mut open_rpc = Project::new(info);
    open_rpc.add_module(P::build_openrpc_module());
    open_rpc
}
