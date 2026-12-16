//! The layout of an Android App Bundle (`.aab`), from the public format description
//! (<https://developer.android.com/guide/app-bundle/app-bundle-format>).
//!
//! A bundle is a ZIP file of modules. This tool writes the one module every bundle has, `base`:
//!
//! ```text
//! BundleConfig.pb              how the bundle is split into APKs (the defaults, and the version of
//!                              the tool that wrote it, which `bundletool` insists on)
//! base/manifest/AndroidManifest.xml   the manifest, in aapt2's protocol buffer form
//! base/native.pb              which CPU each `lib/<abi>` folder is for, so stores send a device only its own
//! base/resources.pb            the compiled resources, in aapt2's protocol buffer form
//! base/res/...                 the files the resources point at
//! base/assets/...              the app's assets
//! base/lib/<abi>/lib<name>.so  a native library for each CPU
//! ```
//!
//! `aapt2 link --proto-format` writes the module's manifest, resources and assets in the shapes of
//! an APK with the protocol buffer encoding; this moves them to where a bundle keeps them.
use super::zip::{self, Entry};

/// The version `BundleConfig.pb` names as the tool that wrote the bundle (`bundletool.version`).
/// `bundletool` reads it to know which features the bundle may use; this tool writes only what
/// the format has had since this release.
const WRITER_VERSION: &str = "1.15.0";

/// `BundleConfig.pb`: the protocol buffer message `BundleConfig { bundletool { version } }`, which is
/// field 1 holding a message whose field 2 is the version text (its field 1 is reserved).
fn config() -> Vec<u8> {
    let version = WRITER_VERSION.as_bytes();
    let mut inner = vec![0x12, version.len() as u8];

    inner.extend(version);

    let mut out = vec![0x0a, inner.len() as u8];

    out.extend(inner);
    out
}

/// A protocol buffer field holding bytes (a message or text): its tag, its length and the bytes.
fn field(number: u8, bytes: &[u8]) -> Vec<u8> {
    let mut out = vec![number << 3 | 2];
    let mut length = bytes.len();

    while length >= 0x80 {
        out.push((length & 0x7f) as u8 | 0x80);
        length >>= 7;
    }

    out.push(length as u8);
    out.extend(bytes);
    out
}

/// The value of `AbiAlias` in the bundle format's targeting message for an ABI folder name.
fn abi_alias(abi: &str) -> Option<u8> {
    match abi {
        "armeabi" => Some(1),
        "armeabi-v7a" => Some(2),
        "arm64-v8a" => Some(3),
        "x86" => Some(4),
        "x86_64" => Some(5),
        _ => None,
    }
}

/// `native.pb`: `NativeLibraries`, a `TargetedNativeDirectory { path, targeting { abi { alias } } }` for
/// each ABI folder of `libraries`, in the order they first appear.
fn native_libraries(libraries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut seen: Vec<&str> = Vec::new();
    let mut out = Vec::new();

    for (name, _) in libraries {
        let folder = name
            .rsplit_once('/')
            .map(|(folder, _)| folder)
            .ok_or_else(|| format!("`{name}` is not in a lib/<abi> folder"))?;

        if seen.contains(&folder) {
            continue;
        }

        seen.push(folder);

        let abi = folder
            .strip_prefix("lib/")
            .and_then(abi_alias)
            .ok_or_else(|| format!("`{folder}` is not the folder of a CPU a bundle knows"))?;
        // `NativeDirectoryTargeting { abi }` and `Abi { alias }`: the alias is field 1 of the Abi, which
        // is field 1 of the targeting.
        let targeting = field(1, &[0x08, abi]);
        let mut directory = field(1, folder.as_bytes());

        directory.extend(field(2, &targeting));
        out.extend(field(1, &directory));
    }

    Ok(out)
}

/// The bundle of `proto`, the archive `aapt2 link --proto-format` wrote, and of the native
/// libraries `libraries` (each a path inside the module and its bytes).
pub(crate) fn assemble(proto: &[u8], libraries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut files = vec![Entry::stored("BundleConfig.pb", &config())?];
    let mut manifest = false;

    for mut entry in zip::entries(proto)? {
        entry.name = match entry.name.as_str() {
            "AndroidManifest.xml" => {
                manifest = true;
                "base/manifest/AndroidManifest.xml".to_string()
            }
            // The bundle's own files, which aapt2 does not write.
            "resources.pb" => "base/resources.pb".to_string(),
            other if other.starts_with("META-INF/") => continue,
            other => format!("base/{other}"),
        };
        files.push(entry);
    }

    if !manifest {
        return Err("`aapt2 link --proto-format` wrote no AndroidManifest.xml".into());
    }

    for (name, data) in libraries {
        files.push(Entry::stored(format!("base/{name}"), data)?);
    }

    if !libraries.is_empty() {
        files.push(Entry::stored(
            "base/native.pb",
            &native_libraries(libraries)?,
        )?);
    }

    zip::write(&files)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// What `aapt2 link --proto-format` writes for an app with a resource and an asset.
    fn proto() -> Vec<u8> {
        zip::write(&[
            Entry::stored("AndroidManifest.xml", b"manifest").unwrap(),
            Entry::stored("resources.pb", b"table").unwrap(),
            Entry::stored("res/drawable/icon.png", b"png").unwrap(),
            Entry::stored("assets/level.bin", b"level").unwrap(),
        ])
        .unwrap()
    }

    #[test]
    fn the_module_is_laid_out_the_way_a_bundle_keeps_it() {
        let bundle = assemble(
            &proto(),
            &[
                ("lib/arm64-v8a/libapp.so".into(), b"arm".to_vec()),
                ("lib/x86_64/libapp.so".into(), b"x64".to_vec()),
            ],
        )
        .unwrap();
        let names: Vec<String> = zip::entries(&bundle)
            .unwrap()
            .into_iter()
            .map(|entry| entry.name)
            .collect();

        assert_eq!(
            names,
            [
                "BundleConfig.pb",
                "base/manifest/AndroidManifest.xml",
                "base/resources.pb",
                "base/res/drawable/icon.png",
                "base/assets/level.bin",
                "base/lib/arm64-v8a/libapp.so",
                "base/lib/x86_64/libapp.so",
                "base/native.pb",
            ]
        );
    }

    #[test]
    fn native_pb_targets_each_abi_folder() {
        let pb = native_libraries(&[
            ("lib/arm64-v8a/libapp.so".into(), vec![]),
            ("lib/x86_64/libapp.so".into(), vec![]),
        ])
        .unwrap();
        let one = |path: &str, alias: u8| {
            // directory { path, targeting { abi { alias } } }, itself field 1 of the file.
            let mut directory = vec![0x0a, path.len() as u8];

            directory.extend(path.as_bytes());
            directory.extend([0x12, 0x04, 0x0a, 0x02, 0x08, alias]);

            let mut out = vec![0x0a, directory.len() as u8];

            out.extend(directory);
            out
        };
        let mut want = one("lib/arm64-v8a", 3);

        want.extend(one("lib/x86_64", 5));
        assert_eq!(pb, want);
        assert!(native_libraries(&[("lib/mips9/x.so".into(), vec![])]).is_err());
    }

    #[test]
    fn the_contents_move_without_change() {
        let bundle = assemble(
            &proto(),
            &[("lib/x86_64/libapp.so".into(), b"x64".to_vec())],
        )
        .unwrap();
        let entries = zip::entries(&bundle).unwrap();
        let data = |name: &str| {
            entries
                .iter()
                .find(|e| e.name == name)
                .map(|e| e.data.clone())
        };

        assert_eq!(
            data("base/manifest/AndroidManifest.xml").as_deref(),
            Some(&b"manifest"[..])
        );
        assert_eq!(
            data("base/lib/x86_64/libapp.so").as_deref(),
            Some(&b"x64"[..])
        );
        // The config names its writer: `bundletool` refuses a bundle without a version.
        let config = data("BundleConfig.pb").unwrap();

        assert_eq!(config[0], 0x0a);
        assert_eq!(config[2], 0x12);
        assert_eq!(&config[4..], WRITER_VERSION.as_bytes());
        assert_eq!(config[1] as usize, config.len() - 2);
    }

    #[test]
    fn a_link_without_a_manifest_is_an_error() {
        let none = zip::write(&[Entry::stored("resources.pb", b"table").unwrap()]).unwrap();

        assert!(assemble(&none, &[]).is_err());
    }
}
