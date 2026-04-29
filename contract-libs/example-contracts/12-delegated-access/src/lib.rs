// ============================================================================
// Step 12: Delegated Access — Owner Impersonation via Access Grants
// ============================================================================
//
// DEMO: A vault with a separate manager component. The manager is not the
//   entity owner, so it cannot normally call `#[owner]` methods on the vault.
//   Delegated access grants let the manager temporarily present Owner
//   credentials for a single call.
//
// WHAT'S NEW IN THIS STEP:
//   - `UserDelegatedAccessModifier` — grant temporary access to another component
//   - `GrantScope::Specific(component_id)` — limit the grant to one target
//   - `AbacAttribute::Owner` / `AbacAttributes` — the permission being granted
//   - `.with_delegated_owner(target)` — high-level shorthand (preferred)
//   - `.with_delegated_access(container)` — low-level explicit grant
//   - `CallOptions` — attach access modifiers to a call
//
// HOW ACCESS CONTROL WORKS:
//   Every method in Gen has an access level: `#[view]`, `#[public]`, `#[owner]`,
//   or `#[private]`. When a call arrives, the system checks the caller's identity
//   against the method's required access level. For `#[owner]` methods, only the
//   entity's owner (the account or component that created it) is allowed through.
//
// THE PROBLEM:
//   The manager component lives on the SAME entity as the vault root, but it is
//   NOT the entity owner — it was installed later via `#[install]`. When the
//   manager calls `withdraw()` (an `#[owner]` method on the vault root), the
//   access check fails: "you are not the owner."
//
// HOW DELEGATED ACCESS ACTUALLY WORKS:
//   When you attach a delegated access modifier to a call, here's what happens
//   step by step:
//
//   1. The manager builds a grant: "give Owner permission to ME, scoped to
//      the vault root component."
//
//   2. The grant is attached to the outgoing call message via
//      `.with_delegated_owner(target)` or `.with_delegated_access(container)`.
//
//   3. Before the call is dispatched, the system stamps the grant with the
//      current activation's origin — that is, the identity of whoever is
//      currently executing (the manager component). This stamp is what makes
//      the grant trustworthy: it proves that the granter is the one actually
//      making the call, not some unrelated component forging a grant.
//
//   4. When the vault root receives the call, the access check runs as usual.
//      It sees `#[owner]` and checks: "is the caller the owner?" The caller
//      (the manager) is not the owner. But then it checks the attached grants:
//      "is there a valid delegation that gives the caller Owner permission on
//      me?" It finds one, verifies the stamp matches the caller, and allows
//      the call through.
//
//   The key insight: the grant is NOT self-asserted by the receiver. It's
//   stamped by the system with the caller's identity at dispatch time. A
//   component can only delegate permissions that flow from its own execution
//   context. You can't forge a grant claiming to be someone else — the stamp
//   would not match.
//
//   The grant has three explicit parts:
//     1. WHO gets the access — the manager component (origin)
//     2. WHERE it applies — which specific component (scope)
//     3. WHAT permission — Owner, in this case (attributes)
//
//   And one implicit part stamped by the system:
//     4. WHO is granting it — the current activation's origin (the manager)
//
//   The grant is consumed with the call — it doesn't persist beyond that
//   single invocation. The entity owner stays the same. The manager is just
//   presenting a scoped, single-use credential.
//
// TWO APPROACHES:
//
//   HIGH-LEVEL (preferred):
//     `Self::root_client().remote.with_delegated_owner(target).method().await`
//     One line. Constructs the grant internally — you just say which component
//     you want Owner access to, and the rest is handled for you.
//
//   LOW-LEVEL (for advanced use cases):
//     Build `UserDelegatedAccessModifier` manually, specifying origin, scope,
//     and attributes. Useful when you need non-Owner attributes, or want to
//     grant access to a component on a different entity (not just same-entity
//     root). Wrap in `UserDelegatedAccessModifierContainer` and attach via
//     `.with_delegated_access(container)`.
// ============================================================================

#![no_std]

extern crate alloc;
use genie::contract;

#[contract]
pub mod delegated_access {
    pub mod root {
        use genie::{Result, deploy, event_type, installation_request, owner, view};

        #[event_type]
        pub struct VaultDeposit {
            pub amount: u64,
        }

        #[event_type]
        pub struct VaultWithdraw {
            pub amount: u64,
        }

        pub struct Vault {
            balance: u64,
        }

        impl Vault {
            #[installation_request]
            pub async fn installation_request(
                &mut self,
                _component_type: DelegatedAccessComponents,
            ) -> Result<()> {
                Ok(())
            }

            #[deploy]
            pub async fn deploy() -> Result<Self> {
                Ok(Self { balance: 0 })
            }

            // `#[owner]` — only the vault owner can call directly.
            // The manager will call this with delegated access.
            #[owner]
            pub fn deposit(&mut self, amount: u64) -> Result<u64> {
                self.balance = self.balance.saturating_add(amount);
                VaultDeposit { amount }.emit();
                Ok(self.balance)
            }

            // `#[owner]` — the critical method the manager needs access to.
            #[owner]
            pub fn withdraw(&mut self, amount: u64) -> Result<u64> {
                genie::ensure!(amount <= self.balance, "Insufficient vault balance");
                self.balance = self.balance.saturating_sub(amount);
                VaultWithdraw { amount }.emit();
                Ok(self.balance)
            }

            #[view]
            pub fn get_balance(&self) -> Result<u64> {
                Ok(self.balance)
            }
        }
    }

    // The manager component: does NOT own the vault root, but can perform
    // owner-level operations via delegated access.
    pub mod manager {
        use genie::{
            AbacAttribute, AbacAttributes, DefaultGvmOrigin, GrantScope, GvmComponentId, Result,
            UserDelegatedAccessModifier, UserDelegatedAccessModifierContainer, install, owner,
            view,
        };

        pub struct Manager {
            managed_withdrawals: u64,
        }

        impl Manager {
            #[install]
            pub async fn install(_metadata: ()) -> Result<Self> {
                Ok(Self {
                    managed_withdrawals: 0,
                })
            }

            // Helper: build a delegated-access container granting Owner authority.
            //
            // - `origin`: who gets the access (this manager component)
            // - `scope`: which component the grant applies to (the vault root)
            // - `attributes`: what permission is granted (Owner)
            fn build_delegated_access(
                manager_id: GvmComponentId,
                vault_root_id: GvmComponentId,
            ) -> UserDelegatedAccessModifierContainer {
                let grant = UserDelegatedAccessModifier::new(
                    // Who receives the delegated authority.
                    DefaultGvmOrigin::Component(manager_id),
                    // Where the authority applies — only this specific component.
                    GrantScope::Specific(vault_root_id),
                    // What permission level — Owner, so we can call #[owner] methods.
                    AbacAttributes::from_single(AbacAttribute::Owner),
                );

                UserDelegatedAccessModifierContainer::from_single(grant)
            }

            // LOW-LEVEL APPROACH: Manually build the delegated access container
            // and attach it to the call via the router's `.with_delegated_access()`.
            #[owner]
            pub async fn managed_withdraw_explicit(&mut self, amount: u64) -> Result<u64> {
                let me = Self::context().to;
                let vault_root_id = me.root_component_id();
                let access = Self::build_delegated_access(me, vault_root_id);

                // Use the router's `.with_delegated_access()` method to attach
                // the grant to this specific call.
                let new_balance = Self::root_client()
                    .remote
                    .with_delegated_access(access)
                    .withdraw(amount)
                    .await?;

                self.managed_withdrawals = self.managed_withdrawals.saturating_add(1);
                Ok(new_balance)
            }

            // HIGH-LEVEL APPROACH (preferred): Use `.with_delegated_owner(target)`
            // which constructs the grant internally. One line, same effect.
            #[owner]
            pub async fn managed_withdraw(&mut self, amount: u64) -> Result<u64> {
                let vault_root_id = Self::context().to.root_component_id();

                // `.with_delegated_owner(target)` is a shorthand that:
                //   1. Creates a UserDelegatedAccessModifier for the current component
                //   2. Scopes it to the specified target
                //   3. Grants AbacAttribute::Owner
                //   4. Attaches it to the call
                let new_balance = Self::root_client()
                    .remote
                    .with_delegated_owner(vault_root_id)
                    .withdraw(amount)
                    .await?;

                self.managed_withdrawals = self.managed_withdrawals.saturating_add(1);
                Ok(new_balance)
            }

            #[view]
            pub fn get_managed_withdrawals(&self) -> Result<u64> {
                Ok(self.managed_withdrawals)
            }
        }
    }
}
