//! Linking freestanding programs (`*-none-elf`) with `ld.lld` (see `docs/targets/embedded.md`).
//!
//! How a freestanding build works:
//!
//! - **Target.** `TargetOs::None` (`crates/jaic/src/target.rs`) maps to `OS == .NONE`. `-os none` selects it for checking, `-target aarch64-none-elf` or a workspace with `os_target = .NONE` and `cpu_target = .ARM64` builds it. `TargetCpu::Arm` with a `TargetAbi::CortexM` core is the Cortex-M family: the triple names the core (`cortex-m4`, `cortex-m33`) and LLVM schedules for it. Other CPUs are an error.
//! - **Metaprogram and target.** A target's pointers decide where compile-time code runs: a 32-bit target's runs in the interpreter's address window with the target's `OS` and `CPU`, so host-only code (a board's `configure`, the linker-script writer) cannot be compiled into it. A board therefore sets its triple on the workspace it builds (`llvm_options.target_system_triple`; the triple wins over `os_target` and `cpu_target`): `jaic app.jai +Extensions/Embedded/Boards/Mps2_An386`. `jacket --target <board>` does this. With `+Plugin`, `-target` names the program's target only: the plugins' metaprogram is compiled for the host either way (`crates/jaic-cli/src/run.rs`).
//! - **Linking.** `crates/jaic-native/src/freestanding.rs` runs `ld.lld` directly: `-static -nostdlib --gc-sections`, the objects, any static archives, the compiler-rt builtins, then `additional_linker_arguments`. One of those must be a linker script (`-T script.ld`); without it the build fails and says so. There is no C driver and no other linker to fall back to.
//! - **Libraries.** A `#library` or `#system_library` must be a static archive or object next to the declaring file (`start.a`, `libstart.a`, `start.o`). Anything else, `libc` included, is a link error naming it.
//! - **Builtins.** `libclang_rt.builtins` for the exact target (64-bit division, soft float, atomics outlines) comes from `JAIC_COMPILER_RT` (one archive), else `lib/clang/<version>/lib/<triple>/` or `lib/baremetal/` of an LLVM install, else `libgcc.a` of an installed `arm-none-eabi-gcc` or `avr-gcc`, else the cache `jacket toolchain add` fills (`crates/jaic-toolchain/src/builtins.rs`). An archive built for an OS is never used. Cortex-M builtins must be the soft-float ones (`libclang_rt.builtins-armv7em.a`): LLVM calls `__muldf3` and the like with the base calling convention, which the hard-float `armhf` archive does not follow. `jacket toolchain add` builds the right one. The Cortex-M runtime defines `abort` (it ends the run like a fault) because a GNU `libgcc.a` calls it. Every freestanding link takes them: when none is found, the build stops before `ld.lld` runs, and the error says how to get them (`jacket toolchain add TRIPLE`).
//! - **Runtime.** `Runtime_Support` has an `OS == .NONE` variant, `stdlib/Runtime_Support/freestanding.jai`; its hooks live in `stdlib/internal/freestanding-hooks`, which `Extensions/Embedded` sets:
//!   - `.AUTO` and `.ONLY_INIT` do not define a system entry point; `main` is called by your reset code.
//!   - There is no default heap. The default allocator panics with a message saying the board must set `context.allocator`.
//!   - `write_string` and `print` go through `console_hook`. With none set, output is dropped.
//!   - Failed asserts and checks write their detail to the console, then call `panic_hook`, then halt in a breakpoint loop.
//!
//! Another freestanding CPU or core: `Target::parse` (and `CortexM` for another Cortex-M), `emulation` here, the LLVM CPU in
//! `baseline_cpu` of `jaic-llvm/src/machine.rs`, and the compiler-rt file name (`builtins_file` in `crates/jaic-toolchain/src/builtins.rs`).
//!
//! There is no C driver, libc or startup file: the program defines its own entry point, and a
//! linker script places its sections. `ld.lld` is the only linker used; if it is missing the
//! build fails with a note that says how to get it.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use argdef::os_text;
use jaic::ir::Library;
use jaic::target::{Target, TargetCpu};
use jaic_toolchain::builtins::find_builtins;
use jaic_toolchain::linker::find_linker;
use jaic_toolchain::{Found, Overrides};

use crate::toolchain::{command, lookup, report};

/// How a freestanding program is linked.
pub struct FreestandingLink<'a> {
    pub objects: &'a [PathBuf],
    pub libraries: &'a [Library],
    pub output: &'a Path,
    pub target: Target,
    /// Drop DWARF from the output.
    pub strip_debug: bool,
    /// `additional_linker_arguments`, after jaic's own. One of them must name the linker script
    /// (`-T script.ld`), as `Embedded.link_for` does.
    pub extra_args: &'a [OsString],
}

/// The linker script `args` name (`-T script.ld`, `-Tscript.ld`, `--script=script.ld`).
fn script_file(args: &[OsString]) -> Option<OsString> {
    let mut args = args.iter();

    while let Some(arg) = args.next() {
        if matches!(arg.to_str(), Some("-T" | "--script")) {
            return args.next().cloned();
        }

        if let Some(file) =
            os_text::strip_prefix(arg, "--script=").or_else(|| os_text::strip_prefix(arg, "-T"))
        {
            return Some(file);
        }
    }

    None
}

/// The `-m` emulation of `ld.lld` for a freestanding CPU; `None` for AVR, which has no name
/// and is read from the objects.
fn emulation(cpu: TargetCpu) -> Result<Option<&'static str>, String> {
    match cpu {
        TargetCpu::Arm64 => Ok(Some("aarch64elf")),
        TargetCpu::Arm => Ok(Some("armelf")),
        TargetCpu::Avr => Ok(None),
        other => Err(format!("jaic cannot link a freestanding {other:?} program")),
    }
}

/// The linker script `link` names, or how to add one.
fn required_script(link: &FreestandingLink) -> Result<OsString, String> {
    script_file(link.extra_args).ok_or_else(|| {
        "a freestanding program needs a linker script\n\
         help: call `Embedded.link_for(*options, memory_map)` from the metaprogram, or add \
         `-T <script>` to `additional_linker_arguments`"
            .into()
    })
}

/// The `ld.lld` command for `link`, with the compiler-rt `builtins` archive.
fn lld_command(lld: &Found, link: &FreestandingLink, builtins: &Path) -> Result<Command, String> {
    let mut cmd = command(lld);

    if let Some(emulation) = emulation(link.target.cpu)? {
        cmd.args(["-m", emulation]);
    }

    cmd.args(["-static", "-nostdlib", "--gc-sections"])
        .arg("-o")
        .arg(link.output)
        .args(link.objects);

    if link.strip_debug {
        cmd.arg("--strip-debug");
    }

    for lib in link.libraries {
        if let Some(file) = crate::linker::static_library_file(lib) {
            cmd.arg(file);
        } else {
            let kind = if lib.system {
                "a system library"
            } else {
                "a library"
            };

            return Err(format!(
                "`#library \"{}\"` names {kind}, which a freestanding target cannot link: there \
                 is no libc or dynamic linking\n\
                 help: put a static archive `{0}.a` beside the declaring file, or bind the \
                 symbols with `#elsewhere`",
                lib.name
            ));
        }
    }

    cmd.arg(builtins);
    cmd.args(link.extra_args);
    Ok(cmd)
}

/// Link freestanding objects into an ELF executable with `ld.lld`. The linker script and the
/// compiler builtins are required before the linker starts: every freestanding program links
/// against the builtins, so a missing archive is an error with the command that builds it.
pub fn link_freestanding(link: &FreestandingLink) -> Result<(), String> {
    let script = required_script(link)?;
    let overrides = Overrides::from_env();
    let lookup = lookup()?;
    let lld = find_linker(&lookup, Some(link.target), &overrides)
        .map_err(|missing| missing.to_string())?;
    let builtins =
        find_builtins(&lookup, link.target, &overrides).map_err(|missing| missing.to_string())?;

    report("Linker", &lld, &lookup, Some(link.target));
    report("Builtins", &builtins, &lookup, Some(link.target));
    jaic::progress::tool("Script", &jaic::display_path(Path::new(&script)), true);
    let mut cmd = lld_command(&lld, link, &builtins.program)?;
    let out = crate::linker::run_captured(&mut cmd).map_err(|e| crate::linker_not_run(&lld, &e))?;

    if out.status.success() {
        Ok(())
    } else {
        Err(crate::link_failure(&lld.program, &out))
    }
}

#[cfg(test)]
mod tests {
    use jaic_toolchain::Origin;

    use super::*;

    fn words(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    #[test]
    fn the_script_is_found_in_each_spelling() {
        let script = |args: &[&str]| script_file(&words(args));

        assert_eq!(script(&["-T", "board.ld"]), Some("board.ld".into()));
        assert_eq!(script(&["-Tboard.ld"]), Some("board.ld".into()));
        assert_eq!(script(&["-x", "--script=b.ld"]), Some("b.ld".into()));
        assert_eq!(script(&["-x"]), None);
        // `-T` must have its operand; the one at the end of the list names no script.
        assert_eq!(script(&["-x", "-T"]), None);
    }

    fn link<'a>(objects: &'a [PathBuf], extra: &'a [OsString]) -> FreestandingLink<'a> {
        FreestandingLink {
            objects,
            libraries: &[],
            output: Path::new("out.elf"),
            target: Target::parse("aarch64-none-elf").unwrap(),
            strip_debug: false,
            extra_args: extra,
        }
    }

    fn lld() -> Found {
        Found::new("ld.lld", Origin::System)
    }

    fn args(cmd: &Command) -> Vec<String> {
        cmd.get_args()
            .map(|a| a.to_string_lossy().into_owned())
            .collect()
    }

    #[test]
    fn a_link_without_a_script_says_how_to_add_one() {
        let error = required_script(&link(&[], &[])).unwrap_err();

        assert!(error.contains("linker script"), "{error}");
        assert!(error.contains("link_for"), "{error}");
    }

    #[test]
    fn the_link_line_is_static_and_has_no_c_runtime() {
        let objects = [PathBuf::from("a.o")];
        let extra = words(&["-T", "board.ld"]);
        let builtins = Path::new("rt.a");
        let cmd = lld_command(&lld(), &link(&objects, &extra), builtins).unwrap();

        assert_eq!(
            args(&cmd),
            [
                "-m",
                "aarch64elf",
                "-static",
                "-nostdlib",
                "--gc-sections",
                "-o",
                "out.elf",
                "a.o",
                "rt.a",
                "-T",
                "board.ld"
            ]
        );
    }

    /// `ld.lld` has no `-m` name for AVR: it takes the machine from the objects.
    #[test]
    fn an_avr_link_names_no_emulation() {
        let extra = words(&["-T", "board.ld"]);
        let request = FreestandingLink {
            target: Target::parse("avr-none-elf").unwrap(),
            ..link(&[], &extra)
        };
        let cmd = lld_command(&lld(), &request, Path::new("rt.a")).unwrap();

        assert!(!args(&cmd).contains(&"-m".to_string()), "{:?}", args(&cmd));
    }

    #[test]
    fn a_library_that_needs_an_os_is_an_error_naming_it() {
        let extra = words(&["-Tboard.ld"]);
        let libraries = [Library {
            name: "libc".into(),
            system: true,
            link_always: false,
            no_dll: false,
            base_dir: String::new(),
        }];
        let request = FreestandingLink {
            libraries: &libraries,
            ..link(&[], &extra)
        };
        let error = lld_command(&lld(), &request, Path::new("rt.a")).unwrap_err();

        assert!(error.contains("`#library \"libc\"`"), "{error}");
        assert!(error.contains("no libc"), "{error}");
    }
}
