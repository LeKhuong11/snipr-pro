//! Hashes and signatures, computed by Windows.

use windows::Win32::Security::Cryptography::*;
use windows::core::Result;

pub fn sha256(data: &[u8]) -> Result<[u8; 32]> {
    let mut hash = [0; 32];
    // SAFETY: the output has the length of a SHA-256 hash.
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut hash) }.ok()?;
    Ok(hash)
}

/// Checks an ECDSA P-256 signature over the SHA-256 hash of `data`. `public_key`
/// is a `BCRYPT_ECCPUBLIC_BLOB`.
pub fn verify(public_key: &[u8], data: &[u8], signature: &[u8]) -> Result<()> {
    let hash = sha256(data)?;
    let mut key = BCRYPT_KEY_HANDLE::default();
    // SAFETY: the key is used only after the import succeeded, and freed once.
    unsafe {
        BCryptImportKeyPair(
            BCRYPT_ECDSA_P256_ALG_HANDLE,
            None,
            BCRYPT_ECCPUBLIC_BLOB,
            &mut key,
            public_key,
            0,
        )
        .ok()?;
        let result = BCryptVerifySignature(key, None, &hash, signature, BCRYPT_FLAGS(0)).ok();
        let _ = BCryptDestroyKey(key);
        result
    }
}
