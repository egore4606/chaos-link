use chaos_link_core::storage::{SecretProtector, DPAPI_ENTROPY};
use std::ptr;
use windows_sys::Win32::Foundation::{GetLastError, LocalFree};
use windows_sys::Win32::Security::Cryptography::{
    CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
};

/// Protects secrets for the current Windows user account using DPAPI.
#[derive(Debug, Default)]
pub struct DpapiSecretProtector;

impl SecretProtector for DpapiSecretProtector {
    fn protect(&self, plaintext: &[u8]) -> Result<Vec<u8>, String> {
        let mut in_buf = plaintext.to_vec();
        let mut entropy_buf = DPAPI_ENTROPY.to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(in_buf.len())
                .map_err(|_| "secret payload exceeds u32::MAX".to_string())?,
            pbData: in_buf.as_mut_ptr(),
        };
        let entropy_blob = CRYPT_INTEGER_BLOB {
            cbData: entropy_buf.len() as u32,
            pbData: entropy_buf.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };

        // SAFETY: `in_blob` and `entropy_blob` point to valid initialized buffers that
        // outlive the synchronous `CryptProtectData` call. `out_blob` is a valid stack
        // destination whose Windows-allocated buffer is copied and freed via `LocalFree`.
        let ok = unsafe {
            CryptProtectData(
                &in_blob,
                ptr::null(),
                &entropy_blob,
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            // SAFETY: `GetLastError` reads the calling thread's Win32 error slot.
            let err = unsafe { GetLastError() };
            return Err(format!("CryptProtectData failed with Win32 error {err}"));
        }

        let result = if out_blob.pbData.is_null() || out_blob.cbData == 0 {
            Vec::new()
        } else {
            // SAFETY: `CryptProtectData` succeeded and initialized `out_blob.pbData` with
            // `out_blob.cbData` readable bytes. We copy them before calling `LocalFree`.
            let slice =
                unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
            let copied = slice.to_vec();
            // SAFETY: `out_blob.pbData` was allocated by Windows DPAPI and must be freed once
            // with `LocalFree`.
            unsafe {
                LocalFree(out_blob.pbData.cast());
            }
            copied
        };

        Ok(result)
    }

    fn unprotect(&self, ciphertext: &[u8]) -> Result<Vec<u8>, String> {
        let mut in_buf = ciphertext.to_vec();
        let mut entropy_buf = DPAPI_ENTROPY.to_vec();
        let in_blob = CRYPT_INTEGER_BLOB {
            cbData: u32::try_from(in_buf.len())
                .map_err(|_| "ciphertext exceeds u32::MAX".to_string())?,
            pbData: in_buf.as_mut_ptr(),
        };
        let entropy_blob = CRYPT_INTEGER_BLOB {
            cbData: entropy_buf.len() as u32,
            pbData: entropy_buf.as_mut_ptr(),
        };
        let mut out_blob = CRYPT_INTEGER_BLOB {
            cbData: 0,
            pbData: ptr::null_mut(),
        };

        // SAFETY: `in_blob` and `entropy_blob` point to valid initialized buffers that
        // outlive the synchronous `CryptUnprotectData` call.
        let ok = unsafe {
            CryptUnprotectData(
                &in_blob,
                ptr::null_mut(),
                &entropy_blob,
                ptr::null_mut(),
                ptr::null_mut(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out_blob,
            )
        };
        if ok == 0 {
            // SAFETY: `GetLastError` reads the calling thread's Win32 error slot.
            let err = unsafe { GetLastError() };
            return Err(format!("CryptUnprotectData failed with Win32 error {err}"));
        }

        let result = if out_blob.pbData.is_null() || out_blob.cbData == 0 {
            Vec::new()
        } else {
            // SAFETY: `CryptUnprotectData` succeeded and allocated `out_blob.cbData` bytes.
            let slice =
                unsafe { std::slice::from_raw_parts(out_blob.pbData, out_blob.cbData as usize) };
            let copied = slice.to_vec();
            // SAFETY: `out_blob.pbData` was allocated by Windows DPAPI and must be freed once
            // with `LocalFree`.
            unsafe {
                LocalFree(out_blob.pbData.cast());
            }
            copied
        };

        Ok(result)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpapi_roundtrip_encrypts_and_decrypts() {
        let protector = DpapiSecretProtector;
        let plain = b"{\"directorySecret\":\"abc\",\"guestPassword\":\"XYZ12345\"}";
        let encrypted = protector.protect(plain).unwrap();
        assert_ne!(encrypted.as_slice(), plain);
        let decrypted = protector.unprotect(&encrypted).unwrap();
        assert_eq!(decrypted.as_slice(), plain);
    }
}
