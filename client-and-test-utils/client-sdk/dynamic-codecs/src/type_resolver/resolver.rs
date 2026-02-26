use std::collections::HashMap;

use gen_contract_metadata::abi::abi_v1::{
    AbiContract, AbiEnumDef, AbiImportedDef, AbiMethod, AbiMethodValueType, AbiStructDef,
    AbiTypeDefinition, AbiValueType, AbiVariantFields,
};

use gen_system_types::system_types::{self, SystemType};

use crate::error::{DynamicCodecError, Result};

use super::{ResolvedEnumFields, ResolvedEnumVariant, ResolvedStructField, ResolvedTypeTree};

/// Resolves named types and imported type layouts from an ABI contract.
///
/// Uses HashMaps internally for O(1) lookup of methods, types, and events.
pub(crate) struct TypeResolver<'a> {
    methods: HashMap<&'a str, &'a AbiMethod>,
    types: HashMap<&'a str, &'a AbiTypeDefinition>,
    events: HashMap<&'a str, &'a AbiTypeDefinition>,
}

impl<'a> TypeResolver<'a> {
    /// Creates a new type resolver for the given ABI contract.
    ///
    /// Builds internal HashMaps for efficient method, type, and event lookup.
    pub(crate) fn new(abi: &'a AbiContract) -> Self {
        let methods = abi.methods.iter().map(|m| (m.name.as_ref(), m)).collect();
        let types = abi.types.iter().map(|t| (t.name.as_ref(), t)).collect();
        let events = abi.events.iter().map(|e| (e.name.as_ref(), e)).collect();
        Self {
            methods,
            types,
            events,
        }
    }

    /// Finds a method by name in the ABI.
    ///
    /// # Arguments
    ///
    /// * `name` - The method name to find
    ///
    /// # Returns
    ///
    /// The method if found.
    ///
    /// # Errors
    ///
    /// Returns `MethodNotFound` if no method with the given name exists.
    pub(crate) fn find_method(&self, name: &str) -> Result<&'a AbiMethod> {
        self.methods
            .get(name)
            .copied()
            .ok_or_else(|| DynamicCodecError::MethodNotFound(name.to_string()))
    }

    /// Finds a type definition by name in the ABI's types array.
    ///
    /// # Arguments
    ///
    /// * `name` - The type name to find
    ///
    /// # Returns
    ///
    /// The type definition if found.
    ///
    /// # Errors
    ///
    /// Returns `TypeNotFound` if no type with the given name exists.
    pub(crate) fn find_type(&self, name: &str) -> Result<&'a AbiTypeDefinition> {
        self.types
            .get(name)
            .copied()
            .ok_or_else(|| DynamicCodecError::TypeNotFound(name.to_string()))
    }

    /// Finds an event type definition by name in the ABI's events array.
    ///
    /// # Arguments
    ///
    /// * `name` - The event type name to find
    ///
    /// # Returns
    ///
    /// The event type definition if found.
    ///
    /// # Errors
    ///
    /// Returns `EventNotFound` if no event type with the given name exists.
    pub(crate) fn find_event(&self, name: &str) -> Result<&'a AbiTypeDefinition> {
        self.events
            .get(name)
            .copied()
            .ok_or_else(|| DynamicCodecError::EventNotFound(name.to_string()))
    }

    /// Fully resolves an ABI value type into a type tree.
    ///
    /// This is used for decoding event payloads where we have a type definition
    /// rather than a method signature.
    pub(crate) fn resolve_type_definition_tree(
        &self,
        def: &AbiValueType,
        max_depth: u32,
    ) -> Result<ResolvedTypeTree> {
        self.resolve_value_type_tree(def, "event", max_depth, 0)
    }

    /// Fully resolves a method type into an owned tree with a recursion guard.
    pub(crate) fn resolve_method_type_tree(
        &self,
        ty: &'a AbiMethodValueType,
        max_depth: u32,
    ) -> Result<ResolvedTypeTree> {
        self.resolve_method_type_tree_inner(ty, "method", max_depth, 0)
    }

    fn resolve_method_type_tree_inner(
        &self,
        ty: &'a AbiMethodValueType,
        context: &str,
        max_depth: u32,
        depth: u32,
    ) -> Result<ResolvedTypeTree> {
        self.check_depth(context, max_depth, depth)?;
        let next_depth = depth.saturating_add(1);
        match ty {
            AbiMethodValueType::Primitive(p) => Ok(ResolvedTypeTree::Primitive(*p)),
            AbiMethodValueType::Named(name) => {
                let def = self.find_type(name.as_ref())?;
                self.resolve_definition_tree(def, def.name.as_ref(), max_depth, next_depth)
            }
            AbiMethodValueType::Array { inner, length } => {
                let inner_ctx = format!("{context}[]");
                let inner_resolved =
                    self.resolve_method_type_tree_inner(inner, &inner_ctx, max_depth, next_depth)?;
                Ok(ResolvedTypeTree::Array {
                    inner: Box::new(inner_resolved),
                    length: *length,
                })
            }
            AbiMethodValueType::Vector(inner) => {
                let inner_ctx = format!("{context}[]");
                let inner_resolved =
                    self.resolve_method_type_tree_inner(inner, &inner_ctx, max_depth, next_depth)?;
                Ok(ResolvedTypeTree::Vector(Box::new(inner_resolved)))
            }
            AbiMethodValueType::Tuple(elements) => {
                let resolved = elements
                    .iter()
                    .enumerate()
                    .map(|(i, elem)| {
                        self.resolve_method_type_tree_inner(
                            elem,
                            &format!("{context}.{i}"),
                            max_depth,
                            next_depth,
                        )
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok(ResolvedTypeTree::Tuple(resolved))
            }
            AbiMethodValueType::Option(inner) => {
                let inner_ctx = format!("{context}?");
                let inner_resolved =
                    self.resolve_method_type_tree_inner(inner, &inner_ctx, max_depth, next_depth)?;
                Ok(ResolvedTypeTree::Option(Box::new(inner_resolved)))
            }
            AbiMethodValueType::Map { key, value } => {
                let key_ctx = format!("{context}.key");
                let value_ctx = format!("{context}.value");
                let key_resolved =
                    self.resolve_method_type_tree_inner(key, &key_ctx, max_depth, next_depth)?;
                let value_resolved =
                    self.resolve_method_type_tree_inner(value, &value_ctx, max_depth, next_depth)?;
                Ok(ResolvedTypeTree::Map {
                    key: Box::new(key_resolved),
                    value: Box::new(value_resolved),
                })
            }
            AbiMethodValueType::Set(inner) => {
                let inner_ctx = format!("{context}.element");
                let inner_resolved =
                    self.resolve_method_type_tree_inner(inner, &inner_ctx, max_depth, next_depth)?;
                Ok(ResolvedTypeTree::Set(Box::new(inner_resolved)))
            }
            AbiMethodValueType::Imported(imported) => {
                self.resolve_imported_method_type_tree(imported, max_depth, next_depth)
            }
            AbiMethodValueType::ContractRef(_) => {
                // ContractRef types (including SelfRef variants) are validated contract-side as GvmComponentId
                self.resolve_contract_ref_as_gvm_component_id()
            }
        }
    }

    fn resolve_definition_tree(
        &self,
        def: &'a AbiTypeDefinition,
        type_name: &str,
        max_depth: u32,
        depth: u32,
    ) -> Result<ResolvedTypeTree> {
        self.resolve_value_type_tree(&def.def, type_name, max_depth, depth)
    }

    fn resolve_value_type_tree(
        &self,
        ty: &AbiValueType,
        context: &str,
        max_depth: u32,
        depth: u32,
    ) -> Result<ResolvedTypeTree> {
        self.check_depth(context, max_depth, depth)?;
        let next_depth = depth.saturating_add(1);
        match ty {
            AbiValueType::Primitive(p) => Ok(ResolvedTypeTree::Primitive(*p)),
            AbiValueType::Named(name) => {
                let def = self.find_type(name.as_ref())?;
                self.resolve_definition_tree(def, def.name.as_ref(), max_depth, next_depth)
            }
            AbiValueType::Array { inner, length } => {
                let inner_ctx = format!("{context}[]");
                let inner_resolved =
                    self.resolve_value_type_tree(inner, &inner_ctx, max_depth, next_depth)?;
                Ok(ResolvedTypeTree::Array {
                    inner: Box::new(inner_resolved),
                    length: *length,
                })
            }
            AbiValueType::Vector(inner) => {
                let inner_ctx = format!("{context}[]");
                let inner_resolved =
                    self.resolve_value_type_tree(inner, &inner_ctx, max_depth, next_depth)?;
                Ok(ResolvedTypeTree::Vector(Box::new(inner_resolved)))
            }
            AbiValueType::Tuple(elements) => {
                let resolved = elements
                    .iter()
                    .enumerate()
                    .map(|(i, elem)| {
                        self.resolve_value_type_tree(
                            elem,
                            &format!("{context}.{i}"),
                            max_depth,
                            next_depth,
                        )
                    })
                    .collect::<Result<Vec<_>>>()?;
                Ok(ResolvedTypeTree::Tuple(resolved))
            }
            AbiValueType::Option(inner) => {
                let inner_ctx = format!("{context}?");
                let inner_resolved =
                    self.resolve_value_type_tree(inner, &inner_ctx, max_depth, next_depth)?;
                Ok(ResolvedTypeTree::Option(Box::new(inner_resolved)))
            }
            AbiValueType::Map { key, value } => {
                let key_ctx = format!("{context}.key");
                let value_ctx = format!("{context}.value");
                let key_resolved =
                    self.resolve_value_type_tree(key, &key_ctx, max_depth, next_depth)?;
                let value_resolved =
                    self.resolve_value_type_tree(value, &value_ctx, max_depth, next_depth)?;
                Ok(ResolvedTypeTree::Map {
                    key: Box::new(key_resolved),
                    value: Box::new(value_resolved),
                })
            }
            AbiValueType::Set(inner) => {
                let inner_ctx = format!("{context}.element");
                let inner_resolved =
                    self.resolve_value_type_tree(inner, &inner_ctx, max_depth, next_depth)?;
                Ok(ResolvedTypeTree::Set(Box::new(inner_resolved)))
            }
            AbiValueType::Imported(imported) => {
                self.resolve_imported_value_type_tree(imported, max_depth, next_depth)
            }
            AbiValueType::Struct(struct_def) => {
                self.resolve_struct_def_tree(struct_def, context, context, max_depth, next_depth)
            }
            AbiValueType::Enum(enum_def) => {
                self.resolve_enum_def_tree(enum_def, context, context, max_depth, next_depth)
            }
            AbiValueType::ContractRef(_) => {
                // ContractRef types (including SelfRef variants) are validated contract-side as GvmComponentId
                self.resolve_contract_ref_as_gvm_component_id()
            }
        }
    }

    fn resolve_struct_def_tree(
        &self,
        def: &AbiStructDef,
        type_name: &str,
        context: &str,
        max_depth: u32,
        depth: u32,
    ) -> Result<ResolvedTypeTree> {
        self.check_depth(context, max_depth, depth)?;
        let next_depth = depth.saturating_add(1);
        let mut fields = Vec::with_capacity(def.fields.len());
        for field in &def.fields {
            let field_ctx = format!("{context}.{}", field.name);
            let resolved =
                self.resolve_value_type_tree(&field.r#type, &field_ctx, max_depth, next_depth)?;
            fields.push(ResolvedStructField {
                name: field.name.to_string(),
                r#type: resolved,
            });
        }
        Ok(ResolvedTypeTree::Struct {
            type_name: type_name.to_string(),
            fields,
        })
    }

    fn resolve_enum_def_tree(
        &self,
        def: &AbiEnumDef,
        type_name: &str,
        context: &str,
        max_depth: u32,
        depth: u32,
    ) -> Result<ResolvedTypeTree> {
        self.check_depth(context, max_depth, depth)?;
        let next_depth = depth.saturating_add(1);
        let mut variants = Vec::with_capacity(def.variants.len());
        for variant in &def.variants {
            let variant_ctx = format!("{context}::{}", variant.name);
            let fields = match &variant.fields {
                // Unit variant: no fields. Example enum: `enum Message { Quit, Move, Write, ChangeColor }`
                None => ResolvedEnumFields::Unit,
                // Tuple variant: [field1, field2, ...]. Example enum: `enum Message { Move(i32, i32), Write(String), ChangeColor(u8, u8, u8) }`
                Some(AbiVariantFields::Tuple(types)) => {
                    let values = types
                        .iter()
                        .enumerate()
                        .map(|(i, ty)| {
                            self.resolve_value_type_tree(
                                ty,
                                &format!("{variant_ctx}.{i}"),
                                max_depth,
                                next_depth,
                            )
                        })
                        .collect::<Result<Vec<_>>>()?;
                    ResolvedEnumFields::Tuple(values)
                }
                // Named variant: {"field1": value1, "field2": value2}. Example enum: `enum Message { Move { x: i32, y: i32 }, Write { message: String }, ChangeColor { r: u8, g: u8, b: u8 } }`
                Some(AbiVariantFields::Named(named_fields)) => {
                    let mut fields_resolved = Vec::with_capacity(named_fields.len());
                    for field in named_fields {
                        let field_ctx = format!("{variant_ctx}.{}", field.name);
                        let resolved = self.resolve_value_type_tree(
                            &field.r#type,
                            &field_ctx,
                            max_depth,
                            next_depth,
                        )?;
                        fields_resolved.push(ResolvedStructField {
                            name: field.name.to_string(),
                            r#type: resolved,
                        });
                    }
                    ResolvedEnumFields::Named(fields_resolved)
                }
            };

            variants.push(ResolvedEnumVariant {
                name: variant.name.to_string(),
                fields,
            });
        }
        Ok(ResolvedTypeTree::Enum {
            type_name: type_name.to_string(),
            variants,
        })
    }

    fn resolve_imported_method_type_tree(
        &self,
        imported: &AbiImportedDef,
        max_depth: u32,
        depth: u32,
    ) -> Result<ResolvedTypeTree> {
        self.resolve_imported_type_tree_inner(imported, max_depth, depth)
    }

    fn resolve_imported_value_type_tree(
        &self,
        imported: &AbiImportedDef,
        max_depth: u32,
        depth: u32,
    ) -> Result<ResolvedTypeTree> {
        self.resolve_imported_type_tree_inner(imported, max_depth, depth)
    }

    fn resolve_imported_type_tree_inner(
        &self,
        imported: &AbiImportedDef,
        max_depth: u32,
        depth: u32,
    ) -> Result<ResolvedTypeTree> {
        // Strict policy: imported types must be known system types (identified by *path*).
        // We intentionally do NOT fall back to the embedded `layout`, because we want to
        // deprecate it for imported types in the future.
        //
        // Also: do NOT look up the extracted type name back through `self.types`.
        // Some ABIs define named types whose definitions are `imported { path, layout }`;
        // name-based lookup would create a self-recursive resolution loop.
        let type_name = system_types::extract_type_name(imported.path.as_ref());

        if let Some(system_type) = SystemType::from_path(imported.path.as_ref())
            && let Some(layout) = system_type.expanded_layout()
        {
            let resolved = self.resolve_value_type_tree(
                &layout,
                &format!("imported::{type_name}"),
                max_depth,
                depth,
            )?;

            // For system types that support string parsing (e.g., GvmComponentId with
            // bech32m), wrap the resolved layout in StringParsable so the parser accepts
            // the human-readable string form.
            if system_type.supports_string_parsing() {
                return Ok(ResolvedTypeTree::StringParsable {
                    system_type,
                    type_name: type_name.to_string(),
                });
            }

            return Ok(resolved);
        }

        Err(DynamicCodecError::UnknownImportedType {
            path: imported.path.to_string(),
        })
    }

    /// Resolve a ContractRef type as a GvmComponentId.
    ///
    /// ContractRef types are wrappers around GvmComponentId.
    /// For dynamic codec purposes, resolve as the GvmComponentId system type layout,
    /// wrapped in `StringParsable` so callers pass the bech32m string form.
    fn resolve_contract_ref_as_gvm_component_id(&self) -> Result<ResolvedTypeTree> {
        let system_type = SystemType::GvmComponentId;
        if system_type.expanded_layout().is_none() {
            return Err(DynamicCodecError::UnknownImportedType {
                path: "genie::GvmComponentId".to_string(),
            });
        }

        Ok(ResolvedTypeTree::StringParsable {
            system_type,
            type_name: "GvmComponentId".to_string(),
        })
    }

    fn check_depth(&self, context: &str, max_depth: u32, depth: u32) -> Result<()> {
        if depth >= max_depth {
            return Err(DynamicCodecError::RecursionDepthExceeded {
                context: context.to_string(),
                depth,
                max: max_depth,
            });
        }
        Ok(())
    }
}
