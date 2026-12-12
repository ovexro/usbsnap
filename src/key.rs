//! The ADB key that identifies this PC to the phone.
//!
//! `adb_client` generates a fresh random key on every connection when the key
//! file is missing, so the phone would ask "Allow USB debugging?" every time
//! and "Always allow" would never stick. We keep one key of our own.

use std::fs;
use std::io::Write;
use std::os::unix::fs::{OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use rand::rngs::SysRng;
use rsa::PrivateKey;
use rsa::pkcs8::{EncodePrivateKey, LineEnding};

/// ADB requires 2048-bit RSA keys.
const KEY_BITS: usize = 2048;

/// Path of the key in `dir`, creating it (mode 600) on first use.
pub fn ensure_key(dir: &Path) -> Result<PathBuf> {
    let path = dir.join("adbkey");
    if path.exists() {
        return Ok(path);
    }
    fs::create_dir_all(dir)?;
    let key = PrivateKey::new(&mut SysRng, KEY_BITS).context("generating the ADB key")?;
    let pem = key
        .to_pkcs8_pem(LineEnding::LF)
        .context("encoding the ADB key")?;
    // Write to a temp file first so a crash never leaves a half-written key.
    let tmp = dir.join("adbkey.part");
    let mut f = fs::OpenOptions::new()
        .write(true)
        .create(true)
        .truncate(true)
        .mode(0o600)
        .open(&tmp)?;
    f.write_all(pem.as_bytes())?;
    f.sync_all()?;
    fs::rename(&tmp, &path)?;
    debug_assert_eq!(
        fs::metadata(&path)?.permissions().mode() & 0o777,
        0o600,
        "key file must be private"
    );
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn key_is_created_once_and_private() {
        let dir = std::env::temp_dir().join(format!("usbsnap-test-key-{}", std::process::id()));
        let first = ensure_key(&dir).unwrap();
        let pem1 = fs::read_to_string(&first).unwrap();
        assert!(pem1.starts_with("-----BEGIN PRIVATE KEY-----"));
        assert_eq!(
            fs::metadata(&first).unwrap().permissions().mode() & 0o777,
            0o600
        );
        // Second call must not regenerate: this is the whole point.
        let second = ensure_key(&dir).unwrap();
        assert_eq!(pem1, fs::read_to_string(&second).unwrap());
        fs::remove_file(&first).unwrap();
        fs::remove_dir(&dir).unwrap();
    }
}
