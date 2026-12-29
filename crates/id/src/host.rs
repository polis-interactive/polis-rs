use crate::Id;
use std::io;

impl Id {
    /// Derive a public Polis identity from the platform's machine identifier.
    ///
    /// Call once during startup. This performs synchronous OS access, writes
    /// no files and returns an error if a usable identifier is unavailable.
    pub fn from_host() -> io::Result<Self> {
        #[cfg(target_os = "linux")]
        {
            let raw = std::fs::read_to_string("/etc/machine-id")?;
            derive("linux", &raw)
        }
        #[cfg(any(target_os = "macos", target_os = "windows"))]
        {
            let raw = sysinfo::Product::uuid().ok_or_else(|| {
                io::Error::new(io::ErrorKind::NotFound, "platform UUID unavailable")
            })?;
            derive(std::env::consts::OS, &raw)
        }
        #[cfg(not(any(target_os = "linux", target_os = "macos", target_os = "windows")))]
        {
            Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "no machine ID provider for this platform",
            ))
        }
    }
}

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
fn derive(platform: &str, raw: &str) -> io::Result<Id> {
    use hmac::{Hmac, Mac};
    use sha2::Sha256;
    use uuid::Uuid;

    // Accept the native layouts only. Never include raw device data in errors.
    let text = raw.trim_ascii();
    let expected = if platform == "linux" { 32 } else { 36 };
    let invalid = || io::Error::new(io::ErrorKind::InvalidData, "invalid platform identifier");
    if text.len() != expected {
        return Err(invalid());
    }
    let uuid = Uuid::try_parse(text).map_err(|_| invalid())?;
    if uuid.is_nil() || uuid.is_max() {
        return Err(invalid());
    }

    // This public, versioned key separates Polis IDs from other uses of the
    // same machine identifier. Changing the derivation changes deployed IDs.
    let mut mac =
        Hmac::<Sha256>::new_from_slice(b"polis-id/host/v1").expect("HMAC accepts keys of any size");
    mac.update(platform.as_bytes());
    mac.update(&[0]);
    mac.update(uuid.as_bytes());
    let digest = mac.finalize().into_bytes();
    let mut bytes = [0; 8];
    bytes.copy_from_slice(&digest[..8]);
    Ok(Id::from_bytes(bytes))
}

#[cfg(all(
    test,
    any(target_os = "linux", target_os = "macos", target_os = "windows")
))]
mod tests {
    use super::*;

    #[test]
    fn canonical_bytes_and_platform_names_are_stable() {
        let linux = "00112233445566778899aabbccddeeff\n";
        let uuid = "00112233-4455-6677-8899-AABBCCDDEEFF";
        // Independent HMAC-SHA256 vectors over the same 16 bytes.
        for (platform, input, expected) in [
            ("linux", linux, 0xaed1_a6ed_0e37_77ac),
            ("macos", uuid, 0x1b5b_c887_7ed6_8f7b),
            ("windows", uuid, 0x4c81_61f2_2dae_dcd3),
        ] {
            let id = derive(platform, input).unwrap();
            assert_eq!(id.to_u64(), expected);
            assert_eq!(
                derive(platform, &input.trim().to_ascii_lowercase()).unwrap(),
                id
            );
        }
    }

    #[test]
    fn rejects_missing_malformed_and_placeholder_ids_without_echoing_them() {
        for (platform, raw) in [
            ("linux", ""),
            ("linux", "uninitialized\n"),
            ("linux", "00000000000000000000000000000000"),
            ("linux", "ffffffffffffffffffffffffffffffff"),
            ("linux", "00112233445566778899aabbccddeefg"),
            ("linux", "00112233-4455-6677-8899-aabbccddeeff"),
            ("macos", "00000000-0000-0000-0000-000000000000"),
            ("macos", "00112233445566778899aabbccddeeff"),
            ("windows", "FFFFFFFF-FFFF-FFFF-FFFF-FFFFFFFFFFFF"),
            ("windows", "00112233-4455-6677-8899-aabbccddeefz"),
        ] {
            let error = derive(platform, raw).unwrap_err();
            assert_eq!(error.kind(), io::ErrorKind::InvalidData);
            assert_eq!(std::format!("{error}"), "invalid platform identifier");
        }
    }
}
