//! The signing key of this installation (docs/conception/07-securite.md, "Identité du
//! serveur").
//!
//! The server id is public: any machine could answer with it. The key proves the server
//! is the one the phone was paired with: the phone sends a random challenge, the server
//! signs it with its private key, and the phone checks the signature with the public key
//! it kept at pairing, before it sends its token. Ed25519, kept encrypted with the other
//! secrets.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use ring::{
    rand::SystemRandom,
    signature::{Ed25519KeyPair, KeyPair},
};
use thiserror::Error;

use crate::settings::{SettingsError, SettingsStore};

const SECRET_NAME: &str = "server_signing_key";
/// Signed before the server id and the challenge: a signature made for something else
/// is never a proof.
pub const PROOF_CONTEXT: &str = "askarr server proof v1";
/// A challenge is base64url, between these lengths.
const CHALLENGE_CHARS: std::ops::RangeInclusive<usize> = 16..=128;

#[derive(Debug, Error)]
pub enum ServerKeyError {
    #[error("the signing key could not be made")]
    Generate,
    #[error("the stored signing key cannot be read")]
    Unreadable,
    #[error(transparent)]
    Settings(#[from] SettingsError),
}

pub struct ServerKey {
    pair: Ed25519KeyPair,
    public: String,
}

impl std::fmt::Debug for ServerKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ServerKey")
            .field("public", &self.public)
            .finish_non_exhaustive()
    }
}

/// The text signed for a challenge.
pub fn proof_message(server_id: &str, challenge: &str) -> String {
    format!("{PROOF_CONTEXT}\n{server_id}\n{challenge}")
}

/// Whether a challenge sent by a phone has the expected shape.
pub fn is_challenge(challenge: &str) -> bool {
    CHALLENGE_CHARS.contains(&challenge.len())
        && challenge
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

impl ServerKey {
    /// The key of this installation, made at the first start.
    pub async fn load_or_create(settings: &SettingsStore) -> Result<Self, ServerKeyError> {
        let stored = match settings.secret(SECRET_NAME).await? {
            Some(stored) => stored,
            None => {
                let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new())
                    .map_err(|_| ServerKeyError::Generate)?;
                let encoded = URL_SAFE_NO_PAD.encode(pkcs8.as_ref());
                settings.set_secret(SECRET_NAME, &encoded).await?;
                encoded
            }
        };
        let pkcs8 = URL_SAFE_NO_PAD
            .decode(stored)
            .map_err(|_| ServerKeyError::Unreadable)?;
        let pair = Ed25519KeyPair::from_pkcs8(&pkcs8).map_err(|_| ServerKeyError::Unreadable)?;
        let public = URL_SAFE_NO_PAD.encode(pair.public_key().as_ref());
        Ok(Self { pair, public })
    }

    /// The public key, base64url without padding: 32 bytes.
    pub fn public_key(&self) -> &str {
        &self.public
    }

    /// The signature of a challenge, base64url without padding: 64 bytes.
    pub fn prove(&self, server_id: &str, challenge: &str) -> String {
        URL_SAFE_NO_PAD.encode(
            self.pair
                .sign(proof_message(server_id, challenge).as_bytes())
                .as_ref(),
        )
    }
}

#[cfg(test)]
mod tests {
    use ring::signature::{ED25519, UnparsedPublicKey};

    use super::*;

    #[test]
    fn a_proof_checks_with_the_public_key_only_for_its_challenge() {
        let pkcs8 = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).unwrap();
        let pair = Ed25519KeyPair::from_pkcs8(pkcs8.as_ref()).unwrap();
        let key = ServerKey {
            public: URL_SAFE_NO_PAD.encode(pair.public_key().as_ref()),
            pair,
        };
        let proof = URL_SAFE_NO_PAD
            .decode(key.prove("server-1", "abcdefghijklmnop"))
            .unwrap();
        let public = UnparsedPublicKey::new(&ED25519, URL_SAFE_NO_PAD.decode(key.public_key()).unwrap());
        assert!(
            public
                .verify(proof_message("server-1", "abcdefghijklmnop").as_bytes(), &proof)
                .is_ok()
        );
        assert!(
            public
                .verify(proof_message("server-1", "another-challenge").as_bytes(), &proof)
                .is_err()
        );
        assert!(
            public
                .verify(proof_message("server-2", "abcdefghijklmnop").as_bytes(), &proof)
                .is_err()
        );
    }

    #[test]
    fn only_a_base64url_challenge_of_a_sane_length_is_taken() {
        assert!(is_challenge("abcdefghijklmnop"));
        assert!(is_challenge(&"A-_9".repeat(8)));
        assert!(!is_challenge("short"));
        assert!(!is_challenge(&"a".repeat(129)));
        assert!(!is_challenge("abcdefghijklmnop\n"));
    }
}
