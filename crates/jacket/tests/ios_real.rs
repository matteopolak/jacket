//! `jacket build --target ios-simulator` and the iOS target of `jaic` against a real Xcode: the hello sample is built
//! for the simulator as an `.app`, and for a device as a program, and Apple's own tools (`vtool`, `plutil`,
//! `codesign`) accept what comes out. With a simulator runtime installed the app is run, and its log lines and its
//! screen are checked.
//!
//! The tools come from the Xcode `xcode-select` names. Without one a test says what is missing and how to get it, and
//! on a host that requires its tools (`JACKET_TEST_REQUIRE_TOOLS`) it fails.
#![cfg(target_os = "macos")]
use std::path::{Path, PathBuf};
use std::process::Command;

use test_support::{TempDir, toolchain};

const INSTALL_HINT: &str = "install Xcode with an iOS platform (`xcodebuild -downloadPlatform iOS`) and select it with \
`xcode-select -s /Applications/Xcode.app` (docs/targets/ios.md)";

/// The iOS SDKs of the selected Xcode, or `None` after a note on a host that may skip.
fn xcode() -> Option<()> {
    let sdk = |name: &str| {
        let out = Command::new("xcrun")
            .args(["--sdk", name, "--show-sdk-path"])
            .output()
            .ok()?;

        out.status.success().then_some(out.stdout)
    };

    if sdk("iphoneos").is_none() || sdk("iphonesimulator").is_none() {
        toolchain::unavailable("Xcode's iOS SDKs", INSTALL_HINT);

        return None;
    }

    toolchain::require("vtool")?;
    toolchain::require("codesign")?;
    toolchain::require("plutil")?;

    Some(())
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

/// A copy of the hello sample in a folder of its own.
fn sample(name: &str) -> (TempDir, PathBuf) {
    let jacket = Path::new(env!("CARGO_BIN_EXE_jacket"));
    let _ = toolchain::paired_jaic(jacket);
    let root = TempDir::new(name);
    let project = root.join("hello");

    std::fs::create_dir_all(&project).unwrap();

    for file in ["jacket.toml", "main.jai"] {
        std::fs::copy(
            test_support::repo::path("examples/ios-hello").join(file),
            project.join(file),
        )
        .unwrap();
    }

    (root, project)
}

/// `jacket` run in `project` with `args`.
fn jacket(project: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_jacket"));

    command
        .args(args)
        .current_dir(project)
        .env("JAIC_STDLIB", test_support::repo::stdlib());
    command
}

/// What `vtool -show-build` says about the Mach-O file: the platform and the oldest OS.
fn build_version(file: &Path) -> (String, String) {
    let text = run(Command::new("vtool").arg("-show-build").arg(file));
    let field = |name: &str| {
        text.lines()
            .find_map(|line| line.trim().strip_prefix(name))
            .map_or_else(
                || panic!("no `{name}` in\n{text}"),
                |value| value.trim().to_string(),
            )
    };

    (field("platform"), field("minos"))
}

fn property_list(file: &Path) -> serde_json::Value {
    let json = run(Command::new("plutil")
        .args(["-convert", "json", "-o", "-"])
        .arg(file));

    serde_json::from_str(&json).unwrap()
}

#[test]
fn the_simulator_app_has_the_bundle_layout_a_platform_and_an_ad_hoc_signature() {
    if xcode().is_none() {
        return;
    }

    let (_root, project) = sample("ios-simulator-app");

    run(&mut jacket(
        &project,
        &["build", "--target", "ios-simulator"],
    ));

    let app = project.join("target/out/ios-simulator/debug/hello.app");

    assert!(app.join("hello").is_file(), "no program in the bundle");
    assert!(
        app.join("_CodeSignature").is_dir(),
        "the bundle is not signed"
    );

    let plist = property_list(&app.join("Info.plist"));

    assert_eq!(plist["CFBundleIdentifier"], "dev.jacket.hello");
    assert_eq!(plist["CFBundleExecutable"], "hello");
    assert_eq!(plist["CFBundlePackageType"], "APPL");
    assert_eq!(plist["MinimumOSVersion"], "16.0");
    assert_eq!(plist["CFBundleSupportedPlatforms"][0], "iPhoneSimulator");
    // The scene UIKit requires of an app built with a current SDK, named after the class `Extensions/iOS_App` makes.
    assert_eq!(
        plist["UIApplicationSceneManifest"]["UISceneConfigurations"]["UIWindowSceneSessionRoleApplication"]
            [0]["UISceneDelegateClassName"],
        "JaiSceneDelegate"
    );

    let (platform, minos) = build_version(&app.join("hello"));

    assert_eq!(platform, "IOSSIMULATOR");
    assert_eq!(minos, "16.0");

    // The signature is the one `codesign` itself checks, and it is ad hoc: no identity signed it.
    run(Command::new("codesign")
        .args(["--verify", "--strict"])
        .arg(&app));

    let signed = run(Command::new("codesign").arg("-dv").arg(&app));

    assert!(signed.contains("Signature=adhoc"), "{signed}");
}

#[test]
fn a_device_program_is_an_arm64_ios_executable() {
    if xcode().is_none() {
        return;
    }

    let (root, project) = sample("ios-device-program");
    let program = root.join("hello-device");

    run(Command::new(toolchain::built_jaic())
        .arg(project.join("main.jai"))
        .args(["-os", "ios", "-cpu", "arm64", "-exe"])
        .arg(&program)
        .env("JAIC_STDLIB", test_support::repo::stdlib()));

    let (platform, minos) = build_version(&program);

    assert_eq!(platform, "IOS");
    assert_eq!(minos, "16.0");

    let info = run(Command::new("file").arg(&program));

    assert!(info.contains("arm64"), "{info}");
}

#[test]
fn a_device_build_without_a_signing_identity_stops_and_says_how_to_name_one() {
    if xcode().is_none() {
        return;
    }

    let (_root, project) = sample("ios-device-unsigned");
    let out = jacket(&project, &["build", "--target", "ios"])
        .env_remove("JACKET_IOS_IDENTITY")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr);

    assert!(!out.status.success(), "{text}");
    assert!(text.contains("JACKET_IOS_IDENTITY"), "{text}");
    assert!(text.contains("never makes certificates"), "{text}");
    assert!(
        !project.join("target/out/ios").exists(),
        "an app was made without an identity"
    );
}

#[test]
fn a_missing_xcode_stops_the_build_with_how_to_install_it() {
    let (_root, project) = sample("ios-no-xcode");
    let out = jacket(&project, &["build", "--target", "ios-simulator"])
        .env("DEVELOPER_DIR", "/nonexistent-xcode")
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&out.stderr);

    assert!(!out.status.success(), "{text}");
    assert!(text.contains("iPhoneSimulator.platform"), "{text}");
    assert!(text.contains("xcodebuild -downloadPlatform iOS"), "{text}");
}

#[test]
fn the_app_runs_in_the_simulator_logs_its_lines_and_draws() {
    if xcode().is_none() {
        return;
    }

    // `simctl` lists no device without a runtime: the smoke script says so, and a host may skip.
    let runtimes = run(Command::new("xcrun").args(["simctl", "list", "runtimes", "available"]));

    if !runtimes.contains("iOS ") {
        toolchain::unavailable("an iOS simulator runtime", INSTALL_HINT);

        return;
    }

    let (_root, project) = sample("ios-simulator-run");

    run(&mut jacket(
        &project,
        &["build", "--target", "ios-simulator"],
    ));

    let app = project.join("target/out/ios-simulator/debug/hello.app");
    let out = Command::new(test_support::repo::path("tools/ci/ios_simulator_smoke.sh"))
        .arg(&app)
        .output()
        .unwrap();
    let text = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );

    assert!(out.status.success(), "{text}");
    assert!(
        text.contains("ok: the app logged every line it should"),
        "{text}"
    );
    assert!(text.contains("ok: the app drew to the screen"), "{text}");
}
