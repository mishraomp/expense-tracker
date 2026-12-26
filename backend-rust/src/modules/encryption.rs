//! AES-256-GCM for stored refresh tokens. The format is base64 of IV (16) + ciphertext + tag (16),
//! so either backend can read what the other one wrote.

use aes_gcm::{
    AesGcm, KeyInit, Nonce,
    aead::{Aead, consts::U16},
    aes::Aes256,
};
use base64::{Engine, prelude::BASE64_STANDARD};
use std::{
    collections::HashMap,
    sync::{LazyLock, Mutex, PoisonError},
};

const IV: usize = 16;
const TAG: usize = 16;

type KeyCache = HashMap<(String, &'static str), [u8; 32]>;

/// Derived keys by secret and salt. One scrypt run needs a 16 MB buffer, which the allocator can keep
/// for each worker thread, so each key is derived only once.
static KEYS: LazyLock<Mutex<KeyCache>> = LazyLock::new(Mutex::default);

fn derive_key(secret: &str, salt: &'static str) -> Result<[u8; 32], String> {
    let mut keys = KEYS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(key) = keys.get(&(secret.to_owned(), salt)) {
        return Ok(*key);
    }
    // The defaults of Node's scryptSync: N = 2^14, r = 8, p = 1.
    let params = scrypt::Params::new(14, 8, 1).map_err(|e| e.to_string())?;
    let mut key = [0u8; 32];
    scrypt::scrypt(secret.as_bytes(), salt.as_bytes(), &params, &mut key).map_err(|e| e.to_string())?;
    keys.insert((secret.to_owned(), salt), key);
    Ok(key)
}

fn cipher(secret: Option<&str>) -> Result<AesGcm<Aes256, U16>, String> {
    let (secret, salt) = match secret {
        Some(s) => (s, "expense-tracker-salt"),
        None => {
            tracing::warn!("ENCRYPTION_KEY not set. Using default key for development. DO NOT USE IN PRODUCTION!");
            ("default-dev-key-change-me", "salt")
        }
    };
    let key = derive_key(secret, salt)?;
    AesGcm::new_from_slice(&key).map_err(|e| e.to_string())
}

pub fn encrypt(secret: Option<&str>, text: &str) -> Result<String, String> {
    if text.is_empty() {
        return Err("Cannot encrypt empty plaintext".into());
    }
    let iv: [u8; IV] = rand::random();
    let sealed = cipher(secret)?.encrypt(&Nonce::<U16>::from(iv), text.as_bytes()).map_err(|e| e.to_string())?;
    Ok(BASE64_STANDARD.encode([iv.as_slice(), &sealed].concat()))
}

pub fn decrypt(secret: Option<&str>, text: &str) -> Result<String, String> {
    if text.is_empty() {
        return Err("Cannot decrypt empty ciphertext".into());
    }
    let data = BASE64_STANDARD.decode(text).map_err(|e| e.to_string())?;
    let (iv, sealed) = data.split_first_chunk::<IV>().filter(|(_, s)| s.len() >= TAG).ok_or("ciphertext too short")?;
    let plain = cipher(secret)?
        .decrypt(&Nonce::<U16>::from(*iv), sealed)
        .map_err(|_| "Unsupported state or unable to authenticate data".to_owned())?;
    String::from_utf8(plain).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_derived_once_per_secret_and_salt() {
        let a = derive_key("cache-test", "salt").unwrap();
        assert_eq!(KEYS.lock().unwrap().get(&("cache-test".to_owned(), "salt")), Some(&a));
        assert_eq!(derive_key("cache-test", "salt").unwrap(), a);
        assert_ne!(derive_key("cache-test", "expense-tracker-salt").unwrap(), a);
        assert_ne!(derive_key("cache-test-2", "salt").unwrap(), a);
    }

    #[test]
    fn round_trip() {
        let a = encrypt(Some("k"), "refresh-token").unwrap();
        assert_ne!(a, encrypt(Some("k"), "refresh-token").unwrap());
        assert_eq!(decrypt(Some("k"), &a).unwrap(), "refresh-token");
        assert!(decrypt(Some("other"), &a).is_err());
        assert!(encrypt(None, "").is_err());
        assert!(decrypt(None, "AAAA").is_err());
    }

    #[test]
    fn reads_what_the_typescript_backend_wrote() {
        // EncryptionUtil.encrypt('1//refresh-token') with ENCRYPTION_KEY=test-key, and without a key.
        assert_eq!(
            decrypt(Some("test-key"), "XpZifPxT5++FAugGfm3MxpMq4nVRTchWH4WGQRftAQkdtieQ75XLjpjnf8o/TLBP").unwrap(),
            "1//refresh-token"
        );
        assert_eq!(
            decrypt(None, "SmO/ZXGqDh3FCUDAyco+1GMAVGbJc4CdLaKAC6Qc9Wv8OVobPBF/EHLNd89etfNx").unwrap(),
            "1//refresh-token"
        );
    }
}
