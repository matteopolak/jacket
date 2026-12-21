//! `jacket build --target ios` and `--target ios-simulator`: builds the project as an iOS
//! executable and packs it, with an `Info.plist` and the project's resources, into an `.app`
//! folder (`docs/targets/ios.md`).
//!
//! The pieces are Xcode's: its iOS SDK, which `jaic` links against, and `codesign`. A simulator
//! app is signed ad hoc, which the simulator accepts. An app for a device is signed with the
//! identity and provisioning profile the developer names; jacket never makes either.
mod plist;

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use jacket_config::env::{IOS_IDENTITY, IOS_PROFILE};

use crate::compile::{self, Context};

/// The iOS release apps are built to run on: jaic's `IOS_MIN_VERSION`.
const MIN_OS: &str = jaic::target::IOS_MIN_VERSION;

/// What the app is built to run on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    /// An iPhone or iPad (`--target ios`).
    Device,
    /// The simulator on this Mac (`--target ios-simulator`).
    Simulator,
}

impl Kind {
    /// The `--target` word that selects it, and the name of its output folder.
    const fn word(self) -> &'static str {
        match self {
            Kind::Device => "ios",
            Kind::Simulator => "ios-simulator",
        }
    }
}

/// What `args` ask to build for.
fn kind(args: &[OsString]) -> Option<Kind> {
    [Kind::Device, Kind::Simulator]
        .into_iter()
        .find(|kind| crate::target_words::selected(args, kind.word()))
}

/// Whether `args` ask for an iOS target (`--target ios`, `--target ios-simulator`).
pub(crate) fn selected(args: &[OsString]) -> bool {
    kind(args).is_some()
}

/// `args` for `jacket check --target ios`: the target becomes `-os ios`. Nothing is linked, so
/// no Xcode is needed.
pub(crate) fn for_check(args: &[OsString]) -> Vec<OsString> {
    let Some(kind) = kind(args) else {
        return args.to_vec();
    };

    crate::target_words::replace(args, kind.word(), &["-os", "ios"])
}

/// The LLVM triple of an app for `kind`: the simulator runs the CPU of this Mac.
fn triple(kind: Kind) -> String {
    let arch = match (kind, std::env::consts::ARCH) {
        (Kind::Device, _) | (Kind::Simulator, "aarch64") => "arm64",
        (Kind::Simulator, other) => other,
    };

    match kind {
        Kind::Device => format!("{arch}-apple-ios{MIN_OS}"),
        Kind::Simulator => format!("{arch}-apple-ios{MIN_OS}-simulator"),
    }
}

/// `jacket build --target ios`.
pub(crate) fn build(args: &[OsString], ctx: &Context) -> std::process::ExitCode {
    match try_build(args, ctx) {
        Ok(app) => {
            crate::status::row("app", crate::shown::path(&app, ctx.cwd));
            std::process::ExitCode::SUCCESS
        }
        Err(message) => crate::commands::fail(message),
    }
}

fn run(what: &str, command: &mut Command) -> Result<std::process::Output, String> {
    let output = command.output().map_err(|e| {
        format!(
            "could not start {what} (`{}`): {e}",
            command.get_program().to_string_lossy()
        )
    })?;

    if output.status.success() {
        Ok(output)
    } else {
        Err(format!(
            "{what} failed\n{}{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr)
        ))
    }
}

/// What signs a device app: an identity from the developer's keychain and the provisioning
/// profile that names the app and its devices.
struct Signing {
    identity: OsString,
    profile: PathBuf,
}

/// The identity and profile of a device build, or what is missing and how to get it. Jacket never
/// creates either: a certificate and a profile belong to the developer's Apple account.
fn device_signing(
    identity: Option<OsString>,
    profile: Option<OsString>,
    project: &Path,
) -> Result<Signing, String> {
    let identity = identity.ok_or_else(|| {
        format!(
            "an app for an iOS device needs a code-signing identity: set {} to the name of one \
             (`security find-identity -v -p codesigning` lists the ones in your keychain)\n\
             help: jacket never makes certificates or provisioning profiles; make them in Xcode or \
             at developer.apple.com, or build for the simulator with `--target ios-simulator` \
             (docs/targets/ios.md)",
            IOS_IDENTITY.name
        )
    })?;
    let profile = profile.map_or_else(
        || project.join("ios").join("embedded.mobileprovision"),
        PathBuf::from,
    );

    if !profile.is_file() {
        return Err(format!(
            "an app for an iOS device needs a provisioning profile: {} is not a file\n\
             help: download the profile of the app from your Apple developer account, then put it \
             in `ios/embedded.mobileprovision` or set {} to it (docs/targets/ios.md)",
            profile.display(),
            IOS_PROFILE.name
        ));
    }

    Ok(Signing {
        identity,
        profile,
    })
}

fn try_build(args: &[OsString], ctx: &Context) -> Result<PathBuf, String> {
    let kind = kind(args).ok_or("no iOS target in the arguments")?;
    let Some(loaded) = ctx.loaded else {
        return Err(format!(
            "`--target {}` builds a project: run it where a jacket.toml is",
            kind.word()
        ));
    };

    if !cfg!(target_os = "macos") {
        return Err(format!(
            "`--target {}` needs Xcode's iOS SDK, which only a Mac has: build on a Mac",
            kind.word()
        ));
    }

    // The SDK first: the compile would find it missing only after it has run.
    jaic_toolchain::apple::ios_sdk(&jaic_toolchain::System, kind == Kind::Simulator)
        .map_err(|missing| missing.to_string())?;

    let project = loaded.dir();
    let signing = match kind {
        Kind::Device => Some(device_signing(
            IOS_IDENTITY.non_empty(),
            IOS_PROFILE.non_empty(),
            project,
        )?),
        Kind::Simulator => None,
    };
    let jaic = crate::tools::locate(crate::tools::JAIC, "jacket build")?;
    let name = crate::android::project_name(loaded);
    let (bundle_id, executable) = plist::identifiers(&name);
    let folder = crate::output::folder(project, Some(&loaded.config), ctx.cwd);
    let out = folder.join("out").join(kind.word()).join(&ctx.profile.name);
    let stage = folder
        .join("cache")
        .join(kind.word())
        .join(&ctx.profile.name);
    let rest = crate::target_words::replace(args, kind.word(), &[]);

    for dir in [&out, &stage] {
        std::fs::create_dir_all(dir)
            .map_err(|e| format!("cannot write `{}`: {e}", dir.display()))?;
    }

    let mut argv = compile::jaic_argv(false, &rest, ctx)?;

    argv.extend([
        "-target".into(),
        triple(kind).into(),
        "-exe".into(),
        executable.clone().into(),
    ]);
    argv.extend(["-output_path".into(), stage.clone().into()]);
    argv.extend(["-intermediate_path".into(), stage.join("obj").into()]);
    std::fs::create_dir_all(stage.join("obj")).map_err(|e| e.to_string())?;
    crate::status::row("building", triple(kind));

    let mut env = vec![(jacket_config::env::PROJECT.name, OsString::from(&name))];

    env.extend(crate::tools::driver_env());
    let code = crate::tools::status(jaic.as_os_str(), &argv, &env)
        .map_err(|e| format!("could not start `jaic`: {e}"))?;

    if code != 0 {
        return Err(format!("`jaic` failed for {}", triple(kind)));
    }

    // A new bundle each time: a file the project no longer has is not left in an old one.
    let app = out.join(format!("{executable}.app"));

    if app.exists() {
        std::fs::remove_dir_all(&app)
            .map_err(|e| format!("cannot remove the old `{}`: {e}", app.display()))?;
    }

    std::fs::create_dir_all(&app).map_err(|e| format!("cannot write `{}`: {e}", app.display()))?;
    std::fs::copy(stage.join(&executable), app.join(&executable))
        .map_err(|e| format!("cannot copy the program into `{}`: {e}", app.display()))?;

    let ios = project.join("ios");
    let own_plist = ios.join("Info.plist");

    if own_plist.is_file() {
        std::fs::copy(&own_plist, app.join("Info.plist")).map_err(|e| e.to_string())?;
    } else {
        std::fs::write(
            app.join("Info.plist"),
            plist::generate(&plist::Identity {
                bundle_id: &bundle_id,
                name: &name,
                executable: &executable,
                minimum_os: MIN_OS,
                simulator: kind == Kind::Simulator,
            }),
        )
        .map_err(|e| e.to_string())?;
    }

    if ios.join("Resources").is_dir() {
        copy_tree(&ios.join("Resources"), &app)?;
    }

    sign(&app, signing.as_ref(), &stage)?;
    Ok(app)
}

/// Copies the files and folders of `from` into `to`, keeping their names.
fn copy_tree(from: &Path, to: &Path) -> Result<(), String> {
    for entry in
        std::fs::read_dir(from).map_err(|e| format!("cannot read `{}`: {e}", from.display()))?
    {
        let entry = entry.map_err(|e| e.to_string())?;
        let target = to.join(entry.file_name());

        if entry.path().is_dir() {
            std::fs::create_dir_all(&target)
                .map_err(|e| format!("cannot write `{}`: {e}", target.display()))?;
            copy_tree(&entry.path(), &target)?;
        } else {
            std::fs::copy(entry.path(), &target)
                .map_err(|e| format!("cannot copy `{}`: {e}", entry.path().display()))?;
        }
    }

    Ok(())
}

/// Signs `app`: ad hoc without `signing` (the simulator takes that), else with the identity,
/// carrying the profile and the entitlements it grants.
fn sign(app: &Path, signing: Option<&Signing>, stage: &Path) -> Result<(), String> {
    let mut codesign = Command::new("codesign");

    codesign.args(["--force", "--timestamp=none", "--sign"]);

    let Some(signing) = signing else {
        codesign.arg("-").arg(app);
        return run(
            "`codesign` (Xcode's command-line tools sign the app)",
            &mut codesign,
        )
        .map(drop);
    };

    std::fs::copy(&signing.profile, app.join("embedded.mobileprovision"))
        .map_err(|e| format!("cannot copy the provisioning profile: {e}"))?;

    // The profile is a signed message holding a property list; its `Entitlements` are what the
    // app may ask the system for, and what the signature must carry.
    let decoded = stage.join("profile.plist");
    let entitlements = stage.join("entitlements.plist");

    run(
        "`security cms` (reads the provisioning profile)",
        Command::new("security")
            .args(["cms", "-D", "-i"])
            .arg(&signing.profile)
            .arg("-o")
            .arg(&decoded),
    )?;
    run(
        "`plutil` (reads the profile's entitlements)",
        Command::new("plutil")
            .args(["-extract", "Entitlements", "xml1", "-o"])
            .arg(&entitlements)
            .arg(&decoded),
    )?;
    codesign
        .arg(&signing.identity)
        .arg("--entitlements")
        .arg(&entitlements)
        .arg(app);
    run(
        "`codesign` (signs the app with your identity)",
        &mut codesign,
    )
    .map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(words: &[&str]) -> Vec<OsString> {
        words.iter().map(OsString::from).collect()
    }

    #[test]
    fn both_ios_targets_are_found_and_not_after_the_programs_words() {
        assert_eq!(kind(&args(&["--target", "ios"])), Some(Kind::Device));
        assert_eq!(
            kind(&args(&["-o", "-target=ios-simulator"])),
            Some(Kind::Simulator)
        );
        assert_eq!(kind(&args(&["--target", "android"])), None);
        assert!(!selected(&args(&["--", "--target", "ios"])));
    }

    #[test]
    fn a_check_gets_the_ios_os_in_place_of_either_target() {
        assert_eq!(
            for_check(&args(&["a.jai", "--target", "ios-simulator", "-quiet"])),
            args(&["a.jai", "-os", "ios", "-quiet"])
        );
        assert_eq!(for_check(&args(&["-target=ios"])), args(&["-os", "ios"]));
    }

    #[test]
    fn the_triples_are_the_devices_and_the_simulator_of_this_mac() {
        assert_eq!(triple(Kind::Device), "arm64-apple-ios16.0");
        assert!(triple(Kind::Simulator).ends_with("-apple-ios16.0-simulator"));
    }

    #[test]
    fn a_device_build_without_an_identity_says_how_to_name_one() {
        let message = device_signing(None, None, Path::new("/nowhere"))
            .err()
            .unwrap_or_default();

        assert!(message.contains("JACKET_IOS_IDENTITY"), "{message}");
        assert!(message.contains("never makes certificates"), "{message}");
        assert!(message.contains("--target ios-simulator"), "{message}");
    }

    #[test]
    fn a_device_build_without_a_profile_says_where_it_looked() {
        let message = device_signing(Some("Me".into()), None, Path::new("/nowhere"))
            .err()
            .unwrap_or_default();

        assert!(
            message.contains("/nowhere/ios/embedded.mobileprovision"),
            "{message}"
        );
        assert!(message.contains("JACKET_IOS_PROFILE"), "{message}");

        let given = device_signing(
            Some("Me".into()),
            Some("/gone.mobileprovision".into()),
            Path::new("/p"),
        )
        .err()
        .unwrap_or_default();

        assert!(given.contains("/gone.mobileprovision"), "{given}");
    }
}
