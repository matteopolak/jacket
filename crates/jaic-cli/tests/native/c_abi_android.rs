//! Ours: C `long double` on x86-64 Android, which is binary128 there: an argument or result
//! travels in one `xmm` register (psABI 3.2.3, SSE and SSEUP), as Clang passes it for
//! `x86_64-linux-android`. The programs are linked statically against the NDK's bionic, so they
//! run on this Linux kernel without Android's dynamic linker.
use jaic_toolchain::android::find_ndk;
use jaic_toolchain::{Lookup, System};
use test_support::TempDir;

use super::{build_and_run_with, repo_root};

/// The c-long-double fixture's calls into C and callbacks from it, for x86-64 Android with
/// LLVM and with our own code generator. Needs the Android NDK (`ANDROID_NDK_HOME`,
/// docs/targets/android.md); without it the test fails saying how to install it.
#[test]
#[ignore = "needs the Android NDK (docs/targets/android.md); run with --run-ignored all"]
fn c_long_double_on_x86_64_android() {
    let lookup = Lookup::new(&System);
    let ndk = find_ndk(&lookup).unwrap_or_else(|m| panic!("{}\n{}", m.what, m.notes.join("\n")));
    let clang = ndk.clang(&lookup).unwrap();
    let ar = ndk.llvm.join("bin/llvm-ar");
    let fixture = repo_root().join("tests/compiler/native/c-long-double");
    let dir = TempDir::new("native-c-long-double-android");

    for name in [
        "longdouble.c",
        "longdouble.h",
        "types.jai",
        "foreign_calls.jai",
        "callbacks.jai",
    ] {
        std::fs::copy(fixture.join(name), dir.join(name)).unwrap();
    }

    for (program, args) in [
        (
            &clang,
            &[
                "--target=x86_64-linux-android24",
                "-O1",
                "-c",
                "longdouble.c",
            ][..],
        ),
        (&ar, &["rcs", "liblongdouble.a", "longdouble.o"][..]),
    ] {
        let out = std::process::Command::new(program)
            .args(args)
            .current_dir(dir.path())
            .output()
            .unwrap();

        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    let calls = "third 0.333333 wide true\nadd true mix 10.5\nto_double true\nbox 6 tagged 6 true pair true 1\nspill 46.25\nvsum true true\nvmix true 4\n";
    let callbacks = "apply 7.5 true\nbox_apply 4.5\n";

    for backend in ["llvm", "direct"] {
        for (name, expected) in [("foreign_calls", calls), ("callbacks", callbacks)] {
            let output = build_and_run_with(
                &dir.join(format!("{name}.jai")),
                dir.path(),
                &format!("{name}-{backend}"),
                &[
                    "-backend",
                    backend,
                    "-target",
                    "x86_64-linux-android",
                    "-link_arg",
                    "-static",
                ],
            )
            .unwrap_or_else(|e| panic!("{name} with {backend}: {e}"));

            assert_eq!(
                String::from_utf8_lossy(&output.stdout),
                expected,
                "{name} with {backend}"
            );
        }
    }
}
