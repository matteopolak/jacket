//! `jacket build --target android` writes a signed APK holding a library for each CPU.
//!
//! The NDK is a stand-in whose clang copies the first object to the output instead of linking
//! it: what is under test is jacket's and jaic's side (the Android code generation, the link
//! command, the packaging and signing), not bionic, which only a real NDK has. The SDK tools
//! are the real ones from `ANDROID_HOME`.
#![cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

use test_support::{TempDir, toolchain};

/// Records its arguments, then "links" by copying the first object file to `-o`.
const CLANG: &str = r#"#!/bin/sh
echo "$@" >> "$(dirname "$0")/../../../../../../calls.log"
out=""
first=""
while [ $# -gt 0 ]; do
    case "$1" in
        -o) out="$2"; shift ;;
        *.o) [ -z "$first" ] && first="$1" ;;
    esac
    shift
done
cp "$first" "$out"
"#;

/// The folder the NDK keeps its LLVM in for the machine running the test.
const HOST_TAG: &str = if cfg!(target_os = "macos") {
    "darwin-x86_64"
} else {
    "linux-x86_64"
};

fn fake_ndk(root: &Path) {
    let llvm = root.join("ndk/toolchains/llvm/prebuilt").join(HOST_TAG);
    let bin = llvm.join("bin");

    std::fs::create_dir_all(&bin).unwrap();
    std::fs::create_dir_all(llvm.join("sysroot")).unwrap();
    std::fs::write(bin.join("clang"), CLANG).unwrap();
    std::fs::set_permissions(bin.join("clang"), std::fs::Permissions::from_mode(0o755)).unwrap();
}

/// The Android SDK `ANDROID_HOME` names. Without one the test says it is skipped, and on a host
/// that requires its tools (`JACKET_TEST_REQUIRE_TOOLS`) it fails, so a missing SDK is never a pass.
/// The exception is arm64 Linux: Google ships no build tools for it (`aapt2` is x86-64 only), so
/// there is no SDK to name, and the test says so.
fn sdk() -> Option<std::path::PathBuf> {
    if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
        toolchain::skip("the Android SDK has no build tools for arm64 Linux");

        return None;
    }

    let found = jacket_config::env::ANDROID_HOME
        .non_empty()
        .map(std::path::PathBuf::from)
        .filter(|dir| dir.is_dir());

    if found.is_none() {
        let why = "ANDROID_HOME does not name an Android SDK (docs/targets/android.md says how to install one)";

        assert!(!toolchain::strict(), "{why}");
        toolchain::skip(why);
    }

    found
}

fn tool_output(program: &Path, args: &[&str]) -> String {
    let out = Command::new(program).args(args).output().unwrap();

    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn a_project_builds_into_a_signed_apk_with_both_cpus() {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let (Some(sdk), Some(_)) = (sdk(), toolchain::require("keytool")) else {
        return;
    };

    let root = TempDir::new("android-apk");
    let project = root.join("hello");

    fake_ndk(&root);
    std::fs::create_dir_all(&project).unwrap();
    std::fs::write(
        project.join("jacket.toml"),
        "[project]\nentry = [\"main.jai\"]\n",
    )
    .unwrap();
    std::fs::write(
        project.join("main.jai"),
        "#import \"Basic\";\nmain :: () { print(\"hello\\n\"); }\n",
    )
    .unwrap();

    let home = root.join("home");

    std::fs::create_dir_all(&home).unwrap();

    let built = Command::new(jacket)
        .args(["build", "--target", "android"])
        .current_dir(&project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .env("ANDROID_NDK_HOME", root.join("ndk"))
        .env("ANDROID_HOME", &sdk)
        .env("HOME", &home)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );

    assert!(built.status.success(), "{text}");

    let apk = project.join("target/out/android/debug/hello.apk");

    assert!(apk.is_file(), "{text}");

    let tools = sdk.join("build-tools");
    let newest = std::fs::read_dir(&tools)
        .unwrap()
        .flatten()
        .next()
        .unwrap()
        .path();
    let badging = tool_output(
        &newest.join("aapt2"),
        &["dump", "badging", apk.to_str().unwrap()],
    );

    assert!(
        badging.contains("package: name='dev.jacket.hello'"),
        "{badging}"
    );
    assert!(
        badging.contains("native-code: 'arm64-v8a' 'x86_64'"),
        "{badging}"
    );
    assert!(badging.contains("minSdkVersion:'24'"), "{badging}");

    let verified = Command::new(newest.join("apksigner"))
        .args(["verify", apk.to_str().unwrap()])
        .output()
        .unwrap();

    assert!(
        verified.status.success(),
        "{}",
        String::from_utf8_lossy(&verified.stderr)
    );

    // jaic linked each CPU for its triple with the NDK clang, against the NDK's sysroot.
    let calls = std::fs::read_to_string(root.join("calls.log")).unwrap();

    assert!(
        calls.contains("--target=aarch64-unknown-linux-android24"),
        "{calls}"
    );
    assert!(
        calls.contains("--target=x86_64-unknown-linux-android24"),
        "{calls}"
    );
    assert!(calls.contains("--sysroot="), "{calls}");
    assert!(calls.contains("-shared"), "{calls}");
}

#[test]
fn without_an_ndk_the_build_says_how_to_get_one() {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let Some(sdk) = sdk() else {
        return;
    };
    let root = TempDir::new("android-no-ndk");

    std::fs::write(
        root.join("jacket.toml"),
        "[project]\nentry = [\"main.jai\"]\n",
    )
    .unwrap();
    std::fs::write(root.join("main.jai"), "main :: () {}\n").unwrap();

    let built = Command::new(jacket)
        .args(["build", "--target", "android"])
        .current_dir(&root)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .env("ANDROID_HOME", sdk)
        .env_remove("ANDROID_NDK_HOME")
        .env_remove("ANDROID_NDK_ROOT")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&built.stderr);

    assert!(!built.status.success());
    assert!(text.contains("no Android NDK"), "{text}");
    assert!(text.contains("sdkmanager"), "{text}");
}

#[test]
fn bundle_writes_a_signed_app_bundle_next_to_the_apk() {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let (Some(sdk), Some(_), Some(_), Some(_)) = (
        sdk(),
        toolchain::require("keytool"),
        toolchain::require("jarsigner"),
        toolchain::require("unzip"),
    ) else {
        return;
    };

    let root = TempDir::new("android-aab");
    let project = root.join("hello");

    fake_ndk(&root);
    std::fs::create_dir_all(project.join("android/assets")).unwrap();
    std::fs::write(
        project.join("jacket.toml"),
        "[project]\nentry = [\"main.jai\"]\n",
    )
    .unwrap();
    std::fs::write(
        project.join("main.jai"),
        "#import \"Basic\";\nmain :: () { print(\"hello\\n\"); }\n",
    )
    .unwrap();
    std::fs::write(project.join("android/assets/level.txt"), "one").unwrap();

    let home = root.join("home");

    std::fs::create_dir_all(&home).unwrap();

    let built = Command::new(jacket)
        .args(["build", "--target", "android", "--bundle"])
        .current_dir(&project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .env("ANDROID_NDK_HOME", root.join("ndk"))
        .env("ANDROID_HOME", &sdk)
        .env("HOME", &home)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );

    assert!(built.status.success(), "{text}");

    let out = project.join("target/out/android/debug");
    let aab = out.join("hello.aab");

    assert!(out.join("hello.apk").is_file(), "{text}");
    assert!(aab.is_file(), "{text}");

    // The module's files are where the bundle format keeps them.
    let listing = tool_output(Path::new("unzip"), &["-Z1", aab.to_str().unwrap()]);
    let names: Vec<&str> = listing.lines().collect();

    for wanted in [
        "BundleConfig.pb",
        "base/manifest/AndroidManifest.xml",
        "base/resources.pb",
        "base/assets/level.txt",
        "base/lib/arm64-v8a/libhello.so",
        "base/lib/x86_64/libhello.so",
    ] {
        assert!(
            names.contains(&wanted),
            "{wanted} is missing from {names:?}"
        );
    }

    // The manifest is aapt2's protocol buffer form, not the APK's binary XML or the text.
    assert!(
        !names.contains(&"AndroidManifest.xml") && !names.contains(&"base/AndroidManifest.xml"),
        "{names:?}"
    );

    let verified = tool_output(Path::new("jarsigner"), &["-verify", aab.to_str().unwrap()]);

    assert!(verified.contains("jar verified"), "{verified}");

    // Google's own tool accepts the bundle and splits it for each CPU. It is optional: it is a
    // download (https://github.com/google/bundletool/releases), not part of the SDK.
    let Some(bundletool) = toolchain::optional("bundletool") else {
        return;
    };
    let validated = tool_output(
        &bundletool,
        &["validate", &format!("--bundle={}", aab.display())],
    );

    assert!(validated.contains("Feature module: base"), "{validated}");

    let apks = out.join("hello.apks");
    let key = home.join(".android/debug.keystore");
    let built = Command::new(&bundletool)
        .args([
            "build-apks",
            "--ks-pass=pass:android",
            "--key-pass=pass:android",
        ])
        .args(["--ks-key-alias=androiddebugkey"])
        .arg(format!("--bundle={}", aab.display()))
        .arg(format!("--output={}", apks.display()))
        .arg(format!("--ks={}", key.display()))
        .output()
        .unwrap();

    assert!(
        built.status.success(),
        "{}{}",
        String::from_utf8_lossy(&built.stdout),
        String::from_utf8_lossy(&built.stderr)
    );

    let splits = tool_output(Path::new("unzip"), &["-Z1", apks.to_str().unwrap()]);

    // A device gets the code for its own CPU, not both.
    assert!(splits.contains("splits/base-arm64_v8a.apk"), "{splits}");
    assert!(splits.contains("splits/base-x86_64.apk"), "{splits}");
}
