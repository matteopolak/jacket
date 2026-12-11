//! What `jacket toolchain add` downloads and unpacks. Everything is fetched over https from a
//! pinned URL and checked against a pinned sha256 before it is used; nothing else in jacket
//! reaches the network for a build.
//!
//! The real work is done by `curl` and `tar`, through [`crate::net`] as in `jacket upgrade`.
use std::path::Path;

use crate::net::Curl;
use crate::upgrade::checksum::sha256_file;

/// Saves `url` as `dest`, unless `dest` already holds a file with the sha256 `sha256`. A
/// download whose hash differs is deleted and is an error.
pub(super) fn pinned(url: &str, sha256: &str, dest: &Path) -> Result<(), String> {
    if dest.is_file() && sha256_file(dest).is_ok_and(|hash| hash == sha256) {
        return Ok(());
    }

    let curl = Curl::get(url, "jacket toolchain add").retry(3);

    if let Some(parent) = dest.parent() {
        std::fs::create_dir_all(parent).map_err(|e| format!("{}: {e}", parent.display()))?;
    }

    // Appended, not swapped: `llvm-18.1` would otherwise download to `llvm-18.part`.
    let mut partial = dest.as_os_str().to_os_string();

    partial.push(".part");
    let partial = std::path::PathBuf::from(partial);

    if let Err(error) = curl.output(&partial).run() {
        let _ = std::fs::remove_file(&partial);
        return Err(error);
    }

    let hash = sha256_file(&partial).map_err(|e| format!("{}: {e}", partial.display()))?;

    if hash != sha256 {
        let _ = std::fs::remove_file(&partial);

        return Err(format!(
            "{url} has the sha256 {hash}, not the pinned {sha256}; nothing was installed"
        ));
    }

    std::fs::rename(&partial, dest).map_err(|e| format!("{}: {e}", dest.display()))
}

/// Unpacks the tar archive `archive` (`.tar`, `.tar.xz`, `.tar.gz`) into the existing folder
/// `dest`.
pub(super) fn untar(archive: &Path, dest: &Path) -> Result<(), String> {
    crate::net::untar(archive, dest, "jacket toolchain add")
}

/// Unpacks the files of the Debian package `deb` into the existing folder `dest`.
pub(super) fn unpack_deb(deb: &Path, scratch: &Path, dest: &Path) -> Result<(), String> {
    let bytes = std::fs::read(deb).map_err(|e| format!("{}: {e}", deb.display()))?;
    let (name, data) =
        crate::deb::deb_data(&bytes).map_err(|e| format!("{}: {e}", deb.display()))?;

    std::fs::create_dir_all(scratch).map_err(|e| format!("{}: {e}", scratch.display()))?;
    let tar = scratch.join(name);

    std::fs::write(&tar, data).map_err(|e| format!("{}: {e}", tar.display()))?;
    let result = untar(&tar, dest);
    let _ = std::fs::remove_file(&tar);

    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_download_is_refused_unless_it_is_https() {
        let dir = test_support::TempDir::new("fetch-https");
        let error = pinned("http://example.com/a", "00", &dir.join("a")).unwrap_err();

        assert!(error.contains("only https"), "{error}");
    }

    #[test]
    fn a_file_with_the_pinned_hash_is_not_fetched_again() {
        let dir = test_support::TempDir::new("fetch-cached");
        let file = dir.write("a", "hello");
        let hash = sha256_file(&file).unwrap();

        // The URL would fail: the file is already there and matches.
        pinned("https://invalid.invalid/a", &hash, &file).unwrap();
    }
}
