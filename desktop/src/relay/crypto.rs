//! End-to-end encryption between this computer and a paired phone, the
//! same as the Electron app's `mobileRelayCrypto.ts` and the mobile app:
//! HKDF-SHA256 keys from the pairing secret, AES-256-GCM packets laid out
//! as nonce (12) | tag (16) | ciphertext, in unpadded base64url.

use aes_gcm::aead::{Aead, AeadCore, KeyInit, OsRng, Payload};
use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::Aes256Gcm;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use base64::Engine;
use hkdf::Hkdf;
use serde_json::Value;
use sha2::{Digest, Sha256};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Direction {
    HostToPhone,
    PhoneToHost,
}

impl Direction {
    fn label(self) -> &'static str {
        match self {
            Direction::HostToPhone => "host-to-phone",
            Direction::PhoneToHost => "phone-to-host",
        }
    }
}

/// 32 random bytes in base64url: pairing secrets and the host token.
pub fn random_secret() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    URL_SAFE_NO_PAD.encode(bytes)
}

fn derive(master: &str, host: &str, device: &str, info: &str) -> Result<[u8; 32], String> {
    let secret = URL_SAFE_NO_PAD.decode(master).map_err(|_| "invalid_master")?;
    let salt = format!("{host}:{device}");
    let hk = Hkdf::<Sha256>::new(Some(salt.as_bytes()), &secret);
    let mut out = [0u8; 32];
    hk.expand(info.as_bytes(), &mut out).map_err(|_| "hkdf")?;
    Ok(out)
}

/// What the phone shows the relay to prove the pairing.
pub fn auth(master: &str, host: &str, device: &str) -> Result<String, String> {
    Ok(URL_SAFE_NO_PAD.encode(derive(master, host, device, "superior-relay-auth-v1")?))
}

/// The relay keeps only this hash of `auth`.
pub fn auth_hash(auth: &str) -> String {
    Sha256::digest(auth.as_bytes()).iter().map(|b| format!("{b:02x}")).collect()
}

fn aad(host: &str, device: &str, direction: Direction) -> String {
    format!("superior:v1:{host}:{device}:{}", direction.label())
}

pub fn encrypt(payload: &Value, master: &str, host: &str, device: &str, direction: Direction) -> Result<String, String> {
    let key = derive(master, host, device, "superior-mobile-e2ee-v1")?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| "key")?;
    let nonce = Aes256Gcm::generate_nonce(&mut OsRng);
    let plain = serde_json::to_vec(payload).map_err(|e| e.to_string())?;
    let aad = aad(host, device, direction);
    let sealed = cipher.encrypt(&nonce, Payload { msg: &plain, aad: aad.as_bytes() }).map_err(|_| "encrypt")?;
    // aes-gcm appends the tag; the protocol puts it right after the nonce.
    let (body, tag) = sealed.split_at(sealed.len() - 16);
    let mut packet = Vec::with_capacity(12 + sealed.len());
    packet.extend_from_slice(&nonce);
    packet.extend_from_slice(tag);
    packet.extend_from_slice(body);
    Ok(URL_SAFE_NO_PAD.encode(packet))
}

pub fn decrypt(packet: &str, master: &str, host: &str, device: &str, direction: Direction) -> Result<Value, String> {
    if packet.len() < 38 || packet.len() > 180_000 {
        return Err("invalid_packet".into());
    }
    let bytes = URL_SAFE_NO_PAD.decode(packet).map_err(|_| "invalid_packet")?;
    if bytes.len() < 29 {
        return Err("invalid_packet".into());
    }
    let key = derive(master, host, device, "superior-mobile-e2ee-v1")?;
    let cipher = Aes256Gcm::new_from_slice(&key).map_err(|_| "key")?;
    let mut sealed = bytes[28..].to_vec();
    sealed.extend_from_slice(&bytes[12..28]);
    let aad = aad(host, device, direction);
    let nonce = aes_gcm::Nonce::from_slice(&bytes[..12]);
    let plain = cipher.decrypt(nonce, Payload { msg: &sealed, aad: aad.as_bytes() }).map_err(|_| "decrypt")?;
    serde_json::from_slice(&plain).map_err(|_| "invalid_packet".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const HOST: &str = "11111111-1111-4111-8111-111111111111";
    const DEVICE: &str = "22222222-2222-4222-8222-222222222222";

    #[test]
    fn round_trip_and_direction_binding() {
        let master = random_secret();
        assert_eq!(master.len(), 43);
        let value = json!({"v": 1, "type": "ok"});
        let packet = encrypt(&value, &master, HOST, DEVICE, Direction::HostToPhone).unwrap();
        assert_eq!(decrypt(&packet, &master, HOST, DEVICE, Direction::HostToPhone).unwrap(), value);
        assert!(decrypt(&packet, &master, HOST, DEVICE, Direction::PhoneToHost).is_err());
    }

    #[test]
    fn matches_node_hkdf() {
        // Node: hkdfSync('sha256', Buffer.alloc(32, 1), 'h:d', 'superior-relay-auth-v1', 32)
        let master = URL_SAFE_NO_PAD.encode([1u8; 32]);
        let a = auth(&master, "h", "d").unwrap();
        assert_eq!(a, "jCLx-XfUqDKsMy1pKj8IWC7qown4HcFuLWtv6okRj4E");
        assert_eq!(auth_hash(&a), "9c2709299c33388c1725e5bec26ea74ebee015142b67129786ebe910576a73ba");
        // A packet sealed by Node's crypto, as the phone protocol lays it out.
        let packet = "BwcHBwcHBwcHBwcHzDs9ahOV7BFVtbl9ty0_jJ9HAOR3uIMH_04LcCpx5uw4sBRjZ5eJ690J2cil";
        let value = decrypt(packet, &master, "h", "d", Direction::PhoneToHost).unwrap();
        assert_eq!(value["type"], "ping");
    }
}
