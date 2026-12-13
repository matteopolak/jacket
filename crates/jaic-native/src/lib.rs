//! Native output without LLVM.
//!
//! The build options code generation takes ([`Options`]), the system linker ([`link`],
//! [`archive`], [`link_wasm`]) and the loader for the code generation backend ([`backend`]).
//! `jaic-llvm` implements the backend; a driver that links it directly never uses the loader,
//! and one that does not link it opens `libjaic_backend` the first time a build needs it.
#[cfg(target_os = "macos")]
mod apple_ld;
pub mod backend;
pub mod codeview_names;
mod freestanding;
mod link;
mod link_options;
mod linker;
pub mod machine_code;
#[cfg(target_os = "macos")]
mod malloc_zone;
mod options;
pub mod stages;
mod toolchain;
mod wasm;

use jaic::ir::{Library, Program};

/// The LLVM prefix this build was made against (`build.rs`), searched after the environment.
pub(crate) const BAKED_LLVM_PREFIX: Option<&str> = option_env!("LLVM_PREFIX_AT_BUILD");

pub use self::freestanding::{FreestandingLink, link_freestanding};
pub use self::link::{LinkInputs, LinkRequest, link, link_inputs};
pub use self::linker::{
    OutputKind, archive, check_sanitizer_target, link_failure, linker_not_run, output_extension,
    require_dsymutil, with_output_extension, write_dsym,
};
pub use self::options::{
    Codegen, ObjectWriter, OptLevel, Options, SANCOV_PASS, Sanitize, macos_deployment_target,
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

    use jaic::target::Target as BuildTarget;
    use jaic::target::TargetCpu;
    use jaic::toolchain::Linker;

    use super::*;
    use crate::link::{LinkArg, order_link_groups, toolchain_for, uses_compiler_helpers};
    use crate::linker::{library_args, render_link_arg};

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
        let cross = Some(BuildTarget::windows(TargetCpu::X64, false));

        assert_eq!(output_extension(cross, OutputKind::Executable), Some("exe"));
        assert_eq!(
            output_extension(cross, OutputKind::DynamicLibrary),
            Some("dll")
        );
    }

    #[test]
    fn a_dotted_program_name_gets_the_platform_extension() {
        use std::path::Path;

        let named = |name: &str| with_output_extension(Path::new(name), "exe");

        assert_eq!(
            named("21.3_allocators_check"),
            Path::new("21.3_allocators_check.exe")
        );
        assert_eq!(named("game"), Path::new("game.exe"));
        assert_eq!(named("game.exe"), Path::new("game.exe"));
        assert_eq!(named("GAME.EXE"), Path::new("GAME.EXE"));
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

        assert_eq!(
            output_extension(target("aarch64-pc-windows-gnu"), OutputKind::Executable),
            Some("exe")
        );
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
        let args =
            |name: &str, toolchain| library_args(&lib(name), toolchain, true, false, &[]).unwrap();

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
        jaic::interp::add_library_dir(dir.clone());

        let lib = Library {
            name: "bindings/helperprobe".into(),
            system: false,
            link_always: false,
            no_dll: false,
            base_dir: dir.join("elsewhere").display().to_string(),
        };
        let msvc = BuildTarget::windows(TargetCpu::X64, true).toolchain();
        let args = library_args(&lib, msvc, false, true, &[]).unwrap();

        assert_eq!(
            args,
            vec![LinkArg::File(
                dir.join("libhelperprobe.lib").display().to_string()
            )]
        );
        // A target other than the host does not use the host's helpers.
        assert!(library_args(&lib, msvc, true, false, &[]).is_err());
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
        let args = library_args(&lib, toolchain, true, false, &[]).unwrap();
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

        order_link_groups(&mut groups);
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
}
