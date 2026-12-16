//! The layout of an Android App Bundle (`.aab`), from the public format description
//! (<https://developer.android.com/guide/app-bundle/app-bundle-format>).
//!
//! A bundle is a ZIP file of modules. This tool writes the one module every bundle has, `base`:
//!
//! ```text
//! BundleConfig.pb              how the bundle is split into APKs (empty: the defaults)
//! base/manifest/AndroidManifest.xml   the manifest, in aapt2's protocol buffer form
//! base/resources.pb            the compiled resources, in aapt2's protocol buffer form
//! base/res/...                 the files the resources point at
//! base/assets/...              the app's assets
//! base/lib/<abi>/lib<name>.so  a native library for each CPU
//! ```
//!
//! `aapt2 link --proto-format` writes the module's manifest, resources and assets in the shapes of
//! an APK with the protocol buffer encoding; this moves them to where a bundle keeps them.
use super::zip::{self, Entry};

/// The bundle of `proto`, the archive `aapt2 link --proto-format` wrote, and of the native
/// libraries `libraries` (each a path inside the module and its bytes).
pub(crate) fn assemble(proto: &[u8], libraries: &[(String, Vec<u8>)]) -> Result<Vec<u8>, String> {
    let mut files = vec![Entry::stored("BundleConfig.pb", &[])?];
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
            ]
        );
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
        assert_eq!(data("BundleConfig.pb").as_deref(), Some(&b""[..]));
    }

    #[test]
    fn a_link_without_a_manifest_is_an_error() {
        let none = zip::write(&[Entry::stored("resources.pb", b"table").unwrap()]).unwrap();

        assert!(assemble(&none, &[]).is_err());
    }
}
