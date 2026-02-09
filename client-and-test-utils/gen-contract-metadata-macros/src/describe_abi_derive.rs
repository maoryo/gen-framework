use syn::{DeriveInput, parse_macro_input};

/// Entry point for the DescribeAbi derive macro.
pub(crate) fn derive_describe_abi(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let parsed = parse_macro_input!(input as DeriveInput);
    let result = gen_contract_metadata_macros_impl::expand_describe_abi(&parsed);

    match result {
        Ok(tokens) => tokens.into(),
        Err(err) => err.write_errors().into(),
    }
}

#[cfg(test)]
mod tests {
    use proc_macro2::TokenStream as TokenStream2;
    use syn::DeriveInput;
    use syn::parse_quote;

    fn normalize_tokens(tokens: TokenStream2) -> String {
        tokens
            .to_string()
            .chars()
            .filter(|c| !c.is_whitespace())
            .collect()
    }

    #[test]
    fn expansion_does_not_reference_std_paths() {
        let derive_input: DeriveInput = parse_quote! {
            struct Unit;
        };
        let tokens = gen_contract_metadata_macros_impl::expand_describe_abi(&derive_input).unwrap();

        let normalized = normalize_tokens(tokens);
        assert!(
            !normalized.contains("::std::"),
            "found std path in expansion: {normalized}"
        );
    }

    #[test]
    fn expansion_uses_into_for_tuple_structs() {
        let derive_input: DeriveInput = parse_quote! {
            struct Tup(u32, bool);
        };
        let tokens = gen_contract_metadata_macros_impl::expand_describe_abi(&derive_input).unwrap();

        let normalized = normalize_tokens(tokens);
        assert!(
            !normalized.contains("::std::"),
            "found std path in expansion: {normalized}"
        );
        assert!(
            normalized.contains("].into()"),
            "expected array into Vec pattern: {normalized}"
        );
    }

    #[test]
    fn expansion_uses_into_for_named_structs_and_enums() {
        let derive_input: DeriveInput = parse_quote! {
            enum E {
                Unit,
                Tuple(u32),
                Named { a: u64, b: bool },
            }
        };
        let tokens = gen_contract_metadata_macros_impl::expand_describe_abi(&derive_input).unwrap();

        let normalized = normalize_tokens(tokens);
        assert!(
            !normalized.contains("::std::"),
            "found std path in expansion: {normalized}"
        );
        assert!(
            normalized.contains("].into()"),
            "expected array into Vec pattern: {normalized}"
        );
    }
}
