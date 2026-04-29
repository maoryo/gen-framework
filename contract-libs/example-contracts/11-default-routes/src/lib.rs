// ============================================================================
// Step 12: Default Routes — Transparent Call Forwarding
// ============================================================================
//
// WHAT'S NEW IN THIS STEP:
//   - `Component::set_default_route(target)` — transparent call forwarding
//   - `Component::remove_default_route(contract)` — undo the routing
//   - Proxy pattern: wrap another contract and intercept/forward calls
//
// HOW DEFAULT ROUTES WORK:
//   Every call in Gen is addressed to a specific (contract, entity, component_index)
//   tuple. Normally, a call to your entity is handled by the component at that index
//   on your entity. Default routes change this: they tell the system "when someone
//   sends a call for contract X to MY entity, don't handle it here — forward it
//   to a different component on a different entity instead."
//
//   Concretely, `set_default_route(target_component_id)` does this:
//     1. Reads the contract code from the target component.
//     2. Registers a rule on your entity: "for calls matching that contract code,
//        redirect to the target component."
//     3. From that point on, any call to (target_contract, MY_entity, index) is
//        silently re-routed to (target_contract, TARGET_entity, index).
//
//   The caller doesn't know the redirect happened — they think they're talking
//   to your entity, but the target entity handles it. This is the foundation for:
//     - Upgradeable contracts: point the route at a new implementation.
//     - Access control wrappers: gate who can reach the real contract.
//     - Metering: count calls before forwarding them.
//
//   `remove_default_route(contract)` removes the rule, and calls to that contract
//   on your entity will stop being forwarded (and fail if you don't handle them).
//
// DEMO: A proxy contract that wraps Step 5's counter. After setting up a default
//   route, calls addressed to the counter's contract on the proxy's entity are
//   transparently forwarded to the real counter. The proxy can also explicitly
//   forward calls with added logic (counting, logging).
//
// IMPORTANT:
//   Default routes affect ALL methods for the routed contract, not just specific
//   ones. Any call matching the contract code gets forwarded — there is no
//   per-method filtering. This is powerful but coarse-grained.
// ============================================================================

#![no_std]

extern crate alloc;
use genie::contract;

#[contract]
pub mod default_routes {
    pub mod root {
        use custom_errors_example::custom_errors::CustomErrorsClient;
        use genie::prelude::Component;
        use genie::{GvmComponentId, GvmContract, Result, deploy, event_type, owner, public, view};

        #[event_type]
        pub struct RouteSet {
            pub target_counter_bytes: u64,
        }

        pub struct DefaultRoutesProxy {
            // The root component ID of the target counter-with-max.
            target_root: GvmComponentId,
            // The contract reference of the target.
            target_contract: GvmContract,
            // How many calls we've proxied.
            proxy_calls: u64,
        }

        impl DefaultRoutesProxy {
            // Deploy: point at an existing counter-with-max contract.
            #[deploy]
            pub async fn deploy(target_contract: GvmContract) -> Result<Self> {
                // Install a resetter on the target counter so we can reset it too.
                let resetter_id = CustomErrorsClient::installer()
                    .resetter
                    .install(target_contract)
                    .await?;

                // The root component ID is always at index 0 of the target entity.
                let target_root = resetter_id.root_component_id();

                Ok(Self {
                    target_root,
                    target_contract,
                    proxy_calls: 0,
                })
            }

            // Set up a default route: calls addressed to the target contract
            // at our entity will be forwarded to the actual target.
            #[owner]
            pub async fn setup_default_route(&mut self) -> Result<()> {
                // After this call, if someone sends a message to
                // (target_contract, our_entity, root_index), it gets forwarded
                // to self.target_root transparently.
                Component::set_default_route(self.target_root).await?;
                Ok(())
            }

            // Remove the default route, stopping forwarding.
            #[owner]
            pub async fn remove_route(&mut self) -> Result<()> {
                Component::remove_default_route(self.target_contract).await?;
                Ok(())
            }

            // Explicitly proxy an increment call (not using default route).
            // This lets us add logic before/after the forwarded call.
            #[owner]
            pub async fn proxy_increment(&mut self) -> Result<u64> {
                // Bump the proxy counter only after the remote call succeeds —
                // a failed forward should not be recorded as a successful proxy.
                let client = CustomErrorsClient::new(self.target_root);
                let result = client.root.remote.increment().await?;
                self.proxy_calls = self.proxy_calls.saturating_add(1);

                Ok(result)
            }

            // Read the target counter's value through the client. We expose
            // this as a `#[public]` transaction rather than a `#[view]`
            // because it makes an async cross-contract remote call — the
            // view pipeline does not support that flow in this contract's
            // setup (installing a resetter on the target at deploy time
            // causes the view runtime to see an extra kernel event and
            // abort). The `#[public]` path is the safe general choice for
            // proxy-style reads.
            #[public]
            pub async fn get_target_counter(&self) -> Result<u64> {
                let client = CustomErrorsClient::new(self.target_root);
                Ok(client.root.remote.get_counter().await?)
            }

            #[view]
            pub fn get_proxy_calls(&self) -> Result<u64> {
                Ok(self.proxy_calls)
            }
        }
    }
}
