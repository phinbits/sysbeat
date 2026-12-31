use std::ffi::c_void;
use std::ptr;

type Ref = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFDataCreate(allocator: Ref, bytes: *const u8, length: isize) -> Ref;
    fn CFRelease(value: Ref);
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecKeyAlgorithmRSASignatureMessagePKCS1v15SHA256: Ref;
    fn SecCertificateCreateWithData(allocator: Ref, der: Ref) -> Ref;
    fn SecCertificateCopyKey(certificate: Ref) -> Ref;
    fn SecKeyVerifySignature(
        key: Ref,
        algorithm: Ref,
        signed: Ref,
        signature: Ref,
        error: *mut Ref,
    ) -> u8;
}

unsafe extern "C" {
    fn CC_SHA1(data: *const u8, length: u32, digest: *mut u8) -> *mut u8;
}

/// Something of Core Foundation that is released when dropped.
struct Owned(Ref);

impl Owned {
    fn new(value: Ref) -> Option<Self> {
        (!value.is_null()).then_some(Self(value))
    }

    fn data(bytes: &[u8]) -> Option<Self> {
        let length = isize::try_from(bytes.len()).ok()?;
        // SAFETY: it copies `length` bytes, which `bytes` has.
        Self::new(unsafe { CFDataCreate(ptr::null(), bytes.as_ptr(), length) })
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        // SAFETY: it isn't null and was made by a Create or Copy call, so it is ours to release.
        unsafe { CFRelease(self.0) }
    }
}

pub fn fits(certificate: &[u8], message: &[u8], signature: &[u8]) -> bool {
    verify(certificate, message, signature).unwrap_or(false)
}

fn verify(certificate: &[u8], message: &[u8], signature: &[u8]) -> Option<bool> {
    let der = Owned::data(certificate)?;
    // SAFETY: `der` is a CFData. Null comes back if it has no certificate.
    let certificate = Owned::new(unsafe { SecCertificateCreateWithData(ptr::null(), der.0) })?;
    // SAFETY: `certificate` is a SecCertificate.
    let key = Owned::new(unsafe { SecCertificateCopyKey(certificate.0) })?;
    let (message, signature) = (Owned::data(message)?, Owned::data(signature)?);
    // SAFETY: the key, both CFData and the algorithm's constant live through the call. No error is
    // asked for.
    let answer = unsafe {
        SecKeyVerifySignature(
            key.0,
            kSecKeyAlgorithmRSASignatureMessagePKCS1v15SHA256,
            message.0,
            signature.0,
            ptr::null_mut(),
        )
    };
    Some(answer != 0)
}

/// The SHA-1 of a certificate, which is how a code requirement names one.
pub fn fingerprint(certificate: &[u8]) -> String {
    let mut digest = [0u8; 20];
    // SAFETY: it reads all of `certificate`, which is far below 4 GB, and writes 20 bytes.
    unsafe {
        CC_SHA1(
            certificate.as_ptr(),
            certificate.len() as u32,
            digest.as_mut_ptr(),
        );
    }
    digest.iter().map(|b| format!("{b:02x}")).collect()
}
