//! Where `jacket doc` gets the browser compiler bundle its Run buttons and playground need.
//!
//! A release of jacket pins the SHA-256 of the one archive its release workflow built
//! (`tools/browser/package_doc_runtime.py`). The first `jacket doc` downloads that archive from
//! the release of the same version, checks it against the pin and unpacks it into the user cache
//! folder; every later run reads the cache and never touches the network. A build from a checkout
//! has no pin: it uses the checkout's own bundle, building it there when it is missing.
//!
//! ```text
//! <user cache>/jacket/playground/<version>-<hash prefix>/
//!     jacket-playground-<version>.tar.gz    what was downloaded (or placed by hand)
//!     bundle/                               what it holds, with `.complete` once unpacked
//! ```
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::net::Curl;
use crate::upgrade::checksum;

/// The pinned SHA-256 of this version's archive, set when a release is built
/// (`JACKET_PLAYGROUND_SHA256`, by the release workflow). A build without it is a development
/// build.
pub(super) const PIN: Option<&str> = option_env!("JACKET_PLAYGROUND_SHA256");

/// The version of this `jacket`, which names the release the archive is in.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The file inside a bundle folder that says it was unpacked in full, and holds the pin.
const COMPLETE: &str = ".complete";

/// Where a checkout keeps the bundle it builds, below its root.
const CHECKOUT_BUNDLE: &str = "target/doc-runtime";

/// The script that builds a bundle, below a checkout's root.
const BUILD_SCRIPT: &str = "tools/browser/build_scripting_wasm.py";

/// The name of the archive of `version`, in its release and in the cache.
pub(super) fn archive_name(version: &str) -> String {
    format!("jacket-playground-{version}.tar.gz")
}

/// Where the archive of `version` is published.
pub(super) fn archive_url(version: &str) -> String {
    format!(
        "https://github.com/{}/releases/download/v{version}/{}",
        crate::upgrade::REPO,
        archive_name(version)
    )
}

/// What moves bytes: the download and the unpacking, apart so tests run offline.
pub(super) trait Transport {
    /// Saves the file at `url` as `dest`.
    fn download(&self, url: &str, dest: &Path) -> Result<(), String>;

    /// Unpacks `archive` into the existing folder `dest`.
    fn unpack(&self, archive: &Path, dest: &Path) -> Result<(), String>;
}

/// `curl` and `tar`, as `jacket upgrade` starts them.
pub(super) struct System;

impl Transport for System {
    fn download(&self, url: &str, dest: &Path) -> Result<(), String> {
        crate::prerequisite::require(&jaic_toolchain::package::Need::Curl, "curl", "jacket doc")?;
        Curl::get(url, "jacket doc")
            .retry(3)
            .max_time(600)
            .output(dest)
            .run()
            .map(|_| ())
    }

    fn unpack(&self, archive: &Path, dest: &Path) -> Result<(), String> {
        crate::net::untar(archive, dest, "jacket doc")
    }
}

/// What a `jacket doc` run asks of the bundle.
pub(super) enum Choice<'a> {
    /// `--no-playground`: none, and the Run buttons say so.
    None,
    /// `--runtime DIR`: a bundle the user built.
    Given(&'a Path),
    /// Whatever this build of jacket uses.
    Default,
}

/// The folder of the bundle `choice` names, or none for `--no-playground`.
///
/// A release build (with a pin) downloads or reuses the archive of its own version in the cache
/// under `cache` (the user cache folder). A development build (without) uses the bundle in the
/// checkout that holds `stdlib`, which `build` makes when it is not there yet.
pub(super) fn resolve(
    choice: &Choice,
    pin: Option<&str>,
    cache: impl FnOnce() -> Result<PathBuf, String>,
    stdlib: &Path,
    transport: &dyn Transport,
    build: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<Option<PathBuf>, String> {
    match choice {
        Choice::None => Ok(None),
        Choice::Given(dir) => Ok(Some((*dir).to_path_buf())),
        Choice::Default => match pin {
            Some(pin) => cached(&cache()?, VERSION, pin, transport).map(Some),
            None => checkout(stdlib, build).map(Some),
        },
    }
}

/// Whether the site has a playground, and the folder of the bundle it copies: the one `--runtime`
/// names, none with `--no-playground`, else this jacket's own (see the module). `--check` writes
/// no site, so it has a playground without getting the bundle: nothing is downloaded or built.
pub(super) fn for_site(
    args: &super::DocArgs,
    stdlib: &Path,
) -> Result<(bool, Option<PathBuf>), String> {
    let choice = match (&args.runtime, args.no_playground) {
        (Some(dir), _) => Choice::Given(dir),
        (None, true) => Choice::None,
        (None, false) => Choice::Default,
    };

    if args.check && matches!(choice, Choice::Default) {
        return Ok((true, None));
    }

    let dir = resolve(
        &choice,
        PIN,
        jacket_config::user_cache_dir,
        stdlib,
        &System,
        &build_checkout,
    )?;

    Ok((dir.is_some(), dir))
}

/// The unpacked bundle of `version` in `cache`: already there, or downloaded and checked
/// against `pin` first. A file in the cache whose hash is not `pin` is an error, never replaced
/// quietly.
pub(super) fn cached(
    cache: &Path,
    version: &str,
    pin: &str,
    transport: &dyn Transport,
) -> Result<PathBuf, String> {
    let pin = pin.trim().to_ascii_lowercase();

    if pin.len() != 64 || !pin.bytes().all(|b| b.is_ascii_hexdigit()) {
        return Err(format!(
            "this jacket was built with a malformed playground hash `{pin}`; reinstall jacket, or use `jacket doc --no-playground`"
        ));
    }

    let dir = cache
        .join("jacket")
        .join("playground")
        .join(format!("{version}-{}", &pin[..12]));
    let bundle = dir.join("bundle");

    if std::fs::read_to_string(bundle.join(COMPLETE)).is_ok_and(|text| text.trim() == pin) {
        return Ok(bundle);
    }

    let archive = dir.join(archive_name(version));
    let url = archive_url(version);
    let place = |reason: String| {
        format!(
            "cannot get the playground for jacket {version}: {reason}\nhelp: `jacket doc --no-playground` builds the site without it\nhelp: or save {url} as {} yourself; it must have the SHA-256 {pin}",
            archive.display()
        )
    };

    std::fs::create_dir_all(&dir).map_err(|e| {
        place(format!(
            "cannot create {}: {}",
            dir.display(),
            jaic::io_reason(&e)
        ))
    })?;

    if archive.is_file() {
        let found = checksum::sha256_file(&archive).map_err(|e| {
            place(format!(
                "cannot read {}: {}",
                archive.display(),
                jaic::io_reason(&e)
            ))
        })?;

        if found != pin {
            return Err(place(format!(
                "{} has the SHA-256 {found}, not the pinned {pin}; delete it and run again to download it",
                archive.display()
            )));
        }
    } else {
        let part = dir.join(format!(
            "{}.{}.part",
            archive_name(version),
            std::process::id()
        ));

        eprintln!("jacket doc: downloading the playground for jacket {version} (first run only)");

        transport.download(&url, &part).map_err(|e| {
            let _ = std::fs::remove_file(&part);
            place(format!("the download failed: {e}"))
        })?;
        let found = checksum::sha256_file(&part).map_err(|e| {
            let _ = std::fs::remove_file(&part);

            place(format!(
                "downloading {url} gave no file: {}",
                jaic::io_reason(&e)
            ))
        })?;

        if found != pin {
            let _ = std::fs::remove_file(&part);

            return Err(place(format!(
                "{url} has the SHA-256 {found}, not the pinned {pin}, so it was not used"
            )));
        }

        std::fs::rename(&part, &archive).map_err(|e| {
            place(format!(
                "cannot move the download to {}: {}",
                archive.display(),
                jaic::io_reason(&e)
            ))
        })?;
    }

    let staging = dir.join(format!("bundle.{}.tmp", std::process::id()));
    let _ = std::fs::remove_dir_all(&staging);
    let _ = std::fs::remove_dir_all(&bundle);
    let unpacked = std::fs::create_dir_all(&staging)
        .map_err(|e| {
            format!(
                "cannot create {}: {}",
                staging.display(),
                jaic::io_reason(&e)
            )
        })
        .and_then(|()| transport.unpack(&archive, &staging))
        .and_then(|()| super::playground::bundle(&staging).map(|_| ()))
        .and_then(|()| {
            std::fs::write(staging.join(COMPLETE), &pin)
                .and_then(|()| std::fs::rename(&staging, &bundle))
                .map_err(|e| jaic::io_reason(&e))
        });

    if let Err(e) = unpacked {
        let _ = std::fs::remove_dir_all(&staging);

        return Err(place(format!(
            "{} could not be unpacked: {e}",
            archive.display()
        )));
    }

    Ok(bundle)
}

/// The bundle of the checkout that holds `stdlib`: `target/doc-runtime` below its root, made with
/// `build` (given the root) when it is missing. A `stdlib` that is not in a checkout is an error.
pub(super) fn checkout(
    stdlib: &Path,
    build: &dyn Fn(&Path) -> Result<(), String>,
) -> Result<PathBuf, String> {
    let root = stdlib
        .parent()
        .filter(|root| root.join(BUILD_SCRIPT).is_file())
        .ok_or_else(|| {
            format!(
                "this jacket is a development build, which takes the playground from a checkout of the jacket repository, and `{}` is not in one\nhelp: use a released jacket, pass `--runtime DIR` with a bundle you built, or pass `--no-playground`",
                stdlib.display()
            )
        })?;
    let bundle = root.join(CHECKOUT_BUNDLE);

    if super::playground::bundle(&bundle).is_err() {
        build(root)?;
        super::playground::bundle(&bundle)
            .map_err(|e| format!("the checkout's bundle is not complete after building it: {e}"))?;
    }

    Ok(bundle)
}

/// Builds the bundle of the checkout at `root` with its own script, which needs `python3`, the
/// pinned Rust toolchain and its `wasm32-unknown-unknown` target.
pub(super) fn build_checkout(root: &Path) -> Result<(), String> {
    let python = crate::prerequisite::require(
        &jaic_toolchain::package::Need::Python,
        "python3",
        "jacket doc",
    )?;

    eprintln!(
        "jacket doc: building the playground from this checkout (first run only, several minutes)"
    );
    let status = Command::new(python)
        .arg(BUILD_SCRIPT)
        .args(["--release", "--output", CHECKOUT_BUNDLE])
        .current_dir(root)
        .status()
        .map_err(|e| {
            format!(
                "cannot start {BUILD_SCRIPT}: {}\nhelp: or pass `--no-playground`",
                jaic::io_reason(&e)
            )
        })?;

    if status.success() {
        Ok(())
    } else {
        Err(format!(
            "{BUILD_SCRIPT} failed ({status})\nhelp: it needs the pinned Rust toolchain with `rustup target add wasm32-unknown-unknown`; or pass `--no-playground`"
        ))
    }
}

#[cfg(test)]
#[path = "asset_tests.rs"]
mod tests;
