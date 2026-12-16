//! Win32 CNG AES-256-GCM Encryption & Atomic Encrypted WAL Persistence

use rand::RngCore;
use serde::de::DeserializeOwned;
use serde::Serialize;
use std::path::{Path, PathBuf};

/// Authenticated AES-256-GCM cipher backed by Windows Cryptography API: Next Generation (`bcrypt`).
pub struct Aes256GcmCipher;

impl Aes256GcmCipher {
    pub const NONCE_LEN: usize = 12;
    pub const TAG_LEN: usize = 16;

    /// Encrypts `plaintext` with a 256-bit `key` using AES-256-GCM.
    /// Output layout: `[12-byte random nonce][16-byte GMAC auth tag][ciphertext bytes]`.
    #[cfg(windows)]
    pub fn encrypt(key: &[u8; 32], plaintext: &[u8]) -> anyhow::Result<Vec<u8>> {
        use windows::Win32::Security::Cryptography::{
            BCryptCloseAlgorithmProvider, BCryptDestroyKey, BCryptEncrypt,
            BCryptGenerateSymmetricKey, BCryptOpenAlgorithmProvider, BCryptSetProperty,
            BCRYPT_AES_ALGORITHM, BCRYPT_ALG_HANDLE, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO,
            BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION, BCRYPT_CHAINING_MODE,
            BCRYPT_CHAIN_MODE_GCM, BCRYPT_FLAGS, BCRYPT_KEY_HANDLE,
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS,
        };

        let mut nonce = [0u8; Self::NONCE_LEN];
        rand::thread_rng().fill_bytes(&mut nonce);
        let mut tag = [0u8; Self::TAG_LEN];

        unsafe {
            let mut h_alg = BCRYPT_ALG_HANDLE::default();
            let status = BCryptOpenAlgorithmProvider(
                &mut h_alg,
                BCRYPT_AES_ALGORITHM,
                None,
                BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
            );
            if status.is_err() {
                anyhow::bail!("BCryptOpenAlgorithmProvider failed: {:?}", status);
            }

            let chain_mode_bytes: Vec<u8> = BCRYPT_CHAIN_MODE_GCM
                .as_wide()
                .iter()
                .chain(std::iter::once(&0u16))
                .flat_map(|u| u.to_le_bytes())
                .collect();

            let set_res = BCryptSetProperty(h_alg.into(), BCRYPT_CHAINING_MODE, &chain_mode_bytes, 0);
            if set_res.is_err() {
                let _ = BCryptCloseAlgorithmProvider(h_alg, 0);
                anyhow::bail!("BCryptSetProperty(BCRYPT_CHAIN_MODE_GCM) failed: {:?}", set_res);
            }

            let mut h_key = BCRYPT_KEY_HANDLE::default();
            let key_res = BCryptGenerateSymmetricKey(h_alg, &mut h_key, None, key, 0);
            if key_res.is_err() {
                let _ = BCryptCloseAlgorithmProvider(h_alg, 0);
                anyhow::bail!("BCryptGenerateSymmetricKey failed: {:?}", key_res);
            }

            let mut auth_info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
                cbSize: std::mem::size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
                dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
                pbNonce: nonce.as_mut_ptr(),
                cbNonce: nonce.len() as u32,
                pbTag: tag.as_mut_ptr(),
                cbTag: tag.len() as u32,
                ..Default::default()
            };

            let mut ciphertext = vec![0u8; plaintext.len()];
            let mut cb_result: u32 = 0;

            let enc_res = BCryptEncrypt(
                h_key,
                Some(plaintext),
                Some(&mut auth_info as *mut _ as *const _),
                None,
                Some(&mut ciphertext),
                &mut cb_result,
                BCRYPT_FLAGS(0),
            );

            let _ = BCryptDestroyKey(h_key);
            let _ = BCryptCloseAlgorithmProvider(h_alg, 0);

            if enc_res.is_err() {
                anyhow::bail!("BCryptEncrypt(AES-256-GCM) failed: {:?}", enc_res);
            }
            ciphertext.truncate(cb_result as usize);

            let mut out = Vec::with_capacity(Self::NONCE_LEN + Self::TAG_LEN + ciphertext.len());
            out.extend_from_slice(&nonce);
            out.extend_from_slice(&tag);
            out.extend_from_slice(&ciphertext);
            Ok(out)
        }
    }

    /// Decrypts and authenticates an AES-256-GCM payload created by `encrypt`.
    #[cfg(windows)]
    pub fn decrypt(key: &[u8; 32], blob: &[u8]) -> anyhow::Result<Vec<u8>> {
        use windows::Win32::Security::Cryptography::{
            BCryptCloseAlgorithmProvider, BCryptDecrypt, BCryptDestroyKey,
            BCryptGenerateSymmetricKey, BCryptOpenAlgorithmProvider, BCryptSetProperty,
            BCRYPT_AES_ALGORITHM, BCRYPT_ALG_HANDLE, BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO,
            BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION, BCRYPT_CHAINING_MODE,
            BCRYPT_CHAIN_MODE_GCM, BCRYPT_FLAGS, BCRYPT_KEY_HANDLE,
            BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS,
        };

        if blob.len() < Self::NONCE_LEN + Self::TAG_LEN {
            anyhow::bail!("Encrypted payload shorter than AES-GCM nonce+tag header");
        }

        let mut nonce = [0u8; Self::NONCE_LEN];
        nonce.copy_from_slice(&blob[..Self::NONCE_LEN]);
        let mut tag = [0u8; Self::TAG_LEN];
        tag.copy_from_slice(&blob[Self::NONCE_LEN..Self::NONCE_LEN + Self::TAG_LEN]);
        let ciphertext = &blob[Self::NONCE_LEN + Self::TAG_LEN..];

        unsafe {
            let mut h_alg = BCRYPT_ALG_HANDLE::default();
            let status = BCryptOpenAlgorithmProvider(
                &mut h_alg,
                BCRYPT_AES_ALGORITHM,
                None,
                BCRYPT_OPEN_ALGORITHM_PROVIDER_FLAGS(0),
            );
            if status.is_err() {
                anyhow::bail!("BCryptOpenAlgorithmProvider failed: {:?}", status);
            }

            let chain_mode_bytes: Vec<u8> = BCRYPT_CHAIN_MODE_GCM
                .as_wide()
                .iter()
                .chain(std::iter::once(&0u16))
                .flat_map(|u| u.to_le_bytes())
                .collect();

            let set_res = BCryptSetProperty(h_alg.into(), BCRYPT_CHAINING_MODE, &chain_mode_bytes, 0);
            if set_res.is_err() {
                let _ = BCryptCloseAlgorithmProvider(h_alg, 0);
                anyhow::bail!("BCryptSetProperty(BCRYPT_CHAIN_MODE_GCM) failed: {:?}", set_res);
            }

            let mut h_key = BCRYPT_KEY_HANDLE::default();
            let key_res = BCryptGenerateSymmetricKey(h_alg, &mut h_key, None, key, 0);
            if key_res.is_err() {
                let _ = BCryptCloseAlgorithmProvider(h_alg, 0);
                anyhow::bail!("BCryptGenerateSymmetricKey failed: {:?}", key_res);
            }

            let mut auth_info = BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO {
                cbSize: std::mem::size_of::<BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO>() as u32,
                dwInfoVersion: BCRYPT_AUTHENTICATED_CIPHER_MODE_INFO_VERSION,
                pbNonce: nonce.as_mut_ptr(),
                cbNonce: nonce.len() as u32,
                pbTag: tag.as_mut_ptr(),
                cbTag: tag.len() as u32,
                ..Default::default()
            };

            let mut plaintext = vec![0u8; ciphertext.len()];
            let mut cb_result: u32 = 0;

            let dec_res = BCryptDecrypt(
                h_key,
                Some(ciphertext),
                Some(&mut auth_info as *mut _ as *const _),
                None,
                Some(&mut plaintext),
                &mut cb_result,
                BCRYPT_FLAGS(0),
            );

            let _ = BCryptDestroyKey(h_key);
            let _ = BCryptCloseAlgorithmProvider(h_alg, 0);

            if dec_res.is_err() {
                anyhow::bail!(
                    "BCryptDecrypt(AES-256-GCM) authentication failed or corrupted data: {:?}",
                    dec_res
                );
            }

            plaintext.truncate(cb_result as usize);
            Ok(plaintext)
        }
    }

    #[cfg(not(windows))]
    pub fn encrypt(_key: &[u8; 32], _plaintext: &[u8]) -> anyhow::Result<Vec<u8>> {
        anyhow::bail!("Win32 CNG AES-256-GCM encryption is only supported on Windows")
    }

    #[cfg(not(windows))]
    pub fn decrypt(_key: &[u8; 32], _blob: &[u8]) -> anyhow::Result<Vec<u8>> {
        anyhow::bail!("Win32 CNG AES-256-GCM decryption is only supported on Windows")
    }
}

/// Encrypted atomic disk Write-Ahead Log (WAL) store for `CloudSyncManager`.
#[derive(Debug, Clone)]
pub struct EncryptedWalStore {
    path: PathBuf,
    key: [u8; 32],
}

impl EncryptedWalStore {
    pub fn new(path: PathBuf, key: [u8; 32]) -> Self {
        Self { path, key }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Serializes `data`, encrypts it with AES-256-GCM, and atomically writes it via `.tmp` + rename.
    pub fn save_snapshot<T: Serialize>(&self, data: &T) -> anyhow::Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let json_bytes = serde_json::to_vec(data)?;
        let encrypted = Aes256GcmCipher::encrypt(&self.key, &json_bytes)?;

        let tmp_path = self.path.with_extension("wal.tmp");
        std::fs::write(&tmp_path, &encrypted)?;
        std::fs::rename(&tmp_path, &self.path)?;
        Ok(())
    }

    /// Reads, decrypts, and deserializes an encrypted WAL snapshot if the file exists.
    pub fn load_snapshot<T: DeserializeOwned>(&self) -> anyhow::Result<Option<T>> {
        if !self.path.exists() {
            return Ok(None);
        }
        let encrypted = std::fs::read(&self.path)?;
        let plaintext = Aes256GcmCipher::decrypt(&self.key, &encrypted)?;
        let decoded: T = serde_json::from_slice(&plaintext)?;
        Ok(Some(decoded))
    }
}
