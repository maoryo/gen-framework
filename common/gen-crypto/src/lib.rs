//! Cryptographic primitives and utilities for the Gen-BC platform.
//!
//! This crate provides implementations of various cryptographic algorithms and utilities:
//! - ECDSA (Elliptic Curve Digital Signature Algorithm)
//! - EdDSA (Edwards-curve Digital Signature Algorithm)
//! - Keccak256 (SHA-3 variant)
//!
//! TODO: Verify documentation for the module is correct and descriptive. https://linear.app/genlabs/issue/VTF-52/gen-crypto-verify-the-documentation-in-librs-is-correct-and

/// Module for Elliptic Curve Digital Signature Algorithm (ECDSA)
pub mod ecdsa;

/// Module for Edwards-curve Digital Signature Algorithm (EdDSA)
pub mod eddsa;

/// KeyGen seed material used for wallet/root-seed derivation.
pub mod keygen_seed;

/// BIP-39 mnemonic generation and secret phrase handling.
pub mod mnemonic;

/// Module for Keccak256 hash function (SHA-3 variant)
pub mod keccak256;

/// Deterministic identity derivation from an arbitrary seed.
pub mod seed_identity;

/// Module for SHA-256 hasher that fulfils `std::hash::Hasher`
pub mod sha256_hasher;
