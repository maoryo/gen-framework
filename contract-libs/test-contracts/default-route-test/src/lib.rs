#![no_std]

//! Default-route test contract.
//!
//! This crate records the supported Genie-side default-route patterns in one place:
//! - Recommended installer flow: `install(...).await?` then `Self::set_default_route(...)`
//! - Component helper: `Self::set_default_route(...)`
//! - Component helper queries: `Self::get_default_route(...)` and `Self::remove_default_route(...)`
//! - Low-level API: `Component::set_default_route(...)`

extern crate alloc;

use genie::contract;

pub use crate::default_route_test::DefaultRouteTestClient;

#[contract]
pub mod default_route_test {
    pub mod root {
        use genie::{GvmContract, Result, deploy, installation_request};

        pub struct DefaultRouteTestRoot {
            fungible_token_contract: GvmContract,
        }

        impl DefaultRouteTestRoot {
            #[deploy]
            pub async fn deploy(fungible_token_contract: GvmContract) -> Result<Self> {
                Ok(Self {
                    fungible_token_contract,
                })
            }

            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: DefaultRouteTestComponents,
            ) -> Result<GvmContract> {
                Ok(self.fungible_token_contract)
            }
        }
    }

    pub mod builder_route {
        use fungible_token::fungible_token_contract::implementation::implementation as ft_impl;
        use genie::{
            AmountInSubunits, GvmComponentId, GvmComponentIndex, GvmContract, Result, install,
            owner, view,
        };

        /// Records the recommended install-time route setup.
        pub struct BuilderRoute {
            my_holder: ft_impl::Holder,
        }

        impl BuilderRoute {
            #[install]
            pub async fn install(fungible_token_contract: GvmContract) -> Result<Self> {
                let my_holder = ft_impl::Holder::install(fungible_token_contract).await?;
                Self::set_default_route(*my_holder).await?;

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

            #[view]
            pub async fn get_my_holder_default_route(&self) -> Result<Option<GvmComponentIndex>> {
                Self::get_default_route(*self.my_holder.header().contract()).await
            }

            #[owner]
            pub async fn remove_my_holder_default_route(&self) -> Result<()> {
                Self::remove_default_route(*self.my_holder.header().contract()).await
            }
        }
    }

    pub mod self_route {
        use fungible_token::fungible_token_contract::implementation::implementation as ft_impl;
        use genie::{AmountInSubunits, GvmComponentId, GvmContract, Result, install, view};

        /// Records the component-level helper syntax.
        pub struct SelfRoute {
            my_holder: ft_impl::Holder,
        }

        impl SelfRoute {
            #[install]
            pub async fn install(fungible_token_contract: GvmContract) -> Result<Self> {
                let my_holder = ft_impl::Holder::install(fungible_token_contract).await?;

                Self::set_default_route(*my_holder).await?;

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
        use fungible_token::fungible_token_contract::implementation::implementation as ft_impl;
        use genie::prelude::Component;
        use genie::{AmountInSubunits, GvmComponentId, GvmContract, Result, install, view};

        /// Records the low-level explicit API syntax.
        pub struct ComponentRoute {
            my_holder: ft_impl::Holder,
        }

        impl ComponentRoute {
            #[install]
            pub async fn install(fungible_token_contract: GvmContract) -> Result<Self> {
                let my_holder = ft_impl::Holder::install(fungible_token_contract).await?;

                Component::set_default_route(*my_holder).await?;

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
}
