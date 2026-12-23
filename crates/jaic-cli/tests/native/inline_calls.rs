//! `direct` puts the bodies of `inline` procedures at their calls. Cranelift calls them, so the
//! two must print the same output, stack traces and failure reports, and the interpreter the
//! same output.
use test_support::TempDir;
use test_support::process::checked;

use super::{cranelift_builds_here, exe_path, jaic, repo_root};

#[test]
fn inlined_procedures_behave_as_called_ones() {
    if !cranelift_builds_here()
        || !cfg!(all(
            any(target_os = "linux", target_os = "windows"),
            target_arch = "x86_64"
        ))
    {
        return;
    }

    let source = repo_root().join("tests/compiler/native/inline-calls/main.jai");
    let dir = TempDir::new("inline-calls");
    let expected = checked(jaic!().arg("-interp").arg(&source));

    for debug in [&[][..], &["-no_debug_info"]] {
        let build = |backend: &str| {
            let exe = exe_path(dir.path(), &format!("{backend}{}", debug.len()));

            checked(
                jaic!()
                    .args(["-backend", backend])
                    .args(debug)
                    .arg(&source)
                    .arg("-exe")
                    .arg(&exe),
            );
            exe
        };
        let (called, inlined) = (build("cranelift"), build("direct"));

        // With debug information only the library's procedures are taken.
        if !debug.is_empty() && cfg!(target_os = "linux") {
            let symbols = test_support::toolchain::function_symbols(&inlined);
            let has = |name: &str| symbols.iter().any(|s| s.split('.').next() == Some(name));

            assert!(!has("asked"), "every call says `inline`: {symbols:?}");
            assert!(has("declined"), "its call says `no_inline`: {symbols:?}");
        }

        for case in ["none", "null", "null-unchecked-caller", "bounds"] {
            let run = |exe: &std::path::Path| {
                let out = std::process::Command::new(exe).arg(case).output().unwrap();

                (
                    out.status.success(),
                    String::from_utf8_lossy(&out.stdout).into_owned(),
                    String::from_utf8_lossy(&out.stderr).into_owned(),
                )
            };
            let want = run(&called);

            assert_eq!(want.0, case == "none", "{case}: {want:?}");
            assert!(want.1.starts_with(&expected), "{case}: {want:?}");
            assert_eq!(run(&inlined), want, "{case} {debug:?}");
        }
    }
}
