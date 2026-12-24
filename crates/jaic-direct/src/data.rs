//! The program's globals as sections: zero data in `.bss`, the rest in `.data`/`.rodata`, with
//! pointers as relocations; the source file names failed checks report; and the fiber
//! routines, as code bytes.
use jaic::ir::{Program, RelocTarget as IrTarget};
use jaic_object::{
    ObjectSink, Piece, PieceDef, PieceReloc, RelocKind, RelocTarget, SectionId, SectionKind,
};

use crate::Error;
use crate::symbols::Symbols;

/// The section a global goes to, and whether it is all zero bytes.
fn section_of(global: &jaic::ir::Global) -> (SectionKind<'_>, bool) {
    let zero = global.init.iter().all(|&b| b == 0) && global.relocs.is_empty();
    let kind = match (
        &global.section,
        zero,
        global.read_only,
        global.relocs.is_empty(),
    ) {
        (Some(name), ..) => SectionKind::Named {
            name,
            code: false,
            writable: !global.read_only,
        },
        (None, true, false, _) => SectionKind::Bss,
        (None, _, false, _) => SectionKind::Data,
        (None, _, true, true) => SectionKind::ReadOnly,
        (None, _, true, false) => SectionKind::ReadOnlyRelocated,
    };

    (kind, zero)
}

/// The globals of one section, laid out from the section's start.
struct Laid<'p> {
    kind: SectionKind<'p>,
    /// The largest alignment of its globals.
    align: u32,
    piece: Piece,
}

fn target_of(symbols: &Symbols<'_>, target: IrTarget) -> jaic_object::SymId {
    match target {
        IrTarget::Global(g) => symbols.global(g),
        IrTarget::Func(f) => symbols.func(f),
        IrTarget::Foreign(f) => symbols.foreign(f).0,
    }
}

/// Every global laid out in its section, the sections in the order the globals first use them:
/// what appending them one by one makes, since every data section is empty before them.
fn lay_out<'p>(program: &'p Program, symbols: &Symbols<'_>, pointer: RelocKind) -> Vec<Laid<'p>> {
    let mut laid: Vec<Laid<'p>> = Vec::new();

    for i in program.output_globals() {
        let global = &program.globals[i];
        let (kind, _) = section_of(global);
        let k = laid.iter().position(|l| l.kind == kind).unwrap_or_else(|| {
            laid.push(Laid {
                kind,
                align: 1,
                piece: Piece::default(),
            });
            laid.len() - 1
        });
        let l = &mut laid[k];
        let align = global.align.max(1) as u32;
        let p = &mut l.piece;

        l.align = l.align.max(align);

        let at = if kind == SectionKind::Bss {
            // Only zero globals go there: no bytes, as `append_zero`.
            let at = p.zeros.next_multiple_of(u64::from(align));

            p.zeros = at + global.size;
            at
        } else {
            let at = p.bytes.len().next_multiple_of(align as usize);
            let end = at + global.size as usize;

            p.bytes.resize(at, 0);
            p.bytes
                .extend_from_slice(&global.init[..global.init.len().min(global.size as usize)]);
            p.bytes.resize(end, 0);
            at as u64
        };

        p.defs.push(PieceDef {
            sym: symbols.global(jaic::ir::GlobalId(i as u32)),
            at,
            size: global.size,
        });
        p.relocs
            .extend(global.relocs.iter().map(|reloc| PieceReloc {
                at: at + reloc.offset,
                kind: pointer,
                target: RelocTarget::Sym(target_of(symbols, reloc.target)),
                addend: reloc.addend,
            }));
    }

    laid
}

/// Writes every global into `sink`, defining its symbol: laid out on the pool, then appended a
/// section at a time.
///
/// # Errors
/// A global that holds a foreign address (no access shape for it yet), or an object error.
pub fn define_data(
    sink: &mut dyn ObjectSink<'_>,
    program: &Program,
    symbols: &Symbols<'_>,
) -> Result<(), Error> {
    // A pointer field is as wide as the target's pointers (wasm32: 4 bytes).
    let pointer = if sink.spec().machine == jaic_object::Machine::Wasm32 {
        RelocKind::Abs32
    } else {
        RelocKind::Abs64
    };
    let laid = jaic::pool::units(1, |_| lay_out(program, symbols, pointer), || {})
        .pop()
        .expect("one task");
    // Made in the order the globals first use them, as one by one.
    let ids: Vec<SectionId> = laid.iter().map(|l| sink.section(l.kind, l.align)).collect();
    // A piece is laid out from offset 0: it goes as one where its section holds nothing yet, or
    // ends at a multiple of the piece's alignment (wasm's check file names come first).
    let whole = ids.iter().enumerate().all(|(k, id)| {
        !ids[..k].contains(id)
            && sink
                .section_len(*id)
                .is_some_and(|len| len.is_multiple_of(u64::from(laid[k].align)))
    });

    if whole {
        for (l, id) in laid.into_iter().zip(ids) {
            sink.append_piece(id, l.piece, l.align);
        }
    } else {
        // Two kinds name one section (a `@Section` spelled as a standard one), whose globals
        // interleave, or a section holds unaligned bytes already: the globals go one by one.
        drop(laid);
        define_one_by_one(sink, program, symbols, pointer);
    }

    if let (Some(switch), Some(prepare)) = (symbols.fiber(false), symbols.fiber(true)) {
        use jaic::fiber::code;

        let windows = sink.spec().format == jaic_object::Format::Coff;
        let arm64 = sink.spec().machine == jaic_object::Machine::A64;
        let text = sink.section(SectionKind::Text, 16);
        let (s, p): (&[u8], &[u8]) = match (arm64, windows) {
            (true, true) => (&code::AARCH64_WIN_SWITCH, &code::AARCH64_PREPARE),
            (true, false) => (&code::AARCH64_SWITCH, &code::AARCH64_PREPARE),
            (false, true) => (&code::WIN64_SWITCH, &code::WIN64_PREPARE),
            (false, false) => (&code::X86_64_SWITCH, &code::X86_64_PREPARE),
        };

        for (sym, bytes) in [(switch, s), (prepare, p)] {
            let at = sink.append(text, &crate::units::code_padded(bytes, arm64), 16);

            sink.define(sym, text, at, bytes.len() as u64);
        }
    }

    Ok(())
}

/// The `.drectve` section that puts each `#program_export` procedure in a DLL's export table
/// (harmless in an executable), as the other backends do. A name the directives cannot carry goes
/// to the linker as an argument instead (`Target::exports_through_linker`).
pub fn define_exports(
    sink: &mut dyn ObjectSink<'_>,
    funcs: &[Option<jaic::ir::Func>],
    target: jaic::target::Target,
) {
    // By name: the functions' numbers differ in a build that took modules from a cache.
    let names: std::collections::BTreeSet<&str> = funcs
        .iter()
        .flatten()
        .filter_map(|func| match &func.linkage {
            jaic::ir::Linkage::Export(name) if !target.exports_through_linker(name) => {
                Some(name.as_str())
            }
            _ => None,
        })
        .collect();
    let mut directives = String::new();

    for name in names {
        directives.push_str(" /EXPORT:");
        directives.push_str(name);
    }

    if !directives.is_empty() {
        let section = sink.section(SectionKind::Directives, 1);

        sink.append(section, directives.as_bytes(), 1);
    }
}

/// Appends every global to its section in order, defining its symbol and adding its pointers.
fn define_one_by_one(
    sink: &mut dyn ObjectSink<'_>,
    program: &Program,
    symbols: &Symbols<'_>,
    pointer: RelocKind,
) {
    for i in program.output_globals() {
        let global = &program.globals[i];
        let sym = symbols.global(jaic::ir::GlobalId(i as u32));
        let (kind, zero) = section_of(global);
        let align = global.align.max(1) as u32;
        let section = sink.section(kind, align);
        let offset = if zero && matches!(kind, SectionKind::Bss) {
            sink.append_zero(section, global.size, align)
        } else {
            let mut bytes = global.init.clone();

            bytes.resize(global.size as usize, 0);
            sink.append(section, &bytes, align)
        };

        sink.define(sym, section, offset, global.size);

        for reloc in &global.relocs {
            sink.reloc(
                section,
                offset + reloc.offset,
                pointer,
                RelocTarget::Sym(target_of(symbols, reloc.target)),
                reloc.addend,
            );
        }
    }
}

/// Writes the names of the files whose checks were lowered (the strings a failed check's report
/// prints), after the code that asks for them, spelled as Cranelift's and LLVM's checks spell
/// them (`jaic::display_path`). Files no report names get no string and no symbol.
pub fn define_file_names(sink: &mut dyn ObjectSink<'_>, program: &Program, symbols: &Symbols<'_>) {
    let mut section = None;

    for (i, sym) in symbols.used_files() {
        let path = program
            .file_paths
            .get(i as usize)
            .map_or("", String::as_str);
        let section = *section.get_or_insert_with(|| sink.section(SectionKind::ReadOnly, 1));
        let mut bytes = jaic::display_path(std::path::Path::new(path)).into_bytes();

        bytes.push(0);

        let offset = sink.append(section, &bytes, 1);

        sink.define(sym, section, offset, bytes.len() as u64);
    }
}
