//! The Cranelift target for a build: triple, calling convention and code generation flags.
use cranelift_codegen::isa::OwnedTargetIsa;
use cranelift_codegen::settings::{self, Configurable};
use jaic::abi::Arch;
use jaic::target::{Target, TargetAbi, TargetCpu, TargetOs};
use jaic_native::Options;

use super::{R, unsupported};

/// The calling-convention family of `target`, which must be one this backend compiles for:
/// x86-64 or `AArch64` on Linux or macOS, or x86-64 Windows with the Microsoft toolchain.
pub(crate) fn arch(target: Target) -> R<Arch> {
    match (target.cpu, target.os, target.abi) {
        (TargetCpu::X64 | TargetCpu::Arm64, TargetOs::Linux | TargetOs::MacOS, _)
        | (TargetCpu::X64, TargetOs::Windows, TargetAbi::Msvc) => target
            .arch()
            .ok_or_else(|| unsupported(format!("the target `{target}`"))),
        _ => Err(unsupported(format!(
            "the target `{target}` (only x86-64 and arm64 Linux and macOS, and x86-64 Windows MSVC)"
        ))),
    }
}

/// The triple Cranelift is given. On macOS it names the deployment target, which the object's
/// build version records, as LLVM's does (`jaic_native::macos_deployment_target`).
fn triple(target: Target, options: &Options) -> R<String> {
    let arch = match target.cpu {
        TargetCpu::X64 => "x86_64",
        TargetCpu::Arm64 => "aarch64",
        _ => return Err(unsupported(format!("the target `{target}`"))),
    };

    Ok(match target.os {
        TargetOs::MacOS => {
            let version =
                jaic_native::macos_deployment_target(options.codegen.macos_version.as_deref());
            format!("{arch}-apple-macosx{version}")
        }
        TargetOs::Linux => format!("{arch}-unknown-linux-gnu"),
        // COFF objects and the Microsoft x64 convention (`WindowsFastcall`), Cranelift's default
        // for this triple.
        TargetOs::Windows => format!("{arch}-pc-windows-msvc"),
        _ => return Err(unsupported(format!("the target `{target}`"))),
    })
}

/// The target ISA with the flags of an unoptimized build: no optimization, the single-pass
/// register allocator (half the compile time of the default one), position-independent code
/// (outside Windows),
/// frame records in every function (Apple's ABI needs them, and stack walks follow them), and
/// several scalar results returned however many registers they need, and 128-bit integers passed as
/// LLVM passes them. Windows frames larger than
/// a page probe each page as they grow, since the stack is committed one guard page at a time.
pub(crate) fn target_isa(target: Target, options: &Options) -> R<OwnedTargetIsa> {
    isa_with(target, options, true)
}

/// The same target for code that is not position independent through a GOT: Cranelift reaches
/// every symbol through the GOT when it is (a load from `GOTPCREL` on x86-64), and a GOT entry
/// cannot carry an offset, so a function that names a constant could not keep the constant's
/// place out of its code. `None` on Windows, whose code names every symbol directly already. A function compiled for it calls every function and names every
/// symbol as one the linker places near (`Cx::near`), so it names no imported address.
pub(crate) fn near_isa(target: Target, options: &Options) -> R<Option<OwnedTargetIsa>> {
    if target.os == TargetOs::Windows {
        return Ok(None);
    }

    isa_with(target, options, false).map(Some)
}

fn isa_with(target: Target, options: &Options, pic: bool) -> R<OwnedTargetIsa> {
    arch(target)?;
    let triple = triple(target, options)?;
    let windows = target.os == TargetOs::Windows;
    let mut flags = settings::builder();

    for (name, value) in [
        ("opt_level", "none"),
        ("regalloc_algorithm", "single_pass"),
        // Position independence through a GOT is ELF's and Mach-O's. A PE image is rebased by
        // its base relocations, and every COFF reference is PC-relative (`Symbols::coff`).
        (
            "is_pic",
            if windows || !pic {
                "false"
            } else {
                "true"
            },
        ),
        // The code generator calls the C library itself for operations the target lacks an
        // instruction for (`floor`, `ceil`, `trunc`, `memcpy` of an aggregate). Not position
        // independent, it names such a callee by absolute address unless it may call it relative
        // to the instruction, which the linker accepts (a stub or a PLT entry reaches a callee
        // in another image).
        (
            "use_colocated_libcalls",
            if windows || pic {
                "false"
            } else {
                "true"
            },
        ),
        ("preserve_frame_pointers", "true"),
        (
            "enable_verifier",
            if cfg!(debug_assertions) {
                "true"
            } else {
                "false"
            },
        ),
        ("enable_multi_ret_implicit_sret", "true"),
        // `s128` and `u128` arguments and results pass as LLVM passes them, so calls to
        // compiler-rt's 128-bit routines (and to LLVM-built code) agree on where the halves go.
        ("enable_llvm_abi_extensions", "true"),
        // Linux objects carry `.eh_frame` and Windows ones `.pdata`/`.xdata` (`unwind.rs`);
        // macOS unwinds by frame pointers.
        (
            "unwind_info",
            if windows || target.os == TargetOs::Linux {
                "true"
            } else {
                "false"
            },
        ),
        (
            "enable_probestack",
            if windows {
                "true"
            } else {
                "false"
            },
        ),
        ("probestack_strategy", "inline"),
        // x86-64 C-variadic calls pass their callee in it (`Helper::VariadicCall`).
        (
            "enable_pinned_reg",
            if target.cpu == TargetCpu::X64 {
                "true"
            } else {
                "false"
            },
        ),
    ] {
        flags
            .set(name, value)
            .map_err(|e| format!("Cranelift setting `{name}`: {e}"))?;
    }

    let builder = cranelift_codegen::isa::lookup_by_name(&triple)
        .map_err(|e| format!("Cranelift has no backend for `{triple}`: {e}"))?;

    builder
        .finish(settings::Flags::new(flags))
        .map_err(|e| format!("Cranelift target `{triple}`: {e}").into())
}
