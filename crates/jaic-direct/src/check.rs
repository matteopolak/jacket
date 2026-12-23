//! What this backend refuses, found before anything is released, so `program` is whole for
//! another backend. Lowering then asserts instead of refusing.
use jaic::abi::Arch;
use jaic::ir::{Callee, Func, Gap, Inst, Program};
use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_asm::x64::Text;
use jaic_native::{Codegen, OptLevel, Options, Sanitize};

use crate::Error;
use crate::a64::lower::A64Lower;
use crate::func::lower::TargetLower;
use crate::x64::lower::X64Lower;

/// The name of `inst` as a refusal says it: the variant, with the operation where there is one.
pub fn inst_name(inst: &Inst) -> String {
    match inst {
        Inst::IConst {
            ..
        } => "IConst".into(),
        Inst::FConst {
            ..
        } => "FConst".into(),
        Inst::Bin {
            op, ..
        } => format!("Bin({op:?})"),
        Inst::Un {
            op, ..
        } => format!("Un({op:?})"),
        Inst::Cmp {
            op, ..
        } => format!("Cmp({op:?})"),
        Inst::Conv {
            op, ..
        } => format!("Conv({op:?})"),
        Inst::SlotAddr {
            ..
        } => "SlotAddr".into(),
        Inst::GlobalAddr {
            ..
        } => "GlobalAddr".into(),
        Inst::FuncAddr {
            ..
        } => "FuncAddr".into(),
        Inst::ForeignAddr {
            ..
        } => "ForeignAddr".into(),
        Inst::Load {
            ..
        } => "Load".into(),
        Inst::Store {
            ..
        } => "Store".into(),
        Inst::PtrAdd {
            ..
        } => "PtrAdd".into(),
        Inst::Copy {
            ..
        } => "Copy".into(),
        Inst::Vector {
            ..
        } => "Vector".into(),
        Inst::Zero {
            ..
        } => "Zero".into(),
        Inst::Call(call) => match call.callee {
            Callee::Func(_) => "Call".into(),
            Callee::Foreign(_) => "Call(foreign)".into(),
            Callee::Indirect(..) => "Call(indirect)".into(),
        },
        Inst::Intrinsic(call) => format!("Intrinsic({:?})", call.op),
        Inst::Asm(_) => "an `#asm` block".into(),
        Inst::Loc {
            ..
        } => "Loc".into(),
    }
}

/// Every reason this backend leaves a build to another one: a closed list, decided from the
/// options, the target and the program before any code is made. docs/tools/build-profiles.md
/// has a row for each.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rule {
    OptimizedBuild,
    Sanitizers,
    EmitIr,
    TargetFeatures,
    IrOutput,
    LlvmPasses,
    FramePointers,
    MachineLevel,
    Target,
    ModuleAsm,
    WideFloat,
    WideInt,
    LlvmIntrinsic,
    OverAlignedArgument,
    FrameSize,
    Section,
    WasmStacks,
    WasmCycleCounter,
}

impl Rule {
    /// Every rule, in the order of the documented table.
    pub const ALL: [Rule; 18] = [
        Rule::OptimizedBuild,
        Rule::Sanitizers,
        Rule::EmitIr,
        Rule::TargetFeatures,
        Rule::IrOutput,
        Rule::LlvmPasses,
        Rule::FramePointers,
        Rule::MachineLevel,
        Rule::Target,
        Rule::ModuleAsm,
        Rule::WideFloat,
        Rule::WideInt,
        Rule::LlvmIntrinsic,
        Rule::OverAlignedArgument,
        Rule::FrameSize,
        Rule::Section,
        Rule::WasmStacks,
        Rule::WasmCycleCounter,
    ];

    /// The rule's name in the documented table.
    pub fn name(self) -> &'static str {
        match self {
            Rule::OptimizedBuild => "optimization",
            Rule::Sanitizers => "sanitizers",
            Rule::EmitIr => "emit-ir",
            Rule::TargetFeatures => "cpu-features",
            Rule::IrOutput => "llvm-output",
            Rule::LlvmPasses => "llvm-passes",
            Rule::FramePointers => "frame-pointers",
            Rule::MachineLevel => "machine-level",
            Rule::Target => "target",
            Rule::ModuleAsm => "module-asm",
            Rule::WideFloat => "wide-float",
            Rule::WideInt => "wide-int",
            Rule::LlvmIntrinsic => "llvm-intrinsic",
            Rule::OverAlignedArgument => "argument-alignment",
            Rule::FrameSize => "frame-size",
            Rule::Section => "section",
            Rule::WasmStacks => "wasm-fibers",
            Rule::WasmCycleCounter => "wasm-cycle-counter",
        }
    }
}

/// What a lowering says of a construct it does not compile.
pub struct Refusal {
    /// The rule it belongs to; `None` when the IR is not what a lowering takes, which is a fault
    /// of the compiler and stops the build.
    rule: Option<Rule>,
    what: String,
}

impl Refusal {
    pub(crate) fn new(rule: Rule, what: impl Into<String>) -> Refusal {
        Refusal {
            rule: Some(rule),
            what: what.into(),
        }
    }

    pub(crate) fn fault(what: impl Into<String>) -> Refusal {
        Refusal {
            rule: None,
            what: what.into(),
        }
    }
}

pub(crate) fn unsupported(rule: Rule, what: impl std::fmt::Display) -> Error {
    Error::Unsupported {
        rule,
        what: what.to_string(),
        place: None,
    }
}

/// What a construct the legalizer leaves to the backend is refused as.
fn unsupported_gap(gap: Gap) -> Error {
    let rule = match gap {
        Gap::Int128(_) => Rule::WideInt,
        _ => Rule::WideFloat,
    };

    unsupported(rule, gap.describe())
}

/// Build options this backend cannot honour.
///
/// # Errors
/// [`Error::Unsupported`] naming the option.
pub fn check_options(options: &Options) -> Result<(), Error> {
    // Every field is named, so a new option does not compile until it is decided here.
    let Options {
        opt_level,
        // Checked against the targets direct lowers for.
        target: _,
        emit_ir,
        debug_info: _,
        sanitize,
        cpu,
        features,
        codegen,
        // Caches, of compiled functions and of LLVM's `module_units`, which change no output.
        code_store: _,
        object_cache: _,
    } = options;
    let Sanitize {
        address,
        undefined,
        coverage,
        fuzzer,
    } = *sanitize;
    let Codegen {
        machine_level,
        // The optimization pipeline's switches: an unoptimized build has no pipeline.
        loop_unrolling: _,
        loop_vectorization: _,
        slp_vectorization: _,
        merge_functions: _,
        // Honoured by the object writer.
        function_sections: _,
        macos_version: _,
        // Direct inlines only what is marked `inline` and makes no tail calls.
        disable_inlining: _,
        tail_calls: _,
        // How LLVM divides its work, and its verifier.
        split_modules: _,
        single_unit: _,
        units: _,
        units_of_llvm: _,
        module_units: _,
        split_units: _,
        verify_ir: _,
        o0_passes,
        frame_pointers,
        // Direct never uses the red zone.
        no_red_zone: _,
        ir_after,
        bitcode_after,
        bitcode_before,
    } = codegen;
    let refused = [
        (
            *opt_level != OptLevel::O0,
            Rule::OptimizedBuild,
            "optimized builds (`-o`, `-od`, `-O1` and above)",
        ),
        (
            address || undefined || fuzzer || coverage,
            Rule::Sanitizers,
            "sanitizers and coverage (`-sanitize`, `-coverage`)",
        ),
        (
            emit_ir.is_some(),
            Rule::EmitIr,
            "writing LLVM IR (`-emit_ir`)",
        ),
        (
            cpu.is_some() || features.is_some(),
            Rule::TargetFeatures,
            "a target CPU or features",
        ),
        (
            ir_after.is_some() || bitcode_after.is_some() || bitcode_before.is_some(),
            Rule::IrOutput,
            "writing LLVM IR or bitcode (`output_llvm_ir`, `output_bitcode`)",
        ),
        (
            o0_passes.is_some(),
            Rule::LlvmPasses,
            "an LLVM pass pipeline (`-dev_o0_passes`)",
        ),
        (
            *frame_pointers == Some(false),
            Rule::FramePointers,
            "leaving out frame pointers (`enable_frame_pointers`)",
        ),
        (
            machine_level.is_some_and(|level| level != OptLevel::O0),
            Rule::MachineLevel,
            "a machine code optimization level (`machine_code_optimization_setting`)",
        ),
    ];

    match refused.iter().find(|(asked, ..)| *asked) {
        Some(&(_, rule, what)) => Err(unsupported(rule, what)),
        None => Ok(()),
    }
}

pub(crate) fn at(func: &Func, refusal: Refusal) -> Error {
    let place = format!("in '{}'", func.display_name());
    let Refusal {
        rule,
        what,
    } = refusal;

    match rule {
        Some(rule) => Error::Unsupported {
            rule,
            what,
            place: Some(place),
        },
        None => Error::Failed(format!(
            "direct cannot lower {what}, {place} (a fault in jaic)"
        )),
    }
}

/// What a call needs that the x86-64 lowering does not give: an `llvm.*` procedure it has no
/// lowering of.
fn call_refusal(program: &Program, inst: &Inst) -> Option<Refusal> {
    let Inst::Call(call) = inst else {
        return None;
    };
    let Callee::Foreign(id) = call.callee else {
        return None;
    };
    let foreign = &program.foreigns[id.0 as usize];

    (foreign.symbol.starts_with("llvm.")
        && jaic::ir::LlvmIntrinsic::parse(&foreign.symbol).is_none())
    .then(|| {
        Refusal::new(
            Rule::LlvmIntrinsic,
            format!("the intrinsic `{}`", foreign.symbol),
        )
    })
}

/// A call that hands C a by-value argument the frame cannot align.
fn argument_refusal(program: &Program, inst: &Inst) -> Option<Refusal> {
    let Inst::Call(call) = inst else {
        return None;
    };
    let sig = match &call.callee {
        Callee::Foreign(id) => &program.foreigns[id.0 as usize].sig,
        Callee::Indirect(_, sig) => sig,
        Callee::Func(_) => return None,
    };

    crate::abi::alignment_refusal(sig).map(|why| Refusal::new(Rule::OverAlignedArgument, why))
}

/// The same for a procedure C calls, which keeps its own copy of such an argument.
fn scan_alignment(program: &Program) -> Result<(), Error> {
    for func in program.funcs.iter().flatten() {
        if let Some(why) = crate::abi::alignment_refusal(&func.sig) {
            return Err(
                unsupported(Rule::OverAlignedArgument, why).at(|| format!("in '{}'", func.name))
            );
        }
    }

    Ok(())
}

/// The same for a procedure placed in a section of its own: all code made here goes to the text
/// section.
fn scan_sections(program: &Program) -> Result<(), Error> {
    for func in program.funcs.iter().flatten() {
        if let Some(section) = &func.section {
            let why = format!("`@Section(\"{section}\")` on a procedure");

            return Err(unsupported(Rule::Section, why).at(|| format!("in '{}'", func.name)));
        }
    }

    Ok(())
}

/// Finds the first thing this backend cannot compile in `program` for `target`.
///
/// # Errors
/// [`Error::Unsupported`] naming it and the function it is in.
pub fn scan(program: &Program, target: Target, caps: &jaic::ir::Capabilities) -> Result<(), Error> {
    scan_finding(program, target, caps).map(|_| ())
}

/// [`scan`], also answering which foreign symbols the program references (as
/// `Program::referenced_foreigns` would), for the x86-64 and arm64 targets whose walk sees every
/// instruction anyway.
///
/// # Errors
/// As [`scan`].
pub fn scan_finding(
    program: &Program,
    target: Target,
    caps: &jaic::ir::Capabilities,
) -> Result<Option<Vec<bool>>, Error> {
    if !program.module_asm.is_empty() {
        return Err(unsupported(
            Rule::ModuleAsm,
            "module assembly (`@Module_Asm`)",
        ));
    }

    if target.cpu == TargetCpu::Wasm {
        if let Some((func, gap)) = jaic::ir::first_gap(program, caps) {
            return Err(unsupported_gap(gap).at(|| format!("in '{func}'")));
        }

        return crate::wasm::scan(program).map(|()| None);
    }

    match target.arch() {
        Some(Arch::X86_64 | Arch::Win64)
            if matches!(
                target.os,
                TargetOs::Linux | TargetOs::Android | TargetOs::MacOS | TargetOs::Windows
            ) =>
        {
            debug_assert_eq!(target.cpu, TargetCpu::X64);
            scan_alignment(program)?;
            scan_sections(program)?;
            scan_with::<X64Lower<'static, Text<'static>>>(
                program,
                target,
                *caps,
                &|program, inst| {
                    call_refusal(program, inst).or_else(|| argument_refusal(program, inst))
                },
            )
            .map(Some)
        }
        Some(Arch::Aarch64 | Arch::Win64Arm)
            if matches!(
                target.os,
                TargetOs::Linux | TargetOs::Android | TargetOs::MacOS | TargetOs::Windows
            ) =>
        {
            let asked = crate::a64::refusals::Asked::new(program);

            scan_alignment(program)?;
            scan_sections(program)?;

            scan_with::<A64Lower<'static, jaic_asm::a64::Text<'static>>>(
                program,
                target,
                *caps,
                &|program, inst| {
                    crate::a64::refusals::program_refusal(program, inst, target, &asked)
                        .or_else(|| argument_refusal(program, inst))
                },
            )
            .map(Some)
        }
        _ => Err(unsupported(
            Rule::Target,
            format!(
                "the {:?} {:?} target (only x86-64 and arm64 have a lowering so far)",
                target.cpu, target.os
            ),
        )),
    }
}

/// `error`, saying how many functions the target declines when that is more than one.
fn counted(error: Error, declined: usize) -> Error {
    match error {
        Error::Unsupported {
            rule,
            what,
            place: Some(place),
        } if declined > 1 => Error::Unsupported {
            rule,
            what,
            place: Some(format!("{place} ({declined} functions declined in all)")),
        },
        other => other,
    }
}

/// What one run of functions found: the foreign symbols it uses, its first function with a
/// construct the target refuses or leaves out, with the refusal (`None` for a left-out one), and
/// how many of its functions have one.
struct Found {
    used: Vec<bool>,
    first: Option<(usize, Option<Refusal>)>,
    declined: usize,
}

/// Scans the functions `funcs` of `program` in order, as [`scan_with`] does.
fn scan_funcs<L: TargetLower>(
    program: &Program,
    funcs: &[usize],
    target: Target,
    caps: jaic::ir::Capabilities,
    extra: &(dyn Fn(&Program, &Inst) -> Option<Refusal> + Sync),
) -> Found {
    let mut used = vec![false; program.foreigns.len()];
    let mut first = None;
    let mut declined = 0;

    'funcs: for &i in funcs {
        let Some(func) = &program.funcs[i] else {
            continue;
        };
        // The first finding of the run is kept; every function with one is counted.
        let mut decline = |what| {
            first.get_or_insert((i, what));
            declined += 1;
        };

        for block in &func.blocks {
            for inst in &block.insts {
                let foreign = match inst {
                    Inst::Call(call) => match call.callee {
                        jaic::ir::Callee::Foreign(id) => Some(id),
                        _ => None,
                    },
                    Inst::ForeignAddr {
                        foreign, ..
                    } => Some(*foreign),
                    _ => None,
                };

                if let Some(u) = foreign.and_then(|id| used.get_mut(id.0 as usize)) {
                    *u = true;
                }

                // Only calls and intrinsics have gaps or need the whole program to judge.
                let special = matches!(inst, Inst::Call(_) | Inst::Intrinsic(_) | Inst::Asm(_));

                if special && jaic::ir::inst_gap(inst, &caps, program).is_some() {
                    decline(None);
                    continue 'funcs;
                }

                if let Some(what) = L::refuses(func, inst, target)
                    .or_else(|| special.then(|| extra(program, inst)).flatten())
                {
                    decline(Some(what));
                    continue 'funcs;
                }
            }

            if let Some(what) = L::refuses_term(func, &block.term, target) {
                decline(Some(what));
                continue 'funcs;
            }
        }

        // The shape of the function comes last, so a refusal names an instruction when there is one.
        if let Some(what) = L::refuses_func(func, target) {
            decline(Some(what));
        }
    }

    Found {
        used,
        first,
        declined,
    }
}

/// [`scan`] for the target lowering `L`; `extra` adds what needs the whole program (a callee's
/// signature), asked about calls and intrinsics only. Runs of functions are scanned on the pool;
/// the first function in key order (`Program::func_keys`) with a finding decides the error, as a
/// walk in that order would, so the error names the same function however the program numbered
/// them.
fn scan_with<L: TargetLower>(
    program: &Program,
    target: Target,
    caps: jaic::ir::Capabilities,
    extra: &(dyn Fn(&Program, &Inst) -> Option<Refusal> + Sync),
) -> Result<Vec<bool>, Error> {
    let runs = crate::units::plan_units(&program.funcs, &program.func_keys);
    let found = jaic::pool::units(
        runs.len(),
        |r| scan_funcs::<L>(program, &runs[r], target, caps, extra),
        || {},
    );
    let mut used = vec![false; program.foreigns.len()];
    let declined: usize = found.iter().map(|f| f.declined).sum();

    for f in &found {
        if let Some((i, what)) = &f.first {
            // A construct the target leaves out is named before any refusal, wherever it is.
            let gap = jaic::ir::first_gap(program, &caps)
                .map(|(func, gap)| unsupported_gap(gap).at(|| format!("in '{func}'")));
            let func = program.funcs[*i].as_ref().expect("a scanned function");
            let error = match (gap, what) {
                (Some(gap), _) => gap,
                (None, Some(refusal)) => at(
                    func,
                    Refusal {
                        rule: refusal.rule,
                        what: refusal.what.clone(),
                    },
                ),
                (None, None) => unreachable!("the walk found a construct the target leaves out"),
            };

            return Err(counted(error, declined));
        }

        for (u, &f) in used.iter_mut().zip(&f.used) {
            *u |= f;
        }
    }

    for reloc in program.globals.iter().flat_map(|g| &g.relocs) {
        if let jaic::ir::RelocTarget::Foreign(id) = reloc.target
            && let Some(u) = used.get_mut(id.0 as usize)
        {
            *u = true;
        }
    }

    Ok(used)
}
