//! Writing a module's machine code with TPDE instead of LLVM's code generator (`-backend tpde`,
//! `docs/native/tpde-backend.md`). The module is lowered as for LLVM, except that its debug
//! information is debug locations only (turned into line tables from where TPDE placed their
//! code, [`Lines`]), results beyond TPDE's return registers go through memory
//! ([`result_registers`]), and `cpuid` and `xgetbv` are written in the inline assembly TPDE
//! compiles (the forms of Clang's `cpuid.h`).
use std::path::Path;

use inkwell::context::Context;
use inkwell::targets::FileType;
use inkwell::values::FunctionValue;
use jaic::ir::{Inst, Intrinsic, Program};
use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_native::{OptLevel, Options};

use crate::machine::target_machine;

/// How many integer and floating-point results TPDE returns in registers.
pub(crate) struct ResultRegisters {
    pub(crate) int: usize,
    pub(crate) float: usize,
}

/// Why TPDE cannot write this build, before anything is lowered: TPDE writes unoptimized ELF
/// objects for x86-64 and `AArch64` Linux, and honours none of the options that change LLVM's
/// code generation.
pub(crate) fn check(options: &Options, target: Target) -> Result<(), String> {
    let refuse = |what: &str| Err(format!("TPDE does not support {what} (target {target})"));

    if !cfg!(feature = "tpde") {
        return Err(
            "this jaic was built without TPDE\nhelp: build jaic-cli with `--features tpde`, or \
             use `-backend llvm` or `-backend cranelift`"
                .into(),
        );
    }

    if target.os != TargetOs::Linux || !matches!(target.cpu, TargetCpu::X64 | TargetCpu::Arm64) {
        return refuse("this target: it writes ELF objects for x86-64 and arm64 Linux only");
    }

    if options.opt_level != OptLevel::O0 {
        return refuse("optimized builds (`-o`, `-O1` and above)");
    }

    if options.sanitize.any() {
        return refuse("sanitizers or coverage");
    }

    if options.cpu.is_some() || options.features.is_some() {
        return refuse("`-cpu` or target features: it writes code for the baseline CPU");
    }

    let codegen = &options.codegen;

    if codegen
        .machine_level
        .is_some_and(|level| level != OptLevel::O0)
    {
        return refuse("`machine_code_optimization_setting`");
    }

    if codegen.o0_passes.is_some() {
        return refuse("`-dev_o0_passes`");
    }

    Ok(())
}

/// Why TPDE cannot compile `program`, found before anything is lowered: `#asm` string compares
/// (`pcmpistri` and its kin) lower to vectors of booleans, which TPDE does not compile.
pub(crate) fn check_program(program: &Program, target: Target) -> Result<(), String> {
    let compare = instructions(program).find_map(|inst| match inst {
        Inst::Intrinsic(call) if matches!(call.op, Intrinsic::StringCompare(..)) => Some(call.op),
        _ => None,
    });

    match compare {
        Some(op) => Err(format!(
            "TPDE does not support the `#asm` string compare {op:?} (target {target})\nhelp: use \
             `-backend llvm`"
        )),
        None => Ok(()),
    }
}

/// Every instruction of `program`'s functions.
fn instructions(program: &Program) -> impl Iterator<Item = &Inst> {
    program
        .funcs
        .iter()
        .flatten()
        .flat_map(|f| &f.blocks)
        .flat_map(|b| &b.insts)
}

/// How many integer and floating-point results TPDE returns in registers: those of the C
/// convention (LLVM's own code generator returns more).
pub(crate) fn result_registers(target: Target) -> ResultRegisters {
    match target.cpu {
        TargetCpu::Arm64 => ResultRegisters {
            int: 8,
            float: 8,
        },
        _ => ResultRegisters {
            int: 2,
            float: 2,
        },
    }
}

/// The assembly a TPDE build needs beside its compiled modules, which TPDE cannot hold: the
/// program's `@Module_Asm` text and, when it switches fibers, the fiber routines
/// (`jaic::fiber::object_asm`). `None` when there is none.
pub(crate) fn assembly(program: &Program, target: Target) -> Option<String> {
    let fibers = instructions(program).any(|inst| {
        matches!(inst, Inst::Intrinsic(call)
                if matches!(call.op, Intrinsic::FiberInit | Intrinsic::FiberSwitch))
    });
    let mut text = program.module_asm.join("\n");

    if fibers && let Some(routines) = target.arch().and_then(jaic::fiber::object_asm) {
        text.push('\n');
        text.push_str(&routines);
    }

    (!text.trim().is_empty()).then_some(text)
}

/// Assemble `text` with LLVM into the object `path`.
pub(crate) fn write_assembly(text: &str, options: &Options, path: &Path) -> Result<(), String> {
    let (machine, triple, ..) = target_machine(options)?;
    let context = Context::create();
    let module = context.create_module("jai.asm");

    module.set_triple(&triple);
    module.set_data_layout(&machine.get_target_data().get_data_layout());
    crate::llvm_c::append_module_asm(&module, text);
    machine
        .write_to_file(&module, FileType::Object, path)
        .map_err(|e| e.to_string())
}

/// What a TPDE object's line tables are made from: the program, and the functions the module
/// defines, by program index. Only a TPDE build reads it.
#[cfg_attr(not(feature = "tpde"), allow(dead_code))]
pub(crate) struct Lines<'a, 'ctx> {
    pub(crate) program: &'a Program,
    pub(crate) arch: jaic::abi::Arch,
    pub(crate) defined: &'a [(usize, FunctionValue<'ctx>)],
}

/// Compile `module` with TPDE and write the object to `path`, with line tables and procedures
/// when `lines` is given.
#[cfg(feature = "tpde")]
#[allow(unsafe_code)]
pub(crate) fn write(
    module: &inkwell::module::Module<'_>,
    path: &Path,
    lines: Option<Lines>,
) -> Result<(), String> {
    let module_ref = module.as_mut_ptr().cast();
    // The module is live and only this thread uses it; nothing reads it afterwards.
    let object = match lines {
        // SAFETY: as above.
        None => unsafe { tpde_sys::compile(module_ref) },
        // SAFETY: as above.
        Some(lines) => unsafe {
            tpde_sys::compile_with_sections(module_ref, &mut |funcs| line_sections(&lines, funcs))
        },
    }
    .map_err(|e| format!("TPDE could not compile this build:\n{e}"))?;

    std::fs::write(path, object).map_err(|e| {
        format!(
            "could not write `{}`: {}",
            path.display(),
            jaic::io_reason(&e)
        )
    })
}

/// The debug sections of the functions TPDE compiled: each defined function's code, with its
/// lines read from the locations of its LLVM instructions. The lines are the procedure's own
/// file's (as LLVM's debug information has them) and have no lexical blocks.
#[cfg(feature = "tpde")]
fn line_sections(
    lines: &Lines,
    funcs: &[tpde_sys::CodeFunc],
) -> Result<Vec<tpde_sys::DebugSection>, String> {
    use inkwell::values::AsValueRef;
    use jaic_dwarf::{SrcLoc, Symbol};
    use jaic_tpde::debug::Placed;

    let defined: jaic::fxhash::HashMap<*mut std::ffi::c_void, (usize, FunctionValue)> = lines
        .defined
        .iter()
        .map(|&(i, f)| (f.as_value_ref().cast(), (i, f)))
        .collect();
    let placed = funcs
        .iter()
        .enumerate()
        .filter_map(|(n, code)| {
            let &(index, function) = defined.get(&code.function)?;
            let func = lines.program.funcs[index].as_ref()?;
            let file = func.source_file;
            let local = matches!(
                function.get_linkage(),
                inkwell::module::Linkage::Internal | inkwell::module::Linkage::Private
            );

            Some(Placed {
                index,
                symbol: Symbol {
                    symbol: n as u32,
                    external: !local,
                },
                name: func.name.clone(),
                size: code.size,
                locs: code
                    .lines
                    .iter()
                    .map(|l| SrcLoc {
                        file,
                        line: l.line,
                        col: l.col,
                        scope: 0,
                    })
                    .collect(),
                starts: (0u32..)
                    .zip(code.lines)
                    .map(|(k, l)| (l.offset, k))
                    .collect(),
            })
        })
        .collect();

    jaic_tpde::debug::sections(lines.program, lines.arch, placed)
}

#[cfg(not(feature = "tpde"))]
pub(crate) fn write(
    _module: &inkwell::module::Module<'_>,
    _path: &Path,
    _lines: Option<Lines>,
) -> Result<(), String> {
    unreachable!("`check` refuses TPDE builds without the feature")
}
