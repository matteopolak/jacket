//! `-os none` (`Operating_System_Tag.NONE`): freestanding aarch64 programs linked by `ld.lld` and
//! run on QEMU's `virt` machine, which reports the exit code through semihosting
//! (docs/targets/embedded.md). Tests that need QEMU or Clang are skipped, with a note, when the
//! tool is missing, except on CI (`CI` is set), where a missing tool fails.
#![cfg(feature = "llvm")]

use std::path::Path;
use std::process::{Command, Output};

use test_support::{TempDir, toolchain};

fn fixture(name: &str) -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/freestanding");
    std::fs::read_to_string(path.join(name)).unwrap()
}

/// How a fixture project is put together.
struct Setup<'a> {
    /// The program's source file in `tests/freestanding`.
    program: &'a str,
    /// The linker script, `ram.ld` or `flash.ld`.
    script: &'a str,
    /// A `Optimization_Type` member.
    optimization: &'a str,
    /// `OMIT` for the bare programs, `ONLY_INIT` for the ones on the board.
    runtime: &'a str,
    /// The `exit` code of `bare.jai`.
    exit_code: u8,
    /// Statements of the metaprogram that pass the linker script.
    linker_arguments: &'a str,
}

impl Default for Setup<'_> {
    fn default() -> Self {
        Self {
            program: "bare.jai",
            script: "ram.ld",
            optimization: "DEBUG",
            runtime: "OMIT",
            exit_code: 0,
            linker_arguments: SCRIPT,
        }
    }
}

/// Writes the fixture project into `dir`. `start.o` is assembled when `clang` is given.
fn project(dir: &TempDir, setup: &Setup, clang: Option<&Path>) {
    std::fs::write(
        dir.join("prog.jai"),
        fixture(setup.program).replace("EXIT_CODE", &setup.exit_code.to_string()),
    )
    .unwrap();
    let board = if setup.runtime == "OMIT" {
        ""
    } else {
        r#"add_build_file("board.jai", w);"#
    };

    std::fs::write(
        dir.join("build.jai"),
        fixture("build.jai")
            .replace("LINKER_ARGUMENTS", setup.linker_arguments)
            .replace("OPTIMIZATION", &format!(".{}", setup.optimization))
            .replace(".RUNTIME", &format!(".{}", setup.runtime))
            .replace(
                "    set_build_options(options, w);",
                &format!("    set_build_options(options, w);\n    {board}"),
            ),
    )
    .unwrap();
    std::fs::write(dir.join("board.jai"), fixture("board.jai")).unwrap();
    std::fs::write(dir.join("board.ld"), fixture(setup.script)).unwrap();
    std::fs::write(dir.join("start.S"), fixture("start.S")).unwrap();

    if let Some(clang) = clang {
        let status = Command::new(clang)
            .args([
                "--target=aarch64-none-elf",
                "-c",
                "start.S",
                "-o",
                "start.o",
            ])
            .current_dir(dir.path())
            .status()
            .unwrap();

        assert!(status.success(), "assembling start.S");
    }
}

fn build(dir: &TempDir) -> Output {
    test_support::jaic!()
        .args(["-backend", "llvm"])
        .arg("build.jai")
        .current_dir(dir.path())
        .output()
        .unwrap()
}

/// The linker script made by `Embedded.link_for`: all RAM, or flash for the code and RAM for the data.
const RAM_MAP: &str =
    "Embedded.link_for(*options, Embedded.Memory_Map.{ ram = .{ 0x4000_0000, 0x100_0000 } });";

const FLASH_MAP: &str = "Embedded.link_for(*options, Embedded.Memory_Map.{ flash = .{ 0x4000_0000, 0x10_0000 }, ram = .{ 0x4010_0000, 0xf0_0000 } });";

const SCRIPT: &str = r#"options.additional_linker_arguments = string.["-T", "board.ld"];"#;

#[test]
fn a_none_program_runs_on_qemu_and_exits_through_semihosting() {
    if !toolchain::buildable("aarch64-none-elf") {
        return;
    }

    let Some(clang) = toolchain::require("clang") else {
        return;
    };
    let Some(qemu) = toolchain::optional("qemu-system-aarch64") else {
        return;
    };

    for code in [0, 7] {
        let dir = TempDir::new(&format!("freestanding-exit-{code}-{}", std::process::id()));

        project(
            &dir,
            &Setup {
                exit_code: code,
                ..Setup::default()
            },
            Some(&clang),
        );
        let built = build(&dir);
        let stderr = String::from_utf8_lossy(&built.stderr);

        assert!(built.status.success(), "jaic build.jai failed:\n{stderr}");
        let run = Command::new(&qemu)
            .args([
                "-M",
                "virt",
                "-cpu",
                "cortex-a53",
                "-nographic",
                "-nic",
                "none",
            ])
            .args(["-semihosting-config", "enable=on,target=native"])
            .arg("-kernel")
            .arg(dir.join("prog.elf"))
            .output()
            .unwrap();

        assert_eq!(run.status.code(), Some(i32::from(code)), "{run:?}");
    }
}

#[test]
// The ELF header of a file checked above to be little-endian, not program data.
#[allow(clippy::disallowed_methods)]
fn the_output_is_a_static_aarch64_elf_executable() {
    if !toolchain::buildable("aarch64-none-elf") {
        return;
    }

    let Some(clang) = toolchain::require("clang") else {
        return;
    };
    let dir = TempDir::new(&format!("freestanding-elf-{}", std::process::id()));

    project(&dir, &Setup::default(), Some(&clang));
    let built = build(&dir);
    let stderr = String::from_utf8_lossy(&built.stderr);

    assert!(built.status.success(), "{stderr}");
    let bytes = std::fs::read(dir.join("prog.elf")).unwrap();

    assert_eq!(&bytes[..4], b"\x7fELF");
    assert_eq!(bytes[4], 2, "ELF64");
    assert_eq!(bytes[5], 1, "little-endian");
    assert_eq!(u16::from_le_bytes([bytes[16], bytes[17]]), 2, "ET_EXEC");
    assert_eq!(
        u16::from_le_bytes([bytes[18], bytes[19]]),
        183,
        "EM_AARCH64"
    );
    let entry = u64::from_le_bytes(bytes[24..32].try_into().unwrap());

    assert_eq!(entry, 0x4000_0000, "the script puts the reset code first");
}

#[test]
fn a_freestanding_link_without_a_linker_script_says_how_to_add_one() {
    let dir = TempDir::new(&format!("freestanding-script-{}", std::process::id()));

    project(
        &dir,
        &Setup {
            linker_arguments: "",
            ..Setup::default()
        },
        None,
    );
    let built = build(&dir);
    let stderr = String::from_utf8_lossy(&built.stderr);

    assert!(!built.status.success());
    assert!(stderr.contains("needs a linker script"), "{stderr}");
    assert!(stderr.contains("-T <script>"), "{stderr}");
}

#[test]
fn a_named_linker_that_is_missing_fails_and_no_other_linker_runs() {
    let dir = TempDir::new(&format!("freestanding-lld-{}", std::process::id()));

    project(&dir, &Setup::default(), None);
    std::fs::write(
        dir.join("prog.jai"),
        "#program_export \"jai_start\"\njai_start :: () #c_call #no_context {}\n",
    )
    .unwrap();
    // The builtins are found before the linker starts; this archive is never read.
    std::fs::write(dir.join("rt.a"), "").unwrap();
    let built = test_support::jaic!()
        .args(["-backend", "llvm"])
        .arg("build.jai")
        .env("JAIC_LINKER", dir.join("no-such-lld"))
        .env("JAIC_COMPILER_RT", dir.join("rt.a"))
        .current_dir(dir.path())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);

    assert!(!built.status.success());
    assert!(stderr.contains("could not run the linker"), "{stderr}");
    assert!(stderr.contains("note: JAIC_LINKER names it"), "{stderr}");
    assert!(!dir.join("prog.elf").exists());
}

#[test]
fn a_library_that_needs_an_os_is_a_link_error_naming_it() {
    let dir = TempDir::new(&format!("freestanding-libc-{}", std::process::id()));

    project(&dir, &Setup::default(), None);
    std::fs::write(
        dir.join("prog.jai"),
        "libc :: #system_library \"libc\";\nputs :: (text: *u8) -> s32 #foreign libc;\n\
         #program_export \"jai_start\"\njai_start :: () #c_call #no_context { puts(\"hi\"); }\n",
    )
    .unwrap();
    let built = build(&dir);
    let stderr = String::from_utf8_lossy(&built.stderr);

    assert!(!built.status.success());
    assert!(stderr.contains("cannot call `puts`"), "{stderr}");
    assert!(stderr.contains("no operating system"), "{stderr}");
}

#[test]
fn a_system_entry_point_is_refused_on_a_target_with_no_system() {
    let dir = TempDir::new(&format!("freestanding-entry-{}", std::process::id()));

    project(
        &dir,
        &Setup {
            runtime: "ENTRY_POINT_AND_INIT",
            ..Setup::default()
        },
        None,
    );
    let built = build(&dir);
    let stderr = String::from_utf8_lossy(&built.stderr);

    assert!(!built.status.success());
    assert!(stderr.contains("has none"), "{stderr}");
    assert!(stderr.contains(".ONLY_INIT"), "{stderr}");
}

/// Builds `setup` and runs it on QEMU. `None` when Clang, LLD or QEMU is missing and not required.
fn run(name: &str, setup: &Setup) -> Option<Output> {
    if !toolchain::buildable("aarch64-none-elf") {
        return None;
    }

    let clang = toolchain::require("clang")?;
    let qemu = toolchain::optional("qemu-system-aarch64")?;
    let dir = TempDir::new(&format!("freestanding-{name}-{}", std::process::id()));

    project(&dir, setup, Some(&clang));
    let built = build(&dir);
    let stderr = String::from_utf8_lossy(&built.stderr);

    assert!(
        built.status.success(),
        "{name}: jaic build.jai failed:\n{stderr}"
    );
    Some(qemu_run(&qemu, &dir.join("prog.elf")))
}

/// The console text of a run: QEMU's semihosting console writes to standard error.
fn console(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

/// Runs `elf` on QEMU's `virt` machine, killing it after 30 seconds: a program that never exits
/// is a failure, not a hung test run.
fn qemu_run(qemu: &Path, elf: &Path) -> Output {
    let mut child = Command::new(qemu)
        .args([
            "-M",
            "virt",
            "-cpu",
            "cortex-a53",
            "-nographic",
            "-nic",
            "none",
        ])
        .args(["-semihosting-config", "enable=on,target=native"])
        .arg("-kernel")
        .arg(elf)
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let started = std::time::Instant::now();

    while child.try_wait().unwrap().is_none() {
        if started.elapsed() > std::time::Duration::from_secs(30) {
            child.kill().unwrap();
            break;
        }

        std::thread::sleep(std::time::Duration::from_millis(20));
    }

    child.wait_with_output().unwrap()
}

fn board(program: &str, optimization: &str) -> Setup<'static> {
    Setup {
        program: Box::leak(program.to_string().into_boxed_str()),
        optimization: Box::leak(optimization.to_string().into_boxed_str()),
        runtime: "ONLY_INIT",
        ..Setup::default()
    }
}

#[test]
fn basic_print_and_temporary_storage_work_with_no_operating_system() {
    for optimization in ["DEBUG", "OPTIMIZED"] {
        let Some(out) = run("print", &board("print.jai", optimization)) else {
            return;
        };

        assert_eq!(out.status.code(), Some(0), "{optimization}: {out:?}");
        assert_eq!(
            console(&out),
            "hello 42 world\n1-2\n3.5\n244837814094590\n",
            "{optimization}"
        );
    }
}

#[test]
fn growing_an_array_with_no_heap_reaches_the_panic_hook() {
    let Some(out) = run("heap", &board("heap.jai", "DEBUG")) else {
        return;
    };

    assert_eq!(out.status.code(), Some(70), "{out:?}");
    let stdout = console(&out);

    assert!(stdout.starts_with("before\n"), "{stdout}");
    assert!(
        stdout.contains("panic: allocation with no heap"),
        "{stdout}"
    );
    assert!(!stdout.contains("not reached"), "{stdout}");
}

#[test]
fn a_failed_assert_reports_and_panics() {
    let Some(out) = run("assert", &board("assertion.jai", "DEBUG")) else {
        return;
    };

    assert_eq!(out.status.code(), Some(70), "{out:?}");
    let stdout = console(&out);

    assert!(stdout.contains("assertion failed: value was 3"), "{stdout}");
    assert!(stdout.contains("panic: assertion failed"), "{stdout}");
}

#[test]
fn a_failed_runtime_check_reports_its_reason_and_aborts() {
    let Some(out) = run("bounds", &board("bounds.jai", "DEBUG")) else {
        return;
    };

    assert!(!out.status.success(), "{out:?}");
    let stdout = console(&out);

    assert!(
        stdout.contains("array bounds check failed: index 5 is outside an array of 3 elements"),
        "{stdout}"
    );
    assert!(!stdout.contains("not reached"), "{stdout}");
}

#[test]
fn the_runtime_memory_functions_are_correct_at_every_optimization_level() {
    let expected = "copy true\nmove up true\nmove down true\nset true true\n\
                    struct 2 4\ncmp true true\n";

    for optimization in ["DEBUG", "OPTIMIZED", "VERY_OPTIMIZED"] {
        let Some(out) = run("memory", &board("memory.jai", optimization)) else {
            return;
        };

        assert_eq!(out.status.code(), Some(0), "{optimization}: {out:?}");
        assert_eq!(console(&out), expected, "{optimization}");
    }
}

#[test]
fn init_runtime_copies_data_to_ram_and_zeroes_bss() {
    for script in ["ram.ld", "flash.ld"] {
        let setup = Setup {
            script,
            ..board("data.jai", "DEBUG")
        };
        let Some(out) = run("data", &setup) else {
            return;
        };

        assert_eq!(out.status.code(), Some(0), "{script}: {out:?}");
        assert_eq!(console(&out), "12648430 30 freestanding 0\n5\n", "{script}");
    }
}

#[test]
fn link_for_writes_a_script_for_a_ram_map_and_a_flash_map() {
    for (name, map) in [("ram", RAM_MAP), ("flash", FLASH_MAP)] {
        for program in ["data.jai", "print.jai"] {
            let setup = Setup {
                linker_arguments: map,
                ..board(program, "DEBUG")
            };
            let Some(out) = run(&format!("map-{name}-{program}"), &setup) else {
                return;
            };

            assert_eq!(out.status.code(), Some(0), "{name} {program}: {out:?}");
        }
    }
}

#[test]
fn volatile_barriers_and_sections_work_on_the_target() {
    for optimization in ["DEBUG", "OPTIMIZED"] {
        let setup = Setup {
            linker_arguments: RAM_MAP,
            ..board("devices.jai", optimization)
        };
        let Some(out) = run("devices", &setup) else {
            return;
        };

        assert_eq!(out.status.code(), Some(0), "{optimization}: {out:?}");
        assert_eq!(console(&out), "42 8\n", "{optimization}");
    }
}

#[test]
fn the_heap_allocator_serves_growing_arrays_from_the_linker_script_region() {
    for optimization in ["DEBUG", "OPTIMIZED"] {
        let setup = Setup {
            linker_arguments: RAM_MAP,
            ..board("arena.jai", optimization)
        };
        let Some(out) = run("arena", &setup) else {
            return;
        };

        assert_eq!(out.status.code(), Some(0), "{optimization}: {out:?}");
        assert_eq!(console(&out), "200 20100\n1-2\n", "{optimization}");
    }
}

/// Builds `tests/freestanding/qemu_virt/<program>` with the `Qemu_Virt_Aarch64` board, which needs
/// no assembler, linker script or startup file of its own, and runs it.
fn run_on_board(program: &str) -> Option<Output> {
    if !toolchain::buildable("aarch64-none-elf") {
        return None;
    }

    let qemu = toolchain::optional("qemu-system-aarch64")?;
    let dir = TempDir::new(&format!(
        "freestanding-board-{program}-{}",
        std::process::id()
    ));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/freestanding/qemu_virt");

    for file in ["build.jai", program] {
        std::fs::copy(
            source.join(file),
            dir.join(file.replace(program, "prog.jai")),
        )
        .unwrap();
    }

    let built = build(&dir);
    let stderr = String::from_utf8_lossy(&built.stderr);

    assert!(
        built.status.success(),
        "{program}: jaic build.jai failed:\n{stderr}"
    );
    Some(qemu_run(&qemu, &dir.join("prog.elf")))
}

#[test]
fn the_qemu_virt_board_runs_a_program_with_a_console_and_a_heap() {
    let Some(out) = run_on_board("hello.jai") else {
        return;
    };

    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(console(&out), "hello from 50 cells, last 2500\n");
}

#[test]
fn a_panic_on_the_qemu_virt_board_exits_with_status_1() {
    let Some(out) = run_on_board("panics.jai") else {
        return;
    };

    assert_eq!(out.status.code(), Some(1), "{out:?}");
    let text = console(&out);

    assert!(text.starts_with("before\n"), "{text}");
    assert!(text.contains("assertion failed: boom"), "{text}");
    assert!(text.contains("panic: assertion failed"), "{text}");
}

/// A board is a plugin too: `jaic prog.jai +Extensions/Embedded/Boards/Qemu_Virt_Aarch64` builds
/// the program for the board with no metaprogram of its own.
#[test]
fn a_board_plugin_configures_the_build_without_a_build_file() {
    if !toolchain::buildable("aarch64-none-elf") {
        return;
    }

    let Some(qemu) = toolchain::optional("qemu-system-aarch64") else {
        return;
    };
    let dir = TempDir::new(&format!("freestanding-plugin-{}", std::process::id()));
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/freestanding/qemu_virt");

    std::fs::copy(source.join("hello.jai"), dir.join("prog.jai")).unwrap();
    let built = test_support::jaic!()
        .args(["-backend", "llvm"])
        .args(["prog.jai", "-exe", "prog.elf"])
        .arg("+Extensions/Embedded/Boards/Qemu_Virt_Aarch64")
        .current_dir(dir.path())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&built.stderr);

    assert!(built.status.success(), "jaic failed:\n{stderr}");
    let out = qemu_run(&qemu, &dir.join("prog.elf"));

    assert_eq!(out.status.code(), Some(0), "{out:?}");
    assert_eq!(console(&out), "hello from 50 cells, last 2500\n");
}

/// A board's plugin sets the workspace's options once the default metaprogram has intercepted
/// it. `-check` needs no cross toolchain, so this runs where the board's program cannot be built.
#[test]
fn a_board_plugin_checks_a_program() {
    let source = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/freestanding/qemu_virt");
    let checked = test_support::jaic!()
        .args([
            "-check",
            "hello.jai",
            "+Extensions/Embedded/Boards/Qemu_Virt_Aarch64",
        ])
        .current_dir(source)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&checked.stderr);

    assert!(
        checked.status.success() && !stderr.contains("error["),
        "jaic failed:\n{stderr}"
    );
}

/// A board's reset code is module assembly. An optimized build split into several objects
/// assembles it once, in the first, so the link has one `_start`.
#[test]
fn module_assembly_lands_in_one_object_of_a_split_build() {
    if !toolchain::buildable("aarch64-none-elf") {
        return;
    }

    let dir = TempDir::new(&format!("freestanding-split-{}", std::process::id()));

    std::fs::write(
        dir.join("app.jai"),
        r#"#import "Basic";
Board :: #import "Extensions/Embedded/Boards/Qemu_Virt_Aarch64";

main :: () {
    print("hello\n");
}

#program_export "jai_start"
reset :: () #c_call #no_context {
    Board.start(main);
}
"#,
    )
    .unwrap();
    let output = test_support::jaic!()
        .args(["-backend", "llvm"])
        .args(["-O2", "-dev_split_units", "2", "app.jai"])
        .arg("+Extensions/Embedded/Boards/Qemu_Virt_Aarch64")
        .current_dir(dir.path())
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
}
