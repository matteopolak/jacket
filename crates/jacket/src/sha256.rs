//! SHA-256 of bytes and files, as lower-case hex.
use std::path::Path;

use sha2::{Digest, Sha256};

/// The hash of `bytes`.
///
/// ```
/// assert!(jacket_dep::sha256::hex_of(b"").starts_with("e3b0c442"));
/// ```
#[must_use]
pub fn hex_of(bytes: &[u8]) -> String {
    hex(Sha256::digest(bytes).as_slice())
}

/// The hash of a file, read in chunks.
pub fn of_file(path: &Path) -> std::io::Result<String> {
    use std::io::Read;
    let mut file = std::fs::File::open(path)?;
    let mut hash = Sha256::new();
    let mut chunk = vec![0; 1 << 16];

    loop {
        let read = file.read(&mut chunk)?;

        if read == 0 {
            break;
        }

        hash.update(&chunk[..read]);
    }

    Ok(hex(hash.finalize().as_slice()))
}

/// `bytes` as hex, two digits each.
#[must_use]
pub fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write;

    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_hashes_like_its_bytes() {
        let dir = std::env::temp_dir().join(format!("jacket-sha-{}", std::process::id()));

        std::fs::create_dir_all(&dir).unwrap();
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let path = dir.join("blob");

        std::fs::write(&path, &data).unwrap();
        assert_eq!(of_file(&path).unwrap(), hex_of(&data));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
