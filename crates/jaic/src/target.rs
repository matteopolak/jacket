//! Target selection shared by the command-line tools: `-os`, `-cpu` and `-target` names, and
//! the `Options` they imply when a program is only checked.
//!
//! `jaic::target::Target` is the one value for what a program is built for: `os`, `cpu`, `abi` (`TargetAbi`: `Msvc`, `Gnu`, `Musl`, `Android`, `Apple`, `AppleSimulator`, `Wasi`, `Web`, `CortexM`, `Unknown`), plus `memory32` for `wasm32`. `Display` writes the LLVM triple.
//!
//! The compiler itself also builds and runs on 32-bit hosts (`i686-unknown-linux-gnu`): `compiler_host()` maps x86, arm, s390x and powerpc64 hosts to their `TargetCpu`, and CI runs the `jaic-syntax` and `jaic` tests on i686 in the full tier. A 32-bit host cannot run programs with 8-byte pointers at compile time, since the interpreter window needs a 64-bit address space, and its interpreter makes no native C calls, since every program it runs is in the window. CI's i686 run uses the `i686-host` nextest profile, which leaves out the tests of those two (`.config/nextest.toml`).
//!
//! The 32-bit (`wasm32`, i686, armv7, Cortex-M, AVR), big-endian (s390x, powerpc64) and freestanding targets are experimental: their behaviour and APIs may change in any release.
//!
//! ```text
//! x86_64-pc-windows-msvc   aarch64-unknown-linux-gnu   wasm64-unknown-wasi   wasm32-wasi
//! ```
//! Other spellings (`aarch64-w64-mingw32`, `arm64-apple-macosx11.0`) parse to the same value and print canonically.
//!
//! ## Selecting a target
//!
//! - `-os`, `-cpu` and `-target` become a `Selection`. `select_os_cpu` holds the one default: host CPU for the host OS, x64 for other OSes, wasm for the wasm OS.
//! - `-target` and a workspace's `llvm_options.target_system_triple` go through `Target::parse`, which rejects what jaic can't build for.
//! - `jaic-cli` resolves the final `Target`: `-os windows` off Windows is MinGW, `-os wasm` is a WASI command, a workspace with only `os_target = .WASM` is a bare module. `None` means the host.
//! - `jaic-llvm` matches on `os`/`abi`/`cpu` for every linker, archiver and extension decision. How the C runtime is linked: toolchain.
//!
//! ## Data layout
//!
//! `Target::data_layout()` is the only place a `DataLayout` is chosen (`crates/jaic/src/layout.rs`): pointer size and alignment, byte order, the alignment of each scalar, the size of an x87 `long double`, and the C type widths. It is stored in `sema::Options::layout` and copied into `Types`, `Interp` and the LLVM backend. `Ty::size` and `Ty::align` take it, so a pointer is the target's, never 8 bytes.
//!
//! `crates/jaic-llvm` has a test that builds an LLVM target machine for each supported triple and checks that `DataLayout` agrees with LLVM on `i8` to `i64`, `f32`, `f64`, `ptr` and byte order. `wasm32` pointers are 4 bytes (`Target::memory32`): `string` and `[]` are 12 bytes padded to 16 because `s64` counts stay 8-aligned, `Any` and `Allocator` are 8. `i686` Linux (`TargetCpu::X86`) has 4-byte pointers, `s64` and `float64` aligned to 4 (so `string` is 12 bytes) and a 12-byte `long double`; its ABI is `Arch::X86` (i386 System V: stack arguments, aggregates returned in memory). Builds target the Pentium 4 (`baseline_cpu`) unless told otherwise: LLVM's `generic` 32-bit x86 has no SSE2, so `float64` math would run on the x87 unit. `#asm { cpuid }` compiles for i686 (LLVM swaps `ebx` through another register, which holds the PIC base there); the other `#asm` instructions, `xgetbv` among them, need x86-64. `CPU` is `.CUSTOM` for every CPU the prelude's `CPU_Tag` lacks, so `#if` code that must tell them apart (bindings with per-CPU layouts) tests `ARCHITECTURE`, an `Architecture` enum declared in `stdlib/prelude/platform.jai` (`.X86`, `.WASM32`, ...). `s390x` Linux (`TargetCpu::S390x`, `-target s390x-unknown-linux-gnu`) is 64-bit big-endian with a binary128 `long double`; its ABI is `Arch::S390x` (z/Architecture ELF: 1-, 2-, 4- and 8-byte aggregates travel as exact-size integers, larger ones by reference, every aggregate result through a hidden pointer). The caller widens every integer argument narrower than 64 bits, and the callee every such result, by the type's signedness (`CAbi::extend`, `signext` and `zeroext` in the LLVM IR); `powerpc64` does the same. Compile-time code runs in the interpreter, whose loads and stores swap bytes when the program's order differs from the host's (`Interp::swap_bytes`) and which uses the emulated C library, since native functions would read the wrong bytes (`DataLayout::is_foreign_memory`). An `avr-none` program's window is 48 KiB (`SPAN16` in `interp/window.rs`). `powerpc64` Linux (`TargetCpu::PowerPc64`, `-target powerpc64-unknown-linux-gnu`) is 64-bit big-endian (`ELFv1`, as Debian's glibc is); its ABI is `Arch::PowerPc64` (every aggregate argument by value, every aggregate result through a hidden pointer in `r3`). `long double` is a plain `double` (IBM double-double is not modelled). `armv7` Linux (`TargetCpu::Arm`, `-target armv7-unknown-linux-gnueabihf`) has 4-byte pointers, `long` and `size_t`, and 8-aligned `s64`; its ABI is `Arch::Arm32` (hard-float AAPCS: aggregates up to 4 bytes are one integer, float aggregates travel in VFP registers, other results over 4 bytes use a hidden pointer, variadic calls use core registers). `qemu-arm` reserves the whole 4 GiB guest space, so `tools/dev/qemu_run.sh` gives it a 5 GiB virtual limit and no `-R`. `avr-none` (`TargetCpu::Avr`, `TargetOs::None`) has 2-byte pointers, all alignments 1, a 2-byte `int`, 4-byte `long` and a 10-byte `string`; its ABI is `Arch::Avr` (18 register bytes, each argument rounded to an even size, an aggregate wholly in registers or wholly on the stack, results over 8 bytes through a hidden pointer). Programs for a narrow target run at compile time in the interpreter's address window. The interpreter's libc emulation writes the i686 Linux `stat` record itself (`crates/jaic/src/interp/sandbox`); other 32-bit record layouts must be added there when a target needs them. Cross builds have no memory debugger (`Basic.Preamble` returns early unless the target is the build machine), so tests that read its state guard on `OS == BUILD_OS && CPU == BUILD_CPU`.
//!
//! Each line of a `tools/dev/*-roots.txt` file is a stdlib root that `tools/ci/cross_roots.sh` runs under the target's runner. Under qemu-user a vfork-style `clone` runs as a `fork`, so `Process` starts programs from a copy of itself that reports a failed `exec` through a pipe, and the host cannot start a guest binary, so tests that start their own executable put the words of `--runner` before it (`JACKET_TEST_RUNNER`, jacket test). The i686 root runs natively with `env` as its runner, since `jacket test` refuses a target that is not the machine's without one.
//!
//! Some sema IR is built from layout offsets, not constants: `box_any`, `Type_Info` arrays (`info_view`), relocations (`segments`), the stack-trace node (`trace_layout`) and the atomics. A hard-coded `8` or `16` there is a bug on a narrow target.
//!
//! ## Adding targets
//!
//! - New layout: change `Target::data_layout`; the agreement test says whether LLVM agrees.
//! - New OS or CPU: add the variant, its names, and `parse`/`Display` arms, then follow the compiler errors to each `match`. There are no string comparisons on target names.
//! - New C environment: a `TargetAbi` variant plus the matches (`Toolchain::for_target`, `DebugFormat`).
//!
//! Options: `-os`, `-cpu`, `-target`, `os_target`, `cpu_target`, `llvm_options.target_system_triple`. `JAIC_LINKER` and `JAIC_AR` pick tools, not targets.
//!
//! ## Tool target selection
//!
//! `jaic::target::Selection::build_target` owns command-line native target resolution;
//! `apply_for_mode` also supplies the effective OS/CPU for checking tools and jacket tests.
//! A triple takes precedence over OS/CPU flags. Native cross builds without a triple support
//! Windows, WASI, iOS (arm64) and Android (x64, arm64); checking and interpretation permit every supported OS/CPU combination.
//! Use this policy when adding a consumer rather than deriving defaults from the host again.
//! The compiler driver exposes argument inspection through `jaic_cli_args::arguments::target_flags`,
//! which preserves parser boundaries and uses its existing option table.
//!
//! Wasm uses its own CPU class in checking, interpretation and native builds, including when
//! `-cpu` is supplied. Native link eligibility is separate from OS/CPU metadata: compile-only
//! cases can check a cross target that has no configured native linker.
use std::path::{Path, PathBuf};

use crate::layout::DataLayout;
use crate::sema::{Options, long_double_for};

/// The operating system a program is built for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetOs {
    Windows,
    Linux,
    MacOS,
    /// iPhone and iPad (`Operating_System_Tag.IOS`), on a device or in the simulator
    /// ([`TargetAbi::AppleSimulator`]): Darwin with `UIKit` instead of `AppKit`.
    IOS,
    Wasm,
    /// Android on a 64-bit CPU: Linux with Bionic (`Operating_System_Tag.ANDROID`).
    Android,
    /// No operating system: a freestanding program with no libc and no system entry point
    /// (`Operating_System_Tag.NONE`).
    None,
}

/// The CPU a program is built for (`Wasm` is the CPU of a WebAssembly target).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetCpu {
    X64,
    Arm64,
    /// 32-bit x86 (i686).
    X86,
    /// IBM z/Architecture (s390x), 64-bit big-endian.
    S390x,
    PowerPc64,
    /// 32-bit ARM (armv7-a) with hard-float AAPCS.
    Arm,
    /// 8-bit AVR with 16-bit pointers (Harvard: code and data are separate address spaces).
    Avr,
    Wasm,
}

impl TargetCpu {
    /// Whether the C ABI on `os` has the caller widen a narrow integer argument (by its sign
    /// or with zeros), so a callee may read more than the type's bits.
    pub const fn caller_extends_integers(self, os: TargetOs) -> bool {
        match self {
            TargetCpu::S390x | TargetCpu::PowerPc64 | TargetCpu::Wasm => true,
            TargetCpu::X64 => !matches!(os, TargetOs::Windows),
            TargetCpu::Arm64 => matches!(os, TargetOs::MacOS | TargetOs::IOS),
            _ => false,
        }
    }
}

/// The Android API level programs are built for: the oldest release that has the Vulkan and
/// native-activity interfaces jaic's Android modules use. Every Android triple carries it
/// (`aarch64-unknown-linux-android24`).
pub const ANDROID_API_LEVEL: u32 = 24;

/// The iOS release programs are built for: the oldest one with the `Metal` and `UIKit` interfaces
/// jaic's iOS modules use. Every iOS triple carries it (`aarch64-apple-ios16.0`).
pub const IOS_MIN_VERSION: &str = "16.0";

/// The names `-os` accepts.
pub const OS_NAMES: [&str; 7] = [
    "linux", "windows", "macos", "ios", "wasm", "android", "none",
];

/// The OS named `name` (`linux`, `windows`, `macos`, `ios`, `wasm`, `android` or `none`), or `None` for any
/// other name.
pub fn parse_os(name: &str) -> Option<TargetOs> {
    match name {
        "linux" => Some(TargetOs::Linux),
        "windows" => Some(TargetOs::Windows),
        "macos" => Some(TargetOs::MacOS),
        "ios" => Some(TargetOs::IOS),
        "wasm" => Some(TargetOs::Wasm),
        "android" => Some(TargetOs::Android),
        "none" => Some(TargetOs::None),
        _ => None,
    }
}

/// Parse a `-cpu` value. `wasm` names the CPU of a WebAssembly target.
pub fn parse_cpu(name: &str) -> Option<TargetCpu> {
    match name {
        "x64" | "x86_64" => Some(TargetCpu::X64),
        "arm64" | "aarch64" => Some(TargetCpu::Arm64),
        "x86" | "i686" => Some(TargetCpu::X86),
        "s390x" => Some(TargetCpu::S390x),
        "ppc64" | "powerpc64" => Some(TargetCpu::PowerPc64),
        "arm" | "armv7" | "armhf" => Some(TargetCpu::Arm),
        "avr" => Some(TargetCpu::Avr),
        "wasm" => Some(TargetCpu::Wasm),
        _ => None,
    }
}

/// The name `parse_os` reads back to `os`.
pub fn os_name(os: TargetOs) -> &'static str {
    match os {
        TargetOs::Windows => "windows",
        TargetOs::Linux => "linux",
        TargetOs::MacOS => "macos",
        TargetOs::IOS => "ios",
        TargetOs::Wasm => "wasm",
        TargetOs::Android => "android",
        TargetOs::None => "none",
    }
}

/// The name of `cpu` as flags and notes spell it, such as `x64` or `ppc64`.
pub fn cpu_name(cpu: TargetCpu) -> &'static str {
    match cpu {
        TargetCpu::X64 => "x64",
        TargetCpu::Arm64 => "arm64",
        TargetCpu::X86 => "x86",
        TargetCpu::S390x => "s390x",
        TargetCpu::PowerPc64 => "ppc64",
        TargetCpu::Arm => "arm",
        TargetCpu::Avr => "avr",
        TargetCpu::Wasm => "wasm",
    }
}

/// The architecture of `cpu` as target triples spell it, such as `x86_64` or `aarch64`.
pub fn arch_name(cpu: TargetCpu) -> &'static str {
    match cpu {
        TargetCpu::X64 => "x86_64",
        TargetCpu::Arm64 => "aarch64",
        TargetCpu::X86 => "i686",
        TargetCpu::S390x => "s390x",
        TargetCpu::PowerPc64 => "powerpc64",
        TargetCpu::Arm => "armv7",
        TargetCpu::Avr => "avr",
        TargetCpu::Wasm => "wasm",
    }
}

/// The target `os` and `cpu` as messages name it: `aarch64-linux (arm64)`.
pub fn target_name(os: TargetOs, cpu: TargetCpu) -> String {
    format!("{}-{} ({})", arch_name(cpu), os_name(os), cpu_name(cpu))
}

/// The `Operating_System_Tag` member that names `os` (`OS`, `os_target`, `#module_parameters`
/// assertions).
pub fn os_member(os: TargetOs) -> &'static str {
    match os {
        TargetOs::Windows => "WINDOWS",
        TargetOs::Linux => "LINUX",
        TargetOs::MacOS => "MACOS",
        TargetOs::IOS => "IOS",
        TargetOs::Wasm => "WASM",
        TargetOs::Android => "ANDROID",
        TargetOs::None => "NONE",
    }
}

/// The `CPU_Tag` member that names `cpu`. A wasm target's CPU is `.CUSTOM`.
pub fn cpu_member(cpu: TargetCpu) -> &'static str {
    match cpu {
        TargetCpu::X64 => "X64",
        TargetCpu::Arm64 => "ARM64",
        TargetCpu::X86
        | TargetCpu::S390x
        | TargetCpu::PowerPc64
        | TargetCpu::Arm
        | TargetCpu::Avr
        | TargetCpu::Wasm => "CUSTOM",
    }
}

/// The `Architecture` member that names a target's CPU family, which `CPU_Tag` cannot: every
/// CPU the spec enum lacks is `.CUSTOM`. A WebAssembly target's memory width tells wasm32 from
/// wasm64.
pub fn architecture_member(cpu: TargetCpu, pointer_bytes: u32) -> &'static str {
    match (cpu, pointer_bytes) {
        (TargetCpu::X64, _) => "X64",
        (TargetCpu::Arm64, _) => "ARM64",
        (TargetCpu::X86, _) => "X86",
        (TargetCpu::S390x, _) => "S390X",
        (TargetCpu::PowerPc64, _) => "POWERPC64",
        (TargetCpu::Arm, _) => "ARM",
        (TargetCpu::Avr, _) => "AVR",
        (TargetCpu::Wasm, 4) => "WASM32",
        (TargetCpu::Wasm, _) => "WASM64",
    }
}

/// The C environment a target's code is built for and linked against.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetAbi {
    /// Windows with the Microsoft toolchain and CRT.
    Msvc,
    /// Windows with MinGW-w64 (`-gnu`, `mingw32`), or Linux with glibc.
    Gnu,
    /// Linux with musl.
    Musl,
    /// Android with Bionic.
    Android,
    /// macOS and iOS devices (Mach-O, Apple's frame-record and linker conventions).
    Apple,
    /// The iOS simulator: Apple's conventions, linked against the simulator SDK and recorded in
    /// the object as a simulator platform.
    AppleSimulator,
    /// A WebAssembly System Interface command.
    Wasi,
    /// A WebAssembly program a web page runs (`wasm64-unknown-web`): a WASI command, except that the
    /// page answers the host procedures a WASI command stubs (`Wasi_Runtime`'s `PAGE` parameter).
    Web,
    /// A Cortex-M core with no operating system (`thumbv7em-none-eabihf`): Thumb-2 code, the
    /// hard-float AAPCS, the core named by the triple.
    CortexM(CortexM),
    /// Nothing named: freestanding WebAssembly, bare metal (`*-none-elf`), or a Linux
    /// environment jaic has no name for.
    Unknown,
}

/// The Arm-M architecture of a Cortex-M target, the first part of its triple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CortexM {
    /// `thumbv7em`: Armv7E-M (Cortex-M4 and M7).
    V7em,
    /// `thumbv8m.main`: Armv8-M mainline (Cortex-M33).
    V8mMain,
}

impl CortexM {
    /// The architecture name a triple starts with.
    pub fn triple_arch(self) -> &'static str {
        match self {
            CortexM::V7em => "thumbv7em",
            CortexM::V8mMain => "thumbv8m.main",
        }
    }

    /// The name compiler-rt gives the builtins it builds for this architecture.
    pub fn compiler_rt_arch(self) -> &'static str {
        match self {
            CortexM::V7em => "armv7em",
            CortexM::V8mMain => "armv8m.main",
        }
    }

    /// LLVM's name for the oldest core of this architecture that QEMU and boards use.
    pub fn llvm_cpu(self) -> &'static str {
        match self {
            CortexM::V7em => "cortex-m4",
            CortexM::V8mMain => "cortex-m33",
        }
    }
}

/// What a build writes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum OutputKind {
    /// A program.
    Executable,
    /// A shared library (`.dll`, `.so`, `.dylib`).
    DynamicLibrary,
    /// A static archive.
    StaticLibrary,
}

/// `output` with `extension` appended, unless its name already ends in it: `21.3_alloc` becomes
/// `21.3_alloc.exe` (`with_extension` would make it `21.exe`, and `extension().is_none()` sees
/// `3_alloc` and adds nothing).
///
/// ```
/// use std::path::Path;
///
/// use jaic::target::with_output_extension;
///
/// assert_eq!(
///     with_output_extension(Path::new("21.3_alloc"), "exe"),
///     Path::new("21.3_alloc.exe")
/// );
/// assert_eq!(
///     with_output_extension(Path::new("game.EXE"), "exe"),
///     Path::new("game.EXE")
/// );
/// ```
pub fn with_output_extension(output: &Path, extension: &str) -> PathBuf {
    if output
        .extension()
        .is_some_and(|e| e.eq_ignore_ascii_case(extension))
    {
        return output.to_path_buf();
    }

    let mut name = output.as_os_str().to_os_string();

    name.push(".");
    name.push(extension);
    PathBuf::from(name)
}

/// What a program is built for: OS, CPU and C environment, parsed once from `-os`/`-cpu`,
/// `-target` or a workspace's build options and passed to everything that depends on it.
/// `Display` writes the LLVM triple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Target {
    pub os: TargetOs,
    pub cpu: TargetCpu,
    pub abi: TargetAbi,
    /// A `wasm32` target (32-bit memory); every other target, `wasm64` included, has 8-byte
    /// pointers.
    pub memory32: bool,
}

/// The data layout of every target there is: what a size or an alignment is compared against to
/// tell whether it depends on the target.
pub fn data_layouts() -> &'static [DataLayout] {
    static LAYOUTS: std::sync::OnceLock<Vec<DataLayout>> = std::sync::OnceLock::new();

    LAYOUTS.get_or_init(|| {
        crate::placement::long_lived(|| {
            let oses = [
                TargetOs::Windows,
                TargetOs::Linux,
                TargetOs::MacOS,
                TargetOs::IOS,
                TargetOs::Wasm,
                TargetOs::Android,
                TargetOs::None,
            ];
            let cpus = [
                TargetCpu::X64,
                TargetCpu::Arm64,
                TargetCpu::X86,
                TargetCpu::S390x,
                TargetCpu::PowerPc64,
                TargetCpu::Arm,
                TargetCpu::Avr,
                TargetCpu::Wasm,
            ];
            let mut layouts: Vec<DataLayout> = Vec::new();

            for os in oses {
                for cpu in cpus {
                    for memory32 in [false, true] {
                        let mut target = Target::new(os, cpu);

                        target.memory32 = memory32;

                        let layout = target.data_layout();

                        if !layouts.contains(&layout) {
                            layouts.push(layout);
                        }
                    }
                }
            }

            layouts
        })
    })
}

/// Refuses a triple whose words after the system are not an environment of that system, so that a
/// misspelling is not taken for the plain target.
fn check_ending(triple: &str, parts: &[&str], os: TargetOs, cpu: TargetCpu) -> Result<(), String> {
    let (systems, endings): (&[&str], &[&str]) = match os {
        TargetOs::Linux if cpu == TargetCpu::Arm => (&["linux"], &["gnueabihf", "musleabihf"]),
        TargetOs::Linux => (&["linux"], &["gnu", "musl"]),
        TargetOs::Android => (&["android"], &[]),
        TargetOs::Windows => (&["windows", "mingw32"], &["msvc", "gnu", "gnullvm"]),
        TargetOs::MacOS => (&["darwin", "macos", "macosx"], &[]),
        TargetOs::IOS => (&["ios"], &["simulator", "sim"]),
        TargetOs::Wasm | TargetOs::None => return Ok(()),
    };
    // Apple and Android put a version behind the system's name.
    let is_system = |part: &str| {
        systems.iter().any(|system| {
            part.strip_prefix(system)
                .is_some_and(|version| version.chars().all(|c| c.is_ascii_digit() || c == '.'))
        })
    };
    let ending = match parts.iter().position(|part| is_system(part)) {
        Some(at) => &parts[at + 1..],
        None => &parts[1..],
    };

    match ending {
        [] => Ok(()),
        [word] if endings.contains(word) => Ok(()),
        _ => {
            let ending = ending.join("-");

            Err(if endings.is_empty() {
                format!("unsupported target environment `{ending}` in `{triple}`")
            } else {
                format!(
                    "unsupported target environment `{ending}` in `{triple}`\nhelp: use one of: {}",
                    endings.join(", ")
                )
            })
        }
    }
}

impl Target {
    /// The OS and CPU with the usual environment for it: MSVC on Windows, glibc on Linux, WASI on
    /// wasm.
    pub fn new(os: TargetOs, cpu: TargetCpu) -> Target {
        let abi = match os {
            TargetOs::Windows => TargetAbi::Msvc,
            TargetOs::Linux => TargetAbi::Gnu,
            TargetOs::MacOS | TargetOs::IOS => TargetAbi::Apple,
            TargetOs::Wasm => TargetAbi::Wasi,
            TargetOs::Android => TargetAbi::Android,
            TargetOs::None => TargetAbi::Unknown,
        };

        Target {
            os,
            cpu,
            abi,
            memory32: false,
        }
    }

    /// The platform this compiler runs on.
    pub fn host() -> Target {
        let host = Options::host();
        let mut target = Target::new(host.os, host.cpu);

        target.abi = host.abi;
        target
    }

    /// The C environment of the machine this compiler was built for, on the system `os`.
    pub(crate) fn host_abi(os: TargetOs, cpu: TargetCpu) -> TargetAbi {
        if cfg!(target_env = "gnu") && os == TargetOs::Windows {
            TargetAbi::Gnu
        } else if cfg!(target_env = "musl") && os == TargetOs::Linux {
            TargetAbi::Musl
        } else {
            Target::new(os, cpu).abi
        }
    }

    /// The iOS simulator on `cpu`: Apple silicon Macs run the arm64 one, Intel Macs the x86-64 one.
    pub fn ios_simulator(cpu: TargetCpu) -> Target {
        Target {
            abi: TargetAbi::AppleSimulator,
            ..Target::new(TargetOs::IOS, cpu)
        }
    }

    /// A Windows build for `cpu`: the MSVC environment on a Windows host, MinGW-w64 (whose
    /// cross toolchains exist for macOS and Linux) elsewhere.
    pub fn windows(cpu: TargetCpu, msvc: bool) -> Target {
        Target {
            abi: if msvc {
                TargetAbi::Msvc
            } else {
                TargetAbi::Gnu
            },
            ..Target::new(TargetOs::Windows, cpu)
        }
    }

    /// The WebAssembly target `-os wasm` builds for: a WASI command with 64-bit memory.
    pub fn wasi() -> Target {
        Target::new(TargetOs::Wasm, TargetCpu::Wasm)
    }

    /// The WebAssembly target of a workspace that names no triple: a module the host calls
    /// through its exports.
    pub fn wasm_module() -> Target {
        Target {
            abi: TargetAbi::Unknown,
            ..Target::wasi()
        }
    }

    /// What a target triple such as `aarch64-pc-windows-msvc` says about the target.
    pub fn parse(triple: &str) -> Result<Target, String> {
        let parts: Vec<&str> = triple.split('-').collect();
        let (cpu, memory32) = match parts[0] {
            "x86_64" | "x64" | "amd64" => (TargetCpu::X64, false),
            "aarch64" | "arm64" => (TargetCpu::Arm64, false),
            "i686" | "i586" | "i486" | "i386" => (TargetCpu::X86, false),
            "s390x" => (TargetCpu::S390x, false),
            "powerpc64" | "ppc64" => (TargetCpu::PowerPc64, false),
            "arm" | "armv7" | "armv7a" | "armv7l" | "thumbv7em" | "thumbv8m.main" => {
                (TargetCpu::Arm, false)
            }
            "avr" => (TargetCpu::Avr, false),
            "wasm32" => (TargetCpu::Wasm, true),
            "wasm64" => (TargetCpu::Wasm, false),
            _ => return Err(format!("unsupported target architecture in `{triple}`")),
        };
        let gnu = parts
            .iter()
            .any(|p| p.starts_with("gnu") || p.starts_with("mingw"));
        let cortex_m = match parts[0] {
            "thumbv7em" => Some(CortexM::V7em),
            "thumbv8m.main" => Some(CortexM::V8mMain),
            _ => None,
        };

        if let Some(core) = cortex_m {
            if parts[1..] != ["none", "eabihf"] {
                return Err(format!(
                    "unsupported target in `{triple}`: a Cortex-M target is `{}-none-eabihf`",
                    core.triple_arch()
                ));
            }

            return Ok(Target {
                os: TargetOs::None,
                cpu,
                abi: TargetAbi::CortexM(core),
                memory32: false,
            });
        }

        if matches!(
            cpu,
            TargetCpu::X86 | TargetCpu::S390x | TargetCpu::PowerPc64 | TargetCpu::Arm
        ) && !parts.contains(&"linux")
        {
            return Err(format!(
                "unsupported target OS in `{triple}`: {} is built for Linux only",
                match cpu {
                    TargetCpu::X86 => "32-bit x86",
                    TargetCpu::Arm => "32-bit ARM",
                    TargetCpu::PowerPc64 => "powerpc64",
                    _ => "s390x",
                }
            ));
        }

        if cpu == TargetCpu::Arm && !parts.iter().any(|p| p.ends_with("eabihf")) {
            return Err(format!(
                "unsupported target environment in `{triple}`: 32-bit ARM is built for hard-float (`gnueabihf`, `musleabihf`)"
            ));
        }

        let (os, abi) = if cpu == TargetCpu::Wasm {
            // `wasm64-unknown-wasi`, `wasm32-wasi`, `wasm32-unknown-unknown`, `wasm64-unknown-web`.
            let system = parts.get(2).or(parts.get(1)).copied();
            let abi = match system {
                Some("wasi" | "wasip1" | "wasip2") => TargetAbi::Wasi,
                Some("web") => TargetAbi::Web,
                Some("unknown") => TargetAbi::Unknown,
                _ => return Err(format!("unsupported WebAssembly target `{triple}`")),
            };

            (TargetOs::Wasm, abi)
        } else if cpu == TargetCpu::Avr {
            // `avr-none`, `avr-none-elf`: bare metal, the only kind of AVR target.
            if !parts.contains(&"none") {
                return Err(format!(
                    "unsupported target OS in `{triple}`: AVR is built bare metal (`avr-none`)"
                ));
            }

            (TargetOs::None, TargetAbi::Unknown)
        } else if parts.contains(&"none") && parts.last() == Some(&"elf") {
            // `aarch64-none-elf`: bare metal. Only the CPUs jaic has a freestanding ABI for.
            if cpu != TargetCpu::Arm64 {
                return Err(format!(
                    "unsupported CPU for a freestanding target in `{triple}`: only aarch64 is supported"
                ));
            }

            (TargetOs::None, TargetAbi::Unknown)
        } else if parts
            .iter()
            .any(|p| matches!(*p, "windows" | "mingw32" | "w64"))
        {
            (
                TargetOs::Windows,
                if gnu {
                    TargetAbi::Gnu
                } else {
                    TargetAbi::Msvc
                },
            )
        } else if parts.iter().any(|p| p.starts_with("ios")) {
            // `aarch64-apple-ios16.0`, `arm64-apple-ios-simulator`, `x86_64-apple-ios-sim`.
            if let Some(version) = parts.iter().find_map(|p| p.strip_prefix("ios"))
                && !version.is_empty()
                && version != IOS_MIN_VERSION
            {
                return Err(format!(
                    "unsupported iOS version in `{triple}`: jaic builds for iOS {IOS_MIN_VERSION}"
                ));
            }

            let simulator = parts.iter().any(|p| matches!(*p, "simulator" | "sim"));

            if !matches!(cpu, TargetCpu::X64 | TargetCpu::Arm64)
                || (cpu == TargetCpu::X64 && !simulator)
            {
                return Err(format!(
                    "unsupported target CPU in `{triple}`: iOS devices are arm64, and the simulator is arm64 or x86_64"
                ));
            }

            (
                TargetOs::IOS,
                if simulator {
                    TargetAbi::AppleSimulator
                } else {
                    TargetAbi::Apple
                },
            )
        } else if parts
            .iter()
            .any(|p| p.starts_with("darwin") || p.starts_with("macos") || *p == "apple")
        {
            (TargetOs::MacOS, TargetAbi::Apple)
        } else if parts.contains(&"linux") && parts.iter().any(|p| p.starts_with("android")) {
            // `aarch64-linux-android24`: Android is 64-bit here.
            if let Some(level) = parts.iter().find_map(|p| p.strip_prefix("android"))
                && !level.is_empty()
                && level != ANDROID_API_LEVEL.to_string()
            {
                return Err(format!(
                    "unsupported Android API level in `{triple}`: jaic builds for API level {ANDROID_API_LEVEL}"
                ));
            }

            if !matches!(cpu, TargetCpu::X64 | TargetCpu::Arm64) {
                return Err(format!(
                    "unsupported target CPU in `{triple}`: Android is built for x86_64 and aarch64"
                ));
            }

            (TargetOs::Android, TargetAbi::Android)
        } else if parts.contains(&"linux") {
            let abi = if gnu {
                TargetAbi::Gnu
            } else if parts.iter().any(|p| p.starts_with("musl")) {
                TargetAbi::Musl
            } else {
                TargetAbi::Unknown
            };
            (TargetOs::Linux, abi)
        } else {
            return Err(format!("unsupported target OS in `{triple}`"));
        };

        check_ending(triple, &parts, os, cpu)?;

        Ok(Target {
            os,
            cpu,
            abi,
            memory32,
        })
    }

    /// How this target lays out data. The one place a layout is chosen. `wasm32` has 4-byte
    /// pointers; the rest are 64-bit little-endian.
    pub fn data_layout(self) -> DataLayout {
        let mut layout = DataLayout::lp64_little();

        if self.cpu == TargetCpu::Wasm && self.memory32 {
            layout.pointer_size = 4;
            layout.pointer_align = 4;
            layout.c.long = 4;
            layout.c.size_t = 4;
        }

        if self.cpu == TargetCpu::X86 {
            // System V i386: `s64` and `float64` align to 4, and `long double` is 12 bytes.
            layout.pointer_size = 4;
            layout.pointer_align = 4;
            layout.int_align = [1, 2, 4, 4];
            layout.float_align = [4, 4];
            layout.f80_size = 12;
            layout.f80_align = 4;
            layout.c.long = 4;
            layout.c.size_t = 4;
        }

        if self.cpu == TargetCpu::Arm {
            // AAPCS: 4-byte pointers and `long`, 8-byte `s64` and `float64` alignment, and a
            // `long double` that is a plain `double`.
            layout.pointer_size = 4;
            layout.pointer_align = 4;
            layout.c.long = 4;
            layout.c.size_t = 4;
        }

        if self.cpu == TargetCpu::Avr {
            // avr-gcc: 16-bit pointers, `int` and `size_t`, and no alignment padding at all.
            layout.pointer_size = 2;
            layout.pointer_align = 1;
            layout.int_align = [1, 1, 1, 1];
            layout.float_align = [1, 1];
            layout.stack_align = 1;
            layout.c.int = 2;
            layout.c.long = 4;
            layout.c.size_t = 2;
        }

        if self.cpu == TargetCpu::PowerPc64 {
            // ELFv1 powerpc64 is big-endian LP64; its `long double` is IBM double-double, which
            // `long_double_for` does not model.
            layout.endian = crate::layout::Endian::Big;
        }

        if self.cpu == TargetCpu::S390x {
            // z/Architecture ELF: big-endian, `long double` is a 16-byte binary128 aligned to 8.
            layout.endian = crate::layout::Endian::Big;
        }

        // LLP64: `long` stays 32 bits on 64-bit Windows.
        if self.os == TargetOs::Windows {
            layout.c.long = 4;
        }

        // The stdlib's wasm C library (`internal/files/wasi-libc`) declares 64-bit time fields
        // on wasm32 too.
        layout.c.time_long = if self.cpu == TargetCpu::Wasm {
            8
        } else {
            layout.c.long
        };
        layout
    }

    /// Make `options` target this.
    pub fn apply(self, options: &mut Options) {
        options.os = self.os;
        options.cpu = self.cpu;
        options.layout = self.data_layout();
        options.long_double = long_double_for(self.os, self.cpu, self.abi == TargetAbi::Gnu);
        options.msvc = self.abi == TargetAbi::Msvc;
        options.abi = self.abi;
    }

    /// The C environment this target is built for and linked against.
    pub fn toolchain(self) -> &'static crate::c_runtime::Toolchain {
        crate::c_runtime::Toolchain::for_target(self)
    }

    /// Whether the OS is Windows.
    pub fn is_windows(self) -> bool {
        self.os == TargetOs::Windows
    }

    /// Whether a `#program_export` named `name` reaches the linker as a `/EXPORT:` argument
    /// instead of a directive in the object. link.exe reads an object's directives in the ANSI
    /// code page unless they start with a UTF-8 byte order mark, and lld-link rejects the mark,
    /// so a name that is not ASCII has no directive both read; the command line (UTF-16) does.
    ///
    /// ```
    /// use jaic::target::Target;
    ///
    /// let msvc = Target::parse("x86_64-pc-windows-msvc").unwrap();
    /// assert!(msvc.exports_through_linker("export_\u{436}"));
    /// assert!(!msvc.exports_through_linker("export"));
    /// assert!(
    ///     !Target::parse("x86_64-pc-windows-gnu")
    ///         .unwrap()
    ///         .exports_through_linker("export_\u{436}")
    /// );
    /// ```
    pub fn exports_through_linker(self, name: &str) -> bool {
        self.is_windows() && self.abi == TargetAbi::Msvc && !name.is_ascii()
    }

    /// What `/EXPORT:` takes for each `#program_export` of a program with these functions and
    /// globals: the name, and `,DATA` after a variable's, which an import library then offers
    /// through its `__imp_` pointer only. `through_linker` chooses the names that go to the linker
    /// as arguments (`Target::exports_through_linker`) or those the objects carry. Sorted: the
    /// numbers of functions differ in a build that took modules from a cache.
    pub fn dll_exports(
        self,
        funcs: &[Option<crate::ir::Func>],
        globals: &[crate::ir::Global],
        through_linker: bool,
    ) -> std::collections::BTreeSet<String> {
        let procedures = funcs.iter().flatten().filter_map(|f| match &f.linkage {
            crate::ir::Linkage::Export(name) => Some((name, "")),
            crate::ir::Linkage::Internal => None,
        });
        let variables = globals
            .iter()
            .filter_map(|g| Some((g.export.as_ref()?, ",DATA")));

        procedures
            .chain(variables)
            .filter(|(name, _)| self.exports_through_linker(name) == through_linker)
            .map(|(name, kind)| format!("{name}{kind}"))
            .collect()
    }

    /// The file name extension an output of `kind` gets on this target, where the platform
    /// expects one: `exe`, `dll` and `lib` on Windows, `wasm` (or `a`) for WebAssembly, and
    /// `so` or `dylib` for a shared library on Linux, Android and macOS (with no `lib` prefix:
    /// a library named `app` is `app.so`).
    ///
    /// ```
    /// use jaic::target::{OutputKind, Target};
    ///
    /// let windows = Target::parse("x86_64-pc-windows-msvc").unwrap();
    /// assert_eq!(
    ///     windows.output_extension(OutputKind::Executable),
    ///     Some("exe")
    /// );
    /// let linux = Target::parse("x86_64-unknown-linux-gnu").unwrap();
    /// assert_eq!(linux.output_extension(OutputKind::Executable), None);
    /// assert_eq!(
    ///     linux.output_extension(OutputKind::DynamicLibrary),
    ///     Some("so")
    /// );
    /// assert_eq!(linux.output_extension(OutputKind::StaticLibrary), Some("a"));
    /// ```
    pub fn output_extension(self, kind: OutputKind) -> Option<&'static str> {
        if self.is_wasm() {
            return Some(match kind {
                OutputKind::StaticLibrary => "a",
                _ => "wasm",
            });
        }

        if !self.is_windows() {
            return match kind {
                // `#library "name"` looks for `name.a`, on bare metal too.
                OutputKind::StaticLibrary => Some("a"),
                _ if self.is_freestanding() => None,
                OutputKind::DynamicLibrary if self.is_apple() => Some("dylib"),
                OutputKind::DynamicLibrary => Some("so"),
                OutputKind::Executable => None,
            };
        }

        Some(match kind {
            OutputKind::Executable => "exe",
            OutputKind::DynamicLibrary => "dll",
            OutputKind::StaticLibrary => "lib",
        })
    }

    /// Whether the OS is WebAssembly.
    pub fn is_wasm(self) -> bool {
        self.os == TargetOs::Wasm
    }

    /// A bare-metal target: no operating system, libc, threads or system entry point.
    pub fn is_freestanding(self) -> bool {
        self.os == TargetOs::None
    }

    /// Whether the OS is macOS or iOS: Mach-O, Apple's linker and Apple's calling conventions.
    pub fn is_apple(self) -> bool {
        matches!(self.os, TargetOs::MacOS | TargetOs::IOS)
    }

    /// Whether the OS is macOS.
    pub fn is_macos(self) -> bool {
        self.os == TargetOs::MacOS
    }

    /// Whether the OS is iOS, a device or the simulator.
    pub fn is_ios(self) -> bool {
        self.os == TargetOs::IOS
    }

    /// Whether this is the iOS simulator.
    pub fn is_ios_simulator(self) -> bool {
        self.abi == TargetAbi::AppleSimulator
    }

    /// The calling-convention family for native code on this target; `None` for a 32-bit
    /// WebAssembly target.
    pub fn arch(self) -> Option<crate::abi::Arch> {
        use crate::abi::Arch;

        match (self.cpu, self.os) {
            (TargetCpu::Arm64, TargetOs::Windows) => Some(Arch::Win64Arm),
            (TargetCpu::Arm64, _) => Some(Arch::Aarch64),
            (TargetCpu::X64, TargetOs::Windows) => Some(Arch::Win64),
            (TargetCpu::X64, _) => Some(Arch::X86_64),
            (TargetCpu::X86, _) => Some(Arch::X86),
            (TargetCpu::S390x, _) => Some(Arch::S390x),
            (TargetCpu::PowerPc64, _) => Some(Arch::PowerPc64),
            (TargetCpu::Arm, _) => Some(Arch::Arm32),
            (TargetCpu::Avr, _) => Some(Arch::Avr),
            (TargetCpu::Wasm, _) => Some(Arch::Wasm),
        }
    }
}

impl std::str::FromStr for Target {
    type Err = String;

    fn from_str(triple: &str) -> Result<Self, String> {
        Target::parse(triple)
    }
}

impl std::fmt::Display for Target {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let arch = match self.cpu {
            TargetCpu::X64 => "x86_64",
            TargetCpu::Arm64 => "aarch64",
            TargetCpu::X86 => "i686",
            TargetCpu::S390x => "s390x",
            TargetCpu::PowerPc64 => "powerpc64",
            TargetCpu::Arm => match self.abi {
                TargetAbi::CortexM(core) => return write!(f, "{}-none-eabihf", core.triple_arch()),
                _ => "armv7",
            },
            TargetCpu::Avr => return write!(f, "avr-none-elf"),
            TargetCpu::Wasm if self.memory32 => return write!(f, "wasm32-{}", self.wasm_system()),
            TargetCpu::Wasm => return write!(f, "wasm64-{}", self.wasm_system()),
        };
        let rest = match (self.os, self.abi) {
            (TargetOs::Windows, TargetAbi::Gnu) => "pc-windows-gnu",
            (TargetOs::Windows, _) => "pc-windows-msvc",
            (TargetOs::MacOS, _) => "apple-darwin",
            (TargetOs::IOS, TargetAbi::AppleSimulator) => {
                return write!(f, "{arch}-apple-ios{IOS_MIN_VERSION}-simulator");
            }
            (TargetOs::IOS, _) => return write!(f, "{arch}-apple-ios{IOS_MIN_VERSION}"),
            (TargetOs::Linux, TargetAbi::Gnu) if self.cpu == TargetCpu::Arm => {
                "unknown-linux-gnueabihf"
            }
            (TargetOs::Linux, TargetAbi::Musl) if self.cpu == TargetCpu::Arm => {
                "unknown-linux-musleabihf"
            }
            (TargetOs::Linux, TargetAbi::Gnu) => "unknown-linux-gnu",
            (TargetOs::Linux, TargetAbi::Musl) => "unknown-linux-musl",
            (TargetOs::Linux, _) => "unknown-linux",
            (TargetOs::Android, _) => {
                return write!(f, "{arch}-unknown-linux-android{ANDROID_API_LEVEL}");
            }
            (TargetOs::None, _) => "none-elf",
            (TargetOs::Wasm, _) => unreachable!("a wasm OS has a wasm CPU"),
        };

        write!(f, "{arch}-{rest}")
    }
}

impl Target {
    /// The name of the folders that hold the builds of a library's bindings for this target
    /// (`linux-x64`, `windows-gnu-x64`, `ios-simulator-arm64`, `wasm-wasm32`); `None` for a
    /// freestanding target, which has none.
    ///
    /// ```
    /// use jaic::target::Target;
    ///
    /// let target = Target::parse("aarch64-unknown-linux-gnu").unwrap();
    ///
    /// assert_eq!(target.bindings_platform().as_deref(), Some("linux-arm64"));
    /// ```
    #[must_use]
    pub fn bindings_platform(self) -> Option<String> {
        let os = match (self.os, self.abi) {
            (TargetOs::None, _) => return None,
            (TargetOs::Wasm, _) if self.memory32 => return Some("wasm-wasm32".into()),
            (TargetOs::Wasm, _) => return Some("wasm-wasm64".into()),
            (TargetOs::Linux, TargetAbi::Musl) => "linux-musl",
            (TargetOs::Windows, TargetAbi::Gnu) => "windows-gnu",
            (TargetOs::IOS, TargetAbi::AppleSimulator) => "ios-simulator",
            (os, _) => os_name(os),
        };

        Some(format!("{os}-{}", cpu_name(self.cpu)))
    }

    fn wasm_system(self) -> &'static str {
        match self.abi {
            TargetAbi::Wasi => "unknown-wasi",
            TargetAbi::Web => "unknown-web",
            _ => "unknown-unknown",
        }
    }
}

/// The target the `-os`, `-cpu` and `-target` flags of a checking tool select.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Selection {
    pub os: Option<TargetOs>,
    pub cpu: Option<TargetCpu>,
    pub triple: Option<String>,
}

impl Selection {
    /// Resolve a command-line build target. Checking and interpretation permit any OS/CPU;
    /// native cross builds without a triple support Windows, WASI, iOS (arm64) and Android (x64, arm64).
    pub fn build_target(
        &self,
        host_os: TargetOs,
        host_cpu: TargetCpu,
        native: bool,
    ) -> Result<Option<Target>, String> {
        if let Some(triple) = &self.triple {
            return Target::parse(triple).map(Some);
        }

        let os = self.os.unwrap_or(host_os);
        let cpu = self.cpu.unwrap_or(host_cpu);

        if os == host_os && cpu == host_cpu {
            return Ok(None);
        }

        match os {
            TargetOs::Windows => Ok(Some(Target::windows(
                self.cpu.unwrap_or(if host_os == TargetOs::Windows { host_cpu } else { TargetCpu::X64 }),
                host_os == TargetOs::Windows,
            ))),
            _ if !native => Ok(None),
            TargetOs::IOS if cpu == TargetCpu::Arm64 => Ok(Some(Target::new(TargetOs::IOS, cpu))),
            TargetOs::IOS => Err(
                "an iOS device is arm64: pass -cpu arm64, or -target x86_64-apple-ios-simulator for the Intel simulator"
                    .into(),
            ),
            TargetOs::Android if matches!(cpu, TargetCpu::X64 | TargetCpu::Arm64) => {
                Ok(Some(Target::new(TargetOs::Android, cpu)))
            }
            TargetOs::Android => {
                Err("Android is built for x64 and arm64: pass -cpu x64 or -cpu arm64".into())
            }
            TargetOs::Wasm => Ok(Some(Target::wasi())),
            _ => Err("native cross-compilation is only supported for -os windows and -os wasm; pass -target <triple> for others".into()),
        }
    }

    /// Apply the compiler's effective command-line target, including native build defaults.
    pub fn apply_for_mode(&self, options: &mut Options, native: bool) -> Result<(), String> {
        match self.build_target(options.os(), options.cpu(), native)? {
            Some(target) => target.apply(options),
            None => select_os_cpu(options, self.os, self.cpu),
        }

        Ok(())
    }

    /// Apply the selection to `options` as `jaic` would for the same flags: a triple wins over
    /// the OS and CPU; otherwise [`select_os_cpu`]. Other options are kept.
    pub fn apply(&self, options: &mut Options) -> Result<(), String> {
        match &self.triple {
            Some(triple) => Target::parse(triple)?.apply(options),
            None => select_os_cpu(options, self.os, self.cpu),
        }

        Ok(())
    }
}

/// Apply `-os` and `-cpu` for checking only: that OS and CPU, with its usual C compiler. A
/// wasm target has its own CPU (`CUSTOM`), as a `-os wasm` build and the browser give it, and
/// any other OS than the host's defaults to x64 (Windows with the MinGW-style `long double`).
/// This is the one place that default is decided: the linter, the language server and the
/// command line pass no CPU of their own.
pub fn select_os_cpu(options: &mut Options, os: Option<TargetOs>, cpu: Option<TargetCpu>) {
    if os.is_none() && cpu.is_none() {
        return;
    }

    let host_os = options.os();

    options.os = os.unwrap_or(options.os());
    options.cpu = match options.os() {
        TargetOs::Wasm => TargetCpu::Wasm,
        // The one CPU a freestanding build supports.
        TargetOs::None | TargetOs::IOS => cpu.unwrap_or(TargetCpu::Arm64),
        os => cpu.unwrap_or(if os == host_os {
            options.cpu()
        } else {
            TargetCpu::X64
        }),
    };
    options.layout = Target {
        memory32: false,
        ..Target::new(options.os(), options.cpu())
    }
    .data_layout();
    options.long_double = long_double_for(
        options.os(),
        options.cpu(),
        options.os() == TargetOs::Windows && host_os != TargetOs::Windows,
    );

    // Another OS is checked with its usual C compiler, which for Windows is MinGW's.
    if options.os() != host_os {
        options.msvc = false;
        options.abi = Target::new(options.os(), options.cpu()).abi;
    }
}

#[cfg(test)]
mod tests;
