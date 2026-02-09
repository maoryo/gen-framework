#![no_std]

//! # Pool Consumer Test Contract
//!
//! This test contract demonstrates consuming validated contract reference types
//! from another contract (token-mock) using the **consumer-only approach**.
//!
//! ## Consumer-Only Approach
//!
//! Since the ABI generator cannot resolve types from external crates, contract
//! reference types must be declared on the **consumer side** only. Each consuming
//! contract declares the references it needs in its `Cargo.toml` under
//! `[package.metadata.genie.contract-refs]`.
//!
//! This allows the macro to:
//! 1. Generate local wrapper types (e.g., `token_mock::Alpha`)
//! 2. Include these types in the ABI with full validation metadata
//! 3. Use contract ref types directly in method signatures (no GvmComponentId!)
//!
//! ## Generated Types
//!
//! The macro generates these types from the `Cargo.toml` metadata:
//! - `pool_consumer::token_mock::Alpha` - Validated reference to Alpha token instance
//! - `pool_consumer::token_mock::Beta` - Validated reference to Beta token instance
//! - `pool_consumer::token_mock::Implementation` - Validated reference to token-mock implementation
//!
//! ## Key Benefits
//!
//! **Type-safe entry points**: Methods use `Alpha`, `Beta`, `Implementation` directly
//! instead of raw `GvmComponentId`. Validation happens automatically during
//! deserialization - callers cannot pass invalid component IDs.
//!
//! ## ABI Output
//!
//! The ABI includes `ContractRef` type definitions with validation metadata using compact addressing:
//! - `component_code_name`: "token-mock"
//! - `contract_instance_name`: "alpha" or "beta" (for instances only)
//! - Validation uses compact format:
//!   - Instance: `contract` field with format "deployer_entity::component_index"
//!   - Implementation: `code_id` field with format "pusher_entity::push_index"

extern crate alloc;

use genie::contract;

/// A pool consumer contract that uses validated token references.
#[contract]
pub mod pool_consumer {
    pub mod root {
        use genie::{
            AmountInSubunits, Component, GvmComponentId, Result, deploy, owner, public, view,
        };

        // Use locally generated contract reference types from the Cargo.toml metadata.
        // These are generated in the `token_mock` module by the #[contract] macro
        // and have the same validation behavior as importing from the original contract.
        use crate::pool_consumer::token_mock::{
            Alpha, Beta, Implementation, alpha, implementation,
        };

        /// Pool configuration stored in the contract.
        ///
        /// Store the validated wrapper types directly to maintain type safety
        /// throughout your contract. The types `Alpha`, `Beta`, and `Implementation`
        /// implement `BorshSerialize`/`BorshDeserialize`, so they can be stored in
        /// contract state and will be re-validated on load.
        #[derive(Clone, borsh::BorshSerialize, borsh::BorshDeserialize)]
        pub struct PoolConfig {
            /// Reference to an Alpha token component (validated instance).
            pub alpha_token: Alpha,
            /// Reference to a Beta token component (validated instance).
            pub beta_token: Beta,
            /// Reference to a trusted token-mock implementation (validated by code ID).
            pub trusted_impl: Implementation,
        }

        /// Root component for the pool consumer.
        pub struct PoolConsumerRoot {
            config: PoolConfig,
        }

        impl PoolConsumerRoot {
            /// Deploy the pool consumer contract with validated token references.
            ///
            /// Parameters use contract reference types directly - validation happens
            /// automatically during deserialization. If a caller passes a component
            /// that doesn't match the expected contract instance/implementation,
            /// deserialization fails before this method is even called.
            #[deploy]
            pub async fn deploy(
                alpha_token: Alpha,
                beta_token: Beta,
                trusted_impl: Implementation,
            ) -> Result<Self> {
                // No manual validation needed - types are already validated!
                Ok(Self {
                    config: PoolConfig {
                        alpha_token,
                        beta_token,
                        trusted_impl,
                    },
                })
            }

            /// Perform a swap operation using validated token references.
            ///
            /// Both `from` and `to` use contract reference types directly.
            /// Invalid component IDs are rejected during deserialization,
            /// so this method only receives pre-validated references.
            #[owner]
            pub fn swap(&self, from: Alpha, to: Beta, _amount: AmountInSubunits) -> Result<()> {
                // Use the validated references - no need for manual validation
                let _from_id = from.component_id();
                let _to_id = to.component_id();
                Ok(())
            }

            /// Get the Alpha token as a GvmComponentId.
            #[view]
            pub fn get_alpha_token(&self) -> Result<GvmComponentId> {
                Ok(*self.config.alpha_token.component_id())
            }

            /// Get the Beta token as a GvmComponentId.
            #[view]
            pub fn get_beta_token(&self) -> Result<GvmComponentId> {
                Ok(*self.config.beta_token.component_id())
            }

            /// Get the trusted implementation as a GvmComponentId.
            #[view]
            pub fn get_trusted_impl(&self) -> Result<GvmComponentId> {
                Ok(*self.config.trusted_impl.component_id())
            }

            /// Get the pool configuration with all contract references.
            ///
            /// Returns the full PoolConfig struct containing validated contract
            /// reference types, demonstrating that these types appear in the ABI.
            #[view]
            pub fn get_config(&self) -> Result<PoolConfig> {
                Ok(self.config.clone())
            }

            // =========================================================================
            // Test entry points for runtime validation testing
            // =========================================================================
            //
            // These entry points accept a single contract ref type each, allowing tests
            // to verify that runtime validation correctly rejects invalid references.
            // Each method returns the validated component ID if validation succeeds.

            /// Validates an Alpha contract reference and returns its component ID.
            ///
            /// Used for testing runtime validation - if the caller passes a component
            /// that doesn't match the expected Alpha instance, deserialization fails.
            /// Using #[public] to allow cross-component calls (e.g., from Self::client).
            #[public]
            pub fn validate_alpha(&self, alpha: Alpha) -> Result<GvmComponentId> {
                Ok(*alpha.component_id())
            }

            /// Validates a Beta contract reference and returns its component ID.
            ///
            /// Used for testing runtime validation - if the caller passes a component
            /// that doesn't match the expected Beta instance, deserialization fails.
            #[public]
            pub fn validate_beta(&self, beta: Beta) -> Result<GvmComponentId> {
                Ok(*beta.component_id())
            }

            /// Validates an Implementation contract reference and returns its component ID.
            ///
            /// Used for testing runtime validation - if the caller passes a component
            /// that doesn't match the expected Implementation, deserialization fails.
            #[public]
            pub fn validate_implementation(
                &self,
                implementation: Implementation,
            ) -> Result<GvmComponentId> {
                Ok(*implementation.component_id())
            }

            // =========================================================================
            // Component-level type validation
            // =========================================================================
            //
            // These methods accept component-specific types that validate both the
            // contract instance AND the component type index. For example, `alpha::Holder`
            // validates that the component is from the Alpha instance AND is a Holder
            // component (type_index=1), not a Root component (type_index=0).

            /// Validates an alpha::Root component and returns its component ID.
            ///
            /// Accepts only the Root component (type_index=0) from the Alpha instance.
            /// Passing an Alpha Holder component will fail deserialization.
            #[public]
            pub fn validate_alpha_root(&self, root: alpha::Root) -> Result<GvmComponentId> {
                Ok(*root.component_id())
            }

            /// Validates an alpha::Holder component and returns its component ID.
            ///
            /// Accepts only the Holder component (type_index=1) from the Alpha instance.
            /// Passing an Alpha Root component will fail deserialization.
            #[public]
            pub fn validate_alpha_holder(&self, holder: alpha::Holder) -> Result<GvmComponentId> {
                Ok(*holder.component_id())
            }

            /// Validates an implementation::Root component and returns its component ID.
            ///
            /// Accepts only Root components (type_index=0) from the trusted implementation.
            /// Passing a Holder component will fail deserialization.
            #[public]
            pub fn validate_impl_root(&self, root: implementation::Root) -> Result<GvmComponentId> {
                Ok(*root.component_id())
            }

            /// Validates an implementation::Holder component and returns its component ID.
            ///
            /// Accepts only Holder components (type_index=1) from the trusted implementation.
            /// Passing a Root component will fail deserialization.
            #[public]
            pub fn validate_impl_holder(
                &self,
                holder: implementation::Holder,
            ) -> Result<GvmComponentId> {
                Ok(*holder.component_id())
            }

            // =========================================================================
            // Cross-component call tests using Self::client
            // =========================================================================
            //
            // These methods test that contract ref types can be serialized and sent
            // via Self::client() calls. They call another entry point on the same
            // component, passing a contract ref type through the serialization layer.

            /// Validates an Alpha ref via a cross-component call to self.
            ///
            /// This method tests the serialization of contract ref types by calling
            /// `validate_alpha` on itself through `Self::client()`. The Alpha type must
            /// serialize correctly as a GvmComponentId for the call to succeed.
            #[owner]
            pub async fn validate_alpha_via_client(&self, alpha: Alpha) -> Result<GvmComponentId> {
                // Call validate_alpha on self through the client - this tests serialization
                let self_id = Component::current_operation_context().to;
                let result = Self::client(self_id)
                    .root
                    .remote
                    .validate_alpha(alpha)
                    .await?;
                Ok(result)
            }

            /// Validates an alpha::Holder ref via a cross-component call to self.
            ///
            /// This method tests the serialization of component-level contract ref types
            /// by calling `validate_alpha_holder` on itself through `Self::client()`.
            /// The alpha::Holder type must serialize correctly as a GvmComponentId for the call to succeed.
            #[owner]
            pub async fn validate_alpha_holder_via_client(
                &self,
                holder: alpha::Holder,
            ) -> Result<GvmComponentId> {
                // Call validate_alpha_holder on self through the client - this tests serialization
                let self_id = Component::current_operation_context().to;
                let result = Self::client(self_id)
                    .root
                    .remote
                    .validate_alpha_holder(holder)
                    .await?;
                Ok(result)
            }

            /// Validates an alpha::Holder as an Alpha via cross-component call.
            ///
            /// This method tests that a component-level type (alpha::Holder) can be used
            /// where a contract-level type (Alpha) is expected. Since alpha::Holder is a
            /// more specific type from the same Alpha instance, it should be compatible.
            /// The holder's underlying GvmComponentId is wrapped in Alpha and passed
            /// to `validate_alpha`.
            #[owner]
            pub async fn validate_holder_as_alpha_via_client(
                &self,
                holder: alpha::Holder,
            ) -> Result<GvmComponentId> {
                // Extract the component ID from the Holder and wrap it as Alpha
                // This should succeed because Holder is from the Alpha instance
                let alpha = Alpha::new(*holder.component_id())?;

                // Call validate_alpha through the client - tests that Holder's ID works as Alpha
                let self_id = Component::current_operation_context().to;
                let result = Self::client(self_id)
                    .root
                    .remote
                    .validate_alpha(alpha)
                    .await?;
                Ok(result)
            }
        }
    }
}
