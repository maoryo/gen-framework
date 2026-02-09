# vm-primitives

Shared primitives that must compile in both `std` and Gen's `no_std` + `riscv32im-unknown-none-elf` virtual machine
environments.

The `vm-primitives` crate is intentionally lightweight: it owns only the core data types that smart-contract authors
and VM tooling need to agree on, without pulling in the broader `gen-primitives` dependency graph.

In higher-level parts of the stack, these primitives are often re-exported or wrapped by the broader
`gen-primitives` crate when protocol-wide types are needed. In those cases, `vm-primitives` remains the
single source of truth for the underlying VM-facing types, and `gen-primitives` provides a convenient
aggregation layer for consumers that do not need to be aware of the VM boundary.

## Guidelines for adding primitives

When adding new primitives:

- Keep dependencies `no_std` friendly. Prefer crates that support `alloc` or pure core.
- Add thorough documentation that explains how and when downstream crates should use the primitive.
- Provide any serialization, hashing, and conversion helpers that both the VM and the standard host environment
  require so that the type behaves identically everywhere.

## Contents

At a high level, `vm-primitives` is organized around the following building blocks:

- `EntityId` – identifiers for entities inside the VM.
- `VmId` – identifies which VM a given entity or component belongs to (GVM vs others).
- `ComponentId`, `VmComponentIndex`, `EntityComponentId` – identify components attached to entities and
  their indices within a VM.
- `BlockIndex` – block height/index within a shard, plus overflow helpers.
- `ShardId` – identifies shards and validates shard counts.
- `ActivationId` – tracks activation epochs for components/entities.
- `H160` / `H256` – fixed-size hash types used across the VM boundary.
- `U256` – a 256-bit unsigned integer used for balances, counters, and other large numeric values.
- `gvm` module – GVM-specific root, component, and role identifiers (`GvmContract`, `GvmComponentIndex`,
  `GvmRoleImplementation`, etc.) that are shared between host and VM.

Additional primitives should follow the guidelines above to remain usable in both execution contexts and to
compose cleanly with the existing identifiers and indices.
