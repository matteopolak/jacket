//! The object sink: how a code generator hands sections, symbols and relocations to a file
//! writer, without knowing the file format.
//!
//! The sink is append-only. Callers add bytes to sections, declare symbols, say where each is
//! defined and which fields need a relocation. A writer for a format (`elf`, `macho`, `coff`,
//! `wasm`) lays the file out in [`ObjectSink::finish`]. [`text::AsmSink`] is a sink that writes
//! assembly text instead, which the C driver assembles; it is how tests run code before any
//! binary writer exists.
//!
//! The unwind-table writers ([`unwind_writer`]) take one [`FrameDesc`] per function and write
//! `.eh_frame`, `.pdata`/`.xdata` or `__compact_unwind` into a sink.
//!
//! ```
//! use jaic_object::text::AsmSink;
//! use jaic_object::{Binding, Format, Machine, ObjectSink, ObjectSpec, SectionKind, SymKind};
//!
//! let spec = ObjectSpec {
//!     format: Format::Elf,
//!     machine: Machine::X64,
//!     macos_min: None,
//!     function_sections: false,
//! };
//! let mut sink = AsmSink::new(spec);
//! let data = sink.section(SectionKind::Data, 8);
//! let at = sink.append(data, &[1, 2, 3, 4], 4);
//! let sym = sink.symbol("table", Binding::Global, SymKind::Data);
//!
//! sink.define(sym, data, at, 4);
//! assert!(sink.text().contains("table:"));
//! ```
use std::path::{Path, PathBuf};

mod coff;
mod elf;
mod macho;
pub mod text;
pub mod unwind;
mod wasm;

/// The object file format.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Format {
    Elf,
    MachO,
    Coff,
    Wasm,
}

/// The CPU an object is for.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Machine {
    X64,
    A64,
    Wasm32,
    Wasm64,
}

/// What a writer needs to know about the file it makes.
#[derive(Clone, Debug)]
pub struct ObjectSpec {
    pub format: Format,
    pub machine: Machine,
    /// Mach-O: the minimum macOS recorded in the build version.
    pub macos_min: Option<(u16, u16)>,
    /// ELF: one section per function, so the writer resolves nothing itself.
    pub function_sections: bool,
}

/// A section of the object being written.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SectionId(pub u32);

/// A symbol of the object being written.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SymId(pub u32);

/// What a section holds. The writer chooses the format's name and flags.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SectionKind<'a> {
    Text,
    ReadOnly,
    /// Read-only data that holds pointers, so it needs relocations (`.data.rel.ro`).
    ReadOnlyRelocated,
    Data,
    Bss,
    /// `.debug_*` / `__DWARF,__debug_*` / wasm custom sections, by DWARF name without the dot.
    Dwarf(&'a str),
    CodeViewSymbols,
    CodeViewTypes,
    EhFrame,
    Pdata,
    Xdata,
    CompactUnwind,
    /// COFF `.drectve`.
    Directives,
    /// `@Section(".name")`.
    Named {
        name: &'a str,
        code: bool,
        writable: bool,
    },
}

/// Visibility and linkage of a symbol.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Binding {
    Local,
    Global,
    Hidden,
    Weak,
}

/// What a symbol names.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SymKind {
    Func,
    Data,
}

/// What a relocation points at.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RelocTarget {
    Sym(SymId),
    Section(SectionId),
}

/// What a field must hold, independent of the format. S: the target's address, A: the addend,
/// P: the address of the field itself.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, jaic_codec::Codec)]
pub enum RelocKind {
    /// S + A, 8 bytes.
    Abs64,
    /// S + A, 4 bytes.
    Abs32,
    /// S + A - P (data to code, `.eh_frame`), 4 bytes.
    Rel32,
    /// S + A - P; the caller passes A = -4 for a field that ends its instruction.
    X64Pc32,
    /// The same, for a call or jump to a procedure.
    X64Plt32,
    /// Address of S's GOT entry + A - P (`mov reg, [rip+..]`, relaxable).
    X64GotPcRel,
    A64Call26,
    A64Jump26,
    /// `adrp` page of S + A.
    A64Page21,
    /// The low 12 bits of S + A, scaled for the load or store (`add` uses 1).
    A64PageOff12 {
        scale: u8,
    },
    A64GotPage21,
    A64GotPageOff12,
    /// S + A - image base (`.pdata`).
    CoffImageRel32,
    /// `CodeView` addresses.
    CoffSecRel32,
    CoffSection16,
    WasmFuncIndexLeb,
    WasmTableIndexSleb,
    WasmTableIndexI32,
    WasmTableIndexI64,
    WasmMemAddrLeb,
    WasmMemAddrSleb,
    WasmMemAddrI32,
    WasmMemAddrI64,
    WasmTypeIndexLeb,
    WasmGlobalIndexLeb,
    WasmFuncOffsetI32,
    /// The offset of S + A in the code section, 8 bytes (wasm64 DWARF addresses).
    WasmFuncOffsetI64,
    WasmSectionOffsetI32,
    /// The table number of the table S, a 5-byte LEB (`call_indirect`'s table).
    WasmTableNumberLeb,
}

/// A value type of a wasm signature.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum WasmTy {
    I32,
    I64,
    F32,
    F64,
}

/// Why a sink could not do what it was asked.
#[derive(Debug)]
pub enum ObjectError {
    Io {
        path: PathBuf,
        source: std::io::Error,
    },
    /// The format has no relocation for `kind` on this machine.
    NoRelocation {
        kind: RelocKind,
        format: Format,
        machine: Machine,
    },
    /// A resolved or implicit value does not fit its field.
    OutOfRange {
        section: String,
        offset: u64,
    },
    /// A symbol used by a relocation was never defined and is not `Global` or `Weak`.
    Undefined(String),
    /// The writer for this format or table is not written yet (`what` names it and the part
    /// that owns it).
    Missing {
        what: String,
    },
}

impl std::fmt::Display for ObjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ObjectError::Io {
                path,
                source,
            } => write!(f, "could not write `{}`: {source}", path.display()),
            ObjectError::NoRelocation {
                kind,
                format,
                machine,
            } => write!(
                f,
                "{format:?} objects for {machine:?} have no relocation for {kind:?}"
            ),
            ObjectError::OutOfRange {
                section,
                offset,
            } => write!(f, "a value does not fit its field at {section}+{offset:#x}"),
            ObjectError::Undefined(name) => {
                write!(f, "the symbol `{name}` is used but not defined")
            }
            ObjectError::Missing {
                what,
            } => write!(f, "{what}"),
        }
    }
}

impl std::error::Error for ObjectError {
}

/// Where a code generator puts what it makes. `'a` is how long the closures given to
/// [`ObjectSink::local_symbols`] may borrow.
///
/// What the caller may assume: an offset returned by `append` is final; a [`SymId`] is valid
/// until `finish`; relocations may be added in any order and to bytes appended earlier. What a
/// writer may assume: every relocated field is zero and inside appended bytes; `define` is called
/// at most once per symbol; one `append` to `Text` followed by `define(Func)` over exactly that
/// range is one function (the wasm writer relies on it). A writer may resolve a same-section
/// pc-relative relocation itself; callers must not depend on whether it does.
pub trait ObjectSink<'a> {
    fn spec(&self) -> &ObjectSpec;

    /// The section of `kind`, made on first use. Asking twice gives the same id.
    fn section(&mut self, kind: SectionKind<'_>, align: u32) -> SectionId;

    /// Pads to `align`, appends, returns the offset of the first byte. Offsets never move.
    fn append(&mut self, section: SectionId, bytes: &[u8], align: u32) -> u64;

    /// The bytes `section` holds so far (where the next unaligned append would go), when the
    /// sink keeps count.
    fn section_len(&self, section: SectionId) -> Option<u64> {
        let _ = section;

        None
    }

    /// The same for zero bytes (`Bss`: no file bytes).
    fn append_zero(&mut self, section: SectionId, size: u64, align: u32) -> u64;

    /// Appends assembly text. Only a text sink takes it (see [`text::AsmSink`]); a binary writer
    /// answers [`ObjectError::Missing`]. The returned offset is a position for `define`, not a
    /// byte offset.
    ///
    /// # Errors
    /// When the sink writes bytes, not text.
    fn raw(&mut self, section: SectionId, text: &str) -> Result<u64, ObjectError> {
        let _ = (section, text);

        Err(ObjectError::Missing {
            what: "this object writer takes machine code, not assembly text".into(),
        })
    }

    /// Declares a symbol by its source-level name. The writer adds the format's decoration
    /// (Mach-O's leading underscore).
    fn symbol(&mut self, name: &str, binding: Binding, kind: SymKind) -> SymId;

    /// A run of `count` local symbols, with consecutive ids from the one returned, whose names
    /// are asked for only when the symbol table is written (`name(i, &mut String)`), and only for
    /// those that end up in it.
    fn local_symbols(&mut self, count: u32, kind: SymKind, name: SymbolNames<'a>) -> SymId;

    fn define(&mut self, sym: SymId, section: SectionId, offset: u64, size: u64);

    /// Where this object defines `sym`, its section and offset, when the writer keeps count;
    /// `None` for a symbol it does not define (yet) or a writer that does not say.
    fn defined_at(&self, sym: SymId) -> Option<(SectionId, u64)> {
        let _ = sym;

        None
    }

    /// The field at `offset` must hold zero bytes; the writer stores implicit addends itself.
    fn reloc(
        &mut self,
        section: SectionId,
        offset: u64,
        kind: RelocKind,
        target: RelocTarget,
        addend: i64,
    );

    /// Appends `piece` to `section` at a multiple of `align` (what the piece is laid out for),
    /// defines its symbols and adds its relocations; returns the piece's offset. The same as
    /// [`append`](Self::append) (and [`append_zero`](Self::append_zero) for its zeros),
    /// [`define`](Self::define) and [`reloc`](Self::reloc) in that order; a writer may resolve
    /// some relocations here instead of in `finish`.
    fn append_piece(&mut self, section: SectionId, piece: Piece, align: u32) -> u64 {
        let at = if piece.bytes.is_empty() {
            self.append_zero(section, piece.zeros, align)
        } else {
            let at = self.append(section, &piece.bytes, align);

            if piece.zeros > 0 {
                self.append_zero(section, piece.zeros, 1);
            }

            at
        };

        for f in &piece.defs {
            self.define(f.sym, section, at + f.at, f.size);
        }

        for r in &piece.relocs {
            self.reloc(section, at + r.at, r.kind, r.target, r.addend);
        }

        at
    }

    /// What this writer resolves itself between functions of the same code section, for a
    /// [`Piece`] to resolve before it reaches the writer ([`InPlace::resolve_within`]); `None`
    /// when it resolves nothing. Asked once every symbol is declared.
    fn in_place(&self) -> Option<InPlace> {
        None
    }

    /// Wasm only: the signature of a function symbol. Other writers ignore it.
    fn wasm_signature(&mut self, sym: SymId, params: &[WasmTy], results: &[WasmTy]) {
        let _ = (sym, params, results);
    }

    /// Wasm only: the module the undefined function symbol `sym` is imported from (`env` when
    /// this is never called). Other writers ignore it.
    fn wasm_import_module(&mut self, sym: SymId, module: &str) {
        let _ = (sym, module);
    }

    /// Wasm only: the defined function symbol `sym` is an export of the linked module, under its
    /// name. Other writers ignore it.
    fn wasm_export(&mut self, sym: SymId) {
        let _ = sym;
    }

    /// Lays out and writes the file. Errors found here: undefined locals, out-of-range fields.
    ///
    /// # Errors
    /// See [`ObjectError`].
    fn finish(self: Box<Self>, path: &Path) -> Result<(), ObjectError>;
}

/// A symbol a [`Piece`] defines: where it is from the piece's start, and its size.
#[derive(Clone, Copy, Debug)]
pub struct PieceDef {
    pub sym: SymId,
    pub at: u64,
    pub size: u64,
}

/// A relocation of a [`Piece`], at an offset from the piece's start.
#[derive(Clone, Copy, Debug)]
pub struct PieceReloc {
    pub at: u64,
    pub kind: RelocKind,
    pub target: RelocTarget,
    pub addend: i64,
}

/// Section contents made apart from the writer (on another thread), for
/// [`ObjectSink::append_piece`]: its bytes laid out as they will be in the section (a run of
/// functions, or of globals), the symbols it defines and its relocations.
#[derive(Default, Debug)]
pub struct Piece {
    pub bytes: Vec<u8>,
    /// Zero bytes after `bytes`, appended as [`ObjectSink::append_zero`] does (a `Bss` section
    /// keeps none in the file).
    pub zeros: u64,
    pub defs: Vec<PieceDef>,
    pub relocs: Vec<PieceReloc>,
}

/// The references a writer resolves itself ([`ObjectSink::in_place`]): those of the given kinds
/// to the symbols it may bind early. `Send` and `Sync`, so pieces resolve on their own threads.
#[derive(Clone, Debug)]
pub struct InPlace {
    machine: Machine,
    /// A bit per symbol id: whether a reference to it may be resolved here.
    early: Vec<u64>,
}

impl InPlace {
    pub(crate) fn new(machine: Machine, early: Vec<u64>) -> Self {
        Self {
            machine,
            early,
        }
    }

    /// Resolves the references in `piece` to its own functions that the writer would resolve,
    /// patching the fields and dropping the relocations. A value out of its field's range is
    /// left to the writer, which reports it.
    pub fn resolve_within(&self, piece: &mut Piece) {
        let mut funcs: Vec<(u32, u64)> = piece.defs.iter().map(|f| (f.sym.0, f.at)).collect();

        funcs.sort_unstable();

        let bytes = &mut piece.bytes;

        piece.relocs.retain(|r| {
            let Some(field) = elf::in_place_field(self.machine, r.kind) else {
                return true;
            };

            let RelocTarget::Sym(target) = r.target else {
                return true;
            };

            if !self.early(target) {
                return true;
            }

            let Ok(i) = funcs.binary_search_by_key(&target.0, |f| f.0) else {
                return true;
            };
            let value = (funcs[i].1 as i64)
                .wrapping_add(r.addend)
                .wrapping_sub(r.at as i64);
            let at = r.at as usize;

            !elf::patch_field(field, &mut bytes[at..at + 4], value)
        });
    }

    fn early(&self, sym: SymId) -> bool {
        self.early
            .get(sym.0 as usize / 64)
            .is_some_and(|w| w >> (sym.0 % 64) & 1 == 1)
    }
}

/// Writes the name of local symbol number `i` of a run into the buffer.
pub type SymbolNames<'a> = Box<dyn Fn(u32, &mut String) + 'a>;

/// The writer for `spec`. `scratch` is where section bytes are spooled.
///
/// # Errors
/// The writer's own errors: a scratch file that cannot be made, or a target the format lacks.
pub fn create<'a>(
    spec: ObjectSpec,
    scratch: &Path,
) -> Result<Box<dyn ObjectSink<'a> + 'a>, ObjectError> {
    match spec.format {
        Format::Elf => Ok(Box::new(elf::ElfSink::new(spec, scratch)?)),
        Format::MachO => Ok(Box::new(macho::MachoSink::new(spec, scratch)?)),
        Format::Coff => Ok(Box::new(coff::CoffSink::new(spec, scratch)?)),
        Format::Wasm => Ok(Box::new(wasm::WasmSink::new(spec, scratch)?)),
    }
}

/// The frame of one function. Every `direct` function has this shape; the optimizer may add saves.
#[derive(Clone, Debug)]
pub struct FrameDesc {
    pub func: SymId,
    pub code_len: u32,
    /// Code offsets just after: the push of the frame record.
    pub after_push: u8,
    /// Code offsets just after: the frame-pointer set.
    pub after_set_fp: u8,
    /// Code offsets just after: the stack adjustment.
    pub prologue_len: u8,
    /// Bytes subtracted from the stack pointer after the frame record.
    pub frame_size: u32,
    /// Callee-saved registers stored in the frame: (hardware number, offset below the frame pointer).
    pub saved: Vec<(u8, u32)>,
    /// A leaf written as bytes (helpers): no frame at all.
    pub frameless: bool,
    /// Where the frame is torn down, in code order: one entry per return. Empty for a function
    /// whose frame is never torn down by code of its own.
    pub epilogues: Vec<Epilogue>,
}

/// One epilogue: the frame record is restored and the function returns. Until `released` the frame
/// is still found through the frame pointer; from `released` to `end` only the stack pointer
/// (and the return address, where the machine has a link register) describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub struct Epilogue {
    /// Code offset of the first instruction of the teardown.
    pub start: u32,
    /// Code offset just after the instruction that restored the frame pointer (`pop rbp`, the
    /// `ldp` of the frame record): from here the canonical frame address is relative to the stack
    /// pointer.
    pub released: u32,
    /// Code offset just after the return.
    pub end: u32,
}

/// A function's frame with its unwind rows already encoded where the format allows it
/// ([`FrameRows::of`], on the thread that lowered the function): the writer then only copies them.
#[derive(Debug)]
pub struct FrameRows {
    pub frame: FrameDesc,
    /// `.eh_frame`: the FDE as if it began the section, or why the frame cannot be described.
    eh_frame: Option<Result<Vec<u8>, ObjectError>>,
}

impl FrameRows {
    /// `frame` with the rows `spec`'s unwind table has for it, when they can be made apart from
    /// the writer (`.eh_frame`); otherwise the writer makes them from the frame.
    pub fn of(spec: &ObjectSpec, frame: FrameDesc) -> FrameRows {
        let eh_frame = match spec.format {
            Format::Elf => unwind::eh_frame::fde(spec.machine, &frame),
            _ => None,
        };

        FrameRows {
            frame,
            eh_frame,
        }
    }

    /// `frame` alone: the writer makes its rows.
    pub fn bare(frame: FrameDesc) -> FrameRows {
        FrameRows {
            frame,
            eh_frame: None,
        }
    }
}

/// Writes the unwind tables of a format from one [`FrameDesc`] per function.
pub trait UnwindWriter {
    fn function(&mut self, frame: &FrameDesc);

    /// The same as [`function`](Self::function) on `rows.frame`, taking the rows made already.
    fn add_rows(&mut self, rows: FrameRows) {
        self.function(&rows.frame);
    }

    /// Writes the sections and their relocations into `object`.
    ///
    /// # Errors
    /// See [`ObjectError`].
    fn finish(self: Box<Self>, object: &mut dyn ObjectSink<'_>) -> Result<(), ObjectError>;
}

/// `.eh_frame` for ELF, `.pdata`/`.xdata` for COFF, `__compact_unwind` for Mach-O; `Ok(None)` for
/// wasm, which has none.
///
/// # Errors
/// [`ObjectError::Missing`] when the format and machine have no such table.
pub fn unwind_writer(spec: &ObjectSpec) -> Result<Option<Box<dyn UnwindWriter>>, ObjectError> {
    use unwind::{compact, eh_frame, win_a64, win_x64};

    let writer: Box<dyn UnwindWriter> = match (spec.format, spec.machine) {
        (Format::Wasm, _) => return Ok(None),
        (Format::Elf, m @ (Machine::X64 | Machine::A64)) => {
            Box::new(eh_frame::EhFrameWriter::new(m))
        }
        (Format::MachO, m @ (Machine::X64 | Machine::A64)) => {
            Box::new(compact::CompactWriter::new(m))
        }
        (Format::Coff, Machine::X64) => Box::new(win_x64::WinX64Writer::new()),
        (Format::Coff, Machine::A64) => Box::new(win_a64::WinA64Writer::new()),
        (format, machine) => {
            return Err(ObjectError::Missing {
                what: format!("{format:?} objects for {machine:?} have no unwind table"),
            });
        }
    };

    Ok(Some(writer))
}
