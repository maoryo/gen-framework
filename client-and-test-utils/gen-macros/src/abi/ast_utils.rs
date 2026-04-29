use quote::ToTokens;
use syn::{Attribute, Expr, GenericArgument, Lit, Meta, PathArguments, Type, spanned::Spanned};

const RUST_DEFAULT_RESULT_TYPE: &str = "()";

pub(crate) fn type_to_string(ty: &Type) -> Result<String, syn::Error> {
    match ty {
        Type::Path(type_path) => {
            let path = &type_path.path;
            if path.segments.is_empty() {
                return Err(syn::Error::new(
                    ty.span(),
                    format!(
                        "Type path without segments cannot be resolved: {ty:?}. Expected a type path like `Vec<T>` or `Option<T>`."
                    ),
                ));
            }

            let segment = path
                .segments
                .last()
                .expect("path segments should not be empty after check");
            let base_type = segment.ident.to_string();

            if let PathArguments::AngleBracketed(args) = &segment.arguments {
                let mut inner_types = Vec::new();
                let mut has_non_type_args = false;

                for arg in &args.args {
                    if let GenericArgument::Type(inner_ty) = arg {
                        inner_types.push(type_to_string(inner_ty)?);
                    } else {
                        has_non_type_args = true;
                    }
                }

                if has_non_type_args {
                    return Err(syn::Error::new(
                        args.span(),
                        format!(
                            "Lifetimes and const generics are not supported in ABI generation: {base_type}<...>"
                        ),
                    ));
                }

                if inner_types.is_empty() {
                    return Err(syn::Error::new(
                        args.span(),
                        format!("Empty angle brackets are not valid: {base_type}<>"),
                    ));
                }

                return Ok(format!("{}<{}>", base_type, inner_types.join(", ")));
            }

            Ok(base_type)
        }
        Type::Reference(type_ref) => type_to_string(&type_ref.elem),
        Type::Tuple(type_tuple) => {
            let inner_types_result: Result<Vec<String>, syn::Error> =
                type_tuple.elems.iter().map(type_to_string).collect();
            let inner_types = inner_types_result?;

            if inner_types.is_empty() {
                Ok(RUST_DEFAULT_RESULT_TYPE.to_string())
            } else {
                Ok(format!("({})", inner_types.join(", ")))
            }
        }
        Type::Array(type_array) => format_array_or_slice(&type_array.elem, Some(&type_array.len)),
        Type::Slice(type_slice) => format_array_or_slice(&type_slice.elem, None),
        _ => Err(syn::Error::new(
            ty.span(),
            format!("Unsupported type: {ty:?}."),
        )),
    }
}

pub(crate) fn extract_array_length(expr: &Expr) -> Result<u32, syn::Error> {
    match expr {
        Expr::Lit(expr_lit) => {
            if let Lit::Int(lit_int) = &expr_lit.lit {
                lit_int.base10_parse::<u32>()
            } else {
                Err(syn::Error::new(
                    expr.span(),
                    "Array length must be an integer literal",
                ))
            }
        }
        _ => Err(syn::Error::new(
            expr.span(),
            "Array length must be a constant literal (const expressions not yet supported in ABI)",
        )),
    }
}

pub(crate) fn extract_doc_lines(attrs: &[Attribute]) -> Vec<String> {
    attrs
        .iter()
        .filter_map(|attr| {
            if !attr.path().is_ident("doc") {
                return None;
            }
            match &attr.meta {
                Meta::NameValue(meta) => match &meta.value {
                    Expr::Lit(expr) => match &expr.lit {
                        Lit::Str(lit) => Some(lit.value().trim().to_string()),
                        _ => None,
                    },
                    _ => None,
                },
                _ => None,
            }
        })
        .collect()
}

pub(crate) fn unwrap_result_type(ty: &Type) -> Result<&Type, syn::Error> {
    if let Type::Path(type_path) = ty
        && let Some(segment) = type_path.path.segments.last()
        && segment.ident == "Result"
        && let PathArguments::AngleBracketed(args) = &segment.arguments
    {
        if let Some(GenericArgument::Type(inner_ty)) = args.args.first() {
            return Ok(inner_ty);
        }

        return Err(syn::Error::new(
            ty.span(),
            "Result type must have at least one type argument: Result<T, E>",
        ));
    }

    Err(syn::Error::new(
        ty.span(),
        "Contract methods must return Result<T>. Consider wrapping the return type in Result.",
    ))
}

pub(crate) fn type_error(subject: &str, err: syn::Error) -> syn::Error {
    syn::Error::new(
        err.span(),
        format!("Type used in ABI function '{subject}' is invalid: {err}"),
    )
}

fn format_array_or_slice(elem: &Type, len: Option<&Expr>) -> Result<String, syn::Error> {
    let inner = type_to_string(elem)?;
    Ok(match len {
        Some(len_expr) => format!("[{inner}; {}]", len_expr.to_token_stream()),
        None => format!("[{inner}]"),
    })
}
