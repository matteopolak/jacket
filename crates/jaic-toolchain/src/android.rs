//! The linker for programs built for Android: the clang and lld of the NDK, found through
//! `ANDROID_NDK_HOME` or `ANDROID_NDK_ROOT`. Nothing else is searched, so a build never links
//! against an NDK nobody named.
use std::path::{Path, PathBuf};

use jacket_config::env::{ANDROID_NDK_HOME, ANDROID_NDK_ROOT};
use jaic::target::Target;

use crate::found::{Found, Missing, Origin};
use crate::host::Os;
use crate::lookup::Lookup;

/// The pages that say how to get an NDK, as the note of a missing one.
const INSTALL_HINT: &str = "install the Android NDK (r26 or newer) with Android Studio's SDK \
Manager, `sdkmanager \"ndk;27.2.12479018\"` or https://developer.android.com/ndk/downloads, \
then set ANDROID_NDK_HOME to its folder (docs/targets/android.md)";

/// The folder name the NDK gives the LLVM it ships for a machine running `os`. The NDK has one
/// build per OS: the Intel macOS one also runs on Arm Macs.
fn prebuilt_tag(os: Os) -> &'static str {
    match os {
        Os::Linux => "linux-x86_64",
        Os::MacOs => "darwin-x86_64",
        Os::Windows => "windows-x86_64",
    }
}

/// An NDK folder that was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Ndk {
    /// The NDK's root, as the variable named it.
    pub root: PathBuf,
    /// `toolchains/llvm/prebuilt/<host>`: its `bin` has clang and lld, its `sysroot` bionic.
    pub llvm: PathBuf,
    /// The variable that named it.
    pub from: &'static str,
}

impl Ndk {
    /// The NDK's clang driver.
    pub fn clang(&self, lookup: &Lookup) -> Option<PathBuf> {
        lookup.in_dirs(&[self.llvm.join("bin")], "clang")
    }

    /// bionic's headers and libraries.
    pub fn sysroot(&self) -> PathBuf {
        self.llvm.join("sysroot")
    }
}

/// The NDK named by `ANDROID_NDK_HOME`, else `ANDROID_NDK_ROOT`.
pub fn find_ndk(lookup: &Lookup) -> Result<Ndk, Missing> {
    let named = [ANDROID_NDK_HOME, ANDROID_NDK_ROOT]
        .into_iter()
        .find_map(|var| {
            lookup
                .host
                .var(&var)
                .filter(|value| !value.is_empty())
                .map(|value| (var.name, PathBuf::from(value)))
        });
    let Some((from, root)) = named else {
        return Err(Missing::new(
            "no Android NDK: neither ANDROID_NDK_HOME nor ANDROID_NDK_ROOT is set",
            vec![INSTALL_HINT.to_string()],
        ));
    };
    let llvm = root
        .join("toolchains")
        .join("llvm")
        .join("prebuilt")
        .join(prebuilt_tag(lookup.host.os()));
    let ndk = Ndk {
        root,
        llvm,
        from,
    };

    if ndk.clang(lookup).is_none() || !lookup.host.is_dir(&ndk.sysroot()) {
        return Err(Missing::new(
            format!(
                "{from} names `{}`, which is not an Android NDK for this machine: it has no \
                 `{}` with a clang and a sysroot",
                ndk.root.display(),
                Path::new("toolchains/llvm/prebuilt")
                    .join(prebuilt_tag(lookup.host.os()))
                    .display()
            ),
            vec![INSTALL_HINT.to_string()],
        ));
    }

    Ok(ndk)
}

/// The NDK's clang as the program that links `target`: it compiles the C helper a link brings
/// and drives lld, against bionic. Android 16 KiB-page devices need segments aligned to 16 KiB,
/// which is also fine on 4 KiB ones.
pub fn linker(lookup: &Lookup, target: Target) -> Result<Found, Missing> {
    let ndk = find_ndk(lookup)?;
    let Some(clang) = ndk.clang(lookup) else {
        unreachable!("`find_ndk` checked for the clang")
    };

    Ok(Found::new(clang, Origin::System).with_args([
        format!("--target={target}"),
        format!("--sysroot={}", ndk.sysroot().display()),
        "-fuse-ld=lld".to_string(),
        "-Wl,-z,max-page-size=16384".to_string(),
    ]))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::FakeHost;

    fn target() -> Target {
        Target::parse("aarch64-linux-android24").unwrap()
    }

    fn host_with_ndk() -> FakeHost {
        let mut host = FakeHost::debian();

        host.file("/ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/clang");
        host.dir("/ndk/toolchains/llvm/prebuilt/linux-x86_64/sysroot");
        host
    }

    #[test]
    fn no_variable_says_how_to_get_an_ndk() {
        let host = host_with_ndk();
        let error = linker(&Lookup::new(&host), target()).unwrap_err();

        assert!(error.what.contains("ANDROID_NDK_HOME"), "{error}");
        assert!(error.to_string().contains("sdkmanager"), "{error}");
    }

    #[test]
    fn the_ndk_clang_links_for_the_triple_against_its_sysroot() {
        let mut host = host_with_ndk();

        host.set(&ANDROID_NDK_HOME, "/ndk");
        let found = linker(&Lookup::new(&host), target()).unwrap();

        assert_eq!(
            found.program,
            Path::new("/ndk/toolchains/llvm/prebuilt/linux-x86_64/bin/clang")
        );
        let args: Vec<String> = found
            .args
            .iter()
            .map(|a| a.to_string_lossy().replace('\\', "/"))
            .collect();

        assert_eq!(
            args,
            [
                "--target=aarch64-unknown-linux-android24",
                "--sysroot=/ndk/toolchains/llvm/prebuilt/linux-x86_64/sysroot",
                "-fuse-ld=lld",
                "-Wl,-z,max-page-size=16384",
            ]
        );
    }

    #[test]
    fn the_older_variable_is_read_when_the_newer_is_unset() {
        let mut host = host_with_ndk();

        host.set(&ANDROID_NDK_ROOT, "/ndk");
        assert!(find_ndk(&Lookup::new(&host)).is_ok_and(|ndk| ndk.from == "ANDROID_NDK_ROOT"));

        host.set(&ANDROID_NDK_HOME, "/elsewhere");
        let error = find_ndk(&Lookup::new(&host)).unwrap_err();

        assert!(
            error
                .what
                .starts_with("ANDROID_NDK_HOME names `/elsewhere`"),
            "{error}"
        );
    }

    #[test]
    fn a_folder_without_the_llvm_toolchain_is_not_an_ndk() {
        let mut host = FakeHost::debian();

        host.dir("/ndk");
        host.set(&ANDROID_NDK_HOME, "/ndk");
        let error = find_ndk(&Lookup::new(&host)).unwrap_err();

        assert!(error.what.contains("not an Android NDK"), "{error}");
    }
}
