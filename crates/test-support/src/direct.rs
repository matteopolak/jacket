//! Building and running programs through `-backend direct`, for the tests of its parts.
//!
//! A hand-built [`jaic::ir::Program`] is compiled in the process; its entry function is the
//! exported function `jaic_main`, which takes nothing and returns an integer. The native driver
//! prints that integer in decimal and the interpreter run prints the same, so
//! [`same_as_interp`] compares two texts.
use std::path::{Path, PathBuf};
use std::process::Command;

use jaic::ir::{FuncId, Linkage, Program};
use jaic::target::Target;

/// How the code gets from the lowering to an executable.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Via {
    /// `Text` emitters and `AsmSink`, assembled and linked by the C driver.
    TextAsm,
    /// The binary encoders and object writers, linked by jaic's linker.
    Objects,
    /// As [`Via::TextAsm`], on the reference register allocator: the same programs through both
    /// allocators must give the interpreter's results.
    TextAsmReference,
}

/// What to build.
#[allow(
    clippy::large_enum_variant,
    reason = "a test input is built once and moved; the plan fixes this shape"
)]
pub enum Input<'a> {
    /// A Jai file, built by `jaic -backend direct`.
    Jai(&'a Path),
    /// A program built by hand; it exports `jaic_main`.
    Program(Program),
    /// Assembly text that defines `jaic_main`: checks a runner without any lowering.
    Assembly(&'a str),
}

/// A finished run.
#[derive(Debug)]
pub struct Ran {
    /// The exit status; `None` when a signal ended the program.
    pub status: Option<i32>,
    pub stdout: String,
    pub stderr: String,
}

/// The name the entry function of a hand-built program is exported as.
pub const ENTRY: &str = "jaic_main";

/// Exports function `id` of `program` as [`ENTRY`].
pub fn export_entry(program: &mut Program, id: FuncId) {
    program.funcs[id.0 as usize]
        .as_mut()
        .expect("the entry function has a body")
        .linkage = Linkage::Export(ENTRY.into());
}

fn options(target: Target) -> jaic_native::Options {
    jaic_native::Options {
        target: Some(target),
        ..jaic_native::Options::default()
    }
}

fn scratch(name: &str) -> crate::TempDir {
    crate::TempDir::new(name)
}

/// Builds `input` for `target` and returns the file made: the `.s` for [`Via::TextAsm`], the
/// object for [`Via::Objects`]. For targets this host cannot run.
///
/// # Errors
/// What the backend refused or could not do, by name; a missing tool.
pub fn build(input: Input<'_>, target: Target, via: Via) -> Result<PathBuf, String> {
    let dir = scratch("direct-build").keep();

    build_in(&dir, input, target, via)
}

fn build_in(dir: &Path, input: Input<'_>, target: Target, via: Via) -> Result<PathBuf, String> {
    match input {
        Input::Jai(path) => {
            let exe = dir.join("program");
            let mut jaic = Command::new(crate::toolchain::built_jaic());

            // Until the binary encoders land, the text path assembles with the C compiler.
            if via != Via::Objects {
                jaic.env(jaic_direct::ASSEMBLER_VAR, "cc");
            }

            let output = jaic
                .args(["-backend", "direct", "-quiet", "-exe"])
                .arg(&exe)
                .arg(path)
                .output()
                .map_err(|e| e.to_string())?;

            if output.status.success() {
                Ok(exe)
            } else {
                Err(String::from_utf8_lossy(&output.stderr).into_owned())
            }
        }
        Input::Assembly(text) => {
            let out = dir.join("program.s");

            std::fs::write(&out, text).map_err(|e| e.to_string())?;
            Ok(out)
        }
        Input::Program(mut program) => match via {
            Via::TextAsm => {
                let out = dir.join("program.s");

                jaic_direct::emit_text(&mut program, &options(target), &out)
                    .map_err(|e| e.to_string())?;
                Ok(out)
            }
            Via::TextAsmReference => {
                let out = dir.join("program.s");

                jaic_direct::emit_text_with(
                    &mut program,
                    &options(target),
                    &out,
                    jaic_direct::func::alloc::Choice::Reference,
                )
                .map_err(|e| e.to_string())?;
                Ok(out)
            }
            Via::Objects => {
                let out = dir.join("program.o");

                jaic_direct::emit_objects(&mut program, &options(target), &out)
                    .map_err(|e| e.to_string())?
                    .into_iter()
                    .next()
                    .ok_or_else(|| "no object was written".to_string())
            }
        },
    }
}

/// Whether `target` is arm64 Linux run from another CPU's Linux host: the explicit runner is
/// `qemu-aarch64 -L <sysroot>`, linked with `aarch64-linux-gnu-gcc`.
fn is_foreign_arm64(target: Target) -> bool {
    target.cpu == jaic::target::TargetCpu::Arm64
        && target.os == jaic::target::TargetOs::Linux
        && Target::host().cpu != jaic::target::TargetCpu::Arm64
}

/// The sysroot of the arm64 Linux cross toolchain.
const ARM64_SYSROOT: &str = "/usr/aarch64-linux-gnu";

const ARM64_HINT: &str = "install the arm64 runner with `apt-get install qemu-user gcc-aarch64-linux-gnu libc6-dev-arm64-cross`";

fn tool(name: &str) -> Result<PathBuf, String> {
    crate::toolchain::find(name).ok_or_else(|| {
        format!("`{name}` is needed and not installed (install it, e.g. `apt-get install clang`)")
    })
}

/// The C driver: calls [`ENTRY`] and prints its result in decimal.
fn driver() -> String {
    format!(
        "#include <stdio.h>\nextern long long {ENTRY}(void);\nint main(void){{printf(\"%lld\\n\",{ENTRY}());return 0;}}\n"
    )
}

/// An LLVM tool (`clang`, `wasm-ld`) as jaic's own lookup finds it.
fn llvm_tool(name: &str) -> Result<PathBuf, String> {
    crate::toolchain::llvm_tool(name)
}

/// The wasm driver: a WASI command whose `_start` calls [`ENTRY`], writes its result in decimal
/// with `fd_write` and exits with `proc_exit(0)`. No C library: WASI's pointers are 32-bit, so
/// addresses are passed as `u32` on both widths.
fn wasm_driver() -> String {
    format!(
        r#"typedef unsigned int u32;
__attribute__((import_module("wasi_snapshot_preview1"), import_name("fd_write")))
int wasi_fd_write(int fd, u32 iovs, u32 count, u32 written);
__attribute__((import_module("wasi_snapshot_preview1"), import_name("proc_exit")))
void wasi_proc_exit(int code);
extern long long {ENTRY}(void);
static char text[24];
static u32 iov[2];
static u32 written;
void _start(void) {{
    long long v = {ENTRY}();
    unsigned long long u = v < 0 ? 0ull - (unsigned long long)v : (unsigned long long)v;
    int at = 23;
    text[at] = 10;
    do {{ text[--at] = (char)('0' + u % 10); u /= 10; }} while (u);
    if (v < 0) text[--at] = '-';
    iov[0] = (u32)(unsigned long)(text + at);
    iov[1] = (u32)(24 - at);
    wasi_fd_write(1, (u32)(unsigned long)iov, 1, (u32)(unsigned long)&written);
    wasi_proc_exit(0);
}}
"#
    )
}

const NODE_HINT: &str =
    "wasm runs need node 24 or newer first on `PATH` (download it from nodejs.org)";

/// A command that runs a WASI module under node 24's WASI (`tools/wasi_run.ts`); add the module
/// and its arguments.
///
/// # Errors
/// When node 24 or newer is not on `PATH`, with where to get it.
pub fn wasi_runner() -> Result<Command, String> {
    let mut c = Command::new(node24()?);

    c.arg("--no-warnings")
        .arg(crate::repo::root().join("tools/wasi_run.ts"));
    Ok(c)
}

/// `node`, 24 or newer.
fn node24() -> Result<PathBuf, String> {
    let node = tool("node").map_err(|e| format!("{e}; {NODE_HINT}"))?;
    let out = Command::new(&node)
        .arg("--version")
        .output()
        .map_err(|e| e.to_string())?;
    let version = String::from_utf8_lossy(&out.stdout);
    let major: u32 = version
        .trim()
        .trim_start_matches('v')
        .split('.')
        .next()
        .and_then(|m| m.parse().ok())
        .unwrap_or(0);

    if major < 24 {
        return Err(format!(
            "{} is node {}; {NODE_HINT}",
            node.display(),
            version.trim()
        ));
    }

    Ok(node)
}

fn run_tool(command: &mut Command) -> Result<(), String> {
    let out = command.output().map_err(|e| e.to_string())?;

    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{command:?} failed:\n{}",
            String::from_utf8_lossy(&out.stderr)
        ))
    }
}

/// Links the wasm object `built` (or the text `built`, assembled first) with the driver into a
/// WASI command module.
fn link_wasm(dir: &crate::TempDir, built: &Path, target: Target) -> Result<PathBuf, String> {
    let clang = llvm_tool("clang")?;
    let wasm64 = !target.memory32;
    let triple = if wasm64 {
        "--target=wasm64-unknown-unknown"
    } else {
        "--target=wasm32-unknown-unknown"
    };
    let features = [
        "-mbulk-memory",
        "-msign-ext",
        "-mnontrapping-fptoint",
        "-mmultivalue",
        "-msimd128",
    ];
    let program = if built.extension().is_some_and(|e| e == "o") {
        built.to_path_buf()
    } else {
        let program = dir.path().join("program-text.o");
        let mut assemble = Command::new(&clang);

        assemble
            .arg(triple)
            .args(features)
            .arg("-c")
            .arg(built)
            .arg("-o")
            .arg(&program);

        if wasm64 {
            // llvm/llvm-project#242985: the wasm64 assembler checks a 64-bit `call_indirect` index
            // against a 32-bit table; drop this once the pinned LLVM has the fix.
            assemble.arg("-Wa,--no-type-check");
        }

        run_tool(&mut assemble)?;
        program
    };

    let source = dir.write("driver.c", wasm_driver());
    let driver = dir.path().join("driver.o");

    run_tool(
        Command::new(&clang)
            .arg(triple)
            .args(["-O1", "-fno-builtin", "-nostdlib", "-c"])
            .arg(&source)
            .arg("-o")
            .arg(&driver),
    )?;

    let module = dir.path().join("program.wasm");

    jaic_native::link_wasm(&jaic_native::WasmLink {
        objects: &[driver, program],
        memory64: wasm64,
        libraries: &[],
        library_dirs: &[],
        output: &module,
        has_start: true,
        strip_debug: false,
        extra_args: &["-z".into(), "stack-size=1048576".into()],
    })?;
    Ok(module)
}

/// Builds `input` for `target` and runs it: natively when `target` is the host, under
/// `qemu-aarch64` for arm64 Linux from another CPU, under node's WASI for wasm.
///
/// # Errors
/// A missing tool is `Err` with the install command, never a skip; so is anything the backend
/// refuses.
pub fn run(input: Input<'_>, target: Target, via: Via) -> Result<Ran, String> {
    let wasm = target.cpu == jaic::target::TargetCpu::Wasm;
    let host = Target::host();

    // A program for another operating system is not executable here, and its assembly text is
    // not this host's assembler syntax: say so rather than let the assembler complain.
    if !wasm && target.os != host.os {
        return Err(format!(
            "a program for {target} cannot run on {host}: run this test on a {:?} host",
            target.os
        ));
    }

    let dir = scratch("direct-run");
    let built = build_in(dir.path(), input, target, via)?;
    let (exe, args): (PathBuf, Vec<String>) =
        if wasm && built.extension().is_some_and(|e| e == "s" || e == "o") {
            (link_wasm(&dir, &built, target)?, Vec::new())
        } else if built.extension().is_some_and(|e| e == "s" || e == "o") {
            let clang = if is_foreign_arm64(target) {
                tool("aarch64-linux-gnu-gcc").map_err(|e| format!("{e}; {ARM64_HINT}"))?
            } else {
                tool("clang")?
            };
            let source = dir.write("driver.c", driver());
            let exe = dir.path().join("driver");
            let mut link = Command::new(clang);

            link.arg(&source).arg(&built).arg("-o").arg(&exe);

            // `sin` and `cos` are in libm, which Windows has in its C runtime.
            if target.os != jaic::target::TargetOs::Windows {
                link.arg("-lm");
            }

            let out = link.output().map_err(|e| e.to_string())?;

            if !out.status.success() {
                return Err(String::from_utf8_lossy(&out.stderr).into_owned());
            }

            (exe, Vec::new())
        } else {
            (built, Vec::new())
        };
    let mut command = if target == Target::host() {
        Command::new(&exe)
    } else if is_foreign_arm64(target) {
        let qemu = tool("qemu-aarch64").map_err(|e| format!("{e}; {ARM64_HINT}"))?;

        if !Path::new(ARM64_SYSROOT).is_dir() {
            return Err(format!("{ARM64_SYSROOT} is missing; {ARM64_HINT}"));
        }

        let mut c = Command::new(qemu);

        c.arg("-L").arg(ARM64_SYSROOT).arg(&exe);
        c
    } else if wasm {
        let node = node24()?;
        let mut c = Command::new(node);

        c.args(["--no-warnings"])
            .arg(crate::repo::root().join("tools/wasi_run.ts"))
            .arg(&exe);
        c
    } else {
        return Err(format!("no runner for {target} programs on {host}"));
    };
    let output = command.args(args).output().map_err(|e| e.to_string())?;
    let mut stdout = String::from_utf8_lossy(&output.stdout).into_owned();

    // The C driver's `printf` writes in text mode: the lines of a Windows program end in CRLF.
    if cfg!(windows) && target == host {
        stdout = stdout.replace("\r\n", "\n");
    }

    Ok(Ran {
        status: output.status.code(),
        stdout,
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    })
}

/// What the interpreter prints for the entry function of `program`: its first result in decimal.
///
/// # Errors
/// The interpreter's error text.
pub fn interp_output(program: &Program) -> Result<String, String> {
    let id = program
        .funcs
        .iter()
        .position(|f| {
            f.as_ref()
                .is_some_and(|f| f.linkage == Linkage::Export(ENTRY.into()))
        })
        .ok_or_else(|| format!("no function is exported as `{ENTRY}`"))?;
    let mut interp = jaic::interp::Interp::new(
        Box::new(jaic::interp::NativeHost),
        jaic::layout::DataLayout::host(),
    );
    let results = interp
        .call(program, FuncId(id as u32), &[])
        .map_err(|e| format!("{e:?}"))?;

    Ok(format!(
        "{}\n",
        results.first().copied().unwrap_or(0) as i64
    ))
}

/// Runs `input` in the interpreter and through [`run`], and fails with both outputs when they
/// differ.
///
/// # Panics
/// When the outputs differ, or either side fails.
pub fn same_as_interp(input: Input<'_>, target: Target, via: Via) {
    let expected = match &input {
        Input::Program(p) => interp_output(p).expect("the interpreter runs the program"),
        Input::Jai(_) | Input::Assembly(_) => {
            panic!("`same_as_interp` compares hand-built programs")
        }
    };
    // The binary encoders are the product: a program that passes through the text emitters
    // must give the same result through them too.
    let also_objects = match (&input, via) {
        (Input::Program(p), Via::TextAsm) => Some(Input::Program(p.clone())),
        _ => None,
    };
    let mut runs = vec![(via, input)];

    runs.extend(also_objects.map(|input| (Via::Objects, input)));

    for (via, input) in runs {
        let ran = run(input, target, via).unwrap_or_else(|e| panic!("{via:?}: {e}"));

        assert_eq!(
            (ran.status, ran.stdout.as_str()),
            (Some(0), expected.as_str()),
            "{via:?}: the interpreter printed {expected:?}; the program printed {:?} and said {:?}",
            ran.stdout,
            ran.stderr
        );
    }
}
