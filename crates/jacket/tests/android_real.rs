//! `jacket build --target android` against a real Android SDK, NDK and bundletool: the hello
//! sample is built for both CPUs as an APK and as an app bundle, and Google's own tools
//! (`apksigner`, `aapt2`, bundletool) accept what comes out.
//!
//! The tools come from the folders `ANDROID_HOME` and `ANDROID_NDK_HOME` name, and the bundletool
//! jar from `BUNDLETOOL_JAR` (or `$ANDROID_HOME/bundletool/bundletool.jar`); `tools/ci/install_android_sdk.py`
//! installs the pinned set. Without them a test says what is missing and how to get it, and on a
//! host that requires its tools (`JACKET_TEST_REQUIRE_TOOLS`) it fails.
#![cfg(unix)]
use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::{TempDir, toolchain};

const INSTALL_HINT: &str = "run tools/ci/install_android_sdk.py and export the ANDROID_HOME, \
ANDROID_NDK_HOME and BUNDLETOOL_JAR it prints (docs/targets/android.md)";

/// What the real build needs.
struct Real {
    sdk: PathBuf,
    ndk: PathBuf,
    bundletool: PathBuf,
}

impl Real {
    /// The SDK, NDK and bundletool, or `None` after a note on a host that may skip. A missing piece
    /// is reported with how to install it and fails the test on a strict host.
    fn find() -> Option<Real> {
        // Google ships no build tools for arm64 Linux, so there is no SDK to name there.
        if cfg!(all(target_os = "linux", target_arch = "aarch64")) {
            toolchain::skip("the Android SDK has no build tools for arm64 Linux");

            return None;
        }

        let folder = |var: &jacket_config::env::Var| {
            var.non_empty()
                .map(PathBuf::from)
                .filter(|dir| dir.is_dir())
        };
        let sdk = folder(&jacket_config::env::ANDROID_HOME);
        let ndk = folder(&jacket_config::env::ANDROID_NDK_HOME);
        let bundletool = jacket_config::env::BUNDLETOOL_JAR
            .non_empty()
            .map(PathBuf::from)
            .or_else(|| sdk.as_ref().map(|s| s.join("bundletool/bundletool.jar")))
            .filter(|jar| jar.is_file());
        let mut missing = Vec::new();

        if sdk.is_none() {
            missing.push("ANDROID_HOME (the Android SDK)");
        }

        if ndk.is_none() {
            missing.push("ANDROID_NDK_HOME (the Android NDK)");
        }

        if bundletool.is_none() {
            missing.push("BUNDLETOOL_JAR (the bundletool jar)");
        }

        if !missing.is_empty() {
            let why = format!(
                "no real Android toolchain: {} not found; {INSTALL_HINT}",
                missing.join(", ")
            );

            assert!(!toolchain::strict(), "{why}");
            toolchain::skip(&why);

            return None;
        }

        // The tools run on Java, and `jacket` makes the debug key with `keytool`.
        let java = toolchain::require("java")?;

        toolchain::require("keytool")?;
        toolchain::require("jarsigner")?;
        let _ = java;

        Some(Real {
            sdk: sdk?,
            ndk: ndk?,
            bundletool: bundletool?,
        })
    }

    /// The newest build-tools program `name`.
    fn build_tool(&self, name: &str) -> PathBuf {
        let mut versions: Vec<PathBuf> = std::fs::read_dir(self.sdk.join("build-tools"))
            .unwrap()
            .flatten()
            .map(|entry| entry.path())
            .collect();

        versions.sort();
        versions.pop().unwrap().join(name)
    }

    fn bundletool(&self, args: &[String]) -> String {
        run(Command::new("java")
            .arg("-jar")
            .arg(&self.bundletool)
            .args(args))
    }
}

/// The output of a command that must succeed.
fn run(command: &mut Command) -> String {
    let out = command.output().unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(out.status.success(), "{command:?} failed:\n{text}");
    text
}

/// A copy of the hello sample, built with `args`, in a folder of its own. Returns the project and
/// the folder `jacket` took as `HOME` (it keeps the debug key there).
fn build_sample(real: &Real, args: &[&str]) -> (TempDir, PathBuf, PathBuf) {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let root = TempDir::new("android-real");
    let project = root.join("hello");
    let home = root.join("home");

    std::fs::create_dir_all(&project).unwrap();
    std::fs::create_dir_all(&home).unwrap();

    for file in ["jacket.toml", "main.jai"] {
        std::fs::copy(
            test_support::repo::path("examples/android-hello").join(file),
            project.join(file),
        )
        .unwrap();
    }

    run(Command::new(jacket)
        .args(["build", "--target", "android"])
        .args(args)
        .current_dir(&project)
        .env("JAIC_STDLIB", test_support::repo::stdlib())
        .env("ANDROID_HOME", &real.sdk)
        .env("ANDROID_NDK_HOME", &real.ndk)
        .env("HOME", &home));

    (root, project, home)
}

/// The machine field of an ELF file's header (`e_machine`).
fn elf_machine(bytes: &[u8]) -> u16 {
    assert_eq!(&bytes[..4], b"\x7fELF");
    // Read byte by byte: these ELF files are for little-endian CPUs whatever the host is.
    u16::from(bytes[18]) | u16::from(bytes[19]) << 8
}

const EM_X86_64: u16 = 62;
const EM_AARCH64: u16 = 183;

fn unzip_entry(archive: &Path, entry: &str) -> Vec<u8> {
    let out = Command::new("unzip")
        .args(["-p"])
        .arg(archive)
        .arg(entry)
        .output()
        .unwrap();

    assert!(
        out.status.success(),
        "{entry} is not in {}",
        archive.display()
    );
    out.stdout
}

#[test]
fn the_apk_is_signed_and_holds_a_library_for_each_cpu() {
    let Some(real) = Real::find() else {
        return;
    };

    if toolchain::require("unzip").is_none() {
        return;
    }

    let (_root, project, _home) = build_sample(&real, &[]);
    let apk = project.join("target/out/android/debug/hello.apk");

    // The signature is the one `apksigner` itself checks.
    let verified = run(Command::new(real.build_tool("apksigner"))
        .args(["verify", "--verbose"])
        .arg(&apk));

    assert!(verified.contains("Verifies"), "{verified}");
    assert!(
        verified.contains("v2 scheme (APK Signature Scheme v2): true"),
        "{verified}"
    );

    let badging = run(Command::new(real.build_tool("aapt2"))
        .args(["dump", "badging"])
        .arg(&apk));

    assert!(
        badging.contains("package: name='dev.jacket.hello'"),
        "{badging}"
    );
    assert!(badging.contains("minSdkVersion:'24'"), "{badging}");
    assert!(
        badging.contains("native-code: 'arm64-v8a' 'x86_64'")
            || badging.contains("native-code: 'x86_64' 'arm64-v8a'"),
        "{badging}"
    );

    // Each library is built for the CPU of the folder it is in.
    assert_eq!(
        elf_machine(&unzip_entry(&apk, "lib/x86_64/libhello.so")),
        EM_X86_64
    );
    assert_eq!(
        elf_machine(&unzip_entry(&apk, "lib/arm64-v8a/libhello.so")),
        EM_AARCH64
    );
}

#[test]
fn the_bundle_validates_and_splits_for_each_cpu() {
    let Some(real) = Real::find() else {
        return;
    };

    if toolchain::require("unzip").is_none() {
        return;
    }

    let (_root, project, home) = build_sample(&real, &["--bundle"]);
    let out = project.join("target/out/android/debug");
    let aab = out.join("hello.aab");

    assert!(out.join("hello.apk").is_file());

    let validated = real.bundletool(&["validate".into(), format!("--bundle={}", aab.display())]);

    assert!(validated.contains("Feature module: base"), "{validated}");
    assert!(
        validated.contains("File: lib/x86_64/libhello.so"),
        "{validated}"
    );
    assert!(
        validated.contains("File: lib/arm64-v8a/libhello.so"),
        "{validated}"
    );

    // `build-apks` splits the bundle for each CPU, signed with the debug key `jacket` made.
    let apks = out.join("hello.apks");

    real.bundletool(&[
        "build-apks".into(),
        format!("--bundle={}", aab.display()),
        format!("--output={}", apks.display()),
        format!("--ks={}", home.join(".android/debug.keystore").display()),
        "--ks-key-alias=androiddebugkey".into(),
        "--ks-pass=pass:android".into(),
        "--key-pass=pass:android".into(),
    ]);

    let listing = run(Command::new("unzip").args(["-Z1"]).arg(&apks));

    for split in ["splits/base-x86_64.apk", "splits/base-arm64_v8a.apk"] {
        assert!(
            listing.lines().any(|name| name == split),
            "{split} is not in\n{listing}"
        );
    }
}
