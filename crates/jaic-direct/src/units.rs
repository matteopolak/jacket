//! Splitting the program into tasks and running them: each task lowers a run of functions with
//! its own emitter and scratch memory, and the results are appended to the object in the order of
//! the functions' symbolic keys, so the output depends neither on the number of threads nor on the
//! order the program numbered its functions in (a build that takes kept bodies numbers them in
//! another order than the build that made them).
use std::sync::Mutex;

use jaic::ir::{Func, FuncId, Linkage};
use jaic_asm::x64::Text;
use jaic_asm::{CodeReloc, Product};
use jaic_native::stages::{self, Stage};
use jaic_object::{
    FrameRows, ObjectSink, ObjectSpec, Piece, PieceDef, PieceReloc, SectionKind, SymId,
};

use crate::Error;
use crate::a64::lower::A64Lower;
use crate::debug::DebugWriter;
use crate::func::analysis::Analysis;
use crate::func::lower::{Env, TargetLower, lower_func_debug};
use crate::x64::lower::X64Lower;

/// IR instructions a task aims for.
pub const INSTS_PER_TASK: usize = 2000;

/// Runs of function indices, each about [`INSTS_PER_TASK`] instructions, in the order of `keys`
/// (`Program::func_keys`, indexed like `funcs`): what each function is, never where it was
/// numbered.
pub fn plan_units(funcs: &[Option<Func>], keys: &[u64]) -> Vec<Vec<usize>> {
    let mut units = Vec::new();
    let mut current = Vec::new();
    let mut insts = 0;
    let mut order: Vec<usize> = (0..funcs.len()).collect();

    order.sort_by_key(|&i| (keys.get(i).copied().unwrap_or(0), i));

    for i in order {
        let Some(f) = &funcs[i] else {
            continue;
        };

        current.push(i);
        insts += f.blocks.iter().map(|b| b.insts.len() + 1).sum::<usize>();

        if insts >= INSTS_PER_TASK {
            units.push(std::mem::take(&mut current));
            insts = 0;
        }
    }

    if !current.is_empty() {
        units.push(current);
    }

    units
}

/// One function's finished code.
pub struct Done {
    pub sym: SymId,
    /// Its frame, with its unwind rows when the unit made them.
    pub frame: FrameRows,
    /// The function's text or machine code in its unit's [`Unit::text`] or [`Unit::bytes`].
    pub code: std::ops::Range<usize>,
    /// Its relocations in [`Unit::relocs`].
    pub relocs: std::ops::Range<usize>,
    /// What the debug information needs, when the build has it, and whether the function is
    /// visible outside the object.
    pub debug: Option<(jaic_dwarf::FuncDebug, bool)>,
}

/// What a unit's functions became, one after another in a few lists rather than a list each: the
/// emitter's output is copied once, and its buffers stay with the emitter.
#[derive(Default)]
pub struct Unit {
    pub done: Vec<Done>,
    /// Assembly text (the text emitters).
    pub text: String,
    /// Machine code (the binary encoders).
    pub bytes: Vec<u8>,
    /// The relocations against `bytes`, at offsets from each function's start.
    pub relocs: Vec<CodeReloc>,
    /// The bodies lowered, dropped with the unit where units are taken in order: the thread that
    /// built them frees them for less than a worker would.
    pub spent: Vec<Func>,
    /// The blocks of the bodies kept for their debug information, dropped as `spent` is.
    pub spent_blocks: Vec<Vec<jaic::ir::Block>>,
}

fn lower_unit<T: TargetLower>(
    t: &mut T,
    env: &Env<'_>,
    bodies: &[Mutex<Option<Func>>],
    unit: &[usize],
    caps: jaic::ir::Capabilities,
    rows: Option<&ObjectSpec>,
) -> Result<Unit, Error> {
    stages::time(Stage::Emit, || {
        lower_bodies(t, env, bodies, unit, caps, rows)
    })
}

fn lower_bodies<T: TargetLower>(
    t: &mut T,
    env: &Env<'_>,
    bodies: &[Mutex<Option<Func>>],
    unit: &[usize],
    caps: jaic::ir::Capabilities,
    rows: Option<&ObjectSpec>,
) -> Result<Unit, Error> {
    let mut analysis = Analysis::default();

    analysis.use_allocator(env.allocator);
    let mut out = Unit {
        done: Vec::with_capacity(unit.len()),
        ..Unit::default()
    };

    for &i in unit {
        let body = bodies[i]
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .take()
            .expect("each function is compiled once");
        let started = jaic_native::slow::start();
        let func = jaic::ir::legalize_func(&body, caps, true, &|name| {
            env.program.soft_float_routines.get(name).copied()
        });
        let sym = env.symbols.func(FuncId(i as u32));
        let original = env.debug.then_some(&body);
        let keyed = env.cache.and_then(|cache| {
            // Borrowed when legalization changed nothing: the key then hashes it once.
            let original = original.map(|o| match &func {
                std::borrow::Cow::Borrowed(same) => *same,
                std::borrow::Cow::Owned(_) => o,
            });

            Some((cache, cache.key(env, &func, original)?))
        });
        let hit = keyed
            .as_ref()
            .and_then(|(cache, key)| cache.hit(env, key, sym));
        let (frame, parts, code, relocs) = if let Some(hit) = hit {
            let (at, r) = (out.bytes.len(), out.relocs.len());

            out.bytes.extend_from_slice(&hit.code);
            out.relocs.extend(hit.relocs);
            (
                hit.frame,
                hit.debug,
                at..out.bytes.len(),
                r..out.relocs.len(),
            )
        } else {
            let (frame, parts) = lower_func_debug(t, env, &mut analysis, &func, sym, original)?;

            if let Some(started) = started {
                record_slow(started, &body);
            }

            let (code, relocs) = match t.code().product() {
                Product::Text(text) => {
                    let at = out.text.len();

                    out.text.push_str(text);
                    (at..out.text.len(), 0..0)
                }
                Product::Bytes {
                    bytes,
                    relocs,
                } => {
                    if let Some((cache, key)) = &keyed {
                        cache.keep(env, key, bytes, relocs, &frame, parts.as_ref());
                    }

                    let (at, r) = (out.bytes.len(), out.relocs.len());

                    out.bytes.extend_from_slice(bytes);
                    out.relocs.extend_from_slice(relocs);
                    (at..out.bytes.len(), r..out.relocs.len())
                }
            };

            (frame, parts, code, relocs)
        };

        let debug = parts.map(|parts| {
            let record = jaic_dwarf::FuncDebug {
                index: i,
                name: body.display_name().to_string(),
                // `CodeView` keeps the first statement's line at the entry.
                first_line: if env.target.os == jaic::target::TargetOs::Windows {
                    jaic_dwarf::first_line(&body)
                } else {
                    entry_line(&body)
                },
                locs: parts.locs,
                ranges: parts.ranges,
                vars: parts.vars,
                size: frame.code_len,
                frame_size: frame.frame_size,
                frame_local: None,
            };

            (record, matches!(body.linkage, Linkage::Export(_)))
        });

        if debug.is_some() {
            // The debug information reads the function's name, file and variables afterwards.
            let mut kept = body;

            // The blocks are most of the body: they go with the unit, as `spent` does.
            out.spent_blocks.push(std::mem::take(&mut kept.blocks));
            kept.release_body();
            *bodies[i]
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(kept);
        } else {
            out.spent.push(body);
        }

        out.done.push(Done {
            sym,
            frame: match rows {
                Some(spec) => FrameRows::of(spec, frame),
                None => FrameRows::bare(frame),
            },
            code,
            relocs,
            debug,
        });
    }

    Ok(out)
}

/// Lowers every function in `bodies` through the arm64 text emitter and appends the text to
/// `sink` in the order of `units`. Returns the frame description of each function. A function that
/// uses the SHA instructions is preceded by the directives that let the assembler take them.
///
/// # Errors
/// The first function that fails, or an object error.
pub fn compile_a64_text(
    env: &Env<'_>,
    bodies: &[Mutex<Option<Func>>],
    units: &[Vec<usize>],
    caps: jaic::ir::Capabilities,
    sink: &mut dyn ObjectSink<'_>,
) -> Result<Vec<FrameRows>, Error> {
    let section = sink.section(SectionKind::Text, 16);
    let mut frames = Vec::new();

    jaic::pool::units_in_order(
        units.len(),
        |u| {
            let names = |sym: SymId, out: &mut String| env.symbols.write_name(sym, out);
            let text = jaic_asm::a64::Text::new(&names, u as u32);
            let text = if env.target.is_apple() {
                text.mach_o()
            } else {
                text
            };
            let mut t = A64Lower::new(text, env);

            lower_unit(&mut t, env, bodies, &units[u], caps, None)
        },
        |unit: Result<Unit, Error>| {
            let unit = unit?;

            for d in unit.done {
                let text = &unit.text[d.code];
                let text = if text.contains("\tsha") {
                    std::borrow::Cow::Owned(format!(
                        "\t.arch_extension sha2\n\t.arch_extension sha3\n{text}"
                    ))
                } else {
                    std::borrow::Cow::Borrowed(text)
                };
                let at = sink.raw(section, &text).map_err(Error::from)?;

                sink.define(d.sym, section, at, 1);
                frames.push(d.frame);
            }

            Ok::<(), Error>(())
        },
    )?;
    Ok(frames)
}

/// Lowers every function in `bodies` through the x86-64 text emitter and appends the text to
/// `sink` in the order of `units`. Returns the frame description of each function.
///
/// # Errors
/// The first function that fails, or an object error.
pub fn compile_x64_text(
    env: &Env<'_>,
    bodies: &[Mutex<Option<Func>>],
    units: &[Vec<usize>],
    caps: jaic::ir::Capabilities,
    sink: &mut dyn ObjectSink<'_>,
) -> Result<Vec<FrameRows>, Error> {
    let section = sink.section(SectionKind::Text, 16);
    let mut frames = Vec::new();

    jaic::pool::units_in_order(
        units.len(),
        |u| {
            let names = |sym: SymId, out: &mut String| env.symbols.write_name(sym, out);
            let elf = !env.target.is_apple() && env.target.os != jaic::target::TargetOs::Windows;
            let mut t = X64Lower::new(Text::new(&names, u as u32).plt(elf), env);

            lower_unit(&mut t, env, bodies, &units[u], caps, None)
        },
        |unit: Result<Unit, Error>| {
            let unit = unit?;

            for d in unit.done {
                let at = sink.raw(section, &unit.text[d.code]).map_err(Error::from)?;

                sink.define(d.sym, section, at, 1);
                frames.push(d.frame);
            }

            Ok::<(), Error>(())
        },
    )?;
    Ok(frames)
}

/// Lowers every function in `bodies` through the binary encoder of `env.arch` and appends the
/// machine code to `sink` in the order of `units`, with each function's relocations. Returns the frame
/// description of each function. With `debug`, each function's debug record goes to the writer.
///
/// # Errors
/// The first function that fails, or an object error.
pub fn compile_bin(
    env: &Env<'_>,
    bodies: &[Mutex<Option<Func>>],
    units: &[Vec<usize>],
    caps: jaic::ir::Capabilities,
    sink: &mut dyn ObjectSink<'_>,
    mut debug: Option<&mut Box<dyn DebugWriter>>,
) -> Result<Vec<FrameRows>, Error> {
    let section = sink.section(SectionKind::Text, 16);
    let mut frames = Vec::new();
    let arm64 = env.target.cpu == jaic::target::TargetCpu::Arm64;
    // The references the writer would resolve between functions of one unit are resolved in
    // the unit's own task.
    let in_place = sink.in_place();
    // So are the unwind rows of each function, where the format allows.
    let spec = sink.spec().clone();

    jaic::pool::units_in_order(
        units.len(),
        |u| {
            let unit = if arm64 {
                let mut t = A64Lower::new(jaic_asm::a64::Asm::default(), env);

                lower_unit(&mut t, env, bodies, &units[u], caps, Some(&spec))
            } else {
                let mut t = X64Lower::new(jaic_asm::x64::Asm::new(), env);

                lower_unit(&mut t, env, bodies, &units[u], caps, Some(&spec))
            }?;
            let mut piece = code_piece(&unit, arm64);
            let mut unit = unit;

            // The code is freed here, where it was made. The spent IR goes back with the unit:
            // the front end made it on the thread that takes the units, which frees it for less
            // than a worker would (freed here, a whole build cost more).
            unit.bytes = Vec::new();
            unit.relocs = Vec::new();

            if let Some(in_place) = &in_place {
                in_place.resolve_within(&mut piece);
            }

            Ok((unit, piece))
        },
        |made: Result<(Unit, Piece), Error>| {
            let (unit, piece) = made?;

            sink.append_piece(section, piece, 16);

            for d in unit.done {
                if let (Some(writer), Some((record, external))) = (debug.as_mut(), d.debug) {
                    writer.function(d.sym, external, record);
                }

                frames.push(d.frame);
            }

            Ok::<(), Error>(())
        },
    )?;
    Ok(frames)
}

/// The machine code of `unit` laid out as the text section holds it, from a multiple of 16: each
/// function at the next multiple of 16, after the x86-64 `int3` filler (see [`code_padded`]) or
/// arm64's zero bytes.
fn code_piece(unit: &Unit, arm64: bool) -> Piece {
    let mut piece = Piece {
        bytes: Vec::with_capacity(unit.bytes.len() + 16 * unit.done.len()),
        zeros: 0,
        defs: Vec::with_capacity(unit.done.len()),
        relocs: Vec::with_capacity(unit.relocs.len()),
    };

    for d in &unit.done {
        let at = piece.bytes.len().next_multiple_of(16);
        let code = &unit.bytes[d.code.clone()];

        piece.bytes.resize(at, 0);
        piece.bytes.extend_from_slice(code);

        if !arm64 {
            piece
                .bytes
                .resize(at + code.len().next_multiple_of(16), 0xcc);
        }

        piece.defs.push(PieceDef {
            sym: d.sym,
            at: at as u64,
            size: code.len() as u64,
        });
        piece
            .relocs
            .extend(unit.relocs[d.relocs.clone()].iter().map(|r| PieceReloc {
                at: at as u64 + u64::from(r.at),
                kind: r.kind,
                target: jaic_object::RelocTarget::Sym(r.sym),
                addend: r.addend,
            }));
    }

    piece
}

/// `code` followed by the x86-64 `int3` filler up to the next 16 bytes, so the alignment padding
/// between functions is instructions, not zero bytes (`00 00` decodes as an `add`). Arm64 code
/// is whole 4-byte words and its zero padding is `udf #0` already.
pub(crate) fn code_padded(code: &[u8], arm64: bool) -> std::borrow::Cow<'_, [u8]> {
    let end = code.len().next_multiple_of(16);

    if arm64 || end == code.len() {
        return std::borrow::Cow::Borrowed(code);
    }

    let mut padded = code.to_vec();

    padded.resize(end, 0xcc);
    std::borrow::Cow::Owned(padded)
}

/// The line a DWARF function's entry is at: its declaration's, as a breakpoint set on that
/// line expects, else its first statement's.
pub(crate) fn entry_line(body: &jaic::ir::Func) -> Option<u32> {
    body.debug
        .as_ref()
        .map(|d| d.line)
        .filter(|&line| line > 0)
        .or_else(|| jaic_dwarf::first_line(body))
}

/// Lists `body`, compiled since `started`, among the slowest functions of `-timings_raw`.
pub(crate) fn record_slow(started: std::time::Instant, body: &Func) {
    let instructions = body.blocks.iter().map(|b| b.insts.len()).sum();

    jaic_native::slow::record(started, instructions, || body.display_name().to_string());
}
