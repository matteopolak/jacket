//! Experimental Cranelift backend for unoptimized jaic builds (`-backend cranelift`).
//!
//! [`emit_objects`] lowers an `ir::Program` to Cranelift IR, compiles its functions in parallel on
//! jaic's thread pool and writes them as one object file, which the caller links exactly as it
//! links LLVM's objects. It covers what an `-O0` build of a native program needs; anything else
//! (optimized builds, sanitizers, other targets, `#asm`-only instructions...) is an
//! [`Error::Unsupported`] naming the construct, and the driver builds with LLVM instead
//! (`crates/jaic-cranelift/src/lib.rs`).
//!
//! `crates/jaic-cranelift` is the code generator for unoptimized native builds. It writes the objects with [Cranelift](https://cranelift.dev); linking is the same as for the LLVM backend. Optimized builds, and any build Cranelift cannot write, are written by LLVM. `-backend llvm` makes LLVM write unoptimized builds too.
//!
//! What to expect:
//!
//! - **Debug information.** Cranelift builds carry line tables, procedures, lexical scopes, variables, globals and types, as LLVM's `-O0` builds do (debug info): DWARF on Linux and macOS, `CodeView` on Windows. Frame pointers are kept, so debuggers and stack traces can walk the stack through them; Linux and Windows objects also have unwind tables.
//! - **Slower programs.** Generated code takes 1.0 to 1.7 times the cycles of LLVM's `-O0` output.
//! - **Single-pass register allocation.** Cranelift's fastest allocator, which is why code generation is fast and the code is slower.
//!
//! ## How objects are written
//!
//! `emit_objects` in `lib.rs`:
//!
//! 1. Checks the build options and the target (`check_options`, `isa::target_isa`). Anything it cannot build is an `Error::Unsupported`, found here or by the scans in step 2 (`check_program`, `check_lowering`); nothing is written and the program is whole.
//! 2. Declares every function, foreign symbol, global and helper in one `ObjectModule` (`data::Symbols::declare`), then finds what lowering would refuse: `Symbols::check_data` for pointers in globals and `check_lowering` for call signatures and operations that depend on their operands. Lowering asserts instead of refusing.
//! 3. Compiles the functions on jaic's thread pool (`jaic::pool::units`), largest first, in tasks of about 2,000 IR instructions. Each task lowers IR into a Cranelift `Function` (`function.rs`, `inst.rs`, `intrinsics.rs`, `checks.rs`) and compiles it to machine code with relocations.
//! 4. Defines the globals and their relocations, constants last, then each function's compiled bytes as its task finishes, in task order (`jaic::pool::units_in_order`). Each function leaves the program with `Program::take_funcs` and is freed (`Func::release_body`) when compiled.
//! 5. With debug information, writes the DWARF sections (`debuginfo.rs`, with `jaic-dwarf` describing them), or on Windows the `CodeView` sections (`codeview.rs`), into the same object, then the unwind tables (`unwind.rs`) and the object file. Each global's bytes and relocations are freed as the global is defined, the globals themselves (`Program::release_globals`) before the first function is compiled. A build that fails with `Error::Unsupported` leaves the program whole for LLVM (the scans run first, so a rejected global or call does not wait for the code), and one that succeeds cannot be written again from the same program.
//!
//! The IR maps directly: an IR value is defined once and blocks are in reverse post-order, so IR values become Cranelift values with no variables or phis. Aggregates stay in memory. A slot aligned to more than 16 bytes, the frame alignment Cranelift gives, is a larger slot with its address rounded up.
//!
//! **C ABI** (`abi.rs`). A signature is planned once by `jaic::abi::SigPlan`, shared with LLVM and TPDE (result in registers or through a hidden pointer, the dropped out-pointer, each aggregate's classification and register budget); this file maps the plan onto Cranelift types, and each distinct signature a call needs is lowered once and reused. Cranelift passes scalars only, so a by-value aggregate becomes its register pieces, `StructArgument` (x86-64 stack copies) or a pointer. On `AArch64` the all-or-nothing register rule and Apple's stack-only variadic arguments are done by passing padding arguments that use up the registers. Jai-convention procedures use the platform's C convention. On Windows that is `WindowsFastcall`, by the Microsoft x64 rules: an aggregate of 1, 2, 4 or 8 bytes goes in one integer register, any other is passed by pointer to a copy and returned through a hidden pointer, and a variadic `float` or `float64` is passed as its bits in the integer register, which is where the callee reads it.
//!
//! **x86-64 variadic calls.** System V wants `%al` to hold an upper bound on the vector registers a variadic call uses, and Cranelift cannot set it. Such a call goes through `jaic.variadic_call` (`mov eax, 8; jmp r15`) with the callee in Cranelift's pinned register, `r15`, which the caller saves and restores around the call.
//!
//! **Checks.** Null checks use `jaic::ir::NullChecks`, the same elision as LLVM. A failed check calls `Runtime_Support`'s reporter and traps; a null check calls the local `jaic.null_fail`, which takes the location packed in one argument.
//!
//! **Debug information** (`debuginfo.rs`, `codeview.rs`). Each `Inst::Loc` becomes an `ir::SourceLoc` that indexes the function's table of (file, line, column, scope). After compilation, Cranelift's source-location ranges give the line table and the code of each lexical scope. A named variable at a slot's address is that stack slot, found at its frame-pointer offset (`MachBufferFrameLayout`); any other address (an aggregate parameter's pointer, an over-aligned slot) is copied to a pointer slot of its own when it is defined and described with `DW_OP_deref`. The description is `jaic-dwarf`'s, shared with `-backend tpde`; Cranelift installs its sections. Types follow `jaic-llvm`'s mapping. `gimli` writes DWARF 4 with relocations against sections. Up to eight runs of functions (one per 500 functions, split by how much each has to write, so the object depends on the program alone) are separate compile units, built and encoded in parallel, and the last also holds the globals (a unit with no code would leave lldb without breakpoint locations); `Encoded::concat` joins their sections and moves each reference by where its unit starts. A unit repeats the types its variables use. Mach-O debug sections stay in the objects, where lldb and `dsymutil` read each address as its value in place, so offsets between debug sections are written directly and addresses get the target section's address once the object is laid out: the object is written to the file, and `patch_macho` then reads, patches and writes back each debug section in it.
//!
//! **`CodeView`** (`codeview.rs`). Windows objects get `.debug$S` and `.debug$T` from the same lines, scopes and variable homes, in the records LLVM's `-O0` output uses: `S_GPROC32_ID` with `S_FRAMEPROC`, `S_LOCAL` with frame-pointer-relative ranges (or `S_DEFRANGE_REGISTER_REL_INDIR` for a variable reached through a pointer), `S_BLOCK32` for lexical scopes, line tables with columns, and `S_UDT` for each named type. Type names come from `jaic_native::codeview_names`, so the natvis file matches both backends' builds. Structs are referred to through forward declarations, completed once their field lists are written. A scope is written as one block only when its code is a single range once gaps holding no positioned code are joined; otherwise its variables belong to the enclosing scope. Every address is a `SECREL` and `SECTION` relocation pair.
//!
//! **Windows objects** (`isa.rs`, `data.rs`). `x86_64-pc-windows-msvc` objects are COFF. They are built with `is_pic` off and every reference colocated, so calls and data addresses are RIP-relative; with `is_pic` on, every symbol address would load from a GOT, which COFF has not and the `object` crate emulates with `.refptr` stubs. Frames larger than a page are probed inline (`enable_probestack`), since Windows grows the stack one guard page at a time. Only foreign symbols that code or a global refers to are declared (`Program::referenced_foreigns`): the program can list foreign procedures nothing compiled calls, with libraries that are not linked, and the Microsoft linkers fail on any undefined symbol no input defines, even an unreferenced one. Data a DLL exports is read through its `__imp_` pointer, and `#program_export` procedures are listed in a `.drectve` section as `/EXPORT:` directives, as LLVM writes them. MinGW and arm64 Windows are not supported.
//!
//! **Constants** (`data.rs`, `function.rs`). Read-only globals nothing names share equal data objects of about 6 MiB at most (`jaic.constants`, `jaic.constants.1`, ...; a larger constant has one of its own), so the offset in a relocation's addend stays inside the 24 signed bits an arm64 Mach-O addend has. A function names a global by its number (external-name namespace 2), not by that object, and `Symbols::place_global` turns the relocation into one against the object with the global's offset added to its addend when the function is put in the module. The function's bytes therefore do not depend on the other constants, which a stored function needs. Position independent code reaches every symbol through the GOT, which cannot carry an offset, so a function that takes no imported symbol's address is compiled for a second target without it (`isa::near_isa`): its calls and symbols are direct, and it calls `memcpy`, `memmove` and `memset` itself (`Cx::call_mem`), since the frontend's calls to them would be text relocations. The few functions that take an imported address keep the offset in their code. A function that passes or receives an aggregate on the stack is compiled for the position independent target as well, since the code generator copies that aggregate with a call to `memcpy` it names as far away.
//!
//! **Unwinding** (`unwind.rs`). Linux objects get a `.eh_frame` section from Cranelift's unwind information, with function addresses relative to each entry so position-independent links need no text relocations; glibc's `backtrace` needs it, since it does not follow frame pointers. Windows objects get `.xdata` (each function's `UNWIND_INFO`) and `.pdata` (one `RUNTIME_FUNCTION` per function, with image-relative `ADDR32NB` relocations); the crash runtime's `StackWalk64` and `RtlVirtualUnwind` need them, and every x64 function that calls or allocates stack must have one. macOS objects have none: its `backtrace` follows frame pointers. The few functions written as bytes (`Helper::machine_code`) have no entry.
//!
//! **128-bit integers** (`wide_int.rs`). `s128` and `u128` values stay in memory and are loaded as Cranelift's `i128`. Addition, subtraction, multiplication, bitwise operations, shifts, comparisons, conversions to and from 64-bit integers and the overflow checks of addition and subtraction are native instructions; a shift by 128 or more gives 0 (or the sign for a signed right shift). Division, remainder and the conversions to and from `float32` and `float64` call the runtime library's `__divti3`, `__udivti3`, `__modti3`, `__umodti3`, `__floattidf`, `__floatuntidf`, `__floattisf`, `__floatuntisf`, `__fixdfti` and `__fixunsdfti`, which Linux and macOS links provide (macOS from `libclang_rt.osx.a`); the lowering handles `MIN / -1`, values out of range and `NaN` itself. The overflow check of a product is built from 64-bit multiplications. On Windows the toolchain has no such routines and `Runtime_Support` does these operations, so they never reach the backend; a program built without `Runtime_Support` goes to LLVM.
//!
//! **Byte lookup.** On x86-64 `ByteLookup` loads and tests one byte at a time: Cranelift's `swizzle` needs `pshufb` (SSSE3), which baseline x86-64 lacks, and otherwise calls a library routine nothing defines.
//!
//! **Wide floats.** `float16`, `float128` and `long double` are not Cranelift's own. The x87 routines (`long_double_*`) widen each operand to the binary128 that holds it exactly and round once to 64 bits; their results match the processor's, NaN choice and default NaN included (`tests/compiler/native/c-long-double/soft-x87.jai`). Unnormals, pseudo-NaNs and pseudo-infinities, which the processor rejects as operands, give the default NaN, and a pseudo-denormal is read as the smallest normal's range. `soft-x87-table.jai` checks the routines against hardware results for these encodings (`crates/jaic/tests/fixtures/x87-edges.txt`). The compiler instantiates the `stdlib/internal/soft-numbers` procedures for the operations a program uses once the backend is known (`Compiler::prepare_compiled_output_for`, with `CAPABILITIES`), and `jaic::ir::legalize_func` replaces each operation with the call as the function is lowered. This holds with `-backend cranelift` and without `-backend`; a build Cranelift still cannot write (`jaic::ir::first_gap`) goes to LLVM, which ignores the procedures.
//!
//! **Helpers.** Instructions Cranelift has no operation for are small functions written as bytes (`data::Helper::machine_code`): `rdtsc`, `rdtscp`, `pause`, `lfence`, `sfence`, `mfence`, the four `prefetch` hints, `rdrand` and `rdseed` of 16, 32 and 64 bits, `syscall`, `cpuid` and `xgetbv` on x86-64, the x86 SHA instructions (`Helper::Sha`, called only from procedures with the `sha` target feature, which `#asm SHA` adds), and `cntvct_el0`, `yield` and the arm64 SHA instructions (`Helper::ArmSha`, for procedures with `sha2` or `sha3`) on arm64. The x86-64 helpers have Microsoft x64 variants where the calling convention changes the bytes. Each fence and each prefetch hint is its own instruction, since Cranelift has only one fence and no prefetch. Fibers use the same stack-switch and stack-prepare routines as LLVM builds, copied as bytes from `jaic::fiber::code`; a test in `jaic::fiber` checks the copies against the assembled routines. `cpuid`, `xgetbv`, `rdtscp`, `rdrand` and `rdseed` take an output pointer (`jaic.cpuid(leaf, subleaf, out)`, `jaic.rdrand32(out)`) because they return several values (or a success flag) and `cpuid` overwrites `rbx`; the call site reads the results back from a stack slot. `syscall` takes a pointer to the seven words (number and six arguments) it loads into the kernel's registers, and returns the raw result. `sin`, `cos` and `round` call libc.
//!
//! ## Speed
//!
//! Cranelift's codegen phase does less work than LLVM's `-O0` and the whole build is shorter, with or without LLVM's debug info. With Cranelift's default allocator, codegen was no faster than LLVM's. Executables are 3 to 14% larger.
//!
//! This page quotes no seconds, since they follow the machine and its load. Compare the work: build the same program with each backend under valgrind's cachegrind on one thread (`-threads 1`) and compare the instructions, and compare the `jaic-alloc:` counts of `-timings_raw`; `tools/bench/gate.py` does this for its native workloads (performance gate), and its allocation counts see only Rust code, which is where Cranelift runs (note). A generated program's speed is its cycles, or instructions retired, under `perf stat` on `benchmarks/runtime/`, against the same program built with LLVM's `-O0`.
//!
//! ## What it does not do
//!
//! - optimized builds (`-o`, `-od`, `-O1` and above), sanitizers, coverage, LLVM IR or bitcode output, `-cpu` features
//! - targets other than x86-64 and arm64 on Linux and macOS, and x86-64 Windows (MSVC)
//! - `#asm` SIMD string compares (`StringCompare`), the x86 machine instructions on targets other than x86-64, `@Section` on procedures
//! - Microsoft C++ member results
//! - the address of a DLL's variable in a global's initializer
//!
//! Each of these is an `Error::Unsupported`. Options, the constructs `jaic_cranelift::CAPABILITIES` leaves out (`jaic::ir::first_gap`: `float16`, `float128` and `long double` arithmetic, the 128-bit routines a Windows toolchain lacks; and by value, as `jaic::abi::SigPlan::gap` finds them, the `#asm` SSE4.2 string compares (`pcmpistri` and its kin), a C `long double` (or a struct holding only one) passed or returned by value on x86-64, as in a call to `sqrtl`, whose result is in `st(0)` and whose argument is 16-byte aligned on the stack, and a struct of binary128 `long double`s on `AArch64`, which Cranelift has no vector register for) and `llvm.*` operations `jaic::ir::LlvmIntrinsic` does not name (`check_options`, `check_program`) are found before any function is compiled, so LLVM takes the build without the wasted Cranelift work; the call signatures and operations that depend on their operands are found by `check_lowering`, before any function is compiled. The driver (`generate::with` in `crates/jaic-cli/src/backend.rs`) then has LLVM write the build and says so on the `Backend` line:
//!
//! ```text
//!   codegen              llvm 23.1.6 (fallback: Cranelift does not support optimized builds (`-o`, `-od`, `-O1` and above))
//! ```
//! The backend is on the `codegen` row, which shows with the other status rows (a terminal, or `JAIC_PROGRESS`), and under `-verbose` as a `backend` row in any output. A Cranelift build shows `cranelift 0.134.4`.
//!
//! ### How often LLVM takes over
//!
//! Measured on macOS arm64 by building every program with `-backend cranelift` and counting the backend on the `codegen` row:
//!
//! | Programs | Builds | Written by LLVM | Why |
//! | --- | --- | --- | --- |
//! | `tools/differential/jaic_sweep.py --backend cranelift corpus regressions upstream examples` | 741 | 2 | `StringCompare` (the two `asm-string-compare` regressions) |
//!
//! Before fibers were supported they were the third corpus fallback (`http`). A `..` spread next to other arguments for one variadic parameter is an error in programs and in modules, and what follows it lowers into code nothing reaches, so no backend sees it. Both backends pass and fail the same corpus cases and stdlib tests.
//!
//! `-codegen_units` does not apply: there is one object. `#target_features` procedures are compiled for the baseline, since this backend emits no vector instructions that the features would allow.
//!
//! ## Changing the backend
//!
//! - A new IR instruction or intrinsic: add it to `inst.rs` or `intrinsics.rs`. If it cannot be lowered, return `self.unsupported(...)`.
//! - A new option LLVM honours: honour it, or return `unsupported(...)` from `check_options` so LLVM builds it. Never ignore an option that changes behaviour.
//! - `Error::Failed` is for faults (I/O, a Cranelift error); it stops the build instead of handing it to LLVM.
//! - Debug info: positions come from `Cx::set_loc`, variable homes from `Cx::place_vars`, and `jaic-dwarf` describes the DWARF that `debuginfo.rs` installs. A new type kind goes in `jaic-dwarf`'s `Writer::ty`, as in `jaic-llvm`'s `DebugInfo::ty`. Test with `cargo nextest run -p jaic-cli --test debug_info cranelift`. `CodeView`: a new type kind goes in `codeview.rs`'s `Writer::ty` too, and `cargo nextest run -p jaic-cranelift --test codeview` reads the records back with `llvm-readobj` and `llvm-pdbutil`; on Windows, `--test visualizers cdb_natvis` checks them in a debugger.
//! - Test with `cargo nextest run -p jaic-cli --test native cranelift`. Those tests run the corpus, the compiler regressions, the C ABI fixtures (x86-64 too, under Rosetta) and the examples with Cranelift.
//!
//! ## Choosing the backend
//!
//! - `-backend llvm|cranelift|tpde` (`jaic-cli-args`). `tpde` is never chosen without the flag (TPDE backend). Without it, unoptimized builds use Cranelift and optimized builds LLVM (`generate::with` in `crates/jaic-cli/src/backend.rs`), decided from the build's final options, so a metaprogram's `optimization_level` counts.
//! - The `cranelift` feature of `jaic-cli` (on by default) builds it in. Without it, `-backend cranelift` builds with LLVM and says why.
//! - `MACOSX_DEPLOYMENT_TARGET` sets the macOS version recorded in objects, as for LLVM (`jaic_native::macos_deployment_target`).
//!
//! ## Crates it uses
//!
//! - `cranelift-codegen`, `cranelift-frontend`, `cranelift-module`, `cranelift-object` (Apache-2.0 WITH LLVM-exception), pinned to one version; `gimli` and `object`, the versions Cranelift uses.
//! - `jaic` (IR, ABI classification, null-check elision, thread pool) and `jaic-native` (options, link).
mod abi;
mod checks;
mod codeview;
mod data;
mod debuginfo;
mod function;
mod inst;
mod intrinsics;
mod isa;
mod record;
mod unwind;
mod wide_int;
mod wire;

use std::path::{Path, PathBuf};

use cranelift_codegen::control::ControlPlane;
use cranelift_codegen::ir;
use cranelift_module::{FuncId, Module, ModuleReloc};
use cranelift_object::{ObjectBuilder, ObjectModule};
use jaic::ir::Program;
use jaic_native::stages::{self, Stage};
use jaic_native::{OptLevel, Options};

pub(crate) use self::data::Symbols;

/// Why this backend wrote no object.
#[derive(Debug)]
pub enum Error {
    /// The build uses something this backend does not compile; LLVM can build it instead.
    Unsupported {
        /// What, as in "does not support {what}".
        what: String,
        /// Where, as in "in 'main'" or "calling 'printf'".
        place: Option<String>,
    },
    /// Anything else: an I/O error, or a fault in this backend.
    Failed(String),
}

impl Error {
    /// The error said to happen at `place` ("in 'main'"), unless it already names a place
    /// further in.
    pub(crate) fn at(self, place: impl FnOnce() -> String) -> Error {
        match self {
            Error::Unsupported {
                what,
                place: None,
            } => Error::Unsupported {
                what,
                place: Some(place()),
            },
            Error::Failed(message) => Error::Failed(format!("{}: {message}", place())),
            unsupported @ Error::Unsupported {
                ..
            } => unsupported,
        }
    }
}

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Error::Unsupported {
                what,
                place: None,
            } => {
                write!(f, "Cranelift does not support {what}")
            }
            Error::Unsupported {
                what,
                place: Some(place),
            } => write!(f, "Cranelift does not support {what}, {place}"),
            Error::Failed(message) => f.write_str(message),
        }
    }
}

impl From<String> for Error {
    fn from(message: String) -> Error {
        Error::Failed(message)
    }
}

impl From<&str> for Error {
    fn from(message: &str) -> Error {
        Error::Failed(message.to_string())
    }
}

pub(crate) type R<T> = Result<T, Error>;

/// An error naming something this backend does not compile.
pub(crate) fn unsupported(what: impl std::fmt::Display) -> Error {
    Error::Unsupported {
        what: what.to_string(),
        place: None,
    }
}

/// A function the backend spent long on, for `-timings_raw`.
#[derive(Clone, Debug)]
pub struct SlowFunction {
    pub seconds: f64,
    /// IR instructions in its body.
    pub instructions: usize,
    pub name: String,
}

static TRACK_FUNCTIONS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SLOWEST: std::sync::Mutex<Vec<SlowFunction>> = std::sync::Mutex::new(Vec::new());

/// How many functions [`slowest_functions`] keeps.
const SLOWEST_KEPT: usize = 5;

/// Starts timing each function's translation and compilation, for [`slowest_functions`].
pub fn track_functions() {
    TRACK_FUNCTIONS.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// The functions compiled since [`track_functions`] that took longest, slowest first. One huge
/// generated function shows up here: its register allocation can take longer than all the rest.
pub fn slowest_functions() -> Vec<SlowFunction> {
    SLOWEST.lock().unwrap().clone()
}

fn record_function(seconds: f64, instructions: usize, name: &str) {
    let mut slowest = SLOWEST.lock().unwrap();

    if slowest.len() == SLOWEST_KEPT && slowest.last().is_some_and(|f| f.seconds >= seconds) {
        return;
    }

    slowest.push(SlowFunction {
        seconds,
        instructions,
        name: name.to_string(),
    });
    slowest.sort_by(|a, b| b.seconds.total_cmp(&a.seconds));
    slowest.truncate(SLOWEST_KEPT);
}

/// The Cranelift release this backend uses, for the build's `Backend` line.
pub const VERSION: &str = cranelift_object::VERSION;

/// Whether this backend compiles for `target`: x86-64 or arm64 Linux and macOS, and x86-64
/// Windows with the Microsoft toolchain. Elsewhere [`emit_objects`] fails with
/// [`Error::Unsupported`].
///
/// ```
/// use jaic::target::Target;
///
/// assert!(jaic_cranelift::supports(
///     Target::parse("x86_64-unknown-linux-gnu").unwrap()
/// ));
/// assert!(!jaic_cranelift::supports(
///     Target::parse("aarch64-pc-windows-msvc").unwrap()
/// ));
/// ```
#[must_use]
pub fn supports(target: jaic::target::Target) -> bool {
    isa::arch(target).is_ok()
}

/// Translate `program` to one native object file at `path`, as the caller of `jaic_llvm`'s
/// `emit_objects` would get. Returns the objects written (always just `path`).
///
/// Once the code and data are in the object, `program` gives up its function bodies
/// (each as it is compiled, [`Func::release_body`]) and its globals ([`Program::release_globals`]), which the debug
/// sections and the linker never read, so they are not held while the object is finished.
///
/// # Errors
/// [`Error::Unsupported`] before anything is released when the build needs what this backend
/// does not compile; `program` is then whole, for another backend.
pub fn emit_objects(program: &mut Program, options: &Options, path: &Path) -> R<Vec<PathBuf>> {
    check_options(options)?;
    let declared = std::time::Instant::now();
    let target = options.target.unwrap_or_else(jaic::target::Target::host);

    check_program(program, isa::arch(target)?)?;
    let isa = isa::target_isa(target, options)?;
    let near_isa = isa::near_isa(target, options)?;
    let mut builder = ObjectBuilder::new(
        isa.clone(),
        "jai",
        cranelift_module::default_libcall_names(),
    )
    .map_err(|e| e.to_string())?;

    builder.per_function_section(options.codegen.function_sections == Some(true));
    let mut module = ObjectModule::new(builder);
    let func_identities = options
        .code_store
        .is_some()
        .then(|| record::func_identities(program));
    let mut symbols = Symbols::declare(&mut module, program, target, func_identities.as_deref())?;
    let arch = isa::arch(target)?;
    let layout = target.data_layout();

    symbols.check_data(program)?;

    // Everything this backend can refuse is found now, while the program is whole for another
    // backend; lowering then asserts instead of refusing.
    let call_site_sigs = {
        let shared = Shared {
            program: &*program,
            isa: &*isa,
            near_isa: near_isa.as_deref(),
            target,
            arch,
            layout,
            symbols: &symbols,
            debug_info: options.debug_info,
            code_cache: None,
            check_failed_sig: None,
            call_site_sigs: std::sync::Mutex::default(),
        };

        check_lowering(&shared)?;
        shared.call_site_sigs
    };

    // The functions leave the program, each to be freed as soon as it is compiled. The data does
    // not wait for the code: its bytes go into the object now, and the globals are freed before
    // any function is compiled.
    // Made while the program still has its functions and globals: it keys each function by the
    // signatures and globals it names.
    let code_cache = options
        .code_store
        .clone()
        .zip(func_identities)
        .map(|(store, funcs)| {
            record::CodeCache::new(
                store,
                program,
                funcs,
                session_key(options, target, &*isa, near_isa.as_deref()),
            )
        });
    let check_failed_sig = program
        .check_failed
        .and_then(|id| program.func(id))
        .map(|f| f.sig.clone());
    let funcs = program.take_funcs();

    symbols.define_data(&mut module, program, target.is_apple())?;
    program.release_globals();
    let bodies: Vec<std::sync::Mutex<Option<jaic::ir::Func>>> =
        funcs.into_iter().map(std::sync::Mutex::new).collect();
    let shared = Shared {
        program: &*program,
        isa: &*isa,
        near_isa: near_isa.as_deref(),
        target,
        arch,
        layout,
        symbols: &symbols,
        debug_info: options.debug_info,
        code_cache,
        check_failed_sig,
        call_site_sigs,
    };

    stages::record(Stage::Unit, declared, declared.elapsed());
    // Each function goes into the object as it is compiled, in the order the tasks were made,
    // so the code is held once, not once as compiled and once more in the object.
    let mut defined = Defined::default();

    compile_all(&shared, &bodies, |unit| {
        defined.define(&mut module, &symbols, unit)
    })?;

    if let Some(&id) = symbols.helpers.get(&data::Helper::NullFail) {
        let mut ctx = cranelift_codegen::Context::new();
        let mut fb = cranelift_frontend::FunctionBuilderContext::new();

        ctx.func = checks::null_fail_function(&shared, &mut fb)?;
        defined.define(
            &mut module,
            &symbols,
            finish(shared.isa, id, "jaic.null_fail".into(), &mut ctx, None)?,
        )?;
    }

    // In the order of what each helper is, not the map's.
    let mut helpers: Vec<(data::Helper, FuncId)> =
        symbols.helpers.iter().map(|(&h, &id)| (h, id)).collect();

    helpers.sort_by_cached_key(|(h, _)| format!("{h:?}"));

    for (helper, id) in helpers {
        if let Some(code) = helper.machine_code(shared.arch) {
            defined.define(
                &mut module,
                &symbols,
                Compiled {
                    id,
                    name: format!("{helper:?}"),
                    alignment: 16,
                    code: code.into_owned(),
                    relocs: Vec::new(),
                    debug: None,
                    unwind: None,
                },
            )?;
        }
    }

    drop(shared);
    // What the debug sections and the linker read of each function stays.
    program.restore_funcs(
        bodies
            .into_iter()
            .map(|slot| {
                slot.into_inner()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
            })
            .collect(),
    );
    symbols.release_signatures();
    let place = Place {
        target,
        arch,
        layout,
        symbols: &symbols,
    };

    stages::time(Stage::Emit, || {
        object(program, &place, &*isa, module, defined, options, path)
    })?;
    Ok(vec![path.to_path_buf()])
}

/// What the object needs of the functions already defined in it: their debug information and
/// unwind tables, by function.
#[derive(Default)]
struct Defined {
    debug: Vec<(FuncId, debuginfo::FuncDebug)>,
    unwind: Vec<(FuncId, u32, cranelift_codegen::isa::unwind::UnwindInfo)>,
}

impl Defined {
    /// Puts `unit`'s code and relocations in `module` and keeps what the rest needs.
    fn define(
        &mut self,
        module: &mut ObjectModule,
        symbols: &Symbols,
        mut unit: Compiled,
    ) -> R<()> {
        for reloc in &mut unit.relocs {
            symbols.place_global(reloc);
        }

        stages::time(Stage::Emit, || {
            module
                .define_function_bytes(unit.id, unit.alignment, &unit.code, &unit.relocs)
                .map_err(|e| format!("in '{}': {e}", unit.name))
        })?;

        if let Some(d) = unit.debug {
            self.debug.push((unit.id, d));
        }

        if let Some(u) = unit.unwind {
            self.unwind.push((unit.id, unit.code.len() as u32, u));
        }

        Ok(())
    }
}

/// Writes the object file at `path`: the data, unwind tables, debug information and exports of
/// the functions `defined` already put in `module`. ELF and COFF go to the file as they are
/// laid out; Mach-O is written the same way, then its debug sections are patched in the file.
fn object(
    program: &mut Program,
    shared: &Place,
    isa: &dyn cranelift_codegen::isa::TargetIsa,
    module: ObjectModule,
    defined: Defined,
    options: &Options,
    path: &Path,
) -> R<()> {
    let (target, symbols) = (shared.target, shared.symbols);
    let Defined {
        debug,
        unwind,
    } = defined;

    let program = &*program;
    let mut product = module.finish();

    symbols.name_internal(&mut product, program);
    let frames: Vec<_> = unwind
        .into_iter()
        .map(|(id, size, info)| unwind::Frame {
            symbol: product.function_symbol(id),
            size,
            info,
        })
        .collect();

    unwind::emit(&mut product.object, isa, &frames)?;

    if target.os == jaic::target::TargetOs::Windows {
        dll_exports(&mut product.object, program, target);
    }

    let patches = if options.debug_info {
        let funcs: Vec<_> = debug
            .into_iter()
            .map(|(id, d)| {
                let place = debuginfo::Place {
                    symbol: product.function_symbol(id),
                };
                (place, d)
            })
            .collect();
        let globals: Vec<_> = symbols
            .globals
            .iter()
            .map(|&id| debuginfo::Place {
                symbol: product.data_symbol(id),
            })
            .collect();

        // Windows debuggers read CodeView (`DebugFormat::for_target` in `jaic-llvm`), the
        // others DWARF.
        if target.os == jaic::target::TargetOs::Windows {
            codeview::emit(&mut product.object, program, shared.arch, funcs, &globals)?;
            Vec::new()
        } else {
            debuginfo::emit(
                &mut product.object,
                program,
                shared.arch,
                funcs,
                &globals,
                &shared.layout,
            )?
        }
    } else {
        Vec::new()
    };
    let failed = |reason: &dyn std::fmt::Display| -> Error {
        format!("could not write `{}`: {reason}", path.display()).into()
    };

    let file = std::fs::File::create(path).map_err(|e| failed(&jaic::io_reason(&e)))?;

    product
        .object
        .write_stream(std::io::BufWriter::new(file))
        .map_err(|e| failed(&e))?;

    // Mach-O addresses are patched once the file is laid out.
    let macho = product.object.format() == object::BinaryFormat::MachO;

    drop(product);

    if macho {
        debuginfo::patch_macho(path, &patches, &shared.layout)?;
    }

    Ok(())
}

/// The `.drectve` section that puts each `#program_export` procedure in a DLL's export table
/// (harmless in an executable), as LLVM's `dllexport` does. A name the directives cannot carry
/// goes to the linker as an argument instead (`Target::exports_through_linker`).
fn dll_exports(
    object: &mut object::write::Object<'static>,
    program: &Program,
    target: jaic::target::Target,
) {
    let mut directives = String::new();
    let mut seen: jaic::fxhash::HashSet<&str> = jaic::fxhash::HashSet::default();

    for func in program.funcs.iter().flatten() {
        if let jaic::ir::Linkage::Export(name) = &func.linkage
            && !target.exports_through_linker(name)
            && seen.insert(name.as_str())
        {
            directives.push_str(" /EXPORT:");
            directives.push_str(name);
        }
    }

    if directives.is_empty() {
        return;
    }

    let section = object.add_section(
        Vec::new(),
        b".drectve".to_vec(),
        object::SectionKind::Linker,
    );

    object.set_section_data(section, directives.into_bytes(), 1);
}

/// Build options this backend cannot honour.
fn check_options(options: &Options) -> R<()> {
    if options.opt_level != OptLevel::O0 {
        return Err(unsupported(
            "optimized builds (`-o`, `-od`, `-O1` and above)",
        ));
    }

    let s = options.sanitize;

    if s.address || s.undefined || s.fuzzer {
        return Err(unsupported("sanitizers (`-sanitize`)"));
    }

    if s.coverage {
        return Err(unsupported("coverage (`-coverage`)"));
    }

    let c = &options.codegen;

    if options.emit_ir.is_some()
        || c.ir_after.is_some()
        || c.bitcode_after.is_some()
        || c.bitcode_before.is_some()
    {
        return Err(unsupported(
            "writing LLVM IR or bitcode (`-emit_ir`, `output_llvm_ir`, `output_bitcode`)",
        ));
    }

    if c.o0_passes.is_some() {
        return Err(unsupported("LLVM passes (`-dev_o0_passes`)"));
    }

    if options.cpu.is_some() || options.features.is_some() {
        return Err(unsupported(
            "a target CPU or features (`llvm_options.target_system_cpu`/`_features`)",
        ));
    }

    if c.frame_pointers == Some(false) {
        return Err(unsupported(
            "omitting frame pointers (`enable_frame_pointers = false`)",
        ));
    }

    if c.no_red_zone {
        return Err(unsupported("`disable_redzone`"));
    }

    Ok(())
}

/// Program-wide constructs this backend cannot compile.
fn check_program(program: &Program, arch: jaic::abi::Arch) -> R<()> {
    if !program.module_asm.is_empty() {
        return Err(unsupported("module assembly (`@Module_Asm`)"));
    }

    // What lowering never compiles, found before any function is: each is reported at its
    // function, as lowering would, but without the work of the functions before it.
    if let Some((func, gap)) = jaic::ir::first_gap(program, &capabilities(arch)) {
        return Err(unsupported(gap.describe()).at(|| format!("in '{func}'")));
    }

    for func in program.funcs.iter().flatten() {
        for inst in func.blocks.iter().flat_map(|b| &b.insts) {
            if let Some(what) = uncompilable(program, arch, inst) {
                let name = if func.name.is_empty() {
                    func.origin.thunk_name().to_string()
                } else {
                    func.name.clone()
                };

                return Err(unsupported(what).at(|| format!("in '{name}'")));
            }
        }
    }

    Ok(())
}

/// What lowering `inst` would reject as unsupported, if anything: the same constructs `Cx`
/// reports as it reaches them.
fn uncompilable(program: &Program, arch: jaic::abi::Arch, inst: &jaic::ir::Inst) -> Option<String> {
    use jaic::ir::{Callee, Inst, Intrinsic};

    let llvm = |id: &jaic::ir::ForeignId| {
        Some(program.foreigns[id.0 as usize].symbol.as_str()).filter(|s| s.starts_with("llvm."))
    };

    Some(match inst {
        Inst::ForeignAddr {
            foreign, ..
        } => format!("the address of the intrinsic `{}`", llvm(foreign)?),
        Inst::Call(call) => match &call.callee {
            Callee::Foreign(id) => {
                let symbol = llvm(id).filter(|s| jaic::ir::LlvmIntrinsic::parse(s).is_none())?;

                format!("the intrinsic `{symbol}`")
            }
            _ => return None,
        },
        Inst::Intrinsic(call) => match call.op {
            Intrinsic::CpuId
            | Intrinsic::X86Xgetbv
            | Intrinsic::X86Timestamp {
                ..
            }
            | Intrinsic::X86Random {
                ..
            }
            | Intrinsic::X86Fence(_)
            | Intrinsic::X86Pause
            | Intrinsic::X86Prefetch(_)
            | Intrinsic::Syscall
                if !arch.is_x86_64() =>
            {
                format!("the `#asm` instruction {:?}", call.op)
            }
            _ => return None,
        },
        _ => return None,
    })
}

/// What this backend lowers itself, where the toolchain has the 128-bit integer routines
/// (`jaic::ir::first_gap` names the rest, which LLVM compiles): 128-bit integers natively, and no
/// `float16`, `float128` or `long double`.
pub const CAPABILITIES: jaic::ir::Capabilities = jaic::ir::Capabilities {
    int128: true,
    int128_routines: true,
    float16: false,
    float128: false,
    x87: false,
    // Cranelift has no `st(0)` result and no 16-byte aligned stack argument, and no binary128
    // vector registers: LLVM compiles these (`jaic::abi::SigPlan::gap`).
    x87_aggregates: false,
    quad_aggregates: false,
    // LLVM lowers them; Cranelift has no `pcmpistri`.
    string_compare: false,
};

/// [`CAPABILITIES`] for `arch`: Windows toolchains have no 128-bit integer routines.
pub fn capabilities(arch: jaic::abi::Arch) -> jaic::ir::Capabilities {
    jaic::ir::Capabilities {
        int128_routines: arch != jaic::abi::Arch::Win64,
        ..CAPABILITIES
    }
}

/// The classes of the extra arguments a C-variadic call passes beyond `sig`'s parameters.
pub(crate) fn call_site_extra(
    func: &jaic::ir::Func,
    sig: &jaic::ir::Sig,
    args: &[jaic::ir::Val],
) -> Vec<jaic::ir::Ty> {
    if !sig.c_varargs {
        return Vec::new();
    }

    args.iter()
        .skip(sig.params.len())
        .map(|a| func.vals[a.0 as usize])
        .collect()
}

/// `sig` as a call passing `extra` after its parameters lowers it: a C-variadic call's extra
/// arguments are added as the scalars they are.
pub(crate) fn call_site_sig_of<'s>(
    sig: &'s jaic::ir::Sig,
    extra: &[jaic::ir::Ty],
) -> std::borrow::Cow<'s, jaic::ir::Sig> {
    if extra.is_empty() {
        return std::borrow::Cow::Borrowed(sig);
    }

    let mut full = sig.clone();

    full.params.extend_from_slice(extra);
    std::borrow::Cow::Owned(full)
}

/// Finds what lowering would refuse, before any function is compiled: it lowers every call
/// signature the functions use (into `shared.call_site_sigs`, where lowering reads them) and
/// checks the operations whose support depends on their operands. Together with
/// [`check_program`], what refusal this backend has is found here, so that LLVM can take the
/// build while the program is whole.
fn check_lowering(shared: &Shared) -> R<()> {
    use jaic::ir::{Callee, Inst, Intrinsic, Ty};

    let program = shared.program;
    let symbols = shared.symbols;

    for func in program.funcs.iter().flatten() {
        let named = |e: Error| {
            e.at(|| {
                format!(
                    "in '{}'",
                    if func.name.is_empty() {
                        func.origin.thunk_name()
                    } else {
                        &func.name
                    }
                )
            })
        };

        for inst in func.blocks.iter().flat_map(|b| &b.insts) {
            match inst {
                Inst::Call(call) => {
                    let sig = match &call.callee {
                        Callee::Indirect(_, sig) => Some(&**sig),
                        // A C-variadic function has no signature of its own to declare it
                        // with: each call site lowers its own.
                        Callee::Foreign(id)
                            if matches!(
                                symbols.foreigns[id.0 as usize],
                                data::ForeignSym::Func(_)
                            ) && symbols.foreign_sigs[id.0 as usize].is_none() =>
                        {
                            Some(&program.foreigns[id.0 as usize].sig)
                        }
                        _ => None,
                    };

                    if let Some(sig) = sig {
                        let extra = call_site_extra(func, sig, &call.args);

                        shared
                            .lowered_sig(&call_site_sig_of(sig, &extra))
                            .map_err(named)?;
                    }
                }
                Inst::Intrinsic(call) => match call.op {
                    Intrinsic::X86Random {
                        width, ..
                    } if shared.arch.is_x86_64()
                        && !matches!(width, Ty::I16 | Ty::I32 | Ty::I64) =>
                    {
                        return Err(named(unsupported(
                            "an x86 random instruction of this width",
                        )));
                    }
                    Intrinsic::WideInt(op, _) if !wide_int::supported(op, shared.arch) => {
                        return Err(named(unsupported(
                            "`s128` and `u128` division and float conversions on a target without the runtime routines",
                        )));
                    }
                    _ => {}
                },
                _ => {}
            }
        }
    }

    Ok(())
}

impl Shared<'_> {
    /// Lowers `sig` into the cache lowering reads, unless it is there.
    fn lowered_sig(&self, sig: &jaic::ir::Sig) -> R<()> {
        let mut cache = self.call_site_sigs.lock().expect("signature cache");

        if !cache.contains_key(sig) {
            let lowered = abi::lower_sig(
                sig,
                self.arch,
                self.target.is_apple(),
                self.symbols.call_conv,
                &self.layout,
            )?;

            cache.insert(sig.clone(), std::sync::Arc::new(lowered));
        }

        Ok(())
    }
}

/// What a function's debug information is made of besides the code: its index in the program,
/// the line of its first statement, its source positions and where its variables live.
type DebugInput = (
    usize,
    Option<u32>,
    Vec<debuginfo::SrcLoc>,
    Vec<Option<debuginfo::Home>>,
);

/// What every function's lowering reads; shared by the worker threads.
pub(crate) struct Shared<'a> {
    pub(crate) program: &'a Program,
    pub(crate) isa: &'a dyn cranelift_codegen::isa::TargetIsa,
    /// The target for functions that name no imported symbol's address, where the target has one
    /// (`isa::near_isa`).
    pub(crate) near_isa: Option<&'a dyn cranelift_codegen::isa::TargetIsa>,
    pub(crate) target: jaic::target::Target,
    pub(crate) arch: jaic::abi::Arch,
    pub(crate) layout: jaic::layout::DataLayout,
    pub(crate) symbols: &'a Symbols,
    /// Whether to write debug information (`docs/targets/debug-info.md`).
    pub(crate) debug_info: bool,
    /// The compiled functions of earlier builds, when the build keeps them.
    pub(crate) code_cache: Option<record::CodeCache>,
    /// The lowering of each signature a call site needs, made once however many sites share it
    /// (a C-variadic call's signature includes its extra arguments' classes).
    /// The signature of `Program::check_failed`, read before the functions leave the program.
    pub(crate) check_failed_sig: Option<jaic::ir::Sig>,
    pub(crate) call_site_sigs:
        std::sync::Mutex<jaic::fxhash::HashMap<jaic::ir::Sig, std::sync::Arc<abi::Lowered>>>,
}

/// What writing the object reads once the functions are compiled.
struct Place<'a> {
    target: jaic::target::Target,
    arch: jaic::abi::Arch,
    layout: jaic::layout::DataLayout,
    symbols: &'a Symbols,
}

/// One function's machine code, ready to be placed in the object.
struct Compiled {
    id: FuncId,
    name: String,
    alignment: u64,
    code: Vec<u8>,
    relocs: Vec<ModuleReloc>,
    debug: Option<debuginfo::FuncDebug>,
    unwind: Option<cranelift_codegen::isa::unwind::UnwindInfo>,
}

/// IR instructions per compile task: enough to keep the threads' queues short, few enough to
/// balance.
const INSTS_PER_TASK: usize = 2_000;

/// Lower and compile every function with a body, in parallel; `sink` takes each result on this
/// thread in task order, as soon as it and those before it are done.
fn compile_all(
    shared: &Shared,
    bodies: &[std::sync::Mutex<Option<jaic::ir::Func>>],
    mut sink: impl FnMut(Compiled) -> R<()>,
) -> R<()> {
    let size = |f: &jaic::ir::Func| f.blocks.iter().map(|b| b.insts.len() + 1).sum::<usize>();
    // Largest first, in tasks of about `INSTS_PER_TASK` instructions: the pool starts the big
    // functions early and the small ones even out the end.
    let mut funcs: Vec<(usize, usize)> = bodies
        .iter()
        .enumerate()
        .filter_map(|(i, f)| {
            f.lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .as_ref()
                .map(|f| (i, size(f)))
        })
        .collect();

    // Functions of one size go in the order of their symbolic keys, not of their numbers: a build
    // that takes kept bodies numbers them in another order than the build that made them.
    let keys = &shared.program.func_keys;

    funcs.sort_by_key(|&(i, n)| (std::cmp::Reverse(n), keys.get(i).copied().unwrap_or(0), i));
    let mut tasks: Vec<&[(usize, usize)]> = Vec::new();
    let mut start = 0;
    let mut insts = 0;

    for (k, &(_, n)) in funcs.iter().enumerate() {
        insts += n;

        if insts >= INSTS_PER_TASK {
            tasks.push(&funcs[start..=k]);
            (start, insts) = (k + 1, 0);
        }
    }

    if start < funcs.len() {
        tasks.push(&funcs[start..]);
    }

    jaic::pool::units_in_order(
        tasks.len(),
        |task| {
            let mut out = Vec::with_capacity(tasks[task].len());
            let mut ctx = cranelift_codegen::Context::new();
            let mut fb = cranelift_frontend::FunctionBuilderContext::new();

            for &(i, _) in tasks[task] {
                out.push(compile_one(shared, &bodies[i], i, &mut ctx, &mut fb)?);
            }

            Ok::<_, Error>(out)
        },
        |result| {
            for unit in result? {
                sink(unit)?;
            }

            Ok(())
        },
    )
}

/// Compiles the function in `slot` and leaves what debug information and linking read of it
/// there, its body freed.
fn compile_one(
    shared: &Shared,
    slot: &std::sync::Mutex<Option<jaic::ir::Func>>,
    index: usize,
    ctx: &mut cranelift_codegen::Context,
    fb: &mut cranelift_frontend::FunctionBuilderContext,
) -> R<Compiled> {
    let mut func = slot
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .take()
        .expect("has a body");
    let compiled = compile_body(shared, &func, index, ctx, fb);

    func.release_body();
    *slot
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(func);
    compiled
}

fn compile_body(
    shared: &Shared,
    func: &jaic::ir::Func,
    index: usize,
    ctx: &mut cranelift_codegen::Context,
    fb: &mut cranelift_frontend::FunctionBuilderContext,
) -> R<Compiled> {
    let name = if func.name.is_empty() {
        func.origin.thunk_name().to_string()
    } else {
        func.name.clone()
    };
    let id = shared.symbols.funcs[index].expect("declared");

    let started = TRACK_FUNCTIONS
        .load(std::sync::atomic::Ordering::Relaxed)
        .then(std::time::Instant::now);

    let legal = function::legalized(shared, func);
    let keyed = shared.code_cache.as_ref().and_then(|cache| {
        let key = stages::time(Stage::Lower, || cache.key(shared, &legal))?;

        Some((cache, key))
    });

    if let Some((cache, key)) = &keyed
        && let Some(hit) = cache.hit(shared, key, func, index, id, &name)
    {
        return Ok(hit);
    }

    ctx.clear();
    let lowered = stages::time(Stage::Lower, || {
        function::lower(shared, index, &legal, &mut ctx.func, fb)
    })
    .map_err(|e| e.at(|| format!("in '{name}'")))?;

    let debug = shared.debug_info.then_some((
        index,
        debuginfo::first_line(func),
        lowered.locs,
        lowered.homes,
    ));
    let instructions = ctx.func.dfg.num_insts();
    let (isa, cacheable) = (lowered.isa, lowered.cacheable);
    let compiled = stages::time(Stage::Emit, || finish(isa, id, name.clone(), ctx, debug));

    if let (Some((cache, key)), true, Ok(compiled)) = (keyed, cacheable, &compiled) {
        cache.keep(shared, &key, compiled);
    }

    if let Some(started) = started {
        record_function(started.elapsed().as_secs_f64(), instructions, &name);
    }

    compiled
}

/// Compile the function in `ctx` to machine code for function `id`; `debug` is program function
/// index, source positions and variable homes, for its debug information.
fn finish(
    isa: &dyn cranelift_codegen::isa::TargetIsa,
    id: FuncId,
    name: String,
    ctx: &mut cranelift_codegen::Context,
    debug: Option<DebugInput>,
) -> R<Compiled> {
    ctx.compile(isa, &mut ControlPlane::default())
        .map_err(|e| format!("in '{name}': Cranelift failed: {:?}", e.inner))?;
    let compiled = ctx.compiled_code().expect("just compiled");
    let alignment = u64::from(compiled.buffer.alignment);
    let code = compiled.buffer.data().to_vec();
    let relocs = compiled
        .buffer
        .relocs()
        .iter()
        .map(|r| ModuleReloc::from_mach_reloc(r, &ctx.func, id))
        .collect();
    let debug = debug.map(|(index, first_line, locs, homes)| {
        debuginfo::func_debug(index, name.clone(), first_line, locs, &homes, compiled)
    });

    let unwind = if isa.flags().unwind_info() {
        compiled
            .create_unwind_info(isa)
            .map_err(|e| format!("in '{name}': unwind information: {e:?}"))?
    } else {
        None
    };

    Ok(Compiled {
        id,
        name,
        alignment,
        code,
        relocs,
        debug,
        unwind,
    })
}

/// What every function's key starts with: the target, the backend and the options that change
/// the code it makes.
fn session_key(
    options: &Options,
    target: jaic::target::Target,
    isa: &dyn cranelift_codegen::isa::TargetIsa,
    near: Option<&dyn cranelift_codegen::isa::TargetIsa>,
) -> jaic::fingerprint::Fingerprint {
    use std::hash::Hash;

    let mut print = jaic::fingerprint::Fingerprint::new("cranelift code");

    VERSION.hash(&mut print);
    target.to_string().hash(&mut print);
    options.debug_info.hash(&mut print);
    options.codegen.function_sections.hash(&mut print);
    options.codegen.frame_pointers.hash(&mut print);
    options.codegen.macos_version.hash(&mut print);
    isa.flags().to_string().hash(&mut print);
    near.map(|isa| isa.flags().to_string()).hash(&mut print);
    print
}

/// The Cranelift type of an IR scalar class.
pub(crate) fn clif_ty(ty: jaic::ir::Ty) -> R<ir::Type> {
    use jaic::ir::Ty;
    Ok(match ty {
        Ty::I8 => ir::types::I8,
        Ty::I16 => ir::types::I16,
        Ty::I32 => ir::types::I32,
        Ty::I64 | Ty::Ptr => ir::types::I64,
        Ty::F32 => ir::types::F32,
        Ty::F64 => ir::types::F64,
        Ty::F80 | Ty::F128 => return Err(unsupported("`long double` values")),
    })
}

/// For the fuzz targets: bytes that read as System V unwind information are written again as the
/// same bytes, and no bytes make the reader fail otherwise than by saying `None`.
#[doc(hidden)]
pub fn check_unwind_bytes(bytes: &[u8]) {
    if let Some(info) = unwind::from_bytes(bytes) {
        assert_eq!(
            unwind::to_bytes(&info).as_deref(),
            Some(bytes),
            "unwind information does not write again as it was read"
        );
    }
}

#[cfg(test)]
mod tests {
    use jaic::diagnostics::Code;
    use test_support::compiler::compile_virtual;

    use super::{Error, check_program, isa};

    /// The types the compiler wants from the preload file.
    const PRELUDE: &str = "Allocator :: struct { proc: *void; data: *void; }
Source_Code_Location :: struct { fully_pathed_filename: string; line_number: s64; character_number: s64; }";

    /// What `check_program` finds in `go` of a module `User` (`main` calls it): the construct it
    /// names, or nothing.
    fn found(user: &str) -> Option<String> {
        let (c, result) = compile_virtual(
            &[
                ("/modules/User/module.jai", user),
                ("/prelude.jai", PRELUDE),
                ("/main.jai", "#import \"User\"; main :: () { go(); }"),
            ],
            "/main.jai",
            |options| {
                options.preload = Some("/prelude.jai".into());
                options.import_paths = vec!["/modules".into()];
                options.preload_stdlib = Some("/modules".into());
            },
        );

        // The mixed spread is a rejected construct, which fails the compile after the program is
        // generated; any other error is the test's own.
        if let Err(e) = result
            && e.code != Code::SpreadWithOtherArguments
        {
            panic!("{}", e.render(&c.src.sources));
        }

        let arch = isa::arch(jaic::target::Target::host()).unwrap();

        match check_program(&c.out.program, arch) {
            Ok(()) => None,
            Err(Error::Unsupported {
                what, ..
            }) => Some(what),
            Err(e) => panic!("{e}"),
        }
    }

    #[test]
    fn programs_lowering_accepts_pass_the_scan() {
        assert_eq!(found("go :: () { x := 1 + 2; }"), None);
    }
}
