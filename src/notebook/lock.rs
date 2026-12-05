use super::LockError;

const DEFAULT_PBKDF2_ITERATIONS: u32 = 20_000;
const SALT_LEN: usize = 16;
const DIGEST_LEN: usize = 32;
const WIRE_PREFIX: &str = "v1$pbkdf2-sha256$";

/// Salted, stretched PBKDF2-HMAC-SHA256 passcode verifier; never exposes raw material publicly.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PasscodeHash {
    Valid {
        salt: [u8; SALT_LEN],
        digest: [u8; DIGEST_LEN],
        iterations: u32,
    },
    /// Unmatchable sentinel for malformed lock payloads so corrupt data quarantines as locked.
    Corrupt(String),
}

impl PasscodeHash {
    /// Generates a fresh 16-byte salt via `Uuid::new_v4` and derives a 32-byte verifier.
    pub(super) fn create(passcode: &str) -> Result<Self, LockError> {
        if passcode.trim().is_empty() {
            return Err(LockError::EmptyPasscode);
        }
        let salt = *uuid::Uuid::new_v4().as_bytes();
        let digest = pbkdf2_hmac_sha256(passcode.as_bytes(), &salt, DEFAULT_PBKDF2_ITERATIONS);
        Ok(Self::Valid {
            salt,
            digest,
            iterations: DEFAULT_PBKDF2_ITERATIONS,
        })
    }

    /// Constant-time verification against `passcode`.
    pub(super) fn verify(&self, passcode: &str) -> bool {
        match self {
            Self::Valid {
                salt,
                digest,
                iterations,
            } => {
                let candidate = pbkdf2_hmac_sha256(passcode.as_bytes(), salt, *iterations);
                constant_time_eq(&candidate, digest)
            }
            Self::Corrupt(_) => false,
        }
    }

    pub(super) fn from_wire(raw: &str) -> Self {
        Self::parse_valid(raw).unwrap_or_else(|| Self::Corrupt(raw.to_owned()))
    }

    pub(super) fn to_wire(&self) -> String {
        match self {
            Self::Valid {
                salt,
                digest,
                iterations,
            } => format!(
                "{WIRE_PREFIX}{iterations}${}${}",
                encode_hex(salt),
                encode_hex(digest)
            ),
            Self::Corrupt(raw) => raw.clone(),
        }
    }

    fn parse_valid(raw: &str) -> Option<Self> {
        let rest = raw.strip_prefix(WIRE_PREFIX)?;
        let mut parts = rest.split('$');
        let iters_str = parts.next()?;
        let salt_hex = parts.next()?;
        let hash_hex = parts.next()?;
        if parts.next().is_some() {
            return None;
        }
        let iterations: u32 = iters_str.parse().ok()?;
        if iterations == 0 {
            return None;
        }
        let salt_vec = decode_hex(salt_hex)?;
        let hash_vec = decode_hex(hash_hex)?;
        let salt: [u8; SALT_LEN] = salt_vec.try_into().ok()?;
        let digest: [u8; DIGEST_LEN] = hash_vec.try_into().ok()?;
        Some(Self::Valid {
            salt,
            digest,
            iterations,
        })
    }
}

fn encode_hex(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn decode_hex(hex: &str) -> Option<Vec<u8>> {
    if !hex.len().is_multiple_of(2) {
        return None;
    }
    let bytes = hex.as_bytes();
    let mut out = Vec::with_capacity(bytes.len() / 2);
    for pair in bytes.as_chunks::<2>().0 {
        let hi = hex_nibble(pair[0])?;
        let lo = hex_nibble(pair[1])?;
        out.push((hi << 4) | lo);
    }
    Some(out)
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn constant_time_eq(a: &[u8; 32], b: &[u8; 32]) -> bool {
    let mut diff = 0u8;
    for i in 0..32 {
        diff |= a[i] ^ b[i];
    }
    diff == 0
}

fn sha256(data: &[u8]) -> [u8; 32] {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];

    let mut state: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];

    let bit_len = (data.len() as u64) * 8;
    let mut padded = Vec::with_capacity((data.len() + 9).div_ceil(64) * 64);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for block in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for (i, slot) in w.iter_mut().take(16).enumerate() {
            let j = i * 4;
            *slot = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = state;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        state[0] = state[0].wrapping_add(a);
        state[1] = state[1].wrapping_add(b);
        state[2] = state[2].wrapping_add(c);
        state[3] = state[3].wrapping_add(d);
        state[4] = state[4].wrapping_add(e);
        state[5] = state[5].wrapping_add(f);
        state[6] = state[6].wrapping_add(g);
        state[7] = state[7].wrapping_add(h);
    }

    let mut out = [0u8; 32];
    for (i, word) in state.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

fn hmac_sha256(key: &[u8], msg: &[u8]) -> [u8; 32] {
    let mut key_block = [0u8; 64];
    if key.len() > 64 {
        let hashed = sha256(key);
        key_block[..32].copy_from_slice(&hashed);
    } else {
        key_block[..key.len()].copy_from_slice(key);
    }

    let mut inner = Vec::with_capacity(64 + msg.len());
    for &b in &key_block {
        inner.push(b ^ 0x36);
    }
    inner.extend_from_slice(msg);
    let inner_hash = sha256(&inner);

    let mut outer = [0u8; 64 + 32];
    for (i, &b) in key_block.iter().enumerate() {
        outer[i] = b ^ 0x5c;
    }
    outer[64..].copy_from_slice(&inner_hash);
    sha256(&outer)
}

fn pbkdf2_hmac_sha256(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut salt_block = Vec::with_capacity(salt.len() + 4);
    salt_block.extend_from_slice(salt);
    salt_block.extend_from_slice(&1u32.to_be_bytes());

    let mut u = hmac_sha256(password, &salt_block);
    let mut out = u;
    for _ in 1..iterations {
        u = hmac_sha256(password, &u);
        for (dst, src) in out.iter_mut().zip(u.iter()) {
            *dst ^= *src;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_matches_nist_abc_vector() {
        let digest = sha256(b"abc");
        assert_eq!(
            encode_hex(&digest),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn hmac_sha256_matches_rfc4231_vector_1() {
        let key = [0x0bu8; 20];
        let mac = hmac_sha256(&key, b"Hi There");
        assert_eq!(
            encode_hex(&mac),
            "b0344c61d8db38535ca8afceaf0bf12b881dc200c9833da726e9376c2e32cff7"
        );
    }

    #[test]
    fn passcode_hash_roundtrips_and_quarantines_corrupt_wire() {
        let hash = PasscodeHash::create("1234").expect("valid passcode");
        assert!(hash.verify("1234"));
        assert!(!hash.verify("4321"));

        let wire = hash.to_wire();
        let parsed = PasscodeHash::from_wire(&wire);
        assert_eq!(parsed, hash);
        assert!(parsed.verify("1234"));

        let corrupt = PasscodeHash::from_wire("v1$pbkdf2-sha256$0$bad$hex");
        assert!(matches!(corrupt, PasscodeHash::Corrupt(_)));
        assert!(!corrupt.verify("1234"));
        assert!(!corrupt.verify(""));
    }
}
