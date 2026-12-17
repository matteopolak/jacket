//! `jacket build --target android`: builds the project for each Android CPU as a shared
//! library and packs them, with the manifest, resources and assets, into a signed APK
//! (`docs/targets/android.md`). With `--bundle` it also writes an Android App Bundle (`.aab`) for
//! the stores, signed with the same debug key by `jarsigner`.
//!
//! The pieces are the Android SDK's `aapt2`, `zipalign` and `apksigner`, and the NDK's clang
//! that `jaic` links with. The APK is signed with the debug key every Android tool shares
//! (`~/.android/debug.keystore`), made with `keytool` when it is missing; a release key is for
//! the tool that publishes the app.
mod bundle;
mod manifest;
mod sdk;
mod zip;

use std::ffi::{OsStr, OsString};
use std::path::{Path, PathBuf};
use std::process::Command;

use jacket_config::Loaded;

use crate::compile::{self, Context};

/// The API level apps are built to run on: jaic's `ANDROID_API_LEVEL`.
const MIN_SDK: u32 = jaic::target::ANDROID_API_LEVEL;

/// What a built app is called on Android and where its CPUs' libraries go in the APK.
const ABIS: [(&str, &str); 2] = [("arm64-v8a", "arm64"), ("x86_64", "x64")];

/// Whether `args` ask for the Android target (`--target android`, `-target android`).
pub(crate) fn selected(args: &[OsString]) -> bool {
    let region = args
        .iter()
        .position(|a| a == "-" || a == "--")
        .unwrap_or(args.len());
    let words = &args[..region];

    words.iter().enumerate().any(|(at, word)| {
        let word = word.to_string_lossy();

        matches!(word.as_ref(), "--target=android" | "-target=android")
            || (matches!(word.as_ref(), "--target" | "-target")
                && words.get(at + 1).is_some_and(|next| next == "android"))
    })
}

/// Whether the build also writes an App Bundle, and `args` without the `--bundle` that asked.
fn take_bundle(args: &[OsString]) -> (bool, Vec<OsString>) {
    let region = args
        .iter()
        .position(|a| a == "-" || a == "--")
        .unwrap_or(args.len());
    let wanted = args[..region].iter().any(|a| a == "--bundle");
    let kept = args
        .iter()
        .enumerate()
        .filter(|&(at, a)| at >= region || a != "--bundle")
        .map(|(_, a)| a.clone())
        .collect();

    (wanted, kept)
}

/// `args` without the `--target android` that chose this build.
fn without_target(args: &[OsString]) -> Vec<OsString> {
    replace_target(args, &[])
}

/// `args` for `jacket check --target android`: the target becomes `-os android`, which is
/// what each CPU of a build gets. Nothing is linked, so no CPU, NDK or SDK is needed.
pub(crate) fn for_check(args: &[OsString]) -> Vec<OsString> {
    replace_target(args, &["-os", "android"])
}

/// `args` with the `--target android` words replaced by `with`.
fn replace_target(args: &[OsString], with: &[&str]) -> Vec<OsString> {
    let region = args
        .iter()
        .position(|a| a == "-" || a == "--")
        .unwrap_or(args.len());
    let mut kept = Vec::new();
    let mut words = args.iter().enumerate();

    while let Some((at, word)) = words.next() {
        let target = at < region
            && match word.to_string_lossy().as_ref() {
                "--target=android" | "-target=android" => true,
                "--target" | "-target" => {
                    let next = args.get(at + 1).is_some_and(|n| n == "android") && at + 1 < region;

                    if next {
                        words.next();
                    }

                    next
                }
                _ => false,
            };

        if target {
            kept.extend(with.iter().map(OsString::from));
        } else {
            kept.push(word.clone());
        }
    }

    kept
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

/// `jacket build --target android`.
pub(crate) fn build(args: &[OsString], ctx: &Context) -> std::process::ExitCode {
    let (bundle, args) = take_bundle(args);

    match try_build(&args, bundle, ctx) {
        Ok(made) => {
            crate::status::row("apk", crate::shown::path(&made.apk, ctx.cwd));

            if let Some(aab) = &made.aab {
                crate::status::row("aab", crate::shown::path(aab, ctx.cwd));
            }

            std::process::ExitCode::SUCCESS
        }
        Err(message) => crate::commands::fail(message),
    }
}

/// The files a build wrote.
struct Made {
    apk: PathBuf,
    aab: Option<PathBuf>,
}

fn try_build(args: &[OsString], bundle: bool, ctx: &Context) -> Result<Made, String> {
    let Some(loaded) = ctx.loaded else {
        return Err("`--target android` builds a project: run it where a jacket.toml is".into());
    };
    let sdk = sdk::find()?;
    let jaic = crate::tools::locate(crate::tools::JAIC, "jacket build")?;
    let project = loaded.dir();
    let name = project_name(loaded);
    let (package, library) = manifest::identifiers(&name);
    let out = crate::output::folder(project, Some(&loaded.config), ctx.cwd)
        .join("out")
        .join("android")
        .join(&ctx.profile.name);
    let stage = crate::output::folder(project, Some(&loaded.config), ctx.cwd)
        .join("cache")
        .join("android")
        .join(&ctx.profile.name);
    let rest = without_target(args);

    std::fs::create_dir_all(&out).map_err(|e| format!("cannot write `{}`: {e}", out.display()))?;
    std::fs::create_dir_all(&stage)
        .map_err(|e| format!("cannot write `{}`: {e}", stage.display()))?;

    let mut libraries = Vec::new();

    for (abi, cpu) in ABIS {
        let lib_dir = stage.join("lib").join(abi);
        let file = format!("lib{library}.so");
        let mut argv = compile::jaic_argv(false, &rest, ctx)?;

        std::fs::create_dir_all(&lib_dir)
            .map_err(|e| format!("cannot write `{}`: {e}", lib_dir.display()))?;
        argv.extend(
            [
                "-os",
                "android",
                "-cpu",
                cpu,
                "-shared",
                "-exe",
                &file,
                "-output_path",
            ]
            .map(OsString::from),
        );
        argv.push(lib_dir.clone().into());
        argv.extend([
            "-intermediate_path".into(),
            stage.join("obj").join(abi).into(),
        ]);
        std::fs::create_dir_all(stage.join("obj").join(abi)).map_err(|e| e.to_string())?;
        crate::status::row("building", format!("{abi} ({cpu})"));

        let env = [(jacket_config::env::PROJECT.name, OsString::from(&name))];
        let code = crate::tools::status(jaic.as_os_str(), &argv, &env)
            .map_err(|e| format!("could not start `jaic`: {e}"))?;

        if code != 0 {
            return Err(format!("`jaic` failed for {abi}"));
        }

        libraries.push((abi, lib_dir.join(&file)));
    }

    let android = project.join("android");
    let manifest_path = stage.join("AndroidManifest.xml");
    let own_manifest = android.join("AndroidManifest.xml");

    if own_manifest.is_file() {
        std::fs::copy(&own_manifest, &manifest_path).map_err(|e| e.to_string())?;
    } else {
        std::fs::write(
            &manifest_path,
            manifest::generate(&package, &name, &library, sdk.platform >= 31),
        )
        .map_err(|e| e.to_string())?;
    }

    let compiled = stage.join("res.zip");
    let has_res = android.join("res").is_dir();

    if has_res {
        run(
            "`aapt2 compile`",
            Command::new(&sdk.aapt2)
                .arg("compile")
                .arg("--dir")
                .arg(android.join("res"))
                .arg("-o")
                .arg(&compiled),
        )?;
    }

    // `aapt2 link` writes the APK's resources in the form the device reads, or with
    // `--proto-format` in the form a bundle keeps.
    let link = |output: &Path, proto: bool| {
        let mut link = Command::new(&sdk.aapt2);

        link.arg("link")
            .arg("-o")
            .arg(output)
            .arg("--manifest")
            .arg(&manifest_path);
        link.arg("-I").arg(&sdk.android_jar);
        link.args(["--min-sdk-version", &MIN_SDK.to_string()]);
        link.args([
            "--target-sdk-version",
            &sdk.platform.max(MIN_SDK).to_string(),
        ]);
        link.arg("--auto-add-overlay");

        if proto {
            link.arg("--proto-format");
        }

        if android.join("assets").is_dir() {
            link.arg("-A").arg(android.join("assets"));
        }

        if has_res {
            link.arg(&compiled);
        }

        run("`aapt2 link`", &mut link)
    };
    let base = stage.join("base.apk");

    link(&base, false)?;

    let aligned = stage.join("aligned.apk");

    run(
        "`zipalign`",
        Command::new(&sdk.zipalign)
            .args(["-f", "4"])
            .arg(&base)
            .arg(&aligned),
    )?;

    let contents = std::fs::read(&aligned).map_err(|e| e.to_string())?;
    let blobs = libraries
        .iter()
        .map(|(abi, path)| {
            std::fs::read(path)
                .map(|data| (format!("lib/{abi}/lib{library}.so"), data))
                .map_err(|e| format!("cannot read `{}`: {e}", path.display()))
        })
        .collect::<Result<Vec<_>, _>>()?;
    let files: Vec<zip::Stored> = blobs
        .iter()
        .map(|(name, data)| zip::Stored {
            name,
            data,
            align: 16384,
        })
        .collect();
    let unsigned = stage.join("unsigned.apk");

    std::fs::write(&unsigned, zip::append_stored(&contents, &files)?).map_err(|e| e.to_string())?;

    let key = debug_key()?;
    let apk = out.join(format!("{library}.apk"));

    run(
        "`apksigner sign`",
        Command::new(&sdk.apksigner)
            .arg("sign")
            .arg("--ks")
            .arg(&key)
            .args(["--ks-pass", "pass:android", "--key-pass", "pass:android"])
            .arg("--out")
            .arg(&apk)
            .arg(&unsigned),
    )?;

    let aab = if bundle {
        let proto = stage.join("base-proto.zip");

        link(&proto, true)?;

        let bytes = bundle::assemble(&std::fs::read(&proto).map_err(|e| e.to_string())?, &blobs)?;
        let unsigned = stage.join("unsigned.aab");
        let aab = out.join(format!("{library}.aab"));

        std::fs::write(&unsigned, bytes).map_err(|e| e.to_string())?;
        sign_bundle(&key, &unsigned, &aab)?;
        Some(aab)
    } else {
        None
    };

    Ok(Made {
        apk,
        aab,
    })
}

/// Signs `unsigned` into `signed` with the debug key. Bundles are signed with `jarsigner`, a
/// JDK tool, not `apksigner`: the store re-signs what its users receive.
fn sign_bundle(key: &Path, unsigned: &Path, signed: &Path) -> Result<(), String> {
    run(
        "`jarsigner` (a JDK signs the bundle; install one, for example `apt install default-jdk-headless`)",
        Command::new("jarsigner")
            .arg("-keystore")
            .arg(key)
            .args(["-storepass", "android", "-keypass", "android"])
            .args(["-sigalg", "SHA256withRSA", "-digestalg", "SHA-256"])
            .arg("-signedjar")
            .arg(signed)
            .arg(unsigned)
            .arg("androiddebugkey"),
    )
    .map(drop)
}

/// The name of the project: `[package] name`, else its folder's.
fn project_name(loaded: &Loaded) -> String {
    loaded
        .config
        .package
        .name
        .clone()
        .or_else(|| {
            loaded
                .dir()
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
        })
        .unwrap_or_else(|| "app".into())
}

/// The debug keystore (`~/.android/debug.keystore`), made with `keytool` when it is missing.
fn debug_key() -> Result<PathBuf, String> {
    let home = jacket_config::env::HOME
        .non_empty()
        .map(PathBuf::from)
        .ok_or("cannot find the home folder to keep the debug key in")?;
    let key = home.join(".android").join("debug.keystore");

    if key.is_file() {
        return Ok(key);
    }

    std::fs::create_dir_all(key.parent().unwrap_or(Path::new(".")))
        .map_err(|e| format!("cannot write `{}`: {e}", key.display()))?;
    run_keytool(&key)?;
    Ok(key)
}

fn run_keytool(key: &Path) -> Result<(), String> {
    let program: &OsStr = "keytool".as_ref();

    run(
        "`keytool` (a JDK makes the debug key)",
        Command::new(program)
            .args(["-genkeypair", "-keystore"])
            .arg(key)
            .args([
                "-storepass",
                "android",
                "-keypass",
                "android",
                "-alias",
                "androiddebugkey",
                "-keyalg",
                "RSA",
                "-keysize",
                "2048",
                "-validity",
                "10000",
                "-dname",
                "CN=Android Debug,O=Android,C=US",
            ]),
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
    fn the_android_target_is_found_in_either_spelling() {
        assert!(selected(&args(&["--target", "android"])));
        assert!(selected(&args(&["-o", "-target=android"])));
        assert!(!selected(&args(&["--target", "pico"])));
        // After `--` the words are the program's.
        assert!(!selected(&args(&["--", "--target", "android"])));
    }

    #[test]
    fn the_bundle_flag_is_taken_out_before_the_program_s_words() {
        assert_eq!(
            take_bundle(&args(&["a.jai", "--bundle", "-quiet"])),
            (true, args(&["a.jai", "-quiet"]))
        );
        assert_eq!(
            take_bundle(&args(&["--", "--bundle"])),
            (false, args(&["--", "--bundle"]))
        );
    }

    #[test]
    fn a_check_gets_the_android_os_in_place_of_the_target() {
        assert_eq!(
            for_check(&args(&["a.jai", "--target", "android", "-quiet"])),
            args(&["a.jai", "-os", "android", "-quiet"])
        );
        assert_eq!(
            for_check(&args(&["-target=android"])),
            args(&["-os", "android"])
        );
        // After `--` the words are the program's.
        assert_eq!(
            for_check(&args(&["--", "--target", "android"])),
            args(&["--", "--target", "android"])
        );
    }

    #[test]
    fn the_target_is_dropped_and_the_rest_kept() {
        assert_eq!(
            without_target(&args(&["a.jai", "--target", "android", "-o"])),
            args(&["a.jai", "-o"])
        );
        assert_eq!(
            without_target(&args(&["--target=android", "-quiet"])),
            args(&["-quiet"])
        );
    }
}
