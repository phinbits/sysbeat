use std::ptr;

use sha2::{Digest, Sha256};
use windows_sys::Win32::Security::Cryptography::{
    BCRYPT_KEY_HANDLE, BCRYPT_PAD_PKCS1, BCRYPT_PKCS1_PADDING_INFO, BCRYPT_SHA256_ALGORITHM,
    BCryptDestroyKey, BCryptVerifySignature, CERT_CONTEXT, CertCreateCertificateContext,
    CertFreeCertificateContext, CryptImportPublicKeyInfoEx2, X509_ASN_ENCODING,
};

struct Certificate(*const CERT_CONTEXT);

impl Drop for Certificate {
    fn drop(&mut self) {
        // SAFETY: it isn't null and was made for this value alone.
        unsafe { CertFreeCertificateContext(self.0) };
    }
}

struct Key(BCRYPT_KEY_HANDLE);

impl Drop for Key {
    fn drop(&mut self) {
        // SAFETY: it was imported for this value alone.
        unsafe { BCryptDestroyKey(self.0) };
    }
}

pub fn fits(certificate: &[u8], message: &[u8], signature: &[u8]) -> bool {
    verify(certificate, message, signature).unwrap_or(false)
}

fn verify(certificate: &[u8], message: &[u8], signature: &[u8]) -> Option<bool> {
    let length = u32::try_from(certificate.len()).ok()?;
    // SAFETY: it reads `length` bytes, which `certificate` has, and returns null for no certificate.
    let context =
        unsafe { CertCreateCertificateContext(X509_ASN_ENCODING, certificate.as_ptr(), length) };
    let context = (!context.is_null()).then(|| Certificate(context))?;
    let mut key: BCRYPT_KEY_HANDLE = ptr::null_mut();
    // SAFETY: the context and its info live as long as `context`, and `key` is a valid out pointer.
    let imported = unsafe {
        let info = &(*(*context.0).pCertInfo).SubjectPublicKeyInfo;
        CryptImportPublicKeyInfoEx2(X509_ASN_ENCODING, info, 0, ptr::null(), &mut key)
    };
    let key = (imported != 0).then(|| Key(key))?;
    let hash = Sha256::digest(message);
    let padding = BCRYPT_PKCS1_PADDING_INFO {
        pszAlgId: BCRYPT_SHA256_ALGORITHM,
    };
    // SAFETY: every pointer is to something that lives through the call, with its true length.
    let status = unsafe {
        BCryptVerifySignature(
            key.0,
            (&raw const padding).cast(),
            hash.as_ptr(),
            hash.len() as u32,
            signature.as_ptr(),
            u32::try_from(signature.len()).ok()?,
            BCRYPT_PAD_PKCS1,
        )
    };
    Some(status == 0)
}
