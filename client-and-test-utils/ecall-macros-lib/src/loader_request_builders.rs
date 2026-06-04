//! Generator for the loader-subprocess side of the Linux Factory mode's
//! Isolated runner.
//!
//! Mirrors [`crate::wrapper_functions`] but emits the *inverse* action: where
//! the kernel-side wrapper reads input bytes from VM memory, calls the
//! `EcallImplementation` method, and writes the result back, the loader-side
//! builder reads the input bytes from VM memory and packages them — together
//! with the live registers — into an
//! [`gvm_resources::isolated_protocol::EcallRequest`] for transmission to
//! the engine over the loader socket.
//!
//! The dispatch is uniform across most ecalls: every wrapper reads `input`
//! from `(registers.input_data_ptr, registers.input_data_size)` and the
//! standard register convention means the builders are nearly identical.
//! One ecall is special-cased — `yield_execution` — because the
//! engine-side ecall handler needs the loader-supplied
//! [`riscv32_elf_tools::data_layout::DataSnapshot`] when the next step is
//! `AsyncRequest` (`NextExecutionStep::should_capture`). The loader peeks
//! the deserialized `next_step` to decide whether to call
//! `loaded_layout.capture()` and attach the snapshot.
//!
//! The generator emits:
//!
//! ```ignore
//! pub fn <name>_request_builder<MA: MemoryAccessor>(
//!     memory_accessor: &mut MA,
//!     registers: &RegistersInOut,
//!     loaded_layout: &LoadedLayout,    // unused for most ecalls
//! ) -> Result<EcallRequest, UserCodeRunnerError> { … }
//!
//! pub fn build_ecall_request<MA: MemoryAccessor>(
//!     memory_accessor: &mut MA,
//!     registers: &RegistersInOut,
//!     loaded_layout: &LoadedLayout,
//! ) -> Result<EcallRequest, UserCodeRunnerError> {
//!     match EcallCode::from_repr(...) {
//!         Some(EcallCode::<Variant>) => <name>_request_builder(...),
//!         ...
//!         None => Err(UserCodeRunnerError::UnsupportedEcallCode { ecall_code }),
//!     }
//! }
//! ```

use proc_macro2::TokenStream as TokenStream2;
use quote::quote;
use syn::{ItemTrait, TraitItem, TraitItemFn};

use crate::type_validation::verify_first_arg_is_mut_self;

/// Generate the loader-side request-builder functions and the top-level
/// dispatch from the `EcallImplementation` trait definition.
pub fn generate_loader_request_builders_from_trait(input_trait: TokenStream2) -> TokenStream2 {
    let parsed_trait = syn::parse2::<ItemTrait>(input_trait).expect("Expected a trait");

    let methods: Vec<&TraitItemFn> = parsed_trait
        .items
        .iter()
        .filter_map(|item| {
            if let TraitItem::Fn(trait_fn) = item {
                Some(trait_fn)
            } else {
                None
            }
        })
        .collect();

    let builders = methods.iter().map(|m| generate_request_builder(m));
    let dispatch = generate_dispatch(&methods);

    quote! {
        use ::user_code_runner::runner::{MemoryAccessor, RegistersInOut, UserCodeRunnerError, VirtualDataPointer, VirtualDataSize};
        use ::gvm_resources::isolated_protocol::EcallRequest;
        use ::vm_primitives::gvm::VmBytes;
        use ::transpiler::execute::LoadedLayout;
        use ::riscv32_elf_tools::data_layout::DataSnapshotCapture as _;

        /// Reads `size` bytes from VM memory at `ptr` into a `VmBytes`. Mirrors
        /// the kernel-side `get_ecall_arg` helper. `size == 0` short-circuits
        /// to an empty buffer to avoid dereferencing a null pointer.
        fn read_ecall_input<MA: MemoryAccessor>(
            memory_accessor: &mut MA,
            size: u32,
            ptr: u32,
        ) -> Result<VmBytes, UserCodeRunnerError> {
            if size == 0 {
                return Ok(VmBytes::default());
            }
            let mut v = vec![0u8; size as usize];
            memory_accessor.read_memory(
                VirtualDataPointer::new(ptr),
                VirtualDataSize::new(size),
                &mut v,
            )?;
            Ok(VmBytes::from(v))
        }

        #(#builders)*

        #dispatch
    }
}

fn generate_request_builder(input_fn: &TraitItemFn) -> TokenStream2 {
    let fn_name = &input_fn.sig.ident;
    verify_first_arg_is_mut_self(&input_fn.sig.inputs.first());

    let builder_name = syn::Ident::new(
        &format!("{fn_name}_request_builder"),
        proc_macro2::Span::call_site(),
    );

    // `yield_execution` is the one ecall that may attach a `DataSnapshot`
    // to the request: when `next_step.should_capture()` (i.e.
    // `NextExecutionStep::AsyncRequest`), the kernel side needs the
    // loader-side writable region to persist as part of
    // `ExecutionState`. The loader peeks the deserialized args to
    // decide; the kernel side never re-runs the peek.
    //
    // Decode failures and capture failures both surface as
    // `UserCodeRunnerError::RunnerImplementationError`. The decode
    // error in particular used to silently fall through to
    // `snapshot = None`, which would later turn into a kernel-side
    // protocol violation when the engine called `runner.capture()` on
    // a `should_capture` yield — the loader's job is to fail loudly
    // here so the engine sees a typed error instead of a missing
    // snapshot.
    let snapshot_expr = if fn_name == "yield_execution" {
        quote! {
            {
                let (_pending_changes, next_step): (
                    ::ecalls::types::PendingChanges,
                    ::ecalls::types::NextExecutionStep,
                ) = ::borsh::from_slice(input_bytes.as_ref()).map_err(|e| {
                    UserCodeRunnerError::RunnerImplementationError {
                        runner: "yield_execution_request_builder".to_string(),
                        details: ::gen_errors::gvm_error::GvmErrorDetails::new(
                            "decode_yield_execution_args",
                            e.to_string(),
                        ),
                    }
                })?;
                if next_step.should_capture() {
                    let captured = loaded_layout.capture().map_err(|e| {
                        UserCodeRunnerError::RunnerImplementationError {
                            runner: "yield_execution_request_builder".to_string(),
                            details: ::gen_errors::gvm_error::GvmErrorDetails::new(
                                "loaded_layout_capture",
                                e.to_string(),
                            ),
                        }
                    })?;
                    // Serialize once on the loader side so the engine
                    // receives the snapshot as opaque bytes and never
                    // GenZee-inflates loader-controlled input.
                    Some(
                        ::riscv32_elf_tools::data_layout::SerializedDataSnapshot::from_snapshot(
                            &captured,
                        )
                        .map_err(|e| UserCodeRunnerError::RunnerImplementationError {
                            runner: "yield_execution_request_builder".to_string(),
                            details: ::gen_errors::gvm_error::GvmErrorDetails::new(
                                "serialize_snapshot",
                                e.to_string(),
                            ),
                        })?,
                    )
                } else {
                    None
                }
            }
        }
    } else {
        quote! { None }
    };

    quote! {
        #[doc = concat!(
            "Build an [`EcallRequest`] envelope for the `",
            stringify!(#fn_name),
            "` ecall. Reads input bytes from VM memory at the input-data \
             pointer/size carried by the registers and packages them \
             together with the live register snapshot.",
        )]
        pub(crate) fn #builder_name<MA: MemoryAccessor>(
            memory_accessor: &mut MA,
            registers: &RegistersInOut,
            loaded_layout: &LoadedLayout,
        ) -> Result<EcallRequest, UserCodeRunnerError> {
            let (input_data_size, input_data_ptr) = registers.get_input_size_and_ptr();
            let input_bytes = read_ecall_input(memory_accessor, input_data_size, input_data_ptr)?;
            let remaining_gas = memory_accessor.get_gas();
            let snapshot = #snapshot_expr;
            // `loaded_layout` is unused on every builder except
            // `yield_execution_request_builder`; the parameter exists for
            // uniform dispatch through `build_ecall_request`.
            let _ = loaded_layout;
            Ok(EcallRequest {
                registers: registers.clone(),
                input_bytes,
                input_base: input_data_ptr,
                snapshot,
                remaining_gas,
            })
        }
    }
}

fn generate_dispatch(methods: &[&TraitItemFn]) -> TokenStream2 {
    let arms = methods.iter().map(|m| {
        let fn_name = &m.sig.ident;
        let builder_name = syn::Ident::new(
            &format!("{fn_name}_request_builder"),
            proc_macro2::Span::call_site(),
        );
        // EcallCode variants are PascalCase versions of the trait method
        // names (per the convention in `ecalls/src/interface.rs`).
        let variant_name = snake_to_pascal(&fn_name.to_string());
        let variant_ident = syn::Ident::new(&variant_name, proc_macro2::Span::call_site());
        quote! {
            Some(::ecalls::interface::EcallCode::#variant_ident) => {
                #builder_name(memory_accessor, registers, loaded_layout)
            }
        }
    });

    quote! {
        /// Dispatch on the ecall code carried by the registers and call the
        /// matching `<name>_request_builder` to produce the envelope.
        pub(crate) fn build_ecall_request<MA: MemoryAccessor>(
            memory_accessor: &mut MA,
            registers: &RegistersInOut,
            loaded_layout: &LoadedLayout,
        ) -> Result<EcallRequest, UserCodeRunnerError> {
            let ecall_code = registers.get_function_or_ecall_code();
            match ::ecalls::interface::EcallCode::from_repr(ecall_code as i32) {
                #(#arms)*
                None => Err(UserCodeRunnerError::UnsupportedEcallCode { ecall_code }),
            }
        }
    }
}

fn snake_to_pascal(s: &str) -> String {
    s.split('_')
        .map(|part| {
            let mut chars = part.chars();
            match chars.next() {
                Some(first) => first.to_ascii_uppercase().to_string() + chars.as_str(),
                None => String::new(),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snake_to_pascal_handles_typical_cases() {
        assert_eq!(snake_to_pascal("debug_message"), "DebugMessage");
        assert_eq!(snake_to_pascal("storage_get"), "StorageGet");
        assert_eq!(snake_to_pascal("yield_execution"), "YieldExecution");
        assert_eq!(snake_to_pascal("panic"), "Panic");
    }

    #[test]
    fn generator_emits_a_builder_per_method_and_a_dispatch() {
        let input: TokenStream2 = quote! {
            pub trait EcallImplementation {
                fn debug_message(&mut self, msg: &str) -> Result<(), EcallError>;
                async fn storage_get(&mut self, key: &StorageKeyType) -> Result<Option<VmBytes>, EcallError>;
                fn yield_execution(
                    &mut self,
                    pending_changes: PendingChanges,
                    next_step: NextExecutionStep,
                ) -> Result<(), EcallError>;
            }
        };
        let out = generate_loader_request_builders_from_trait(input).to_string();
        assert!(out.contains("fn debug_message_request_builder"));
        assert!(out.contains("fn storage_get_request_builder"));
        assert!(out.contains("fn yield_execution_request_builder"));
        assert!(out.contains("fn build_ecall_request"));
        // yield_execution's branch deserializes args to peek next_step.
        assert!(out.contains("NextExecutionStep"));
        // Regression guard for GVM-1342: the snapshot must be serialized to a
        // `SerializedDataSnapshot` on the loader side so the engine receives
        // opaque bytes and never GenZee-inflates loader input. Fail loudly if
        // the builder ever reverts to attaching a structured snapshot.
        assert!(
            out.contains("from_snapshot"),
            "yield_execution builder must serialize the snapshot via \
             SerializedDataSnapshot::from_snapshot"
        );
        assert!(
            out.contains("serialize_snapshot"),
            "yield_execution builder must surface the serialize_snapshot error label"
        );
    }
}
