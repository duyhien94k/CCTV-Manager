//! Secret storage helpers.
//!
//! - PINs are stored as salted, iterated SHA-256 hashes (`pin$v1$...`) and
//!   verified in the backend; the frontend never receives a stored PIN.
//! - Camera/NVR passwords, RTSP URLs and kv config values are encrypted at
//!   rest with ChaCha20-Poly1305 (`enc:v1:...`). The 32-byte master key
//!   lives in the OS credential store (Windows Credential Manager / macOS
//!   Keychain / Linux Secret Service) via the `keyring` crate. When no OS
//!   store is available (headless Linux, CI), the key falls back to a
//!   permission-restricted file in the app data directory, so a leaked
//!   database file alone still does not reveal the secrets.

use base64::{engine::general_purpose::STANDARD as B64, Engine};
use chacha20poly1305::{
    aead::{Aead, KeyInit},
    ChaCha20Poly1305, Nonce,
};
use sha2::{Digest, Sha256};
use std::path::Path;

const PIN_PREFIX: &str = "pin$v1$";
const ENC_PREFIX: &str = "enc:v1:";
const PIN_ROUNDS: u32 = 100_000;
const KEYRING_SERVICE: &str = "vn.local.cctv-super-tauri";
const KEYRING_USER: &str = "master-key-v1";

fn random_bytes<const N: usize>() -> [u8; N] {
    let mut out = [0u8; N];
    let mut filled = 0;
    while filled < N {
        let id = uuid::Uuid::new_v4();
        let bytes = id.as_bytes();
        let take = (N - filled).min(bytes.len());
        out[filled..filled + take].copy_from_slice(&bytes[..take]);
        filled += take;
    }
    out
}

/// True when `value` is already a stored PIN hash.
pub fn is_pin_hash(value: &str) -> bool {
    value.starts_with(PIN_PREFIX)
}

/// Hash a plaintext PIN for storage. Empty stays empty (no PIN set).
pub fn hash_pin(pin: &str) -> String {
    let pin = pin.trim();
    if pin.is_empty() || is_pin_hash(pin) {
        return pin.to_string();
    }
    let salt = random_bytes::<16>();
    let digest = pin_digest(&salt, pin);
    format!("{PIN_PREFIX}{}${}", hex::encode(salt), hex::encode(digest))
}

fn pin_digest(salt: &[u8], pin: &str) -> [u8; 32] {
    let mut state = Sha256::new();
    state.update(salt);
    state.update(pin.as_bytes());
    let mut digest: [u8; 32] = state.finalize().into();
    for _ in 1..PIN_ROUNDS {
        let mut h = Sha256::new();
        h.update(digest);
        h.update(salt);
        digest = h.finalize().into();
    }
    digest
}

/// Verify a candidate PIN against a stored hash. Legacy plaintext values
/// (pre-migration) still verify so existing installs keep working; they
/// are re-hashed the next time the owning config is saved.
pub fn verify_pin(candidate: &str, stored: &str) -> bool {
    let stored = stored.trim();
    if stored.is_empty() {
        return false;
    }
    if let Some(rest) = stored.strip_prefix(PIN_PREFIX) {
        let mut parts = rest.split('$');
        let (Some(salt_hex), Some(hash_hex)) = (parts.next(), parts.next()) else {
            return false;
        };
        let (Ok(salt), Ok(expected)) = (hex::decode(salt_hex), hex::decode(hash_hex)) else {
            return false;
        };
        let actual = pin_digest(&salt, candidate.trim());
        if actual.len() != expected.len() {
            return false;
        }
        let mut diff = 0u8;
        for (a, b) in actual.iter().zip(expected.iter()) {
            diff |= a ^ b;
        }
        diff == 0
    } else {
        candidate.trim() == stored
    }
}

/// At-rest encryption for database fields, keyed by the OS credential
/// store (with a restricted key-file fallback).
#[derive(Clone)]
pub struct SecretBox {
    cipher: ChaCha20Poly1305,
}

impl SecretBox {
    /// Load the master key from the OS credential store, creating and
    /// storing one on first run. Falls back to `.secret_key` in the app
    /// data directory when the OS store is unavailable.
    pub fn load(app_data_dir: &Path) -> Self {
        let key_file_exists = key_file_path(app_data_dir).exists();
        let key = if let Some(k) = load_key_from_keyring() {
            k
        } else if let Some(k) = load_key_from_file(app_data_dir) {
            k
        } else if key_file_exists {
            // Key file exists but could not be parsed; do not silently rotate
            // to a new key and destroy access to existing encrypted rows.
            eprintln!("[secrets] WARN: .secret_key tồn tại nhưng không đọc được hợp lệ.");
            random_bytes::<32>()
        } else {
            let key = random_bytes::<32>();
            // Always persist a restricted local backup key ONLY when the OS
            // keyring store fails, so a temporary keyring hiccup later won't
            // cause accidental key rotation.
            if store_key_in_keyring(&key).is_err() {
                let _ = store_key_in_file(app_data_dir, &key);
            }
            key
        };
        Self {
            cipher: ChaCha20Poly1305::new((&key).into()),
        }
    }

    /// Test/ephemeral box with a random key.
    #[cfg(test)]
    pub fn ephemeral() -> Self {
        Self {
            cipher: ChaCha20Poly1305::new((&random_bytes::<32>()).into()),
        }
    }

    pub fn encrypt(&self, plaintext: &str) -> String {
        if plaintext.is_empty() || plaintext.starts_with(ENC_PREFIX) {
            return plaintext.to_string();
        }
        let nonce_bytes = random_bytes::<12>();
        let nonce = Nonce::from_slice(&nonce_bytes);
        match self.cipher.encrypt(nonce, plaintext.as_bytes()) {
            Ok(ciphertext) => {
                let mut blob = nonce_bytes.to_vec();
                blob.extend_from_slice(&ciphertext);
                format!("{ENC_PREFIX}{}", B64.encode(blob))
            }
            Err(e) => {
                eprintln!("[secrets] ERROR: Mã hoá secret thất bại: {e}");
                plaintext.to_string()
            }
        }
    }

    /// Decrypt an `enc:v1:` value. Legacy plaintext passes through
    /// unchanged so existing databases migrate on next write. On decrypt
    /// failure (wrong key / corrupted data), logs a warning and returns empty
    /// string instead of exposing raw ciphertext as a credential.
    pub fn decrypt(&self, stored: &str) -> String {
        let Some(encoded) = stored.strip_prefix(ENC_PREFIX) else {
            return stored.to_string();
        };
        let Ok(blob) = B64.decode(encoded) else {
            eprintln!("[secrets] WARN: Giá trị mã hoá base64 không hợp lệ.");
            return String::new();
        };
        if blob.len() <= 12 {
            eprintln!("[secrets] WARN: Giá trị mã hoá bị cắt cụt.");
            return String::new();
        }
        let (nonce_bytes, ciphertext) = blob.split_at(12);
        match self
            .cipher
            .decrypt(Nonce::from_slice(nonce_bytes), ciphertext)
        {
            Ok(plain) => String::from_utf8(plain).unwrap_or_default(),
            Err(_) => {
                eprintln!("[secrets] WARN: Giải mã secret thất bại (sai khoá hoặc dữ liệu hỏng).");
                String::new()
            }
        }
    }

    pub fn is_encrypted(value: &str) -> bool {
        value.starts_with(ENC_PREFIX)
    }
}

fn load_key_from_keyring() -> Option<[u8; 32]> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).ok()?;
    let encoded = entry.get_password().ok()?;
    let bytes = B64.decode(encoded.trim()).ok()?;
    bytes.try_into().ok()
}

fn store_key_in_keyring(key: &[u8; 32]) -> Result<(), String> {
    let entry = keyring::Entry::new(KEYRING_SERVICE, KEYRING_USER).map_err(|e| e.to_string())?;
    entry
        .set_password(&B64.encode(key))
        .map_err(|e| e.to_string())
}

fn key_file_path(app_data_dir: &Path) -> std::path::PathBuf {
    app_data_dir.join(".secret_key")
}

fn load_key_from_file(app_data_dir: &Path) -> Option<[u8; 32]> {
    let encoded = std::fs::read_to_string(key_file_path(app_data_dir)).ok()?;
    let bytes = B64.decode(encoded.trim()).ok()?;
    bytes.try_into().ok()
}

fn store_key_in_file(app_data_dir: &Path, key: &[u8; 32]) -> Result<(), String> {
    std::fs::create_dir_all(app_data_dir).map_err(|e| e.to_string())?;
    let path = key_file_path(app_data_dir);
    std::fs::write(&path, B64.encode(key)).map_err(|e| e.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let _ = std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pin_hash_roundtrip_and_legacy_plaintext() {
        let stored = hash_pin("2468");
        assert!(is_pin_hash(&stored));
        assert!(!stored.contains("2468"));
        assert!(verify_pin("2468", &stored));
        assert!(!verify_pin("2469", &stored));
        assert!(!verify_pin("", &stored));
        // Legacy plaintext still verifies until re-saved.
        assert!(verify_pin("1357", "1357"));
        assert!(!verify_pin("1357", ""));
        assert_eq!(hash_pin(""), "");
        assert_eq!(hash_pin(&stored), stored);
    }

    #[test]
    fn secret_box_roundtrip_and_legacy_plaintext() {
        let box_ = SecretBox::ephemeral();
        let enc = box_.encrypt("rtsp://admin:p@ss@192.168.1.10/stream");
        assert!(SecretBox::is_encrypted(&enc));
        assert!(!enc.contains("p@ss"));
        assert_eq!(
            box_.decrypt(&enc),
            "rtsp://admin:p@ss@192.168.1.10/stream"
        );
        assert_eq!(box_.decrypt("legacy-plain"), "legacy-plain");
        assert_eq!(box_.encrypt(""), "");
        assert_eq!(box_.encrypt(&enc), enc);
    }
}
