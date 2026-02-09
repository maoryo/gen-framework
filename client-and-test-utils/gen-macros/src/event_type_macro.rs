//! Event type macro implementation
//!
//! The `#[event_type]` attribute macro marks a struct as an event type that can be
//! emitted with structured data and included in the contract's ABI.

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{Attribute, Data, DeriveInput, parse_quote, parse2};

/// Implementation of the #[event_type] attribute macro
///
/// This macro:
/// 1. Marks the struct as an event type (for ABI generation via cargo-genie scanning)
/// 2. Automatically derives `BorshSerialize`
/// 3. Generates `EventTypeName` implementation for the struct
/// 4. Generates an inherent `emit()` method for convenience (no trait import needed)
///
/// # Requirements
///
/// - Must be applied to a struct (not enum or union)
///
/// # Generated Code
///
/// This macro generates:
/// - `#[derive(borsh::BorshSerialize)]` - Added automatically
/// - `impl genie::EventTypeName for EventStruct` - Provides the event name for emission
/// - `impl EventStruct { pub fn emit(&self) }` - Convenience method for emitting
pub(crate) fn event_type_impl(_attr: TokenStream2, item: TokenStream2) -> TokenStream2 {
    let mut input = match parse2::<DeriveInput>(item) {
        Ok(input) => input,
        Err(e) => {
            return e.to_compile_error();
        }
    };

    // Verify it's a struct (events are structured data)
    if !matches!(input.data, Data::Struct(_)) {
        return quote! {
            compile_error!("#[event_type] can only be applied to structs, found enum or union");
        };
    }

    // Always add BorshSerialize derive (duplicate derives are allowed by Rust)
    let borsh_derive: Attribute = parse_quote!(#[derive(::borsh::BorshSerialize)]);
    input.attrs.push(borsh_derive);

    let event_name = &input.ident;
    let event_name_str = event_name.to_string();

    // Generate the EventTypeName implementation
    let event_type_name_impl = quote! {
        impl ::genie::EventTypeName for #event_name {
            fn event_type_name() -> &'static str {
                #event_name_str
            }
        }
    };

    // Generate an inherent emit method for convenience (no trait import needed).
    // This calls Event::emit which handles serialization and emission.
    let emit_impl = quote! {
        impl #event_name {
            /// Emits this event instance.
            ///
            /// Serializes the event data and emits it with the event type name.
            ///
            /// # Panics
            ///
            /// Panics if Borsh serialization fails (should not happen with valid types).
            pub fn emit(&self) {
                ::genie::Event::emit(self);
            }
        }
    };

    // Return the modified struct plus the generated implementations
    quote! {
        #input

        #event_type_name_impl

        #emit_impl
    }
}
