#![no_std]

extern crate alloc;

use genie::contract;

/// Minimal test contract that uses FungibleTokenClient + self_refs::Holder
/// via GvmComponentId.try_into() — proving backward compatibility without
/// contract-refs.
#[contract]
pub mod ft_client_test {
    pub mod root {
        use fungible_token::FungibleTokenClient;
        use genie::{AmountInSubunits, GvmComponentId, GvmContract, Result, deploy, owner, view};

        pub struct FtClientTestRoot {
            holder: GvmComponentId,
        }

        impl FtClientTestRoot {
            #[deploy]
            pub async fn deploy(fungible_token_contract: GvmContract) -> Result<Self> {
                let install_result = FungibleTokenClient::installer()
                    .holder
                    .install(fungible_token_contract)
                    .await?;

                Ok(Self {
                    holder: install_result.installed_component,
                })
            }

            #[view]
            pub fn holder_id(&self) -> Result<GvmComponentId> {
                Ok(self.holder)
            }

            #[owner]
            pub async fn transfer_via_client(
                &self,
                destination_id: GvmComponentId,
                amount: AmountInSubunits,
            ) -> Result<()> {
                FungibleTokenClient::new(self.holder)
                    .holder
                    .remote
                    .transfer(amount, destination_id.try_into()?, false)
                    .await?;

                Ok(())
            }
        }
    }
}
