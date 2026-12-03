//! Master key and authenticated encryption of stored secrets.
//!
//! Each secret is encrypted with AES-256-GCM under a random nonce. The secret's name is
//! the associated data, so a ciphertext copied under another name fails to decrypt.
//! The master key never goes into the database (docs/conception/04-donnees.md, section 4).

use std::{
    fs,
    io::{self, Write},
    path::Path,
};

use aes_gcm::{
    Aes256Gcm, Nonce,
    aead::{Aead, KeyInit, Payload},
};
use base64::{Engine, engine::general_purpose::STANDARD};
use thiserror::Error;

pub const KEY_FILE: &str = "secret.key";
const KEY_LEN: usize = 32;
const NONCE_LEN: usize = 12;

#[derive(Debug, Error)]
pub enum CryptoError {
    #[error("master key: {0}")]
    BadKey(String),
    #[error("could not read or write the master key file: {0}")]
    Io(#[from] io::Error),
    #[error("secret {0:?} could not be decrypted (wrong master key or tampered data)")]
    Decrypt(String),
    #[error("secret {0:?} could not be encrypted")]
    Encrypt(String),
}

pub struct EncryptedSecret {
    pub nonce: Vec<u8>,
    pub ciphertext: Vec<u8>,
}

#[derive(Clone)]
pub struct MasterKey {
    cipher: Aes256Gcm,
}

impl std::fmt::Debug for MasterKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("MasterKey(<hidden>)")
    }
}

impl MasterKey {
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, CryptoError> {
        if bytes.len() != KEY_LEN {
            return Err(CryptoError::BadKey(format!(
                "expected {KEY_LEN} bytes, got {}",
                bytes.len()
            )));
        }
        let cipher = Aes256Gcm::new_from_slice(bytes).map_err(|e| CryptoError::BadKey(e.to_string()))?;
        Ok(Self { cipher })
    }

    pub fn from_base64(encoded: &str) -> Result<Self, CryptoError> {
        let bytes = STANDARD
            .decode(encoded.trim())
            .map_err(|e| CryptoError::BadKey(format!("ASKARR_SECRET_KEY is not base64: {e}")))?;
        Self::from_bytes(&bytes)
    }

    /// A fresh random key, for tests and first start.
    pub fn generate() -> (Self, [u8; KEY_LEN]) {
        let mut bytes = [0u8; KEY_LEN];
        rand::fill(&mut bytes);
        // A 32-byte slice is always a valid AES-256 key.
        let key = Self::from_bytes(&bytes).unwrap_or_else(|_| unreachable!("32-byte key"));
        (key, bytes)
    }

    /// Uses `env_key` when given, otherwise reads `<data_dir>/secret.key`, creating it
    /// with mode 0600 on first start.
    pub fn load_or_create(env_key: Option<&str>, data_dir: &Path) -> Result<Self, CryptoError> {
        if let Some(encoded) = env_key {
            return Self::from_base64(encoded);
        }
        let path = data_dir.join(KEY_FILE);
        match fs::read(&path) {
            Ok(bytes) => Self::from_bytes(&bytes),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {
                fs::create_dir_all(data_dir)?;
                let (key, bytes) = Self::generate();
                write_private(&path, &bytes)?;
                tracing::info!(path = %path.display(), "created a new master key");
                Ok(key)
            }
            Err(e) => Err(e.into()),
        }
    }

    pub fn encrypt(&self, name: &str, plaintext: &[u8]) -> Result<EncryptedSecret, CryptoError> {
        let mut nonce_bytes = [0u8; NONCE_LEN];
        rand::fill(&mut nonce_bytes);
        let nonce = Nonce::from(nonce_bytes);
        let ciphertext = self
            .cipher
            .encrypt(
                &nonce,
                Payload {
                    msg: plaintext,
                    aad: name.as_bytes(),
                },
            )
            .map_err(|_| CryptoError::Encrypt(name.to_owned()))?;
        Ok(EncryptedSecret {
            nonce: nonce_bytes.to_vec(),
            ciphertext,
        })
    }

    pub fn decrypt(&self, name: &str, nonce: &[u8], ciphertext: &[u8]) -> Result<Vec<u8>, CryptoError> {
        let nonce: [u8; NONCE_LEN] = nonce
            .try_into()
            .map_err(|_| CryptoError::Decrypt(name.to_owned()))?;
        self.cipher
            .decrypt(
                &Nonce::from(nonce),
                Payload {
                    msg: ciphertext,
                    aad: name.as_bytes(),
                },
            )
            .map_err(|_| CryptoError::Decrypt(name.to_owned()))
    }
}

#[cfg(unix)]
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    use std::os::unix::fs::OpenOptionsExt;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(not(unix))]
fn write_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip() {
        let (key, _) = MasterKey::generate();
        let enc = key.encrypt("radarr.api_key", b"abc123").unwrap();
        assert_ne!(enc.ciphertext, b"abc123");
        let dec = key
            .decrypt("radarr.api_key", &enc.nonce, &enc.ciphertext)
            .unwrap();
        assert_eq!(dec, b"abc123");
    }

    #[test]
    fn ciphertext_is_bound_to_its_name() {
        let (key, _) = MasterKey::generate();
        let enc = key.encrypt("radarr.api_key", b"abc123").unwrap();
        assert!(
            key.decrypt("sonarr.api_key", &enc.nonce, &enc.ciphertext)
                .is_err()
        );
    }

    #[test]
    fn wrong_key_fails() {
        let (a, _) = MasterKey::generate();
        let (b, _) = MasterKey::generate();
        let enc = a.encrypt("x", b"v").unwrap();
        assert!(b.decrypt("x", &enc.nonce, &enc.ciphertext).is_err());
    }

    #[test]
    fn nonces_are_unique() {
        let (key, _) = MasterKey::generate();
        let a = key.encrypt("x", b"v").unwrap();
        let b = key.encrypt("x", b"v").unwrap();
        assert_ne!(a.nonce, b.nonce);
    }

    #[test]
    fn key_file_is_created_once_with_private_mode() {
        let dir = tempfile::tempdir().unwrap();
        let k1 = MasterKey::load_or_create(None, dir.path()).unwrap();
        let enc = k1.encrypt("x", b"v").unwrap();
        let k2 = MasterKey::load_or_create(None, dir.path()).unwrap();
        assert_eq!(k2.decrypt("x", &enc.nonce, &enc.ciphertext).unwrap(), b"v");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(dir.path().join(KEY_FILE))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn env_key_must_be_32_bytes_of_base64() {
        assert!(MasterKey::from_base64("not base64!").is_err());
        assert!(MasterKey::from_base64(&STANDARD.encode([0u8; 16])).is_err());
        assert!(MasterKey::from_base64(&STANDARD.encode([7u8; 32])).is_ok());
    }
}
