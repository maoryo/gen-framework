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
    let describe_body = match &input.data {
        Data::Struct(fields) => build_struct_body(fields)?,
        Data::Enum(variants) => build_enum_body(&ident, variants)?,
    };

    Ok(quote! {
        impl #impl_generics ::gen_contract_metadata::describe_abi::DescribeAbi
            for #ident #ty_generics #where_clause
        {
            fn describe() -> ::gen_contract_metadata::abi::abi_v1::AbiValueType {
                #describe_body
            }
        }
    })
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
    // Note: AbiEnumDef validation only checks count + duplicate names; the actual payload layout
    // is validated elsewhere and doesn't affect enum discriminant constraints.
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
        <#ty as ::gen_contract_metadata::describe_abi::DescribeAbi>::describe()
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
        let describe = quote_spanned! {ty.span()=>
            <#ty as ::gen_contract_metadata::describe_abi::DescribeAbi>::describe()
        };
        rendered.push(quote! {
            ::gen_contract_metadata::abi::abi_v1::AbiStructField::new(
                #name,
                #describe,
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
