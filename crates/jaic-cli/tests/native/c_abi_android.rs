//! Ours: C `long double` on x86-64 Android, which is binary128 there: an argument or result
//! travels in one `xmm` register (psABI 3.2.3, SSE and SSEUP), as Clang passes it for
//! `x86_64-linux-android`. The programs are linked statically against the NDK's bionic, so they
//! run on this Linux kernel without Android's dynamic linker. An Android program writes its
//! output to the system log, which has no static library and no daemon here: [`static_liblog`]
//! stands in, and [`logged`] is what a test expects of it.
use std::path::{Path, PathBuf};

use jaic_toolchain::android::find_ndk;
use jaic_toolchain::{Lookup, System};
use test_support::TempDir;

use super::{build_and_run_with, repo_root};

/// A `liblog.a` for `triple` in `dir`, returned as the `-link_arg` that finds it: the NDK ships
/// `liblog` only as a shared library, and logcat is not there to read. Each entry is written as a
/// line, to standard error at the error priority (6) and to standard output below it. It also
/// gives the program the 64-byte-aligned thread-local segment a static arm64 bionic program must
/// have.
pub(super) fn static_liblog(dir: &Path, triple: &str) -> String {
    let lookup = Lookup::new(&System);
    let ndk = find_ndk(&lookup).unwrap_or_else(|m| panic!("{}\n{}", m.what, m.notes.join("\n")));
    let source = "#include <string.h>\n\
         #include <unistd.h>\n\
         __thread __attribute__((aligned(64), used)) char tls_alignment;\n\
         int __android_log_write(int priority, const char *tag, const char *text) {\n\
             int fd = priority >= 6 ? 2 : 1;\n\
             if (write(fd, text, strlen(text)) < 0 || write(fd, \"\\n\", 1) < 0) return -1;\n\
             return 1;\n\
         }\n";
    let lib: PathBuf = dir.join(format!("liblog-{triple}"));

    std::fs::create_dir_all(&lib).unwrap();
    std::fs::write(lib.join("log.c"), source).unwrap();

    let target = format!("--target={triple}24");

    for (program, args) in [
        (
            ndk.clang(&lookup).unwrap(),
            // Before API 29 Clang emulates thread locals, which gives the program no segment.
            &[target.as_str(), "-O1", "-fno-emulated-tls", "-c", "log.c"][..],
        ),
        (
            ndk.llvm.join("bin/llvm-ar"),
            &["rcs", "liblog.a", "log.o"][..],
        ),
    ] {
        let out = std::process::Command::new(program)
            .args(args)
            .current_dir(&lib)
            .output()
            .unwrap();

        assert!(
            out.status.success(),
            "{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    format!("-L{}", lib.display())
}

/// What logcat keeps of `stdout`: its lines that are not empty, each as one entry.
pub(super) fn logged(stdout: &str) -> String {
    stdout
        .split('\n')
        .filter(|line| !line.is_empty())
        .map(|line| format!("{line}\n"))
        .collect()
}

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
    let liblog = static_liblog(dir.path(), "x86_64-linux-android");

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
                    "-link_arg",
                    &liblog,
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
