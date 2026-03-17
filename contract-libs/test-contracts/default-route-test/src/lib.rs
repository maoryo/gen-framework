#![no_std]

//! Default-route test contract.
//!
//! This crate records the supported Genie-side default-route patterns in one place:
//! - Recommended installer flow: `.with_default_route().install(...)`
//! - Component helper: `Self::set_default_route(...)`
//! - Low-level API: `Component::set_default_route(None, ...)`
//! - Low-level API for another component type: `Component::set_default_route(Some(...), ...)`

extern crate alloc;

use genie::contract;

pub use crate::default_route_test::DefaultRouteTestClient;

#[contract]
pub mod default_route_test {
    pub mod root {
        use genie::{GvmContract, Result, deploy, installation_request};

        pub struct DefaultRouteTestRoot {
            holder_contract: GvmContract,
        }

        impl DefaultRouteTestRoot {
            #[deploy]
            pub async fn deploy(holder_contract: GvmContract) -> Result<Self> {
                Ok(Self { holder_contract })
            }

            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: DefaultRouteTestComponents,
            ) -> Result<GvmContract> {
                Ok(self.holder_contract)
            }
        }
    }

    pub mod builder_route {
        use fungible_token::FungibleTokenClient;
        use fungible_token::fungible_token_contract::instance::gen_token as ft_gen_token;
        use genie::{AmountInSubunits, GvmComponentId, GvmContract, Result, install, view};

        /// Records the recommended install-time route setup.
        pub struct BuilderRoute {
            my_holder: ft_gen_token::Holder,
        }

        impl BuilderRoute {
            #[install]
            pub async fn install(holder_contract: GvmContract) -> Result<Self> {
                let my_holder: ft_gen_token::Holder = FungibleTokenClient::installer()
                    .holder
                    .with_default_route()
                    .install(holder_contract)
                    .await?
                    .installed_component
                    .try_into()?;

                Ok(Self { my_holder })
            }

            #[view]
            pub fn get_my_holder(&self) -> Result<GvmComponentId> {
                Ok(*self.my_holder.component_id())
            }

            #[view]
            pub fn get_balance(&self) -> Result<AmountInSubunits> {
                Ok(self.my_holder.local.balance()?)
            }
        }
    }

    pub mod self_route {
        use fungible_token::FungibleTokenClient;
        use fungible_token::fungible_token_contract::instance::gen_token as ft_gen_token;
        use genie::{AmountInSubunits, GvmComponentId, GvmContract, Result, install, view};

        /// Records the component-level helper syntax.
        pub struct SelfRoute {
            my_holder: ft_gen_token::Holder,
        }

        impl SelfRoute {
            #[install]
            pub async fn install(holder_contract: GvmContract) -> Result<Self> {
                let my_holder: ft_gen_token::Holder = FungibleTokenClient::installer()
                    .holder
                    .install(holder_contract)
                    .await?
                    .installed_component
                    .try_into()?;

                Self::set_default_route(*my_holder.component_id()).await?;

                Ok(Self { my_holder })
            }

            #[view]
            pub fn get_my_holder(&self) -> Result<GvmComponentId> {
                Ok(*self.my_holder.component_id())
            }

            #[view]
            pub fn get_balance(&self) -> Result<AmountInSubunits> {
                Ok(self.my_holder.local.balance()?)
            }
        }
    }

    pub mod component_route {
        use fungible_token::FungibleTokenClient;
        use fungible_token::fungible_token_contract::instance::gen_token as ft_gen_token;
        use genie::prelude::Component;
        use genie::{AmountInSubunits, GvmComponentId, GvmContract, Result, install, view};

        /// Records the low-level explicit API syntax.
        pub struct ComponentRoute {
            my_holder: ft_gen_token::Holder,
        }

        impl ComponentRoute {
            #[install]
            pub async fn install(holder_contract: GvmContract) -> Result<Self> {
                let my_holder: ft_gen_token::Holder = FungibleTokenClient::installer()
                    .holder
                    .install(holder_contract)
                    .await?
                    .installed_component
                    .try_into()?;

                Component::set_default_route(None, *my_holder.component_id()).await?;

                Ok(Self { my_holder })
            }

            #[view]
            pub fn get_my_holder(&self) -> Result<GvmComponentId> {
                Ok(*self.my_holder.component_id())
            }

            #[view]
            pub fn get_balance(&self) -> Result<AmountInSubunits> {
                Ok(self.my_holder.local.balance()?)
            }
        }
    }

    pub mod explicit_target_route {
        use crate::default_route_test::root::DefaultRouteTestComponents;
        use fungible_token::FungibleTokenClient;
        use fungible_token::fungible_token_contract::instance::gen_token as ft_gen_token;
        use genie::prelude::Component;
        use genie::{
            AmountInSubunits, GvmComponentId, GvmComponentIndex, GvmContract, Result,
            VmComponentIndex, install, view,
        };

        /// Records the explicit `Some(targeted_component)` syntax for another role.
        pub struct ExplicitTargetRoute {
            my_holder: ft_gen_token::Holder,
        }

        impl ExplicitTargetRoute {
            #[install]
            pub async fn install(holder_contract: GvmContract) -> Result<Self> {
                let my_holder: ft_gen_token::Holder = FungibleTokenClient::installer()
                    .holder
                    .install(holder_contract)
                    .await?
                    .installed_component
                    .try_into()?;

                // This sets a route for the `ComponentRoute` slot, not for `ExplicitTargetRoute`
                // itself. Calls that logically target `ComponentRoute` will be resolved to this
                // holder component instead.
                // This test should fail once (GVM-734) is implemented.
                // TODO: (GVM-734) - Remove ExplicitTargetRoute test, and modify set_default_route, remove routing_component.
                Component::set_default_route(
                    Some(Self::component_route_index()),
                    *my_holder.component_id(),
                )
                .await?;

                Ok(Self { my_holder })
            }

            fn component_route_index() -> GvmComponentIndex {
                // Use the generated role enum to derive the target slot symbolically instead of
                // hardcoding its numeric component index.
                GvmComponentIndex::specified(VmComponentIndex::new(
                    DefaultRouteTestComponents::ComponentRoute as u32,
                ))
            }

            #[view]
            pub fn get_my_holder(&self) -> Result<GvmComponentId> {
                Ok(*self.my_holder.component_id())
            }

            #[view]
            pub fn get_balance(&self) -> Result<AmountInSubunits> {
                Ok(self.my_holder.local.balance()?)
            }

            #[view]
            pub fn get_targeted_component_index() -> Result<u32> {
                Ok(Self::component_route_index().into_u32())
            }
        }
    }
}
