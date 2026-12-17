use chacha20poly1305::{ChaCha20Poly1305, Nonce};
use chacha20poly1305::aead::{Aead, AeadCore, KeyInit, OsRng};
use x25519_dalek::{PublicKey, StaticSecret};

pub struct CryptoKeys {
    secret: StaticSecret,
    pub public: PublicKey,
}

impl CryptoKeys {
    pub fn new() -> Self {
        let secret = StaticSecret::random_from_rng(OsRng);
        let public = PublicKey::from(&secret);
        Self {
            secret,
            public,
        }
    }

    pub fn public_bytes(&self) -> [u8; 32] {
        self.public.to_bytes()
    }

    pub fn derive_shared_key(&self, peer_public_bytes: [u8; 32]) -> [u8; 32] {
        let peer_public = PublicKey::from(peer_public_bytes);
        self.secret.diffie_hellman(&peer_public).to_bytes()
    }

    pub fn load_or_create(path: &std::path::Path) -> Self {
        if let Ok(bytes) = std::fs::read(path) {
            if bytes.len() == 32 {
                let mut arr = [0u8; 32];
                arr.copy_from_slice(&bytes);
                let secret = StaticSecret::from(arr);
                let public = PublicKey::from(&secret);
                return Self{secret, public};
            }
        }
        let keys = Self::new();
        let _ = std::fs::write(path, keys.secret.to_bytes());
        keys
    }
}

pub fn encrypt(text: &str, shared_key: &[u8; 32]) -> Result<Vec<u8>, chacha20poly1305::Error>{
    let cipher = ChaCha20Poly1305::new(shared_key.into());
    let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
    let mut ciphertext = cipher.encrypt(&nonce, text.as_bytes())?;
    let mut result = nonce.to_vec();
    result.append(&mut ciphertext);
    Ok(result)
}

pub fn decrypt(data: &[u8], shared_key: &[u8; 32]) -> Result<String, chacha20poly1305::Error> {
    if data.len() >= 12 {
        let (nonce_bytes, ciphertext) = data.split_at(12);
        let nonce = Nonce::from_slice(nonce_bytes);
        let cipher = ChaCha20Poly1305::new(shared_key.into());
        let bytes = cipher.decrypt(nonce, ciphertext)?;
        String::from_utf8(bytes).map_err(|_| chacha20poly1305::Error)
    } else {
        Err(chacha20poly1305::Error)
    }
}

pub fn encrypt_bytes(data: &[u8], shared_key: &[u8; 32]) -> Result<Vec<u8>, chacha20poly1305::Error> {
    let cipher = ChaCha20Poly1305::new(shared_key.into());
    let nonce = ChaCha20Poly1305::generate_nonce(&mut OsRng);
    let mut ciphertext = cipher.encrypt(&nonce, data)?;
    let mut result = nonce.to_vec();
    result.append(&mut ciphertext);
    Ok(result)
}

pub fn decrypt_bytes(data: &[u8], shared_key: &[u8; 32]) -> Result<Vec<u8>, chacha20poly1305::Error> {
    if data.len() >= 12 {
        let (nonce_bytes, ciphertext) = data.split_at(12);
        let nonce = Nonce::from_slice(nonce_bytes);
        let cipher = ChaCha20Poly1305::new(shared_key.into());
        cipher.decrypt(nonce, ciphertext)
    } else {
        Err(chacha20poly1305::Error)
    }
}

#[cfg(test)] 
mod tests {
    use super::*;
    #[test]
    fn test_e2e_encryption() {
        let alice = CryptoKeys::new();
        let bob = CryptoKeys::new();
        let alice_shared = alice.derive_shared_key(bob.public_bytes());
        let bob_shared = bob.derive_shared_key(alice.public_bytes());
        assert_eq!(alice_shared, bob_shared);
        let encrypted = encrypt("secret encrypted hi", &alice_shared).unwrap();
        let decrypted = decrypt(&encrypted, &bob_shared).unwrap();
        assert_eq!("secret encrypted hi", &decrypted);
    }
}