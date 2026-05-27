# SDK Parity Test Vectors

These fixtures are deterministic SDK parity vectors, not deployable credentials.

- The mnemonic comes from the public BIP-39 test vectors.
- The private key comes from the public RFC 8032 Ed25519 test vectors.
- CI scanners may flag them because they look like key material, but they are intentional test-only fixtures used to keep Rust and TypeScript signing behavior aligned.
