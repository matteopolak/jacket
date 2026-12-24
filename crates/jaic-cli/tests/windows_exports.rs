//! Ours: an executable with a `#program_export` leaves no import library or export file beside
//! it, whichever linker makes it.

#[cfg(windows)]
mod windows {
    use test_support::toolchain;

    #[test]
    fn an_executable_with_exports_leaves_no_lib_or_exp() {
        // `None` is the linker jaic finds by itself: `link.exe` where Visual Studio is installed.
        for linker in [None, Some("lld-link"), Some("clang-cl")] {
            if let Some(name) = linker
                && toolchain::require(name).is_none()
            {
                continue;
            }

            let dir =
                test_support::TempDir::new(&format!("exports-{}", linker.unwrap_or("default")));

            std::fs::write(
                dir.path().join("program.jai"),
                // The export is not `main`, which the runtime exports itself.
                "#program_export\nexported :: () -> s32 #no_context { return 42; }\nmain :: () {}\n",
            )
            .unwrap();

            let mut command = test_support::jaic!();

            command
                .env("JAIC_STDLIB", test_support::repo::root().join("stdlib"))
                .args(["-quiet", "-exe", "program.exe", "program.jai"])
                .current_dir(dir.path());

            if let Some(name) = linker {
                command.args(["-linker", name]);
            }

            let output = command.output().unwrap();

            assert!(
                output.status.success(),
                "{linker:?}: {}",
                String::from_utf8_lossy(&output.stderr)
            );
            assert!(dir.path().join("program.exe").is_file(), "{linker:?}");

            for extension in ["lib", "exp"] {
                assert!(
                    !dir.path()
                        .join("program")
                        .with_extension(extension)
                        .exists(),
                    "{linker:?} wrote program.{extension}"
                );
            }
        }
    }
}
