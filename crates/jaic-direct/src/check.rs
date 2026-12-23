//! What this backend refuses, found before anything is released, so `program` is whole for
//! another backend. Lowering then asserts instead of refusing.
use jaic::abi::Arch;
use jaic::ir::{Callee, Func, Inst, Program};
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
        Inst::Loc {
            ..
        } => "Loc".into(),
    }
}

pub(crate) fn unsupported(what: impl std::fmt::Display) -> Error {
    Error::Unsupported {
        what: what.to_string(),
        place: None,
    }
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
            "optimized builds (`-o`, `-od`, `-O1` and above)",
        ),
        (
            address || undefined || fuzzer || coverage,
            "sanitizers and coverage (`-sanitize`, `-coverage`)",
        ),
        (emit_ir.is_some(), "writing LLVM IR (`-emit_ir`)"),
        (
            cpu.is_some() || features.is_some(),
            "a target CPU or features",
        ),
        (
            ir_after.is_some() || bitcode_after.is_some() || bitcode_before.is_some(),
            "writing LLVM IR or bitcode (`output_llvm_ir`, `output_bitcode`)",
        ),
        (
            o0_passes.is_some(),
            "an LLVM pass pipeline (`-dev_o0_passes`)",
        ),
        (
            *frame_pointers == Some(false),
            "leaving out frame pointers (`enable_frame_pointers`)",
        ),
        (
            machine_level.is_some_and(|level| level != OptLevel::O0),
            "a machine code optimization level (`machine_code_optimization_setting`)",
        ),
    ];

    match refused.iter().find(|(asked, _)| *asked) {
        Some((_, what)) => Err(unsupported(what)),
        None => Ok(()),
    }
}

fn at(func: &Func, what: String) -> Error {
    Error::Unsupported {
        what,
        place: Some(format!("in '{}'", func.display_name())),
    }
}

/// What a call needs that the x86-64 lowering does not give: an `llvm.*` procedure it has no
/// lowering of.
fn call_refusal(program: &Program, inst: &Inst) -> Option<String> {
    let Inst::Call(call) = inst else {
        return None;
    };
    let Callee::Foreign(id) = call.callee else {
        return None;
    };
    let foreign = &program.foreigns[id.0 as usize];

    (foreign.symbol.starts_with("llvm.")
        && jaic::ir::LlvmIntrinsic::parse(&foreign.symbol).is_none())
    .then(|| format!("the intrinsic `{}`", foreign.symbol))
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
        return Err(unsupported("module assembly (`@Module_Asm`)"));
    }

    if target.cpu == TargetCpu::Wasm {
        if let Some((func, gap)) = jaic::ir::first_gap(program, caps) {
            return Err(unsupported(gap.describe()).at(|| format!("in '{func}'")));
        }

        return crate::wasm::scan(program, target).map(|()| None);
    }

    match target.arch() {
        Some(Arch::X86_64 | Arch::Win64)
            if matches!(
                target.os,
                TargetOs::Linux | TargetOs::Android | TargetOs::MacOS | TargetOs::Windows
            ) =>
        {
            debug_assert_eq!(target.cpu, TargetCpu::X64);
            scan_with::<X64Lower<'static, Text<'static>>>(program, target, *caps, &call_refusal)
                .map(Some)
        }
        Some(Arch::Aarch64 | Arch::Win64Arm)
            if matches!(
                target.os,
                TargetOs::Linux | TargetOs::Android | TargetOs::MacOS | TargetOs::Windows
            ) =>
        {
            // arm64 lowers the SSE4.2 string compares itself (`a64/strcmp.rs`).
            let asked = crate::a64::refusals::Asked::new(program);

            scan_with::<A64Lower<'static, jaic_asm::a64::Text<'static>>>(
                program,
                target,
                jaic::ir::Capabilities {
                    string_compare: true,
                    ..*caps
                },
                &|program, inst| {
                    crate::a64::refusals::program_refusal(program, inst, target, &asked)
                },
            )
            .map(Some)
        }
        _ => Err(unsupported(format!(
            "the {:?} {:?} target (only x86-64 and arm64 have a lowering so far)",
            target.cpu, target.os
        ))),
    }
}

/// `error`, saying how many functions the target declines when that is more than one.
fn counted(error: Error, declined: usize) -> Error {
    match error {
        Error::Unsupported {
            what,
            place: Some(place),
        } if declined > 1 => Error::Unsupported {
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
    first: Option<(usize, Option<String>)>,
    declined: usize,
}

/// Scans the functions `funcs` of `program` in order, as [`scan_with`] does.
fn scan_funcs<L: TargetLower>(
    program: &Program,
    funcs: &[usize],
    target: Target,
    caps: jaic::ir::Capabilities,
    extra: &(dyn Fn(&Program, &Inst) -> Option<String> + Sync),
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
                let special = matches!(inst, Inst::Call(_) | Inst::Intrinsic(_));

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
    extra: &(dyn Fn(&Program, &Inst) -> Option<String> + Sync),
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
                .map(|(func, gap)| unsupported(gap.describe()).at(|| format!("in '{func}'")));
            let func = program.funcs[*i].as_ref().expect("a scanned function");
            let error = match (gap, what) {
                (Some(gap), _) => gap,
                (None, Some(what)) => at(func, what.clone()),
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
