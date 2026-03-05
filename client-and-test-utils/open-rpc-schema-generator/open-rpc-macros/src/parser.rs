//! Parser for RPC trait definitions.
//!
//! This module extracts method information from trait definitions annotated with
//! jsonrpsee's `#[rpc]` and `#[method]` attributes.

use darling::FromMeta;
use proc_macro2::TokenStream;
use quote::quote;
use syn::{
    Attribute, Expr, FnArg, GenericArgument, ItemTrait, Lit, Meta, Pat, PathArguments, ReturnType,
    Token, TraitItem, Type, punctuated::Punctuated,
};

fn default_namespace() -> String {
    "gen".to_string()
}

/// Parsed attributes from `#[open_rpc(...)]`.
#[non_exhaustive]
#[derive(Default, FromMeta)]
#[darling(default)]
pub(crate) struct OpenRpcAttr {
    /// Namespace prefix for method names (e.g., "gen" for "gen_methodName").
    /// Defaults to "gen".
    ///
    /// This prefix is prepended to all method names in the generated OpenRPC spec
    /// to match the wire format (e.g., method "submitActivation" becomes "gen_submitActivation").
    #[darling(default = "default_namespace")]
    pub(crate) namespace: String,
    /// Optional tag to apply to all methods
    #[darling(default)]
    pub(crate) tag: Option<String>,
}

/// A parsed RPC method.
pub(crate) struct RpcMethod {
    /// The method name from `#[method(name = "...")]`
    pub(crate) name: String,
    /// Method description from doc comments
    pub(crate) description: String,
    /// Parameters (excluding `&self`)
    pub(crate) params: Vec<RpcParam>,
    /// The inner type from `RpcResult<T>` or `Result<T, _>`
    pub(crate) result_type: Option<TokenStream>,
    /// Summary for the result
    pub(crate) result_summary: Option<String>,
    /// Description for the result
    pub(crate) result_description: Option<String>,
    /// Optional tag from `#[open_rpc_tag = "..."]`
    pub(crate) tag: Option<String>,
    /// Whether the method is deprecated
    pub(crate) deprecated: bool,
}

/// A parsed RPC parameter.
pub(crate) struct RpcParam {
    /// Parameter name
    pub(crate) name: String,
    /// Parameter type as a TokenStream (for use in generics)
    pub(crate) ty: TokenStream,
    /// Summary extracted from doc comments
    pub(crate) summary: Option<String>,
    /// Description extracted from doc comments
    pub(crate) description: Option<String>,
}

/// Parsed trait information.
pub(crate) struct ParsedRpcTrait {
    pub(crate) methods: Vec<RpcMethod>,
}

/// Parse an RPC trait and extract method information.
pub(crate) fn parse_rpc_trait(trait_item: &ItemTrait) -> syn::Result<ParsedRpcTrait> {
    let mut methods = Vec::new();

    for item in &trait_item.items {
        if let TraitItem::Fn(method) = item {
            // Check if this method has a #[method(...)] attribute
            let Some(method_name) = extract_method_name(&method.attrs) else {
                continue; // Skip methods without #[method] attribute
            };

            // Extract doc comments and parse them
            let doc_info = extract_doc_info(&method.attrs);

            // Extract parameters (skip &self)
            let params = extract_params(&method.sig.inputs, &doc_info)?;

            // Extract result type from RpcResult<T> or Result<T, E>
            let result_type = extract_result_type(&method.sig.output);

            // Check for deprecated attribute
            let deprecated = has_deprecated_attr(&method.attrs);

            // Get tag from doc comment [Tag] prefix, or from attribute as fallback
            let tag = doc_info.tag.clone().or_else(|| extract_tag(&method.attrs));

            // Build the description - keep the [Tag] prefix if present for consistency
            let description = if let Some(ref t) = tag {
                format!("[{t}] {}", doc_info.description)
            } else {
                doc_info.description.clone()
            };

            methods.push(RpcMethod {
                name: method_name,
                description,
                params,
                result_type,
                result_summary: doc_info.returns_summary.clone(),
                result_description: doc_info.returns_description.clone(),
                tag,
                deprecated,
            });
        }
    }

    Ok(ParsedRpcTrait { methods })
}

/// Extract the method name from `#[method(name = "...")]` attribute.
fn extract_method_name(attrs: &[Attribute]) -> Option<String> {
    for attr in attrs {
        if attr.path().is_ident("method") {
            // Parse the attribute meta
            if let Ok(nested) =
                attr.parse_args_with(Punctuated::<Meta, Token![,]>::parse_terminated)
            {
                for meta in nested {
                    if let Meta::NameValue(nv) = meta
                        && nv.path.is_ident("name")
                        && let Expr::Lit(expr_lit) = nv.value
                        && let Lit::Str(lit) = expr_lit.lit
                    {
                        return Some(lit.value());
                    }
                }
            }
        }
    }
    None
}

/// Documentation info extracted from doc comments.
struct DocInfo {
    /// The main description (everything before # sections)
    description: String,
    /// Arguments section parsed into (name, summary, description) tuples
    arguments: Vec<(String, Option<String>, String)>,
    /// Returns summary (first line after # Returns)
    returns_summary: Option<String>,
    /// Returns description (full section after # Returns)
    returns_description: Option<String>,
    /// Tag extracted from `[Tag]` prefix in description
    tag: Option<String>,
}

/// Extract documentation info from doc comments.
fn extract_doc_info(attrs: &[Attribute]) -> DocInfo {
    let mut doc_lines = Vec::new();

    for attr in attrs {
        if attr.path().is_ident("doc")
            && let Meta::NameValue(nv) = &attr.meta
            && let Expr::Lit(expr_lit) = &nv.value
            && let Lit::Str(lit) = &expr_lit.lit
        {
            doc_lines.push(lit.value());
        }
    }

    parse_doc_lines(&doc_lines)
}

/// Parse doc lines into structured documentation.
fn parse_doc_lines(lines: &[String]) -> DocInfo {
    let mut description_lines = Vec::new();
    let mut arguments = Vec::new();
    let mut returns_lines = Vec::new();

    enum Section {
        Description,
        Arguments,
        Returns,
        Other,
    }

    let mut current_section = Section::Description;

    for line in lines {
        let trimmed = line.trim();

        // Check for section headers
        if trimmed.starts_with("# Arguments") {
            current_section = Section::Arguments;
            continue;
        } else if trimmed.starts_with("# Returns") {
            current_section = Section::Returns;
            continue;
        } else if trimmed.starts_with("# Errors")
            || trimmed.starts_with("# Notes")
            || trimmed.starts_with("# Panics")
            || trimmed.starts_with("# Examples")
            || trimmed.starts_with("# Safety")
        {
            current_section = Section::Other;
            continue;
        }

        match current_section {
            Section::Description => {
                description_lines.push(trimmed.to_string());
            }
            Section::Arguments => {
                // Parse "- param_name (Summary): Description" or "- param_name: Description" format
                if let Some(rest) = trimmed.strip_prefix("- ")
                    && let Some((name_part, desc)) = rest.split_once(':')
                {
                    // Check for "(Summary)" in the name part
                    let (name, summary) = if let Some(paren_start) = name_part.find('(')
                        && let Some(paren_end) = name_part.find(')')
                    {
                        let name = name_part[..paren_start].trim().to_string();
                        let summary = name_part[paren_start + 1..paren_end].to_string();
                        (name, Some(summary))
                    } else {
                        (name_part.trim().to_string(), None)
                    };
                    arguments.push((name, summary, desc.trim().to_string()));
                }
            }
            Section::Returns => {
                if !trimmed.is_empty() && !trimmed.starts_with('-') {
                    returns_lines.push(trimmed.to_string());
                } else if let Some(rest) = trimmed.strip_prefix("- ") {
                    returns_lines.push(rest.to_string());
                }
            }
            Section::Other => {
                // Ignore other sections
            }
        }
    }

    // Clean up description - join and trim
    let description = description_lines
        .iter()
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join(" ")
        .trim()
        .to_string();

    // Extract tag from [Tag] prefix in description (e.g., "[Test] Funds an account...")
    let (tag, description) = extract_tag_from_description(&description);

    // Extract returns info - parse "Summary (Description)" format from first line,
    // then join all lines for the full description
    let (returns_summary, returns_description) = if let Some(first_line) = returns_lines.first() {
        // Parse "Summary (Description)" format from first line
        let (summary, first_line_desc) = if let Some(paren_start) = first_line.find('(')
            && let Some(paren_end) = first_line.rfind(')')
        {
            let summary = first_line[..paren_start].trim().to_string();
            let desc = first_line[paren_start + 1..paren_end].to_string();
            (summary, desc)
        } else {
            (first_line.clone(), first_line.clone())
        };

        // Build full description from all lines
        let full_description = if returns_lines.len() > 1 {
            // Join first line description with remaining lines
            let remaining = returns_lines[1..]
                .iter()
                .map(|s| s.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            format!("{first_line_desc} {remaining}").trim().to_string()
        } else {
            first_line_desc
        };

        (Some(summary), Some(full_description))
    } else {
        (None, None)
    };

    DocInfo {
        description,
        arguments,
        returns_summary,
        returns_description,
        tag,
    }
}

/// Extract a tag from `[Tag]` prefix in description.
///
/// Returns (Some(tag), remaining_description) if a tag is found,
/// or (None, original_description) otherwise.
fn extract_tag_from_description(description: &str) -> (Option<String>, String) {
    let trimmed = description.trim();

    // Look for [Tag] pattern at the start
    if trimmed.starts_with('[')
        && let Some(end_bracket) = trimmed.find(']')
    {
        let tag = trimmed[1..end_bracket].to_string();
        let remaining = trimmed[end_bracket + 1..].trim().to_string();
        return (Some(tag), remaining);
    }

    (None, description.to_string())
}

/// Extract parameters from the method signature.
fn extract_params(
    inputs: &Punctuated<FnArg, Token![,]>,
    doc_info: &DocInfo,
) -> syn::Result<Vec<RpcParam>> {
    let mut params = Vec::new();

    for input in inputs {
        // Skip self parameters
        if let FnArg::Typed(pat_type) = input {
            // Extract parameter name
            let name = if let Pat::Ident(pat_ident) = &*pat_type.pat {
                pat_ident.ident.to_string()
            } else {
                continue;
            };

            // Get the type as a TokenStream
            let actual_ty = &pat_type.ty;

            // Find matching documentation
            let (summary, description) = doc_info
                .arguments
                .iter()
                .find(|(arg_name, _, _)| arg_name == &name)
                .map(|(_, summary, desc)| {
                    // If summary is provided use it, otherwise use description for both
                    let sum = summary.clone().unwrap_or_else(|| desc.clone());
                    (Some(sum), Some(desc.clone()))
                })
                .unwrap_or((None, None));

            params.push(RpcParam {
                name,
                ty: quote! { #actual_ty },
                summary,
                description,
            });
        }
    }

    Ok(params)
}

/// Extract the inner type from `RpcResult<T>` or `Result<T, E>`.
fn extract_result_type(output: &ReturnType) -> Option<TokenStream> {
    if let ReturnType::Type(_, ty) = output
        && let Type::Path(type_path) = &**ty
    {
        let last_segment = type_path.path.segments.last()?;
        let ident_str = last_segment.ident.to_string();

        if (ident_str == "RpcResult" || ident_str == "Result")
            && let PathArguments::AngleBracketed(args) = &last_segment.arguments
            && let Some(GenericArgument::Type(inner_ty)) = args.args.first()
        {
            return Some(quote! { #inner_ty });
        }
    }
    None
}

/// Check if the method has a `#[deprecated]` attribute.
fn has_deprecated_attr(attrs: &[Attribute]) -> bool {
    attrs.iter().any(|attr| attr.path().is_ident("deprecated"))
}

/// Extract custom tag from `#[open_rpc_tag = "..."]` attribute.
fn extract_tag(attrs: &[Attribute]) -> Option<String> {
    for attr in attrs {
        if attr.path().is_ident("open_rpc_tag")
            && let Meta::NameValue(nv) = &attr.meta
            && let Expr::Lit(expr_lit) = &nv.value
            && let Lit::Str(lit) = &expr_lit.lit
        {
            return Some(lit.value());
        }
    }
    None
}
