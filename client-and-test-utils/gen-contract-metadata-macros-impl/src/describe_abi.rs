use darling::{FromDeriveInput, FromField, FromVariant, ast::Data, ast::Fields, ast::Style};
use gen_contract_metadata::abi::abi_v1::{AbiEnumDef, AbiVariant, VariantName};
use proc_macro2::TokenStream as TokenStream2;
use quote::{ToTokens, quote, quote_spanned};
use syn::spanned::Spanned;
use syn::{DeriveInput, Generics, Ident, parse_quote};

/// Expands `#[derive(DescribeAbi)]` into a `DescribeAbi` trait implementation.
///
/// This is the callable, test-friendly version of the proc-macro implementation.
///
/// # Arguments
///
/// * `derive_input` - Parsed `syn::DeriveInput` for the struct/enum being derived.
///
/// # Returns
///
/// Returns the generated `TokenStream2` for the `impl DescribeAbi for ...` block.
///
/// # Errors
///
/// Returns a `darling::Error` when the input can't be interpreted as a supported
/// struct/enum derivation.
pub fn expand_describe_abi(derive_input: &DeriveInput) -> Result<TokenStream2, darling::Error> {
    let input = DescribeAbiInput::from_derive_input(derive_input)?;
    expand(input).map_err(darling::Error::from)
}

#[derive(FromDeriveInput)]
#[darling(attributes(abi), supports(struct_any, enum_any))]
struct DescribeAbiInput {
    ident: Ident,
    generics: Generics,
    data: Data<DescribeAbiVariant, DescribeAbiField>,
}

#[derive(FromVariant)]
struct DescribeAbiVariant {
    ident: Ident,
    fields: Fields<DescribeAbiField>,
}

#[derive(FromField)]
struct DescribeAbiField {
    ident: Option<Ident>,
    ty: syn::Type,
}

impl ToTokens for DescribeAbiField {
    fn to_tokens(&self, tokens: &mut TokenStream2) {
        if let Some(ident) = &self.ident {
            ident.to_tokens(tokens);
        }
        self.ty.to_tokens(tokens);
    }
}

fn expand(input: DescribeAbiInput) -> syn::Result<TokenStream2> {
    let mut generics = input.generics.clone();
    for type_param in generics.type_params_mut() {
        type_param.bounds.push(parse_quote!(
            ::gen_contract_metadata::describe_abi::DescribeAbi
        ));
    }
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();

    let ident = input.ident;
    let name_str = ident.to_string();

    let definition_body = match &input.data {
        Data::Struct(fields) => build_struct_body(fields)?,
        Data::Enum(variants) => build_enum_body(&ident, variants)?,
    };

    let collect_body = build_collect_body(&input.data);
    let dead_code_body = build_dead_code_suppression(&ident, &input.data);

    // The model I'm running is: reference–definition–collection.
    //
    // DescribeAbi consolidates type metadata into a single `describe()` method
    // returning both the reference (how the type appears when used) and the
    // definition (the full structural layout for the ABI types table).
    Ok(quote! {
        impl #impl_generics ::gen_contract_metadata::describe_abi::DescribeAbi
            for #ident #ty_generics #where_clause
        {
            /// Returns both the type reference and definition.
            ///
            /// The model I'm running is: reference–definition–collection.
            fn describe() -> ::gen_contract_metadata::_private::AbiTypeInfo {
                ::gen_contract_metadata::_private::AbiTypeInfo::named_with_def(
                    ::gen_contract_metadata::abi::abi_v1::AbiTypeDefinition {
                        name: ::gen_contract_metadata::abi::abi_v1::TypeName::from(#name_str),
                        docs: ::core::default::Default::default(),
                        def: #definition_body,
                    }
                )
            }

            fn collect_definitions(
                collector: &mut ::gen_contract_metadata::_private::BTreeMap<
                    ::gen_contract_metadata::_private::TypeName,
                    ::gen_contract_metadata::abi::abi_v1::AbiTypeDefinition,
                >,
            ) {
                if collector.contains_key(&::gen_contract_metadata::_private::TypeName::from(#name_str)) {
                    return;
                }
                if let ::core::option::Option::Some(def) = Self::describe().definition {
                    collector.insert(def.name.clone(), def);
                }
                #collect_body
            }

            #[doc(hidden)]
            fn __abi_fields_in_use(&self) {
                #dead_code_body
            }
        }
    })
}

/// Generates a destructuring body for the `__abi_fields_in_use` trait method,
/// marking all struct fields and enum variants as "used". This suppresses
/// dead_code warnings on types annotated with `#[derive(DescribeAbi)]`.
///
/// Since `__abi_fields_in_use` is a trait method (takes `&self`), the compiler
/// considers it potentially callable, treating the field/variant accesses as
/// live. This is the same technique used by `serde::Serialize`.
fn build_dead_code_suppression(
    ident: &Ident,
    data: &Data<DescribeAbiVariant, DescribeAbiField>,
) -> TokenStream2 {
    match data {
        Data::Struct(fields) => build_struct_destructure(ident, fields),
        Data::Enum(variants) => build_enum_destructure(ident, variants),
    }
}

fn build_struct_destructure(_ident: &Ident, fields: &Fields<DescribeAbiField>) -> TokenStream2 {
    match fields.style {
        Style::Unit => quote! { let _ = self; },
        Style::Tuple => {
            let indices: Vec<_> = (0..fields.fields.len()).map(syn::Index::from).collect();
            quote! { #(let _ = &self.#indices;)* }
        }
        Style::Struct => {
            let field_names: Vec<_> = fields
                .fields
                .iter()
                .filter_map(|f| f.ident.as_ref())
                .collect();
            quote! { #(let _ = &self.#field_names;)* }
        }
    }
}

fn build_enum_destructure(ident: &Ident, variants: &[DescribeAbiVariant]) -> TokenStream2 {
    let match_arms: Vec<_> = variants
        .iter()
        .map(|v| render_enum_match_arm(ident, v))
        .collect();

    // Dummy variant constructions suppress "variant never constructed" lint.
    // `loop {}` (type `!`) coerces to any type, avoiding trait bounds.
    let construct_arms: Vec<_> = variants
        .iter()
        .map(|v| render_enum_construct_arm(ident, v))
        .collect();

    quote! {
        match self {
            #(#match_arms),*
        }
        #[allow(unreachable_code)]
        if false {
            #(#construct_arms)*
        }
    }
}

fn render_enum_match_arm(ident: &Ident, v: &DescribeAbiVariant) -> TokenStream2 {
    let variant_ident = &v.ident;
    match v.fields.style {
        Style::Unit => quote! { #ident::#variant_ident => {} },
        Style::Tuple => {
            let bindings: Vec<_> = (0..v.fields.fields.len())
                .map(|i| Ident::new(&format!("__f{i}"), proc_macro2::Span::call_site()))
                .collect();
            quote! {
                #ident::#variant_ident(#(#bindings),*) => {
                    #(let _ = #bindings;)*
                }
            }
        }
        Style::Struct => {
            let field_names: Vec<_> = v
                .fields
                .fields
                .iter()
                .filter_map(|f| f.ident.as_ref())
                .collect();
            quote! {
                #ident::#variant_ident { #(#field_names),* } => {
                    #(let _ = #field_names;)*
                }
            }
        }
    }
}

fn render_enum_construct_arm(ident: &Ident, v: &DescribeAbiVariant) -> TokenStream2 {
    let variant_ident = &v.ident;
    match v.fields.style {
        Style::Unit => quote! { let _: Self = #ident::#variant_ident; },
        Style::Tuple => {
            let loops: Vec<_> = v.fields.fields.iter().map(|_| quote!(loop {})).collect();
            quote! { let _: Self = #ident::#variant_ident(#(#loops),*); }
        }
        Style::Struct => {
            let field_names: Vec<_> = v
                .fields
                .fields
                .iter()
                .filter_map(|f| f.ident.as_ref())
                .collect();
            quote! { let _: Self = #ident::#variant_ident { #(#field_names: loop {}),* }; }
        }
    }
}

fn build_struct_body(fields: &Fields<DescribeAbiField>) -> syn::Result<TokenStream2> {
    match fields.style {
        Style::Unit => Ok(quote! {
            ::gen_contract_metadata::abi::abi_v1::AbiValueType::Struct(
                ::gen_contract_metadata::abi::abi_v1::AbiStructDef::new(
                    ::core::default::Default::default(),
                ),
            )
        }),
        Style::Tuple => {
            let elements: Vec<_> = render_tuple_elements(&fields.fields);
            Ok(quote! {
                ::gen_contract_metadata::abi::abi_v1::AbiValueType::tuple([#(#elements),*].into())
            })
        }
        Style::Struct => {
            let rendered_fields: Vec<_> = render_named_fields(&fields.fields)?;
            Ok(quote! {
                ::gen_contract_metadata::abi::abi_v1::AbiValueType::Struct(
                    ::gen_contract_metadata::abi::abi_v1::AbiStructDef::new([#(#rendered_fields),*].into()),
                )
            })
        }
    }
}

fn build_enum_body(
    enum_ident: &Ident,
    variants: &[DescribeAbiVariant],
) -> syn::Result<TokenStream2> {
    if variants.is_empty() {
        return Err(syn::Error::new(
            enum_ident.span(),
            "DescribeAbi requires at least one enum variant",
        ));
    }

    if variants.len() > 256 {
        return Err(syn::Error::new(
            enum_ident.span(),
            "DescribeAbi enums cannot have more than 256 variants (Borsh u8 index)",
        ));
    }

    // Validate enum invariants during macro expansion so failures become compile-time errors.
    let mut validation_variants: Vec<AbiVariant> = Vec::with_capacity(variants.len());
    for variant in variants {
        validation_variants.push(AbiVariant {
            name: VariantName::from(variant.ident.to_string()),
            fields: None,
            docs: Vec::new(),
        });
    }
    AbiEnumDef::new(validation_variants).map_err(|err| {
        syn::Error::new(
            enum_ident.span(),
            format!("DescribeAbi enum validation failed: {err}"),
        )
    })?;

    let rendered_variants: Vec<TokenStream2> = variants
        .iter()
        .map(render_enum_variant)
        .collect::<syn::Result<Vec<_>>>()?;

    Ok(quote! {
        ::gen_contract_metadata::abi::abi_v1::AbiValueType::Enum(
            ::gen_contract_metadata::abi::abi_v1::AbiEnumDef {
                variants: [#(#rendered_variants),*].into(),
            },
        )
    })
}

/// Generates the body of `collect_definitions` that recurses into all field types.
///
/// Uses a call-site-scoped `collector` identifier to avoid hygiene conflicts
/// when the derive is applied inside a declarative macro expansion
/// (e.g. `construct_fixed_hash!`).
fn build_collect_body(data: &Data<DescribeAbiVariant, DescribeAbiField>) -> TokenStream2 {
    let collector_ident = Ident::new("collector", proc_macro2::Span::call_site());

    let field_collects: Vec<TokenStream2> = match data {
        Data::Struct(fields) => fields
            .fields
            .iter()
            .map(|f| {
                let ty = &f.ty;
                quote_spanned! {ty.span()=>
                    <#ty as ::gen_contract_metadata::describe_abi::DescribeAbi>::collect_definitions(#collector_ident);
                }
            })
            .collect(),
        Data::Enum(variants) => variants
            .iter()
            .flat_map(|v| {
                v.fields.fields.iter().map(|f| {
                    let ty = &f.ty;
                    quote_spanned! {ty.span()=>
                        <#ty as ::gen_contract_metadata::describe_abi::DescribeAbi>::collect_definitions(#collector_ident);
                    }
                })
            })
            .collect(),
    };

    quote! { #(#field_collects)* }
}

fn render_enum_variant(variant: &DescribeAbiVariant) -> syn::Result<TokenStream2> {
    let name = variant.ident.to_string();
    match variant.fields.style {
        Style::Unit => Ok(quote! {
            ::gen_contract_metadata::abi::abi_v1::AbiVariant::unit(#name)
        }),
        Style::Tuple => {
            let elements: Vec<_> = render_tuple_elements(&variant.fields.fields);
            Ok(quote! {
                ::gen_contract_metadata::abi::abi_v1::AbiVariant::tuple(
                    #name,
                    [#(#elements),*].into(),
                )
            })
        }
        Style::Struct => {
            let fields: Vec<_> = render_named_fields(&variant.fields.fields)?;
            Ok(quote! {
                ::gen_contract_metadata::abi::abi_v1::AbiVariant::named(
                    #name,
                    [#(#fields),*].into(),
                )
            })
        }
    }
}

fn render_tuple_elements(fields: &[DescribeAbiField]) -> Vec<TokenStream2> {
    fields.iter().map(render_tuple_element).collect()
}

fn render_tuple_element(field: &DescribeAbiField) -> TokenStream2 {
    let ty = &field.ty;
    quote_spanned! {ty.span()=>
        <#ty as ::gen_contract_metadata::describe_abi::DescribeAbi>::describe().reference
    }
}

fn render_named_fields(fields: &[DescribeAbiField]) -> syn::Result<Vec<TokenStream2>> {
    let mut rendered = Vec::with_capacity(fields.len());
    for field in fields {
        let Some(ident) = field.ident.as_ref() else {
            return Err(syn::Error::new_spanned(
                field,
                "named struct field missing identifier",
            ));
        };
        let name = ident.to_string();
        let ty = &field.ty;
        let type_expr = quote_spanned! {ty.span()=>
            <#ty as ::gen_contract_metadata::describe_abi::DescribeAbi>::describe().reference
        };
        rendered.push(quote! {
            ::gen_contract_metadata::abi::abi_v1::AbiStructField::new(
                #name,
                #type_expr,
                ::core::default::Default::default(),
            )
        });
    }
    Ok(rendered)
}

#[cfg(test)]
mod tests {
    use super::*;
    use syn::parse_quote;

    #[test]
    fn render_named_fields_errors_on_missing_identifier() {
        let fields = vec![DescribeAbiField {
            ident: None,
            ty: parse_quote!(u32),
        }];
        let err = render_named_fields(&fields).unwrap_err();
        assert!(
            err.to_string()
                .contains("named struct field missing identifier")
        );
    }
}
