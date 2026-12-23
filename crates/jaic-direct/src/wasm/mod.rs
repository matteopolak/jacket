//! WebAssembly: a structured-control-flow target that does not use `func::lower` (wasm has no
//! registers). `cfg.rs` rebuilds loops and blocks from the block graph, `emit.rs` writes the
//! instructions as bytes or as assembly text, and `lower.rs` turns IR into stack code.
//!
//! [`scan`] is what `check::scan` asks on a wasm target. [`emit_object`] is the product: the
//! binary encoder into the wasm object writer. [`emit_text`] is the same lowering as LLVM wasm
//! assembly, which `clang --target=wasm32-wasi -c` assembles (tests compare the two).
//!
//! What wasm refuses ([`refuses`], [`scan`]): the cycle counter (LLVM's wasm path refuses it
//! too), fibers (wasm code cannot switch stacks), the x86 machine instructions (`#asm` refuses
//! them for wasm before the backend sees them; this is a backstop), 128-bit division, remainder, product overflow and float conversions (compiler-rt
//! routines a WASI module does not have; on wasm sema calls `Runtime_Support`'s `__jaic_s128_divide`
//! and the like instead, `sema::wide::int128_needs_runtime`, so only hand-built IR meets this), and `llvm.*` procedures other than the shared set and
//! `llvm.wasm.memory.*`.
//!
//! Atomics are plain loads and stores: the module's memory is not shared and it has no threads
//! (no `atomics` feature), so one thread sees every access in order, as with LLVM's wasm output
//! without `+atomics`.
use std::sync::Mutex;

use jaic::abi::{ParamPlan, Passing, PieceTy, RetPlan};
use jaic::ir::{Func, FuncId, Inst, Intrinsic, Program};
use jaic::target::Target;
use jaic_object::{Binding, ObjectSink, RelocTarget, SectionKind, SymId, SymKind, WasmTy};

use crate::Error;
use crate::symbols::{NameTable, Symbols};

pub mod cfg;
pub mod emit;
pub mod lower;
pub mod reducible;

use emit::Emit;
use lower::{Extra, Shared};

/// An `llvm.*` procedure (`#intrinsic "llvm..."`) the wasm lowering writes itself.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LlvmCall {
    /// One every native backend lowers.
    Common(jaic::ir::LlvmIntrinsic),
    /// `llvm.wasm.memory.size.i32` / `.i64`.
    MemorySize,
    /// `llvm.wasm.memory.grow.i32` / `.i64`.
    MemoryGrow,
}

impl LlvmCall {
    /// What the foreign symbol `name` is, or `None` when it is not an `llvm.*` name wasm knows.
    pub fn parse(name: &str) -> Option<LlvmCall> {
        match name {
            "llvm.wasm.memory.size.i32" | "llvm.wasm.memory.size.i64" => Some(LlvmCall::MemorySize),
            "llvm.wasm.memory.grow.i32" | "llvm.wasm.memory.grow.i64" => Some(LlvmCall::MemoryGrow),
            _ => jaic::ir::LlvmIntrinsic::parse(name).map(LlvmCall::Common),
        }
    }
}

/// Why wasm cannot compile `inst`, if it cannot: what LLVM's wasm path refuses (a cycle counter),
/// fibers (wasm code cannot switch stacks), and the instructions of other machines.
pub fn refuses(inst: &Inst) -> Option<String> {
    let Inst::Intrinsic(call) = inst else {
        return None;
    };
    let why = match call.op {
        Intrinsic::CycleCounter => "no cycle counter is visible to wasm code",
        Intrinsic::FiberInit | Intrinsic::FiberSwitch | Intrinsic::FiberFree => {
            "fibers: wasm code cannot switch stacks"
        }
        Intrinsic::X86Timestamp {
            ..
        }
        | Intrinsic::X86Random {
            ..
        }
        | Intrinsic::X86Fence(_)
        | Intrinsic::X86Pause
        | Intrinsic::X86Prefetch(_)
        | Intrinsic::CpuId
        | Intrinsic::X86Xgetbv
        | Intrinsic::X86Inst(..)
        | Intrinsic::Syscall => "an x86 instruction",
        Intrinsic::WideInt(op, _) if !lower::wide_int_inline(op) => {
            "128-bit division, remainder and float conversions call compiler-rt routines, \
             which a WASI module does not have"
        }
        Intrinsic::Wide(..) => "an operation the legalizer leaves to routines",
        _ => return None,
    };

    Some(format!("Intrinsic({:?}) on wasm ({why})", call.op))
}

/// Why wasm cannot compile `func` as a whole, if it cannot.
///
/// A C-variadic procedure is not one: it binds its fixed parameters, and the buffer of the
/// variadic arguments is a last parameter it never reads.
pub fn refuses_func(func: &Func, layout: &jaic::layout::DataLayout) -> Option<String> {
    sig_refusal(&func.sig, layout)
}

fn sig_refusal(sig: &jaic::ir::Sig, layout: &jaic::layout::DataLayout) -> Option<String> {
    let plan = jaic::abi::SigPlan::new(sig, jaic::abi::Arch::Wasm, layout);
    let odd = |p: &jaic::abi::Piece| matches!(p.ty, PieceTy::V2F32 | PieceTy::X87 | PieceTy::F128);
    let bad_ret = matches!(&plan.ret, RetPlan::Registers(_, pieces) if pieces.iter().any(odd));
    let bad_param = plan.params.iter().any(
        |p| matches!(p, ParamPlan::Agg(_, Passing::Registers(pieces)) if pieces.iter().any(odd)),
    );

    (bad_ret || bad_param).then(|| "a C aggregate of wide floats on wasm".into())
}

/// Finds the first thing wasm cannot compile in `program`.
///
/// # Errors
/// [`Error::Unsupported`] naming it and the function it is in.
pub fn scan(program: &Program, target: Target) -> Result<(), Error> {
    if let Some(f) = program
        .foreigns
        .iter()
        .find(|f| f.symbol.starts_with("llvm.") && LlvmCall::parse(&f.symbol).is_none())
    {
        return Err(Error::Unsupported {
            what: format!("the LLVM intrinsic `{}` on wasm", f.symbol),
            place: None,
        });
    }

    let layout = target.data_layout();
    let at = |func: &Func, what: String| Error::Unsupported {
        what,
        place: Some(format!("in '{}'", func.display_name())),
    };

    for func in program.funcs.iter().flatten() {
        for block in &func.blocks {
            for inst in &block.insts {
                if let Some(what) = refuses(inst) {
                    return Err(at(func, what));
                }
            }
        }

        if let Some(what) = refuses_func(func, &layout) {
            return Err(at(func, what));
        }
    }

    Ok(())
}

fn sig_types(sh: &Shared<'_>, sig: &jaic::ir::Sig) -> emit::FuncType {
    sh.signature(sig, &sh.plan(sig))
}

/// Declares the symbols wasm code needs besides the program's, and the file paths checks
/// report, in `sink`.
fn declare_extra(
    sink: &mut dyn ObjectSink<'_>,
    program: &Program,
    symbols: &Symbols<'_>,
    wasm64: bool,
) -> Extra {
    let ptr = if wasm64 {
        WasmTy::I64
    } else {
        WasmTy::I32
    };
    let mut names = Vec::new();
    let mut symbol = |sink: &mut dyn ObjectSink<'_>, name: &str, binding, kind| {
        // The C library is Jai code in the module: a routine it defines is that function.
        if let Some(sym) = exported_func(program, symbols, name) {
            return sym;
        }

        let sym = sink.symbol(name, binding, kind);

        names.push((sym, name.to_string()));
        sym
    };
    let stack_pointer = symbol(sink, "__stack_pointer", Binding::Global, SymKind::Data);
    let table = symbol(
        sink,
        "__indirect_function_table",
        Binding::Global,
        SymKind::Data,
    );
    let libm_names = ["sin", "cos", "fma", "sinf", "cosf", "fmaf"];
    let libm = libm_names.map(|name| {
        let defined = exported_func(program, symbols, name).is_some();
        let sym = symbol(sink, name, Binding::Global, SymKind::Func);
        let ty = if name.ends_with('f') {
            WasmTy::F32
        } else {
            WasmTy::F64
        };
        let params = if name.starts_with("fma") {
            3
        } else {
            1
        };

        if !defined {
            sink.wasm_signature(sym, &vec![ty; params], &[ty]);
        }

        sym
    });
    let defined = exported_func(program, symbols, "wasm_write_string").is_some();
    let write_string = symbol(sink, "wasm_write_string", Binding::Global, SymKind::Func);

    if !defined {
        sink.wasm_signature(write_string, &[WasmTy::I64, ptr, WasmTy::I32], &[]);
    }

    let check_files = program.check_failed.map(|_| {
        let mut bytes = Vec::new();
        let offsets = program
            .file_paths
            .iter()
            .map(|p| {
                let at = bytes.len() as u32;

                bytes.extend_from_slice(jaic::display_path(std::path::Path::new(p)).as_bytes());
                bytes.push(0);
                at
            })
            .collect();

        bytes.push(0);

        let sym = symbol(sink, "__jaic_check_files", Binding::Local, SymKind::Data);
        let section = sink.section(SectionKind::ReadOnly, 1);
        let at = sink.append(section, &bytes, 1);

        sink.define(sym, section, at, bytes.len() as u64);
        (sym, offsets)
    });

    Extra {
        stack_pointer,
        table,
        libm,
        write_string,
        check_files,
        names,
    }
}

/// What one lowered function is.
enum Done {
    Text(SymId, String),
    /// The body, its relocations, and with debug information its record and whether the
    /// function is visible outside the module.
    Bytes(
        SymId,
        Vec<u8>,
        Vec<jaic_asm::CodeReloc>,
        Option<(jaic_dwarf::FuncDebug, bool)>,
    ),
}

/// The symbol of the program's exported function `name`, if it has one.
fn exported_func(program: &Program, symbols: &Symbols<'_>, name: &str) -> Option<SymId> {
    program
        .funcs
        .iter()
        .enumerate()
        .find_map(|(i, f)| match &f.as_ref()?.linkage {
            jaic::ir::Linkage::Export(n) if n == name => Some(symbols.func(FuncId(i as u32))),
            _ => None,
        })
}

/// Whether `func` is an export of the module: a `#program_export` outside WASI's own runtime
/// (whose C functions stay inside), and `_start`, as LLVM's wasm path decides.
fn exported(program: &Program, func: &Func) -> bool {
    let jaic::ir::Linkage::Export(name) = &func.linkage else {
        return false;
    };
    let in_runtime = program
        .file_paths
        .get(func.source_file as usize)
        .and_then(|p| std::path::Path::new(p).parent()?.file_name())
        .is_some_and(|dir| dir == "wasi-runtime");

    name == "_start" || !in_runtime
}

/// Per foreign symbol, the exported function of `funcs` with its name (after the toolchain's
/// renaming), as LLVM's wasm path resolves it, and whether their wasm signatures agree.
fn defined_foreigns(
    shared: &Shared<'_>,
    funcs: &[Option<Func>],
    target: Target,
) -> Vec<Option<(SymId, bool)>> {
    let program = shared.program;
    let mut exports: Vec<(&str, (SymId, &Func))> = funcs
        .iter()
        .enumerate()
        .filter_map(|(i, f)| match &f.as_ref()?.linkage {
            jaic::ir::Linkage::Export(name) => Some((
                name.as_str(),
                (shared.symbols.func(FuncId(i as u32)), f.as_ref()?),
            )),
            jaic::ir::Linkage::Internal => None,
        })
        .collect();

    exports.sort_by(|a, b| a.0.cmp(b.0));
    program
        .foreigns
        .iter()
        .map(|f| {
            let name = target.toolchain().rename(&f.symbol).unwrap_or(&f.symbol);

            exports.binary_search_by(|e| e.0.cmp(name)).ok().map(|at| {
                let (sym, func) = exports[at].1;

                (
                    sym,
                    sig_types(shared, &f.sig) == sig_types(shared, &func.sig),
                )
            })
        })
        .collect()
}

/// Declares one symbol per distinct signature of an indirect call in `funcs`, for the type
/// relocation of `call_indirect`. They are never defined: the wasm writer reads only their
/// signatures.
fn declare_types(
    sink: &mut dyn ObjectSink<'_>,
    shared: &Shared<'_>,
    funcs: &[Option<Func>],
) -> Vec<(emit::FuncType, SymId)> {
    let mut types: Vec<(emit::FuncType, SymId)> = Vec::new();

    for func in funcs.iter().flatten() {
        for block in &func.blocks {
            for inst in &block.insts {
                let Inst::Call(call) = inst else {
                    continue;
                };
                let jaic::ir::Callee::Indirect(_, sig) = &call.callee else {
                    continue;
                };
                let ty = sig_types(shared, &lower::call_site_sig(sig, call, func));

                if types.iter().all(|(t, _)| *t != ty) {
                    let sym = sink.symbol(
                        &format!("__jaic_type.{}", types.len()),
                        Binding::Local,
                        SymKind::Func,
                    );

                    sink.wasm_signature(sym, &ty.params, &ty.results);
                    types.push((ty, sym));
                }
            }
        }
    }

    types
}

/// Lowers all of `program` (checked already) into `sink`: symbols, data, and each function as
/// bytes (`binary`) or assembly text.
fn lower_all<'a>(
    program: &mut Program,
    target: Target,
    caps: jaic::ir::Capabilities,
    sink: &mut dyn ObjectSink<'a>,
    names: &'a NameTable,
    binary: bool,
    debug: Option<&str>,
) -> Result<(), Error> {
    let wasm64 = sink.spec().machine == jaic_object::Machine::Wasm64;

    // Calls look signatures up after the bodies are taken: keep each one.
    for (i, f) in program.funcs.iter().enumerate() {
        if let (Some(f), Some(slot)) = (f, program.reserved_sigs.get_mut(i))
            && slot.is_none()
        {
            *slot = Some(f.sig.clone());
        }
    }

    let symbols = Symbols::declare(sink, program, names, target);
    let extra = declare_extra(sink, program, &symbols, wasm64);
    let used = program.referenced_foreigns();
    let funcs = program.take_funcs();
    let units = crate::units::plan_units(&funcs, &program.func_keys);

    // Only the binary path writes debug information.
    let mut writer = match debug.filter(|_| binary) {
        Some(producer) => Some(crate::debug::debug_writer(target, producer)?),
        None => None,
    };
    let with_debug = writer.is_some();
    // Whether each global is visible outside the object, read before the globals are freed.
    let external: Vec<bool> = program.globals.iter().map(|g| g.export.is_some()).collect();

    crate::data::define_data(sink, program, &symbols)?;
    program.release_globals();

    let bodies = {
        let mut shared = Shared {
            program: &*program,
            symbols: &symbols,
            layout: target.data_layout(),
            wasm64,
            extra,
            types: Vec::new(),
            defined_foreigns: Vec::new(),
        };

        shared.defined_foreigns = defined_foreigns(&shared, &funcs, target);

        shared.types = declare_types(sink, &shared, &funcs);

        // Every function symbol the code calls or takes the address of gets its signature.
        for (i, f) in funcs.iter().enumerate() {
            if let Some(f) = f {
                let ty = sig_types(&shared, &f.sig);
                let sym = symbols.func(FuncId(i as u32));

                sink.wasm_signature(sym, &ty.params, &ty.results);

                if exported(program, f) {
                    sink.wasm_export(sym);
                }
            }
        }

        for (i, foreign) in program.foreigns.iter().enumerate() {
            if foreign.is_data
                || !used.get(i).copied().unwrap_or(true)
                || shared.defined_foreigns[i].is_some()
                || LlvmCall::parse(&foreign.symbol).is_some()
            {
                continue;
            }

            let ty = sig_types(&shared, &foreign.sig);
            let (sym, _) = symbols.foreign(jaic::ir::ForeignId(i as u32));

            sink.wasm_signature(sym, &ty.params, &ty.results);

            // A foreign procedure the program does not define is an import: from its library when
            // the toolchain knows it (WASI), else from `env`, where wasm-ld and most hosts look for
            // the C library and a `#foreign` without one (a web page's `jai_*` procedures). Left
            // undefined, wasm-ld refuses it.
            let module = foreign
                .library
                .and_then(|l| program.libraries.get(l))
                .and_then(|lib| target.toolchain().import_module(&lib.name))
                .unwrap_or("env");

            sink.wasm_import_module(sym, module);
        }

        let section = sink.section(SectionKind::Text, 1);
        let bodies: Vec<Mutex<Option<Func>>> = funcs.into_iter().map(Mutex::new).collect();

        {
            let shared = &shared;
            let bodies = &bodies;

            jaic::pool::units_in_order(
                units.len(),
                |u| {
                    let names = |sym, out: &mut String| shared.name(sym, out);
                    let mut text = emit::Text::new(&names, wasm64);
                    let mut bin = emit::Bin::new(wasm64);
                    let mut scratch = lower::Scratch::default();
                    let mut out = Vec::with_capacity(units[u].len());

                    for &i in &units[u] {
                        let body = bodies[i]
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .take()
                            .expect("each function is compiled once");
                        let func = jaic::ir::legalize_func(&body, caps, true, &|name| {
                            shared.program.soft_float_routines.get(name).copied()
                        });
                        let sym = shared.symbols.func(FuncId(i as u32));

                        if binary {
                            let original = with_debug.then_some(&body);
                            let parts = lower::compile_debug(
                                &func,
                                sym,
                                shared,
                                &mut scratch,
                                &mut bin,
                                original,
                            )?;
                            let debug = parts.map(|p| {
                                let record = jaic_dwarf::FuncDebug {
                                    index: i,
                                    name: body.display_name().to_string(),
                                    first_line: crate::units::entry_line(&body),
                                    locs: p.locs,
                                    ranges: p.ranges,
                                    vars: p.vars,
                                    size: p.size,
                                    frame_size: p.frame_size,
                                    frame_local: p.frame_local,
                                };

                                (record, exported(shared.program, &body))
                            });

                            out.push(Done::Bytes(
                                sym,
                                bin.bytes().to_vec(),
                                bin.relocs().to_vec(),
                                debug,
                            ));

                            if with_debug {
                                // The debug information reads the function's name, file and
                                // variables afterwards.
                                let mut kept = body;

                                kept.release_body();
                                *bodies[i]
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner) =
                                    Some(kept);
                            }
                        } else {
                            lower::compile(&func, sym, shared, &mut scratch, &mut text)?;
                            out.push(Done::Text(sym, text.text().to_string()));
                        }
                    }

                    Ok::<_, Error>(out)
                },
                |done: Result<Vec<Done>, Error>| {
                    for d in done? {
                        match d {
                            Done::Text(sym, text) => {
                                let at = sink.raw(section, &text).map_err(Error::from)?;

                                sink.define(sym, section, at, 1);
                            }
                            Done::Bytes(sym, bytes, relocs, debug) => {
                                let at = sink.append(section, &bytes, 1);

                                sink.define(sym, section, at, bytes.len() as u64);

                                for r in relocs {
                                    sink.reloc(
                                        section,
                                        at + u64::from(r.at),
                                        r.kind,
                                        RelocTarget::Sym(r.sym),
                                        r.addend,
                                    );
                                }

                                if let (Some(writer), Some((record, external))) =
                                    (writer.as_mut(), debug)
                                {
                                    writer.function(sym, external, record);
                                }
                            }
                        }
                    }

                    Ok::<(), Error>(())
                },
            )?;
        }
        bodies
    };

    if let Some(writer) = writer {
        // The debug information reads each function's name, file and variables.
        program.restore_funcs(
            bodies
                .into_iter()
                .map(|b| {
                    b.into_inner()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                })
                .collect(),
        );
        writer
            .finish(
                program,
                &|g| Some((symbols.global(g), *external.get(g.0 as usize)?)),
                sink,
            )
            .map_err(Error::Failed)?;
    }

    Ok(())
}

/// Compiles `program` (checked already) to wasm assembly text at `path`.
///
/// # Errors
/// An object error, or a function the structuring could not handle.
pub fn emit_text(
    program: &mut Program,
    target: Target,
    spec: jaic_object::ObjectSpec,
    caps: jaic::ir::Capabilities,
    path: &std::path::Path,
) -> Result<(), Error> {
    let names = NameTable::of(program);
    let mut sink = jaic_object::text::AsmSink::new(spec);

    lower_all(program, target, caps, &mut sink, &names, false, None)?;
    std::fs::write(path, sink.text())?;
    Ok(())
}

/// Compiles `program` (checked already) to a relocatable wasm object at `path`, through the
/// binary encoder and the wasm object writer. `scratch` is where the writer spools. With `debug`
/// (the producer it names), the DWARF sections are written too.
///
/// # Errors
/// An object error, or a function the structuring could not handle.
pub fn emit_object(
    program: &mut Program,
    target: Target,
    spec: jaic_object::ObjectSpec,
    caps: jaic::ir::Capabilities,
    path: &std::path::Path,
    scratch: &std::path::Path,
    debug: Option<&str>,
) -> Result<(), Error> {
    // A WASI program that starts threads runs them as green threads, which needs the procedures
    // that may block rewritten to unwind and rewind, as every backend does (`jaic::ir::green`);
    // without it the runtime refuses to start a thread. The rewrite is a copy: the caller's
    // program is lowered only when nothing needs it.
    let mut instrumented = jaic::ir::green::instrument(program, target);

    // The rewrite jumps into loops from the entry of a rewinding procedure; structured wasm needs
    // one way into each loop (`reducible.rs`).
    if let Some(rewritten) = &mut instrumented {
        for func in rewritten.funcs.iter_mut().flatten() {
            reducible::make_reducible(func);
        }
    }

    let program = instrumented.as_mut().unwrap_or(program);
    let names = NameTable::of(program);

    std::fs::create_dir_all(scratch)?;

    let mut sink = jaic_object::create(spec, scratch)?;

    lower_all(program, target, caps, &mut *sink, &names, true, debug)?;
    sink.finish(path)?;
    Ok(())
}

/// One function's binary body (see [`emit::Bin`]).
pub struct Body {
    pub sym: SymId,
    /// The locals, the code and the final `end`, without the size.
    pub bytes: Vec<u8>,
    pub relocs: Vec<jaic_asm::CodeReloc>,
}

/// Lowers every function of `program` (checked already) to binary bodies, in function order,
/// with the symbols a text sink for `spec` numbers. Tests compare them with the text path
/// assembled by LLVM.
///
/// # Errors
/// A function the structuring could not handle.
pub fn emit_bodies(
    program: &Program,
    target: Target,
    spec: jaic_object::ObjectSpec,
    caps: jaic::ir::Capabilities,
) -> Result<Vec<Body>, Error> {
    let wasm64 = spec.machine == jaic_object::Machine::Wasm64;
    let names = NameTable::of(program);
    let mut sink = jaic_object::text::AsmSink::new(spec);
    let symbols = Symbols::declare(&mut sink, program, &names, target);
    let extra = declare_extra(&mut sink, program, &symbols, wasm64);
    let mut shared = Shared {
        program,
        symbols: &symbols,
        layout: target.data_layout(),
        wasm64,
        extra,
        types: Vec::new(),
        defined_foreigns: Vec::new(),
    };

    shared.defined_foreigns = defined_foreigns(&shared, &program.funcs, target);

    shared.types = declare_types(&mut sink, &shared, &program.funcs);

    let mut bin = emit::Bin::new(wasm64);
    let mut scratch = lower::Scratch::default();
    let mut out = Vec::new();

    for (i, f) in program.funcs.iter().enumerate() {
        let Some(f) = f else {
            continue;
        };
        let func = jaic::ir::legalize_func(f, caps, true, &|name| {
            program.soft_float_routines.get(name).copied()
        });
        let sym = symbols.func(FuncId(i as u32));

        lower::compile(&func, sym, &shared, &mut scratch, &mut bin)?;
        out.push(Body {
            sym,
            bytes: bin.bytes().to_vec(),
            relocs: bin.relocs().to_vec(),
        });
    }

    Ok(out)
}

/// Compiles `func` to a binary function body with `e`: the entry the binary path takes once the
/// wasm object writer exists. The same as the text path, through [`emit::Bin`].
///
/// # Errors
/// A function the structuring could not handle.
pub fn compile<E: Emit>(
    func: &Func,
    sym: jaic_object::SymId,
    shared: &Shared<'_>,
    scratch: &mut lower::Scratch,
    e: &mut E,
) -> Result<(), Error> {
    lower::compile(func, sym, shared, scratch, e)
}
