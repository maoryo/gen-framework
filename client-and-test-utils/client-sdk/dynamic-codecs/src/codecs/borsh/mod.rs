//! Borsh codec submodule.
//!
//! These helpers expose the Borsh-specific encode/decode functions. Callers can
//! use the codec-specific path (`codecs::borsh::encode_args`) while new codecs
//! are added under this namespace later.

pub mod codec;
pub mod decode;
pub mod encode;
pub mod error;

pub use codec::BorshCodec;
pub use error::BorshError;
