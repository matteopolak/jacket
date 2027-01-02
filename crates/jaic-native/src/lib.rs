//! Native output without LLVM.
//!
//! The build options code generation takes ([`Options`]), the system linker ([`link`],
//! [`archive`], [`link_wasm`]) and the loader for the code generation backend ([`backend`]).
//! `jaic-llvm` implements the backend; a driver that links it directly never uses the loader,
//! and one that does not link it opens `libjaic_backend` the first time a build needs it.
//!
//! `jaic` compiles to object files with `jaic-llvm` and links them with the system `cc` on macOS and Linux, or a Windows toolchain. It adds the libraries named by `#library` and `#system_library` that foreign symbols actually use.
//!
//! Paths and linker arguments are OS strings all the way to the command line: `-link_arg`, `-linker`,
//! `-sysroot` and `-compiler_rt` are passed through as given, and only the ASCII spellings known here are
//! rewritten.
//!
//! ## Linking a program
//!
//! `NativeBackend` in `crates/jaic-cli/src/backend/native.rs` picks the output path (`-output_path` plus `-exe`, else the metaprogram's `output_path`, else the source stem), apply `-O0..-O3` over the metaprogram's setting, and calls code generation and `link`. A metaprogram can also ask for a shared or static library, an object file, or no output (`jaic::build::OutputType`).
//!
//! `used_libraries` keeps libraries a foreign symbol references plus `link_always` ones. `library_args` (`crates/jaic-native/src/linker.rs`) turns each into linker inputs. On macOS and Linux:
//!
//! - `libc`/`c`: nothing. libm: always `-lm` (without SSE4.1, LLVM turns float rounding into libm calls).
//! - Your own library (`#library "native/own"`): looked up beside the declaring file as `own.a`, `libown.a`, then `own.dylib`/`.so`, `libown.dylib`/`.so`. A static archive wins; a shared library adds `-Wl,-rpath,<dir>`.
//! - Apple framework: `-framework <name>`.
//! - Otherwise `lib<name>.a` in the native-libs directories, else `-l<name>`.
//!
//! An Apple executable also records the rpath `/System/Library/Frameworks`, after every other one, so `dlopen("CoreAudio.framework/CoreAudio")` finds a framework that is only in dyld's cache. A dynamic library records none: its rpaths are searched before those of the program that loads it. `jaic`, `jacket`, `jailsp` and `jailint` record the same rpath (`crates/apple_rpath.rs`, which their `build.rs` includes), for compile-time and interpreted code.
//!
//! On a Mac, a plain executable link for the host skips the `cc` driver and runs the selected Xcode's `ld` itself (`crates/jaic-native/src/apple_ld.rs`, with the Xcode found by `crates/jaic-toolchain/src/apple.rs` in `xcode-select`'s order): `cc` is a shim that starts `clang`, which starts `ld` with the SDK, the platform versions (the running macOS and the SDK's `SDKSettings.json`), `-lSystem` and `libclang_rt.osx.a` filled in. The command is `cc`'s own, argument for argument: `SDKROOT` names the SDK and `MACOSX_DEPLOYMENT_TARGET` the minimum macOS, as they do for `cc`. `cc` links instead when `JAIC_LINKER` is set, for a shared library, a sanitized, coverage or cross build, and when the link has an argument other than `-o`, `-l`, `-L`, `-framework` and `-Wl,` (a driver option). There is no second attempt: when `ld` fails, its message is the error, and an Xcode that lacks `ld`, the SDK or `libclang_rt.osx.a` is an error that says how to select another.
//!
//! An unoptimized (`-O0`) build on Linux links with lld when `ld.lld` is found (`faster_link::lld_arguments`): `cc` stays the driver, with `-fuse-ld=lld` (and `-B` for the folder of `ld.lld` when it is not on `PATH`). Without lld on the machine the system linker links, and nothing is said. Optimized builds, cross builds, sanitized builds, a linker named with `-linker` or `JAIC_LINKER`, and a link that passes `-fuse-ld=`, `--ld-path=` or `-B` (`-link_arg`) keep the linker they name or the system's.
//!
//! `#library,no_dll` marks a library with no dynamic form, such as Windows' `uuid.lib`. It links like any other, but the interpreter never loads it: a `link_always` one is skipped while compiling, and a compile-time call into one is an error naming the library.
//!
//! A missing library fails at link time with a hint (`link_failure`, `linker_not_run`). WebAssembly links with `wasm-ld`.
//!
//! ## Changing it
//!
//! - Linker rules: `library_args` in `crates/jaic-native/src/linker.rs`. Keep its search order in step with the interpreter's library loading (`interp/native.rs`). Cross builds do not search host directories.
//! - Static libraries go through `jaic_llvm::archive`. Extra linker flags from a metaprogram arrive as `extra_args` to `link`.
//! - Test: `corpus_runs_natively_like_the_interpreter` in `crates/jaic-cli/tests/native.rs` builds every passing corpus case and compares exit code and stdout. Fixtures are in `crates/jaic-cli/tests/native/`.
//!
//! ## Environment variables and flags
//!
//! - `JAIC_STDLIB`: stdlib directory, by default the `stdlib/` next to the executable.
//! - `JAIC_NATIVE_LIBS`: where third-party static archives are searched; default `native-libs/<os>-<cpu>` beside the library, else under `target/`.
//! - `JAIC_LINKER`, `JAIC_AR`: override the linker or archiver.
//! - `DEVELOPER_DIR`, `SDKROOT`, `MACOSX_DEPLOYMENT_TARGET`: the Xcode, SDK and minimum macOS of the direct `ld`.
//! - Flags: command line.
//!
//! ## Required tools
//!
//! The system `cc` as linker driver (on a Mac, Xcode's `ld` directly), and the LLVM backend.
// Linux only, because it is the one system whose mimalloc default differs (see the module).
#[cfg(all(target_os = "linux", feature = "mimalloc"))]
mod allocator;
#[cfg(target_os = "macos")]
mod apple_ld;
pub mod backend;
mod c_libraries;
pub mod codeview_names;
mod faster_link;
mod freestanding;
mod link;
mod link_options;
mod linker;
#[cfg(target_os = "macos")]
mod malloc_zone;
mod options;
pub mod slow;
pub mod stages;
mod toolchain;
mod wasm;

use jaic::ir::{Library, Program};

/// The LLVM prefix this build was made against (`build.rs`), searched after the environment.
pub(crate) const BAKED_LLVM_PREFIX: Option<&str> = option_env!("LLVM_PREFIX_AT_BUILD");

pub use self::freestanding::{FreestandingLink, link_freestanding};
pub use self::link::{LinkInputs, LinkRequest, link, link_inputs};
pub use self::linker::{
    archive, check_sanitizer_target, link_failure, linker_not_run, require_dsymutil, write_dsym,
};
pub use self::options::{
    CodeStore, Codegen, ObjectCache, OptLevel, Options, SANCOV_PASS, Sanitize,
    macos_deployment_target,
};
pub use self::wasm::{WasmLink, link_wasm};

/// Keep `fork` working when the process's C allocator is mimalloc's macOS zone
/// (the `override` feature of mimalloc); call once at startup. Does nothing elsewhere.
pub fn fix_malloc_zone_for_fork() {
    #[cfg(target_os = "macos")]
    malloc_zone::fix_fork();
}

/// The libraries from `program.libraries` that some referenced foreign symbol uses, or that
/// are `link_always`. A library only unreferenced symbols come from is not linked, so a program
/// that imports a module without calling its bindings needs none of its libraries.
pub fn used_libraries(program: &Program) -> Vec<Library> {
    let mut used: Vec<bool> = program.libraries.iter().map(|l| l.link_always).collect();
    let referenced = program.referenced_foreigns();

    for (foreign, _) in program
        .foreigns
        .iter()
        .zip(referenced)
        .filter(|&(_, referenced)| referenced)
    {
        if let Some(i) = foreign.library.filter(|&i| i < used.len()) {
            used[i] = true;
        }
    }

    program
        .libraries
        .iter()
        .zip(used)
        .filter(|&(_, u)| u)
        .map(|(l, _)| l.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use std::process::Command;

    use jaic::c_runtime::Linker;
    use jaic::target::Target as BuildTarget;
    use jaic::target::TargetCpu;

    use super::*;
    use crate::link::{LinkArg, order_link_groups, toolchain_for, uses_compiler_helpers};
    use crate::linker::{SearchDirs, library_args, render_link_arg};

    #[test]
    fn stamp_names_the_sources_and_layouts() {
        let stamp = backend::stamp();

        assert!(stamp.starts_with(env!("CARGO_PKG_VERSION")), "{stamp}");
        assert!(stamp.contains("/rustc-"), "{stamp}");
    }

    #[test]
    fn sanitizer_lists_parse_into_flags_and_passes() {
        let both = Sanitize::parse("address,undefined").unwrap();

        assert!(both.address && both.undefined);
        assert_eq!(
            both.driver_flag().as_deref(),
            Some("-fsanitize=address,undefined")
        );
        assert_eq!(
            both.passes(OptLevel::O2),
            ["function(bounds-checking<rt-abort>)", "asan"]
        );
        // Unoptimized code needs its slots promoted before bounds checks see any object.
        assert_eq!(
            Sanitize::parse("undefined").unwrap().passes(OptLevel::O0),
            ["function(sroa,bounds-checking<rt-abort>)"]
        );
        assert_eq!(
            Sanitize::parse("address").unwrap().driver_flag().as_deref(),
            Some("-fsanitize=address")
        );
        let coverage = Sanitize::parse("coverage").unwrap();

        assert_eq!(coverage.driver_flag(), None);
        assert_eq!(coverage.passes(OptLevel::O0), ["sancov-module"]);
        let fuzz = Sanitize::parse("address,fuzzer").unwrap();

        assert!(fuzz.any() && fuzz.fuzzer);
        assert_eq!(
            fuzz.driver_flag().as_deref(),
            Some("-fsanitize=address,fuzzer-no-link")
        );
        assert_eq!(fuzz.passes(OptLevel::O2), ["asan", "sancov-module"]);
        assert_eq!(
            Sanitize::parse("fuzzer").unwrap().driver_flag().as_deref(),
            Some("-fsanitize=fuzzer-no-link")
        );
        assert!(Sanitize::parse("thread").is_err());
        assert!(check_sanitizer_target(Some(BuildTarget::windows(TargetCpu::X64, false))).is_err());
        assert!(check_sanitizer_target(Some(BuildTarget::wasm_module())).is_err());
    }

    #[test]
    fn windows_targets_pick_windows_linkers() {
        let target = |triple: &str| Some(BuildTarget::parse(triple).unwrap());
        let linker = |triple: &str| toolchain_for(target(triple)).linker;

        assert_eq!(linker("x86_64-pc-windows-gnu"), Linker::MinGw);
        assert_eq!(linker("x86_64-pc-windows-msvc"), Linker::Msvc);
        assert_eq!(linker("x86_64-unknown-linux-gnu"), Linker::Unix);
    }

    #[test]
    fn each_dotted_program_gets_its_own_pdb() {
        let pdb = |output: &str| linker::pdb_args(std::path::Path::new(output))[1].clone();

        assert_eq!(pdb("21.3_alloc.exe"), "/PDB:21.3_alloc.pdb");
        assert_eq!(pdb("21.3_alloc"), "/PDB:21.3_alloc.pdb");
        assert_eq!(pdb("plugin.dll"), "/PDB:plugin.pdb");
    }

    #[test]
    fn windows_arm64_targets_pick_windows_linkers() {
        let target = |triple: &str| Some(BuildTarget::parse(triple).unwrap());

        assert_eq!(
            toolchain_for(target("aarch64-pc-windows-msvc")).linker,
            Linker::Msvc
        );

        for mingw in ["aarch64-pc-windows-gnu", "aarch64-w64-mingw32"] {
            assert_eq!(toolchain_for(target(mingw)).linker, Linker::MinGw);
        }
    }

    #[test]
    fn windows_system_libraries_link_by_name() {
        let lib = |name: &str| Library {
            name: name.into(),
            system: true,
            link_always: false,
            no_dll: false,
            base_dir: String::new(),
        };
        let msvc = BuildTarget::windows(TargetCpu::X64, true).toolchain();
        let mingw = BuildTarget::windows(TargetCpu::X64, false).toolchain();
        let args = |name: &str, toolchain| {
            library_args(
                &lib(name),
                toolchain,
                true,
                false,
                &[],
                None,
                &SearchDirs::default(),
            )
            .unwrap()
        };

        assert_eq!(
            args("kernel32", mingw),
            vec![LinkArg::Lib("kernel32".into())]
        );

        for row in msvc.runtime_names {
            let name = row.name;

            assert!(args(name, msvc).is_empty(), "{name}");
            assert!(args(name, mingw).is_empty(), "{name}");
        }

        assert_eq!(args("Gdi32", mingw), vec![LinkArg::Lib("gdi32".into())]);
        let mut cmd = Command::new("link");

        render_link_arg(&mut cmd, &LinkArg::Lib("user32".into()), true);
        assert_eq!(cmd.get_args().next().unwrap(), "user32.lib");
    }

    #[test]
    fn a_mac_target_on_a_mac_uses_the_compilers_universal_helpers() {
        let target = |triple| BuildTarget::parse(triple).unwrap();
        let mac_arm = target("aarch64-apple-darwin");
        let mac_x64 = target("x86_64-apple-darwin");
        let linux = target("x86_64-unknown-linux-gnu");

        assert!(uses_compiler_helpers(None, mac_arm));
        assert!(uses_compiler_helpers(Some(mac_arm), mac_arm));
        assert!(uses_compiler_helpers(Some(mac_x64), mac_arm));
        assert!(!uses_compiler_helpers(
            Some(target("i686-unknown-linux-gnu")),
            linux
        ));
        assert!(!uses_compiler_helpers(Some(linux), mac_arm));
    }

    #[test]
    fn a_windows_build_finds_a_helper_import_library_in_the_library_folders() {
        let dir = std::env::temp_dir().join(format!("jaic-helper-import-{}", std::process::id()));

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("libhelperprobe.lib"), "").unwrap();
        let dirs = SearchDirs {
            added: vec![dir.clone()],
            all: vec![dir.clone()],
        };

        let lib = Library {
            name: "bindings/helperprobe".into(),
            system: false,
            link_always: false,
            no_dll: false,
            base_dir: dir.join("elsewhere").display().to_string(),
        };
        let msvc = BuildTarget::windows(TargetCpu::X64, true).toolchain();
        let args = library_args(&lib, msvc, false, true, &[], None, &dirs).unwrap();

        assert_eq!(
            args,
            vec![LinkArg::File(
                dir.join("libhelperprobe.lib").display().to_string()
            )]
        );
        // A target other than the host does not use the host's helpers.
        assert!(library_args(&lib, msvc, true, false, &[], None, &dirs).is_err());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn a_cross_build_compiles_the_crash_runtime_from_source() {
        let stdlib =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib/internal/runtime");
        let lib = Library {
            name: "crash-native/portable_crash".into(),
            system: false,
            link_always: false,
            no_dll: false,
            base_dir: stdlib.display().to_string(),
        };
        let toolchain = BuildTarget::parse("i686-unknown-linux-gnu")
            .unwrap()
            .toolchain();
        let args = library_args(
            &lib,
            toolchain,
            true,
            false,
            &[],
            None,
            &SearchDirs::default(),
        )
        .unwrap();
        // ARM's EABI unwinder finds no frame in code built without unwind tables, so the
        // runtime's own `backtrace` call would come back empty.
        let [LinkArg::Option(flag), LinkArg::File(source)] = args.as_slice() else {
            panic!("{args:?}");
        };

        assert_eq!(flag, "-funwind-tables");
        assert!(
            source
                .replace('\\', "/")
                .ends_with("crash-native/runtime.c"),
            "{source}"
        );
    }

    #[test]
    fn a_mingw_build_compiles_the_crash_runtime_from_source() {
        let stdlib =
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib/internal/runtime");
        let lib = Library {
            name: "crash-native/platform_io_windows_crash".into(),
            system: false,
            link_always: false,
            no_dll: false,
            base_dir: stdlib.display().to_string(),
        };
        let toolchain = BuildTarget::windows(TargetCpu::X64, false).toolchain();
        let args = library_args(
            &lib,
            toolchain,
            true,
            false,
            &[],
            None,
            &SearchDirs::default(),
        )
        .unwrap();
        let [LinkArg::File(source), LinkArg::Lib(dbghelp)] = args.as_slice() else {
            panic!("{args:?}");
        };

        assert!(source.ends_with("runtime-windows.c"), "{source}");
        assert_eq!(dbghelp, "dbghelp");
    }

    #[test]
    fn library_files_link_before_named_libraries() {
        let mut groups = vec![
            vec![LinkArg::Lib("m".into())],
            vec![LinkArg::File("libstb_vorbis.a".into())],
            vec![LinkArg::Framework("AppKit".into())],
            vec![
                LinkArg::File("libone.so".into()),
                LinkArg::Rpath("/dir".into()),
            ],
        ];

        order_link_groups(&mut groups, false);
        assert_eq!(
            groups,
            vec![
                vec![LinkArg::File("libstb_vorbis.a".into())],
                vec![
                    LinkArg::File("libone.so".into()),
                    LinkArg::Rpath("/dir".into()),
                ],
                vec![LinkArg::Lib("m".into())],
                vec![LinkArg::Framework("AppKit".into())],
            ]
        );
    }

    #[test]
    fn archives_that_may_need_each_other_are_one_group() {
        let option = |text: &str| vec![LinkArg::Option(text.into())];
        let archive = |name: &str| vec![LinkArg::File(name.into())];
        let system = vec![LinkArg::Lib("m".into())];
        let mut groups = vec![archive("libzstd.a"), system.clone(), archive("libktx.a")];

        order_link_groups(&mut groups, true);
        assert_eq!(
            groups,
            [
                option("-Wl,--start-group"),
                archive("libzstd.a"),
                archive("libktx.a"),
                option("-Wl,--end-group"),
                system.clone(),
            ]
        );

        let mut one = vec![system.clone(), archive("libktx.a")];

        order_link_groups(&mut one, true);
        assert_eq!(one, [archive("libktx.a"), system]);
    }
}
