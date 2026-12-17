//! The Android SDK pieces an APK needs: `aapt2`, `zipalign`, `apksigner` and an `android.jar`.
//! The SDK is the folder `ANDROID_HOME` (or `ANDROID_SDK_ROOT`) names; nothing else is searched.
use std::path::{Path, PathBuf};

use jacket_config::env::{ANDROID_HOME, ANDROID_SDK_ROOT};

const INSTALL_HINT: &str = "install the Android SDK command-line tools \
(https://developer.android.com/studio#command-line-tools-only), then run \
`sdkmanager \"build-tools;35.0.0\" \"platforms;android-35\"` and set ANDROID_HOME to the SDK folder \
(docs/targets/android.md)";

/// The tools and platform an APK is built with.
#[derive(Debug, PartialEq, Eq)]
pub(crate) struct Sdk {
    pub aapt2: PathBuf,
    pub zipalign: PathBuf,
    pub apksigner: PathBuf,
    /// The platform's `android.jar`, which `aapt2` resolves the manifest's attributes against.
    pub android_jar: PathBuf,
    /// The platform's API level.
    pub platform: u32,
}

/// The numbers in a folder name, so `35.0.1` sorts after `34.0.0` and `9.0.0`.
fn version_key(name: &str) -> Vec<u32> {
    name.split(|c: char| !c.is_ascii_digit())
        .filter_map(|part| part.parse().ok())
        .collect()
}

/// The folders of `dir`, newest version first.
fn newest_first(dir: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.is_dir())
        .collect();

    found.sort_by_key(|path| {
        std::cmp::Reverse(version_key(
            &path.file_name().unwrap_or_default().to_string_lossy(),
        ))
    });
    found
}

/// The SDK at `home`: the newest build tools that have all three programs, and the newest
/// platform that has an `android.jar`.
pub(crate) fn at(home: &Path) -> Result<Sdk, String> {
    let tool = |dir: &Path, name: &str| {
        [
            name.to_string(),
            format!("{name}.exe"),
            format!("{name}.bat"),
        ]
        .into_iter()
        .map(|file| dir.join(file))
        .find(|path| path.is_file())
    };
    let tools = newest_first(&home.join("build-tools"))
        .into_iter()
        .find_map(|dir| {
            Some((
                tool(&dir, "aapt2")?,
                tool(&dir, "zipalign")?,
                tool(&dir, "apksigner")?,
            ))
        });
    let Some((aapt2, zipalign, apksigner)) = tools else {
        return Err(format!(
            "`{}` has no build-tools with aapt2, zipalign and apksigner\nnote: {INSTALL_HINT}",
            home.display()
        ));
    };
    let platform = newest_first(&home.join("platforms"))
        .into_iter()
        .find_map(|dir| {
            let level = dir
                .file_name()?
                .to_str()?
                .strip_prefix("android-")?
                .parse::<u32>()
                .ok()?;
            let jar = dir.join("android.jar");

            jar.is_file().then_some((level, jar))
        });
    let Some((platform, android_jar)) = platform else {
        return Err(format!(
            "`{}` has no platform with an android.jar\nnote: {INSTALL_HINT}",
            home.display()
        ));
    };

    Ok(Sdk {
        aapt2,
        zipalign,
        apksigner,
        android_jar,
        platform,
    })
}

/// The SDK `ANDROID_HOME` or `ANDROID_SDK_ROOT` names.
pub(crate) fn find() -> Result<Sdk, String> {
    let named = [ANDROID_HOME, ANDROID_SDK_ROOT]
        .into_iter()
        .find_map(|var| {
            var.non_empty()
                .map(|value| (var.name, PathBuf::from(value)))
        });

    match named {
        Some((_, home)) if home.is_dir() => at(&home),
        Some((name, home)) => Err(format!(
            "{name} names `{}`, which is not a folder\nnote: {INSTALL_HINT}",
            home.display()
        )),
        None => Err(format!(
            "no Android SDK: neither ANDROID_HOME nor ANDROID_SDK_ROOT is set\nnote: {INSTALL_HINT}"
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, "").unwrap();
    }

    #[test]
    fn the_newest_complete_build_tools_and_platform_win() {
        let dir = test_support::TempDir::new("android-sdk");
        let home = dir.path();

        for version in ["9.0.0", "34.0.0"] {
            for tool in ["aapt2", "zipalign", "apksigner"] {
                touch(&home.join("build-tools").join(version).join(tool));
            }
        }

        // The newest build-tools lack `apksigner`, so they are passed over.
        touch(&home.join("build-tools/35.0.0/aapt2"));
        touch(&home.join("platforms/android-33/android.jar"));
        touch(&home.join("platforms/android-35/android.jar"));
        // A platform without its jar is not one.
        std::fs::create_dir_all(home.join("platforms/android-36")).unwrap();

        let sdk = at(home).unwrap();

        assert_eq!(sdk.aapt2, home.join("build-tools/34.0.0/aapt2"));
        assert_eq!(sdk.platform, 35);
        assert_eq!(
            sdk.android_jar,
            home.join("platforms/android-35/android.jar")
        );
    }

    #[test]
    fn a_folder_with_nothing_says_how_to_install() {
        let dir = test_support::TempDir::new("android-empty-sdk");
        let error = at(dir.path()).unwrap_err();

        assert!(error.contains("no build-tools"), "{error}");
        assert!(error.contains("sdkmanager"), "{error}");
    }

    #[test]
    fn versions_compare_by_number() {
        assert!(version_key("35.0.1") > version_key("9.0.0"));
        assert!(version_key("34.0.0") < version_key("34.0.1"));
    }
}
