use std::cell::RefCell;
use std::fs;
use std::process::Command;

use test_support::TempDir;

use super::*;
use crate::upgrade::checksum::sha256_hex;

const VERSION: &str = "9.8.7";

/// The files of a bundle, as the release archive holds them.
const FILES: [&str; 4] = [
    "jai_wasm.wasm",
    "engine.mjs",
    "jaifmt-playground.jai",
    "examples.json",
];

/// A bundle folder with the required files.
fn stage(dir: &Path) {
    fs::create_dir_all(dir).unwrap();

    for name in FILES {
        fs::write(dir.join(name), "{\"examples\":[]}").unwrap();
    }
}

/// An archive of a staged bundle in `dir`, and its SHA-256.
fn archive(dir: &Path) -> (Vec<u8>, String) {
    let staged = dir.join("staged");

    stage(&staged);
    let file = dir.join("made.tar.gz");
    let status = Command::new("tar")
        .arg("-czf")
        .arg(&file)
        .arg("-C")
        .arg(&staged)
        .arg(".")
        .status()
        .unwrap();

    assert!(status.success());
    let bytes = fs::read(&file).unwrap();
    let hash = sha256_hex(&bytes);

    (bytes, hash)
}

/// A release page that serves `served` for any address, and keeps the addresses asked for.
struct Server {
    served: Option<Vec<u8>>,
    asked: RefCell<Vec<String>>,
}

impl Server {
    fn new(served: Option<Vec<u8>>) -> Self {
        Self {
            served,
            asked: RefCell::new(Vec::new()),
        }
    }
}

impl Transport for Server {
    fn download(&self, url: &str, dest: &Path) -> Result<(), String> {
        self.asked.borrow_mut().push(url.to_owned());

        match &self.served {
            Some(bytes) => fs::write(dest, bytes).map_err(|e| e.to_string()),
            None => Err("curl: (22) The requested URL returned error: 404".into()),
        }
    }

    fn unpack(&self, archive: &Path, dest: &Path) -> Result<(), String> {
        crate::net::untar(archive, dest, "jacket doc")
    }
}

#[test]
fn the_first_run_downloads_checks_and_caches_the_archive() {
    let dir = TempDir::new("doc-asset");
    let (bytes, hash) = archive(dir.path());
    let server = Server::new(Some(bytes));
    let cache = dir.path().join("cache");
    let bundle = cached(&cache, VERSION, &hash, &server).unwrap();

    assert_eq!(
        *server.asked.borrow(),
        [format!(
            "https://github.com/matteopolak/jacket/releases/download/v{VERSION}/jacket-playground-{VERSION}.tar.gz"
        )]
    );
    assert!(bundle.starts_with(&cache));
    assert!(bundle.join("jai_wasm.wasm").is_file());
    assert!(
        bundle
            .parent()
            .unwrap()
            .join(format!("jacket-playground-{VERSION}.tar.gz"))
            .is_file()
    );
    // Nothing half-done is left beside it.
    let names: Vec<_> = fs::read_dir(bundle.parent().unwrap())
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();

    assert!(
        names
            .iter()
            .all(|n| !n.ends_with(".part") && !n.ends_with(".tmp")),
        "{names:?}"
    );
}

#[test]
fn an_archive_with_another_hash_is_refused_and_not_kept() {
    let dir = TempDir::new("doc-asset");
    let (bytes, _) = archive(dir.path());
    let pin = sha256_hex(b"what this jacket was built to expect");
    let server = Server::new(Some(bytes));
    let cache = dir.path().join("cache");
    let error = cached(&cache, VERSION, &pin, &server).unwrap_err();

    assert!(error.contains("not the pinned"), "{error}");
    assert!(error.contains(&pin), "{error}");
    assert!(error.contains("releases/download/v9.8.7/"), "{error}");
    assert!(error.contains("--no-playground"), "{error}");

    let kept = fs::read_dir(
        cache
            .join("jacket/playground")
            .join(format!("{VERSION}-{}", &pin[..12])),
    )
    .unwrap()
    .count();

    assert_eq!(kept, 0, "a refused download stays in the cache");
}

#[test]
fn a_cached_bundle_is_reused_with_no_network() {
    let dir = TempDir::new("doc-asset");
    let (bytes, hash) = archive(dir.path());
    let cache = dir.path().join("cache");
    let first = Server::new(Some(bytes));
    let one = cached(&cache, VERSION, &hash, &first).unwrap();
    // The release page is gone: any request fails, and none is made.
    let offline = Server::new(None);
    let two = cached(&cache, VERSION, &hash, &offline).unwrap();

    assert_eq!(one, two);
    assert!(offline.asked.borrow().is_empty());
}

#[test]
fn a_cached_archive_is_unpacked_again_without_the_network() {
    let dir = TempDir::new("doc-asset");
    let (bytes, hash) = archive(dir.path());
    let cache = dir.path().join("cache");
    let bundle = cached(&cache, VERSION, &hash, &Server::new(Some(bytes))).unwrap();

    fs::remove_dir_all(&bundle).unwrap();
    let offline = Server::new(None);
    let again = cached(&cache, VERSION, &hash, &offline).unwrap();

    assert!(again.join("engine.mjs").is_file());
    assert!(offline.asked.borrow().is_empty());
}

#[test]
fn an_archive_placed_by_hand_is_used_when_its_hash_matches() {
    let dir = TempDir::new("doc-asset");
    let (bytes, hash) = archive(dir.path());
    let cache = dir.path().join("cache");
    let folder = cache
        .join("jacket/playground")
        .join(format!("{VERSION}-{}", &hash[..12]));

    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join(format!("jacket-playground-{VERSION}.tar.gz")),
        &bytes,
    )
    .unwrap();
    let offline = Server::new(None);

    assert!(
        cached(&cache, VERSION, &hash, &offline)
            .unwrap()
            .join("examples.json")
            .is_file()
    );
    assert!(offline.asked.borrow().is_empty());

    // One with another hash is an error that names it, not a download over it.
    let other = TempDir::new("doc-asset-other");
    let pin = sha256_hex(b"another build");
    let folder = other
        .path()
        .join("jacket/playground")
        .join(format!("{VERSION}-{}", &pin[..12]));

    fs::create_dir_all(&folder).unwrap();
    fs::write(
        folder.join(format!("jacket-playground-{VERSION}.tar.gz")),
        &bytes,
    )
    .unwrap();
    let error = cached(other.path(), VERSION, &pin, &offline).unwrap_err();

    assert!(error.contains(&hash), "{error}");
    assert!(error.contains("delete it"), "{error}");
    assert!(offline.asked.borrow().is_empty());
}

#[test]
fn a_failed_download_names_the_address_the_reason_and_the_ways_on() {
    let dir = TempDir::new("doc-asset");
    let pin = sha256_hex(b"x");
    let error = cached(dir.path(), VERSION, &pin, &Server::new(None)).unwrap_err();

    assert!(
        error.contains("https://github.com/matteopolak/jacket/releases/download/v9.8.7/jacket-playground-9.8.7.tar.gz"),
        "{error}"
    );
    assert!(error.contains("404"), "{error}");
    assert!(error.contains("jacket doc --no-playground"), "{error}");
    assert!(error.contains("save https://"), "{error}");
    assert!(
        error.contains(&format!("{VERSION}-{}", &pin[..12])),
        "{error}"
    );
}

#[test]
fn an_archive_that_is_not_a_bundle_is_not_cached() {
    let dir = TempDir::new("doc-asset");
    let junk = b"not a tar file".to_vec();
    let pin = sha256_hex(&junk);
    let error = cached(dir.path(), VERSION, &pin, &Server::new(Some(junk))).unwrap_err();

    assert!(error.contains("could not be unpacked"), "{error}");
    assert!(
        !dir.path()
            .join("jacket/playground")
            .join(format!("{VERSION}-{}", &pin[..12]))
            .join("bundle")
            .exists()
    );
}

#[test]
fn a_malformed_pin_is_reported() {
    let dir = TempDir::new("doc-asset");
    let error = cached(dir.path(), VERSION, "abc", &Server::new(None)).unwrap_err();

    assert!(error.contains("malformed playground hash"), "{error}");
}

/// A checkout: `stdlib/` beside the bundle script.
fn checkout_at(root: &Path) -> PathBuf {
    fs::create_dir_all(root.join("stdlib")).unwrap();
    fs::create_dir_all(root.join("tools/browser")).unwrap();
    fs::write(root.join(BUILD_SCRIPT), "").unwrap();

    root.join("stdlib")
}

#[test]
fn a_development_build_uses_the_checkouts_bundle_without_downloading() {
    let dir = TempDir::new("doc-asset");
    let stdlib = checkout_at(dir.path());

    stage(&dir.path().join(CHECKOUT_BUNDLE));
    let server = Server::new(None);
    let found = resolve(
        &Choice::Default,
        None,
        || panic!("a development build has no use for the cache"),
        &stdlib,
        &server,
        &|_| panic!("the bundle is there"),
    )
    .unwrap();

    assert_eq!(found, Some(dir.path().join(CHECKOUT_BUNDLE)));
    assert!(server.asked.borrow().is_empty());
}

#[test]
fn a_development_build_makes_the_missing_bundle_in_the_checkout() {
    let dir = TempDir::new("doc-asset");
    let stdlib = checkout_at(dir.path());
    let built = RefCell::new(Vec::new());
    let found = checkout(&stdlib, &|root| {
        built.borrow_mut().push(root.to_path_buf());
        stage(&root.join(CHECKOUT_BUNDLE));
        Ok(())
    })
    .unwrap();

    assert_eq!(*built.borrow(), [dir.path().to_path_buf()]);
    assert!(found.join("engine.mjs").is_file());
    // A build that fails is the error, with nothing else tried.
    let other = TempDir::new("doc-asset");
    let stdlib = checkout_at(other.path());
    let error = checkout(&stdlib, &|_| Err("the build failed".into())).unwrap_err();

    assert_eq!(error, "the build failed");
}

#[test]
fn a_development_build_outside_a_checkout_says_what_to_do() {
    let dir = TempDir::new("doc-asset");
    let stdlib = dir.path().join("stdlib");

    fs::create_dir_all(&stdlib).unwrap();
    let error = checkout(&stdlib, &|_| panic!("no checkout to build in")).unwrap_err();

    assert!(error.contains("development build"), "{error}");
    assert!(error.contains("--no-playground"), "{error}");
    assert!(error.contains("--runtime"), "{error}");
}

#[test]
fn a_release_build_ignores_the_checkout_and_the_flags_pick_their_own() {
    let dir = TempDir::new("doc-asset");
    let (bytes, hash) = archive(dir.path());
    let stdlib = checkout_at(&dir.path().join("repo"));

    stage(&dir.path().join("repo").join(CHECKOUT_BUNDLE));
    let cache = dir.path().join("cache");
    let server = Server::new(Some(bytes));
    let found = resolve(
        &Choice::Default,
        Some(&hash),
        || Ok(cache.clone()),
        &stdlib,
        &server,
        &|_| panic!("a release build does not build"),
    )
    .unwrap()
    .unwrap();

    assert!(found.starts_with(&cache));
    // `--no-playground` and `--runtime` need neither the cache nor the network.
    let nowhere = || -> Result<PathBuf, String> { panic!("no cache needed") };
    let none = resolve(
        &Choice::None,
        Some(&hash),
        nowhere,
        &stdlib,
        &Server::new(None),
        &|_| Ok(()),
    );
    let given = resolve(
        &Choice::Given(Path::new("mine")),
        Some(&hash),
        nowhere,
        &stdlib,
        &Server::new(None),
        &|_| Ok(()),
    );

    assert_eq!(none.unwrap(), None);
    assert_eq!(given.unwrap(), Some(PathBuf::from("mine")));
}
