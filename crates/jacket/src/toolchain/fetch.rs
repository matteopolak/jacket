//! What `jacket toolchain add` downloads and unpacks. Everything is fetched over https from a
//! pinned URL and checked against a pinned sha256 before it is used; nothing else in jacket
//! reaches the network for a build.
//!
//! The real work is done by `curl` and `tar`, through [`crate::net`] as in `jacket upgrade`.
use std::path::Path;


/// [`jacket_dep::net::download`] of a pinned file for `jacket toolchain add`.
pub(super) fn pinned(url: &str, sha256: &str, dest: &Path) -> Result<(), String> {
    jacket_dep::net::download(url, Some(sha256), dest, "jacket toolchain add").map(|_| ())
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
    use crate::upgrade::checksum::sha256_file;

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
