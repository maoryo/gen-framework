use googletest::description::Description;
use googletest::matcher::MatcherResult;
use googletest::prelude::*;

pub(crate) struct CompilesMatcher;

impl MatcherBase for CompilesMatcher {}

impl Matcher<&proc_macro2::TokenStream> for CompilesMatcher {
    fn matches(&self, actual: &proc_macro2::TokenStream) -> MatcherResult {
        syn::parse2::<syn::File>(actual.clone()).is_ok().into()
    }

    fn describe(&self, matcher_result: MatcherResult) -> Description {
        match matcher_result {
            MatcherResult::Match => Description::new().text("compiles successfully"),
            MatcherResult::NoMatch => Description::new().text("fails to compile"),
        }
    }

    fn explain_match(&self, _actual: &proc_macro2::TokenStream) -> Description {
        Description::new().text("failed to parse as valid Rust syntax")
    }
}

/// Creates a matcher that checks if a TokenStream compiles
pub(crate) fn compiles() -> CompilesMatcher {
    CompilesMatcher
}

pub(crate) struct ContainsPatternsMatcherImpl {
    patterns: Vec<String>,
}

impl MatcherBase for ContainsPatternsMatcherImpl {}

impl Matcher<&str> for ContainsPatternsMatcherImpl {
    fn matches(&self, actual: &str) -> MatcherResult {
        self.patterns
            .iter()
            .all(|pattern| actual.contains(pattern))
            .into()
    }

    fn describe(&self, matcher_result: MatcherResult) -> Description {
        match matcher_result {
            MatcherResult::Match => {
                Description::new().text(format!("contains all patterns: {:?}", self.patterns))
            }
            MatcherResult::NoMatch => Description::new().text(format!(
                "does not contain all patterns: {:?}",
                self.patterns
            )),
        }
    }

    fn explain_match(&self, actual: &str) -> Description {
        let missing: Vec<_> = self
            .patterns
            .iter()
            .filter(|pattern| !actual.contains(*pattern))
            .collect();
        Description::new().text(format!("missing patterns: {missing:?}"))
    }
}

/// Creates a matcher that checks if a string contains all specified patterns
pub(crate) fn contains_patterns(patterns: &[&str]) -> ContainsPatternsMatcherImpl {
    ContainsPatternsMatcherImpl {
        patterns: patterns.iter().map(|s| s.to_string()).collect(),
    }
}

pub(crate) struct ContainsErrorMatcher;

impl MatcherBase for ContainsErrorMatcher {}

impl Matcher<&proc_macro2::TokenStream> for ContainsErrorMatcher {
    fn matches(&self, actual: &proc_macro2::TokenStream) -> MatcherResult {
        let output_str = actual.to_string();
        (output_str.contains("compile_error!")
            || output_str.contains("compile_error")
            || output_str.contains("Error")
            || output_str.contains("error:"))
        .into()
    }

    fn describe(&self, matcher_result: MatcherResult) -> Description {
        match matcher_result {
            MatcherResult::Match => {
                Description::new().text("contains error indicators (compile_error!, Error, etc.)")
            }
            MatcherResult::NoMatch => Description::new().text("does not contain error indicators"),
        }
    }

    fn explain_match(&self, actual: &proc_macro2::TokenStream) -> Description {
        let output_str = actual.to_string();
        Description::new().text(format!("TokenStream content: {output_str}"))
    }
}

/// Creates a matcher that checks if a TokenStream contains error indicators
pub(crate) fn contains_error() -> ContainsErrorMatcher {
    ContainsErrorMatcher
}

#[cfg(test)]
mod tests {
    use super::*;
    use proc_macro2::TokenStream;
    use quote::quote;

    #[test]
    fn test_compiles_matcher_success() {
        let valid_code = quote! {
            fn hello() -> String {
                "world".to_string()
            }
        };

        assert_that!(&valid_code, compiles());
    }

    #[test]
    fn test_compiles_matcher_failure() {
        let invalid_code: TokenStream = "invalid rust syntax !!!"
            .parse()
            .expect("Failed to parse invalid syntax test case");

        // This should fail - we expect the matcher to NOT match
        let result = compiles().matches(&invalid_code);
        assert_eq!(result, MatcherResult::NoMatch);
    }

    #[test]
    fn test_contains_patterns_matcher_success() {
        let text = "This is a test string with multiple patterns to find";

        assert_that!(text, contains_patterns(&["test", "string", "patterns"]));
    }

    #[test]
    fn test_contains_patterns_matcher_failure() {
        let text = "This is a test string";

        // This should fail - missing pattern
        let result = contains_patterns(&["test", "missing_pattern"]).matches(text);
        assert_eq!(result, MatcherResult::NoMatch);
    }

    #[test]
    fn test_contains_error_matcher_success() {
        let error_tokens = quote! {
            compile_error!("This is an error message");
        };

        assert_that!(&error_tokens, contains_error());
    }

    #[test]
    fn test_contains_error_matcher_failure() {
        let normal_tokens = quote! {
            fn hello() -> String {
                "world".to_string()
            }
        };

        // This should fail - no error indicators
        let result = contains_error().matches(&normal_tokens);
        assert_eq!(result, MatcherResult::NoMatch);
    }
}
