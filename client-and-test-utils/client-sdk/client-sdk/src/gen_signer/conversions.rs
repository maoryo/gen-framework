// TODO GVM-865: Replace VM/crypto signature shims with a shared no_std EdDSA signature primitive.

use gen_crypto::eddsa::EddsaSignature as CryptoEddsaSignature;
use vm_primitives::EddsaSignature;

pub(super) fn crypto_signature_to_wire(signature: &CryptoEddsaSignature) -> EddsaSignature {
    EddsaSignature::new(signature.to_bytes())
}

pub(super) fn wire_signature_to_crypto(signature: &EddsaSignature) -> CryptoEddsaSignature {
    CryptoEddsaSignature::new(signature.to_bytes())
}
