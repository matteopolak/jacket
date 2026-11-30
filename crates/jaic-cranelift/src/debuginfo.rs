//! DWARF for Cranelift builds: line tables, procedures, lexical scopes, variables, globals and
//! types, written with `gimli` into the object `cranelift-object` produced.
//!
//! The lowering tags each instruction with an index into its function's [`SrcLoc`] table and
//! records where each named variable lives ([`Home`]). After compilation Cranelift reports the
//! code range of every tag and the frame offset of every stack slot; [`emit`] turns those into a
//! compile unit as LLVM's `-O0` debug info describes it (`docs/native/debug-info.md`).
use std::path::{Path, PathBuf};
use std::rc::Rc;

use cranelift_codegen::ir::StackSlot;
use gimli::write::{
    Address, AttributeValue, DirectoryId, Dwarf, EndianVec, Expression, FileId, LineProgram,
    LineString, Range, RangeList, RelocateWriter, Relocation, RelocationTarget, Sections, Unit,
    UnitEntryId,
};
use gimli::{Encoding, Format, LineEncoding, RunTimeEndian, constants as dw};
use jaic::fxhash::HashMap;
use jaic::ir::{DebugTypeKind, Func, Inst, Program};
use object::write::{Object, Relocation as ObjReloc, SectionId, SymbolId, SymbolSection};
use object::{
    BinaryFormat, RelocationEncoding, RelocationFlags, RelocationKind, SectionKind, SymbolScope,
};

use super::R;

/// A source position the lowering tags code with (`Inst::Loc`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SrcLoc {
    /// Index into `Program::file_paths`.
    pub(crate) file: u32,
    pub(crate) line: u32,
    pub(crate) col: u32,
    /// Index into `FuncDebug::scopes`.
    pub(crate) scope: u32,
}

/// Where a named variable lives.
#[derive(Clone, Copy, Debug)]
pub(crate) enum Home {
    /// In this stack slot.
    Slot(StackSlot),
    /// At the address stored in this stack slot.
    Pointer(StackSlot),
}

/// What the debug information of one compiled function needs.
pub(crate) struct FuncDebug {
    /// Index into `Program::funcs`.
    pub(crate) index: usize,
    pub(crate) name: String,
    pub(crate) locs: Vec<SrcLoc>,
    /// Code ranges `[start, end)` and the `locs` entry each is at, in address order.
    pub(crate) ranges: Vec<(u32, u32, u32)>,
    /// Per `FuncDebug::vars` entry: its frame-pointer offset and whether that holds its address
    /// rather than the variable.
    pub(crate) vars: Vec<Option<(i64, bool)>>,
    pub(crate) size: u32,
    /// Bytes from the stack pointer after the prologue up to the frame pointer.
    pub(crate) frame_size: u32,
}

impl FuncDebug {
    /// Resolve `homes` against the frame Cranelift laid out.
    pub(crate) fn new(
        index: usize,
        name: String,
        locs: Vec<SrcLoc>,
        homes: &[Option<Home>],
        compiled: &cranelift_codegen::CompiledCode,
    ) -> FuncDebug {
        let buffer = &compiled.buffer;
        let ranges = buffer
            .get_srclocs_sorted()
            .iter()
            .filter(|r| !r.loc.is_default() && r.start < r.end)
            .map(|r| (r.start, r.end, r.loc.bits()))
            .collect();
        let frame_size = buffer.frame_layout().map_or(0, |f| f.frame_to_fp_offset);
        let vars = match buffer.frame_layout() {
            Some(frame) => homes
                .iter()
                .map(|home| {
                    let (slot, deref) = match (*home)? {
                        Home::Slot(s) => (s, false),
                        Home::Pointer(s) => (s, true),
                    };
                    let offset = i64::from(frame.stackslots[slot].offset)
                        - i64::from(frame.frame_to_fp_offset);

                    Some((offset, deref))
                })
                .collect(),
            None => Vec::new(),
        };

        FuncDebug {
            index,
            name,
            locs,
            ranges,
            vars,
            size: buffer.data().len() as u32,
            frame_size,
        }
    }
}

/// Where in the object a function or global starts.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub(crate) symbol: SymbolId,
}

/// The (segment, section) names of a Mach-O section.
type SegmentAndSection = (Vec<u8>, Vec<u8>);

/// A value in a debug section to raise by the address of the section it points into, which the
/// object writer only knows when it lays the file out (Mach-O; [`patch_macho`]).
pub(crate) struct Patch {
    debug_section: &'static str,
    offset: usize,
    /// The (segment, section) pointed into.
    target: Rc<SegmentAndSection>,
}

/// The DWARF register that holds the frame pointer.
fn frame_register(arch: jaic::abi::Arch) -> gimli::Register {
    match arch {
        jaic::abi::Arch::X86_64 | jaic::abi::Arch::Win64 => gimli::X86_64::RBP,
        _ => gimli::AArch64::X29,
    }
}

/// Functions per compile unit before another is started, and the most units a program's functions
/// get. The split depends on the program alone, so the object is the same on every machine.
const FUNCS_PER_UNIT: usize = 500;
const MAX_UNITS: usize = 8;

/// Write debug information for `funcs` (and the program's globals, at `globals[i]`) into
/// `object`. Returns the values to patch once the object is laid out.
///
/// Consecutive runs of functions of about equal weight are compile units of their own, described
/// and encoded in parallel and then joined; the last also describes the globals. Each unit
/// repeats the types its variables use, which is what lets them be built without sharing
/// anything. (A unit without functions has no code ranges, and lldb then finds no breakpoint
/// locations in any unit of the object.)
pub(crate) fn emit(
    object: &mut Object<'static>,
    program: &Program,
    arch: jaic::abi::Arch,
    funcs: &[(Place, FuncDebug)],
    globals: &[Place],
    layout: &jaic::layout::DataLayout,
) -> R<Vec<Patch>> {
    let name = CompileUnitName::of(program);
    let object_ref: &Object<'static> = object;
    let parts = split_by_weight(funcs, program.debug_globals.len() * GLOBAL_WEIGHT);
    let built = jaic::pool::units(
        parts.len(),
        |unit| {
            let mut writer = Writer::new(program, &name);

            for (place, f) in parts[unit] {
                writer.function(object_ref, *place, f, arch);
            }

            if unit + 1 == parts.len() {
                for g in &program.debug_globals {
                    if let Some(&place) = globals.get(g.global.0 as usize) {
                        writer.global(object_ref, place, g);
                    }
                }
            }

            writer.encode()
        },
        || {},
    );

    Encoded::concat(built.into_iter().collect::<R<Vec<_>>>()?).install(object, layout)
}

/// How much one global adds to the work of its unit, in the units of [`split_by_weight`].
const GLOBAL_WEIGHT: usize = 8;

/// `funcs` as consecutive runs, one per [`FUNCS_PER_UNIT`] functions up to [`MAX_UNITS`], each
/// with about the same share of the debug information (lines and variables) to write; the last
/// run is shorter by `tail`, the weight of what is written after it.
fn split_by_weight(funcs: &[(Place, FuncDebug)], tail: usize) -> Vec<&[(Place, FuncDebug)]> {
    let count = funcs.len().div_ceil(FUNCS_PER_UNIT).clamp(1, MAX_UNITS);
    let weight = |f: &FuncDebug| 1 + f.locs.len() + f.ranges.len() + f.vars.len();
    let total: usize = funcs.iter().map(|(_, f)| weight(f)).sum::<usize>() + tail;
    let mut parts = Vec::with_capacity(count);
    let (mut start, mut seen) = (0, 0);

    for (i, (_, f)) in funcs.iter().enumerate() {
        seen += weight(f);

        // The run ends once it holds its share of the whole: `parts.len() + 1` of `count`.
        if seen * count >= total * (parts.len() + 1) && parts.len() + 1 < count {
            parts.push(&funcs[start..=i]);
            start = i + 1;
        }
    }

    parts.push(&funcs[start..]);
    parts
}

const ENCODING: Encoding = Encoding {
    format: Format::Dwarf32,
    version: 4,
    address_size: 8,
};

/// The file and folder every compile unit is named by: those of `main`.
struct CompileUnitName {
    file: Vec<u8>,
    dir: Vec<u8>,
}

impl CompileUnitName {
    fn of(program: &Program) -> Self {
        let main_file = program
            .funcs
            .iter()
            .flatten()
            .find(|f| f.name == "main")
            .map_or(0, |f| f.source_file);
        let path = absolute_path(program, main_file);

        CompileUnitName {
            dir: path.parent().map_or_else(
                || b"/".to_vec(),
                |d| d.to_string_lossy().into_owned().into_bytes(),
            ),
            file: path.to_string_lossy().into_owned().into_bytes(),
        }
    }
}

struct Writer<'p> {
    program: &'p Program,
    dwarf: Dwarf,
    unit: gimli::write::UnitId,
    /// Symbols that `Address::Symbol` indexes.
    symbols: Vec<SymbolId>,
    files: HashMap<u32, FileId>,
    types: HashMap<u32, Option<UnitEntryId>>,
    cu_ranges: RangeList,
}

impl<'p> Writer<'p> {
    fn new(program: &'p Program, name: &CompileUnitName) -> Self {
        let encoding = ENCODING;
        let (cu_name, comp_dir) = (name.file.clone(), name.dir.clone());
        let line_program = LineProgram::new(
            encoding,
            LineEncoding::default(),
            LineString::String(comp_dir.clone()),
            None,
            LineString::String(cu_name.clone()),
            None,
        );
        let mut dwarf = Dwarf::default();
        let unit = dwarf.units.add(Unit::new(encoding, line_program));
        let u = dwarf.units.get_mut(unit);
        let root = u.root();
        let cu = u.get_mut(root);

        cu.set(
            dw::DW_AT_producer,
            AttributeValue::String(b"jaic (Cranelift)".to_vec()),
        );
        cu.set(
            dw::DW_AT_language,
            AttributeValue::Language(dw::DW_LANG_C99),
        );
        cu.set(dw::DW_AT_name, AttributeValue::String(cu_name));
        cu.set(dw::DW_AT_comp_dir, AttributeValue::String(comp_dir));

        Writer {
            program,
            dwarf,
            unit,
            symbols: Vec::new(),
            files: HashMap::default(),
            types: HashMap::default(),
            cu_ranges: RangeList(Vec::new()),
        }
    }

    fn unit(&mut self) -> &mut Unit {
        self.dwarf.units.get_mut(self.unit)
    }

    fn symbol(&mut self, symbol: SymbolId) -> usize {
        self.symbols.push(symbol);
        self.symbols.len() - 1
    }

    /// The line table entry of source file `id`.
    fn file(&mut self, id: u32) -> FileId {
        if let Some(&f) = self.files.get(&id) {
            return f;
        }

        let path = absolute_path(self.program, id);
        let name = path.file_name().map_or_else(
            || b"<unknown>.jai".to_vec(),
            |n| n.to_string_lossy().into_owned().into_bytes(),
        );
        let dir = path
            .parent()
            .map(|d| d.to_string_lossy().into_owned().into_bytes())
            .filter(|d| !d.is_empty());
        let lines = &mut self.unit().line_program;
        let dir: DirectoryId = match dir {
            Some(d) => lines.add_directory(LineString::String(d)),
            None => lines.default_directory(),
        };
        let f = lines.add_file(LineString::String(name), dir, None);

        self.files.insert(id, f);
        f
    }

    fn function(&mut self, object: &Object, place: Place, f: &FuncDebug, arch: jaic::abi::Arch) {
        let Some(func) = self.program.funcs[f.index].as_ref() else {
            return;
        };
        let debug = func.debug.as_deref();
        let symbol = self.symbol(place.symbol);
        let start = |offset: u32| Address::Symbol {
            symbol,
            addend: i64::from(offset),
        };
        let file = self.file(func.source_file);
        let first = first_line(func);
        let line = debug.map_or_else(|| first.unwrap_or(0), |d| d.line);
        let name = debug
            .map(|d| d.name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or(f.name.as_str())
            .as_bytes()
            .to_vec();
        let external = matches!(
            object.symbol(place.symbol).scope,
            SymbolScope::Linkage | SymbolScope::Dynamic
        );

        self.cu_ranges.0.push(Range::StartLength {
            begin: start(0),
            length: u64::from(f.size),
        });
        self.lines(f, start(0), file, first.unwrap_or(line));
        let root = self.unit().root();
        let sp = self.unit().add(root, dw::DW_TAG_subprogram);
        let mut frame_base = Expression::new();

        frame_base.op_reg(frame_register(arch));
        let e = self.unit().get_mut(sp);

        e.set(dw::DW_AT_name, AttributeValue::String(name));
        e.set(dw::DW_AT_decl_file, AttributeValue::FileIndex(Some(file)));
        e.set(dw::DW_AT_decl_line, AttributeValue::Udata(u64::from(line)));
        e.set(dw::DW_AT_low_pc, AttributeValue::Address(start(0)));
        e.set(dw::DW_AT_high_pc, AttributeValue::Udata(u64::from(f.size)));
        e.set(dw::DW_AT_frame_base, AttributeValue::Exprloc(frame_base));

        if external {
            e.set(dw::DW_AT_external, AttributeValue::FlagPresent);
        }

        let Some(debug) = debug else {
            return;
        };
        let scopes = self.scopes(debug, f, sp, symbol);

        for (var, home) in debug.vars.iter().zip(&f.vars) {
            let Some((offset, deref)) = *home else {
                continue;
            };
            let Some(ty) = self.ty(var.ty) else {
                continue;
            };
            let parent = scopes
                .get(var.scope as usize)
                .copied()
                .flatten()
                .unwrap_or(sp);
            let tag = if var.arg > 0 {
                dw::DW_TAG_formal_parameter
            } else {
                dw::DW_TAG_variable
            };
            let mut location = Expression::new();

            location.op_fbreg(offset);

            if deref {
                location.op_deref();
            }

            let v = self.unit().add(parent, tag);
            let e = self.unit().get_mut(v);

            e.set(
                dw::DW_AT_name,
                AttributeValue::String(var.name.as_bytes().to_vec()),
            );
            e.set(dw::DW_AT_decl_file, AttributeValue::FileIndex(Some(file)));
            e.set(
                dw::DW_AT_decl_line,
                AttributeValue::Udata(u64::from(var.line)),
            );
            e.set(dw::DW_AT_type, AttributeValue::UnitRef(ty));
            e.set(dw::DW_AT_location, AttributeValue::Exprloc(location));
        }
    }

    /// The function's line table sequence. Its prologue is at the line of the first statement;
    /// code tagged with no position (stack-trace bookkeeping before the first statement) is
    /// line 0, which debuggers step over.
    fn lines(&mut self, f: &FuncDebug, start: Address, file: FileId, first: u32) {
        let mut files = Vec::with_capacity(f.locs.len());

        for loc in &f.locs {
            files.push(self.file(loc.file));
        }

        let lines = &mut self.unit().line_program;

        lines.begin_sequence(Some(start));
        let row = lines.row();

        row.address_offset = 0;
        row.file = file;
        row.line = u64::from(first);
        row.column = 0;
        lines.generate_row();
        let mut end = 0;
        let mut prologue = true;
        let mut last = None;

        for &(from, to, loc) in &f.ranges {
            let Some(at) = f.locs.get(loc as usize) else {
                continue;
            };

            if from > end && end > 0 && last.is_some() {
                let row = lines.row();

                row.address_offset = u64::from(end);
                row.line = 0;
                row.column = 0;
                lines.generate_row();
                last = None;
            }

            if last != Some((at.file, at.line, at.col)) {
                let row = lines.row();

                row.address_offset = u64::from(from);
                row.file = files[loc as usize];
                row.line = u64::from(at.line);
                row.column = u64::from(at.col);
                row.prologue_end = std::mem::take(&mut prologue);
                lines.generate_row();
                last = Some((at.file, at.line, at.col));
            }

            end = to;
        }

        lines.end_sequence(u64::from(f.size));
    }

    /// The lexical blocks of a function, per `FuncDebug::scopes` entry: `None` for a scope with
    /// no code, whose variables go to the nearest enclosing one.
    fn scopes(
        &mut self,
        debug: &jaic::ir::FuncDebug,
        f: &FuncDebug,
        sp: UnitEntryId,
        symbol: usize,
    ) -> Vec<Option<UnitEntryId>> {
        let n = debug.scopes.len().max(1);
        // The code of each scope, its nested scopes' included.
        let mut code: Vec<Vec<(u32, u32)>> = vec![Vec::new(); n];

        for &(from, to, loc) in &f.ranges {
            let Some(at) = f.locs.get(loc as usize) else {
                continue;
            };
            let mut s = at.scope as usize;

            for _ in 0..n {
                if s >= n || s == 0 {
                    break;
                }

                match code[s].last_mut() {
                    Some(last) if last.1 == from => last.1 = to,
                    _ => code[s].push((from, to)),
                }

                let parent = debug.scopes[s].parent as usize;

                if parent == s {
                    break;
                }

                s = parent;
            }
        }

        let mut entries: Vec<Option<UnitEntryId>> = vec![None; n];

        entries[0] = Some(sp);

        for s in 1..n {
            self.scope_entry(debug, &code, &mut entries, s, symbol);
        }

        // Variables of a scope with no code go to the nearest enclosing scope that has some.
        (0..n)
            .map(|s| {
                let mut s = s;

                for _ in 0..n {
                    if let Some(e) = entries[s] {
                        return Some(e);
                    }

                    s = debug.scopes[s].parent as usize;
                }

                Some(sp)
            })
            .collect()
    }

    fn scope_entry(
        &mut self,
        debug: &jaic::ir::FuncDebug,
        code: &[Vec<(u32, u32)>],
        entries: &mut [Option<UnitEntryId>],
        s: usize,
        symbol: usize,
    ) -> Option<UnitEntryId> {
        if let Some(e) = entries[s] {
            return Some(e);
        }

        if code[s].is_empty() {
            return None;
        }

        let mut p = debug.scopes[s].parent as usize;
        let parent = loop {
            if p == 0 || p == s {
                break entries[0].expect("subprogram");
            }

            if let Some(e) = self.scope_entry(debug, code, entries, p, symbol) {
                break e;
            }

            p = debug.scopes[p].parent as usize;
        };
        let at = |offset: u32| Address::Symbol {
            symbol,
            addend: i64::from(offset),
        };
        let block = self.unit().add(parent, dw::DW_TAG_lexical_block);

        if let [(from, to)] = code[s][..] {
            let e = self.unit().get_mut(block);

            e.set(dw::DW_AT_low_pc, AttributeValue::Address(at(from)));
            e.set(
                dw::DW_AT_high_pc,
                AttributeValue::Udata(u64::from(to - from)),
            );
        } else {
            let list = RangeList(
                code[s]
                    .iter()
                    .map(|&(from, to)| Range::StartLength {
                        begin: at(from),
                        length: u64::from(to - from),
                    })
                    .collect(),
            );
            let id = self.unit().ranges.add(list);

            self.unit()
                .get_mut(block)
                .set(dw::DW_AT_ranges, AttributeValue::RangeListRef(id));
        }

        entries[s] = Some(block);
        Some(block)
    }

    fn global(&mut self, object: &Object, place: Place, g: &jaic::ir::DebugGlobal) {
        let Some(ty) = self.ty(g.ty) else {
            return;
        };
        let file = self.file(g.file);
        let external = matches!(
            object.symbol(place.symbol).scope,
            SymbolScope::Linkage | SymbolScope::Dynamic
        );
        let symbol = self.symbol(place.symbol);
        let mut location = Expression::new();

        location.op_addr(Address::Symbol {
            symbol,
            addend: 0,
        });
        let root = self.unit().root();
        let v = self.unit().add(root, dw::DW_TAG_variable);
        let e = self.unit().get_mut(v);

        e.set(
            dw::DW_AT_name,
            AttributeValue::String(g.name.as_bytes().to_vec()),
        );
        e.set(dw::DW_AT_type, AttributeValue::UnitRef(ty));
        e.set(dw::DW_AT_decl_file, AttributeValue::FileIndex(Some(file)));
        e.set(
            dw::DW_AT_decl_line,
            AttributeValue::Udata(u64::from(g.line)),
        );

        if external {
            e.set(dw::DW_AT_external, AttributeValue::FlagPresent);
        }

        e.set(dw::DW_AT_location, AttributeValue::Exprloc(location));
    }

    fn add(&mut self, tag: dw::DwTag, name: &str) -> UnitEntryId {
        let root = self.unit().root();

        self.add_in(root, tag, name)
    }

    /// An entry tagged `tag` and named `name` (unnamed when empty) inside `parent`.
    fn add_in(&mut self, parent: UnitEntryId, tag: dw::DwTag, name: &str) -> UnitEntryId {
        let id = self.unit().add(parent, tag);

        if !name.is_empty() {
            self.unit().get_mut(id).set(
                dw::DW_AT_name,
                AttributeValue::String(name.as_bytes().to_vec()),
            );
        }

        id
    }

    fn base(&mut self, name: &str, size: u64, encoding: dw::DwAte) -> UnitEntryId {
        let id = self.add(dw::DW_TAG_base_type, name);
        let e = self.unit().get_mut(id);

        e.set(dw::DW_AT_encoding, AttributeValue::Encoding(encoding));
        e.set(dw::DW_AT_byte_size, AttributeValue::Udata(size));
        id
    }

    /// A base type that debuggers show by its Jai name. LLDB names DWARF base types after the C
    /// type of the same encoding and size (`s64` would print as `long`), but keeps typedef names.
    fn named_base(&mut self, name: &str, size: u64, encoding: dw::DwAte) -> UnitEntryId {
        let base = self.base(name, size, encoding);
        let id = self.add(dw::DW_TAG_typedef, name);

        self.unit()
            .get_mut(id)
            .set(dw::DW_AT_type, AttributeValue::UnitRef(base));
        id
    }

    /// The type entry for a `Program::debug_types` key (`None`: no storage, as `void`).
    fn ty(&mut self, key: u32) -> Option<UnitEntryId> {
        if let Some(&t) = self.types.get(&key) {
            return t;
        }

        let program = self.program;
        let Some(t) = program.debug_types.get(&key) else {
            self.types.insert(key, None);
            return None;
        };
        let size = t.size;
        let id = match &t.kind {
            DebugTypeKind::Void => None,
            DebugTypeKind::Bool => Some(self.base(&t.name, size, dw::DW_ATE_boolean)),
            DebugTypeKind::Int {
                signed,
            } => {
                let encoding = if *signed {
                    dw::DW_ATE_signed
                } else {
                    dw::DW_ATE_unsigned
                };
                Some(self.named_base(&t.name, size, encoding))
            }
            DebugTypeKind::Char => Some(self.base(&t.name, 1, dw::DW_ATE_unsigned_char)),
            DebugTypeKind::Float => Some(self.named_base(&t.name, size, dw::DW_ATE_float)),
            DebugTypeKind::Pointer(p) => {
                // Insert first: a pointer may lead back to a type that contains it.
                let id = self.add(dw::DW_TAG_pointer_type, "");

                self.types.insert(key, Some(id));
                self.unit()
                    .get_mut(id)
                    .set(dw::DW_AT_byte_size, AttributeValue::Udata(8));

                if let Some(pointee) = self.ty(*p) {
                    self.unit()
                        .get_mut(id)
                        .set(dw::DW_AT_type, AttributeValue::UnitRef(pointee));
                }

                Some(id)
            }
            DebugTypeKind::Typedef(base) => {
                let id = self.add(dw::DW_TAG_typedef, &t.name);

                self.types.insert(key, Some(id));

                if let Some(base) = self.ty(*base) {
                    self.unit()
                        .get_mut(id)
                        .set(dw::DW_AT_type, AttributeValue::UnitRef(base));
                }

                Some(id)
            }
            DebugTypeKind::Array {
                elem,
                count,
            } => self.ty(*elem).map(|e| {
                let id = self.add(dw::DW_TAG_array_type, "");

                self.unit()
                    .get_mut(id)
                    .set(dw::DW_AT_type, AttributeValue::UnitRef(e));
                let range = self.unit().add(id, dw::DW_TAG_subrange_type);

                self.unit()
                    .get_mut(range)
                    .set(dw::DW_AT_count, AttributeValue::Udata(*count));
                id
            }),
            DebugTypeKind::Enum {
                base,
                members,
                flags,
            } => {
                let base_type = program.debug_types.get(base);
                let unsigned = matches!(
                    base_type.map(|t| &t.kind),
                    Some(DebugTypeKind::Int {
                        signed: false
                    })
                );
                let mut base = self.ty(*base);

                // An `enum_flags` names its base `enum_flags <base>` (docs/tools/debugger-visualizers.md).
                if *flags && let Some(inner) = base {
                    let name = format!("enum_flags {}", base_type.map_or("", |t| t.name.as_str()));
                    let id = self.add(dw::DW_TAG_typedef, &name);

                    self.unit()
                        .get_mut(id)
                        .set(dw::DW_AT_type, AttributeValue::UnitRef(inner));
                    base = Some(id);
                }

                let id = self.add(dw::DW_TAG_enumeration_type, &t.name);
                let e = self.unit().get_mut(id);

                e.set(dw::DW_AT_byte_size, AttributeValue::Udata(size));

                if let Some(base) = base {
                    e.set(dw::DW_AT_type, AttributeValue::UnitRef(base));
                }

                for (name, value) in members {
                    let m = self.unit().add(id, dw::DW_TAG_enumerator);
                    let e = self.unit().get_mut(m);
                    let value = if unsigned {
                        AttributeValue::Udata(*value as u64)
                    } else {
                        AttributeValue::Sdata(*value)
                    };

                    e.set(
                        dw::DW_AT_name,
                        AttributeValue::String(name.as_bytes().to_vec()),
                    );
                    e.set(dw::DW_AT_const_value, value);
                }

                Some(id)
            }
            DebugTypeKind::Struct {
                fields,
                union,
            } => {
                let tag = if *union {
                    dw::DW_TAG_union_type
                } else {
                    dw::DW_TAG_structure_type
                };
                // A nested struct is a child of its owner's entry, so debuggers name it
                // `Owner::Name`. Describing the owner can reach this struct through the owner's
                // fields; then it is done.
                let parent = match t.scope.and_then(|owner| self.ty(owner)) {
                    Some(owner) => owner,
                    None => self.unit().root(),
                };

                if let Some(&done) = self.types.get(&key) {
                    return done;
                }

                let id = self.add_in(parent, tag, &t.name);

                // Insert first so that fields pointing back to the struct resolve.
                self.types.insert(key, Some(id));
                self.unit()
                    .get_mut(id)
                    .set(dw::DW_AT_byte_size, AttributeValue::Udata(size));

                for field in fields {
                    let Some(fty) = self.ty(field.ty) else {
                        continue;
                    };
                    let m = self.unit().add(id, dw::DW_TAG_member);
                    let e = self.unit().get_mut(m);

                    e.set(
                        dw::DW_AT_name,
                        AttributeValue::String(field.name.as_bytes().to_vec()),
                    );
                    e.set(dw::DW_AT_type, AttributeValue::UnitRef(fty));
                    e.set(
                        dw::DW_AT_data_member_location,
                        AttributeValue::Udata(field.offset),
                    );
                }

                Some(id)
            }
        };

        self.types.insert(key, id);
        id
    }

    /// Close the unit and encode it as sections.
    fn encode(mut self) -> R<Encoded> {
        let ranges = std::mem::replace(&mut self.cu_ranges, RangeList(Vec::new()));
        let unit = self.unit();
        let root = unit.root();
        let id = unit.ranges.add(ranges);
        let cu = unit.get_mut(root);

        cu.set(
            dw::DW_AT_low_pc,
            AttributeValue::Address(Address::Constant(0)),
        );
        cu.set(dw::DW_AT_ranges, AttributeValue::RangeListRef(id));
        // Every target this backend writes (x86-64, AArch64) is little-endian.
        let endian = RunTimeEndian::Little;
        let mut sections = Sections::new(SectionWriter {
            data: EndianVec::new(endian),
            relocs: Vec::new(),
        });

        self.dwarf
            .write(&mut sections)
            .map_err(|e| format!("could not write debug information: {e}"))?;
        let mut encoded = Vec::new();

        sections.for_each(|id, w| {
            if !w.data.slice().is_empty() {
                encoded.push((id, w.data.slice().to_vec(), w.relocs.clone()));
            }

            Ok::<_, String>(())
        })?;

        Ok(Encoded {
            symbols: self.symbols,
            sections: encoded,
        })
    }
}

/// Debug sections as gimli wrote them: each with the relocations its bytes need, which refer to
/// other sections and to `symbols` by position.
struct Encoded {
    symbols: Vec<SymbolId>,
    sections: Vec<EncodedSection>,
}

/// A section's id, bytes and relocations.
type EncodedSection = (gimli::SectionId, Vec<u8>, Vec<Relocation>);

impl Encoded {
    /// The sections of `parts` one after another, so their units sit side by side in one
    /// `.debug_info`: every reference to another section or to a symbol moves by where its part
    /// begins.
    fn concat(parts: Vec<Encoded>) -> Encoded {
        let mut all = Encoded {
            symbols: Vec::new(),
            sections: Vec::new(),
        };

        for part in parts {
            let start = |sections: &[EncodedSection], id| {
                sections
                    .iter()
                    .find(|(have, ..)| *have == id)
                    .map_or(0, |(_, data, _)| data.len())
            };
            let bases: Vec<(gimli::SectionId, usize)> = part
                .sections
                .iter()
                .map(|(id, ..)| (*id, start(&all.sections, *id)))
                .collect();
            let base = |id| {
                bases
                    .iter()
                    .find(|(have, _)| *have == id)
                    .map_or(0, |&(_, at)| at)
            };
            let first_symbol = all.symbols.len();

            all.symbols.extend(part.symbols);

            for (id, data, relocs) in part.sections {
                let own = base(id);
                let moved = relocs.into_iter().map(|mut r| {
                    r.offset += own;

                    match &mut r.target {
                        RelocationTarget::Symbol(i) => *i += first_symbol,
                        RelocationTarget::Section(to) => r.addend += base(*to) as i64,
                    }

                    r
                });

                match all.sections.iter_mut().find(|(have, ..)| *have == id) {
                    Some((_, whole, all_relocs)) => {
                        whole.extend(data);
                        all_relocs.extend(moved);
                    }
                    None => all.sections.push((id, data, moved.collect())),
                }
            }
        }

        all
    }

    /// Write the sections into `object`. Returns the values to patch once it is laid out.
    fn install(
        self,
        object: &mut Object<'static>,
        layout: &jaic::layout::DataLayout,
    ) -> R<Vec<Patch>> {
        let macho = object.format() == BinaryFormat::MachO;
        let mut ids: HashMap<gimli::SectionId, SectionId> = HashMap::default();

        for (id, ..) in &self.sections {
            let segment = object.segment_name(object::write::StandardSegment::Debug);
            let name = section_name(*id, macho);
            let section =
                object.add_section(segment.to_vec(), name.into_bytes(), SectionKind::Debug);

            ids.insert(*id, section);
        }

        let mut patches = Vec::new();
        let mut pointed: HashMap<SectionId, Rc<SegmentAndSection>> = HashMap::default();
        let symbols = self.symbols;

        for (id, bytes, relocations) in &self.sections {
            let section = ids[id];
            let mut data = bytes.clone();
            let mut relocs = Vec::new();

            for r in relocations {
                match r.target {
                    RelocationTarget::Symbol(i) => {
                        let symbol = object.symbol(symbols[i]);
                        let SymbolSection::Section(target) = symbol.section else {
                            return Err(format!(
                                "debug information refers to `{}`, which is not defined here",
                                String::from_utf8_lossy(&symbol.name)
                            )
                            .into());
                        };
                        let addend = r.addend + symbol.value as i64;

                        if macho {
                            let pointed = pointed.entry(target).or_insert_with(|| {
                                let section = object.section(target);

                                Rc::new((
                                    section.segment().unwrap_or_default().as_bytes().to_vec(),
                                    section.name().unwrap_or_default().as_bytes().to_vec(),
                                ))
                            });

                            patches.push(Patch {
                                debug_section: macho_name(*id),
                                offset: r.offset,
                                target: Rc::clone(pointed),
                            });
                        }

                        relocs.push((r.offset, r.size, object.section_symbol(target), addend));
                    }
                    RelocationTarget::Section(to) => {
                        // Mach-O debug sections stay in the objects and are never linked
                        // together: an offset into another one is final as it is.
                        if macho {
                            layout.write_uint(
                                &mut data[r.offset..r.offset + r.size as usize],
                                r.addend as u64,
                            );
                        } else {
                            let Some(&to) = ids.get(&to) else {
                                return Err(format!(
                                    "debug information refers to an empty {}",
                                    to.name()
                                )
                                .into());
                            };

                            relocs.push((r.offset, r.size, object.section_symbol(to), r.addend));
                        }
                    }
                }
            }

            object.set_section_data(section, data, 1);

            for (offset, size, symbol, addend) in relocs {
                object
                    .add_relocation(
                        section,
                        ObjReloc {
                            offset: offset as u64,
                            symbol,
                            addend,
                            flags: RelocationFlags::Generic {
                                kind: RelocationKind::Absolute,
                                encoding: RelocationEncoding::Generic,
                                size: size * 8,
                            },
                        },
                    )
                    .map_err(|e| format!("could not write debug information: {e}"))?;
            }
        }

        Ok(patches)
    }
}

/// Add each section's address to the values that point into it, in the written Mach-O object
/// `bytes`. Relocations in debug sections are against sections, and on Mach-O the value in
/// place is the address the relocation resolves to in the object, as lldb and `dsymutil` read
/// it; the object writer stores only the offset.
pub(crate) fn patch_macho(
    bytes: &mut [u8],
    patches: &[Patch],
    layout: &jaic::layout::DataLayout,
) -> R<()> {
    use object::{Object as _, ObjectSection as _};

    if patches.is_empty() {
        return Ok(());
    }

    let file =
        object::File::parse(&*bytes).map_err(|e| format!("could not read the object: {e}"))?;
    let mut sections: HashMap<(Vec<u8>, Vec<u8>), (u64, u64)> = HashMap::default();

    for s in file.sections() {
        let segment = s
            .segment_name_bytes()
            .map_err(|e| e.to_string())?
            .unwrap_or_default()
            .to_vec();
        let name = s.name_bytes().map_err(|e| e.to_string())?.to_vec();
        let offset = s.file_range().map_or(0, |(offset, _)| offset);

        sections.insert((segment, name), (s.address(), offset));
    }

    drop(file);

    for p in patches {
        let Some(&(target, _)) = sections.get(&*p.target) else {
            return Err(format!("no section `{}`", String::from_utf8_lossy(&p.target.1)).into());
        };

        if target == 0 {
            continue;
        }

        let key = (b"__DWARF".to_vec(), p.debug_section.as_bytes().to_vec());
        let Some(&(_, base)) = sections.get(&key) else {
            return Err(format!("no section `{}`", p.debug_section).into());
        };
        let at = base as usize + p.offset;
        let value = layout.read_u64(&bytes[at..at + 8]);

        layout.write_u64(&mut bytes[at..at + 8], value + target);
    }

    Ok(())
}

fn section_name(id: gimli::SectionId, macho: bool) -> String {
    if macho {
        macho_name(id).to_string()
    } else {
        id.name().to_string()
    }
}

/// `__debug_info` for `.debug_info`.
fn macho_name(id: gimli::SectionId) -> &'static str {
    match id {
        gimli::SectionId::DebugAbbrev => "__debug_abbrev",
        gimli::SectionId::DebugInfo => "__debug_info",
        gimli::SectionId::DebugLine => "__debug_line",
        gimli::SectionId::DebugRanges => "__debug_ranges",
        gimli::SectionId::DebugStr => "__debug_str",
        gimli::SectionId::DebugLineStr => "__debug_line_str",
        gimli::SectionId::DebugLoc => "__debug_loc",
        gimli::SectionId::DebugRngLists => "__debug_rnglists",
        gimli::SectionId::DebugLocLists => "__debug_loclists",
        gimli::SectionId::DebugFrame => "__debug_frame",
        _ => "__debug_other",
    }
}

/// A debug section's bytes and the relocations they need.
#[derive(Clone)]
pub(crate) struct SectionWriter {
    pub(crate) data: EndianVec<RunTimeEndian>,
    pub(crate) relocs: Vec<Relocation>,
}

impl RelocateWriter for SectionWriter {
    type Writer = EndianVec<RunTimeEndian>;

    fn writer(&self) -> &Self::Writer {
        &self.data
    }

    fn writer_mut(&mut self) -> &mut Self::Writer {
        &mut self.data
    }

    fn relocate(&mut self, relocation: Relocation) {
        self.relocs.push(relocation);
    }
}

pub(crate) fn absolute_path(program: &Program, id: u32) -> PathBuf {
    let path = program
        .file_paths
        .get(id as usize)
        .map_or("<unknown>.jai", |p| p.as_str());
    std::path::absolute(path).unwrap_or_else(|_| Path::new(path).to_path_buf())
}

/// Line of the first statement of a function (blocks are not in source order).
pub(crate) fn first_line(func: &Func) -> Option<u32> {
    func.blocks
        .iter()
        .flat_map(|b| &b.insts)
        .filter_map(|i| match i {
            Inst::Loc {
                line, ..
            } if *line > 0 => Some(*line),
            _ => None,
        })
        .min()
}

#[cfg(test)]
mod tests {
    use gimli::SectionId::{DebugInfo, DebugStr};
    use object::write::Symbol;
    use object::{Architecture, Endianness, SymbolKind};

    use super::*;

    fn reloc(offset: usize, target: RelocationTarget, addend: i64) -> Relocation {
        Relocation {
            offset,
            size: 4,
            target,
            addend,
            eh_pe: None,
        }
    }

    /// Joining units moves each reference by where its own unit starts: the offsets into another
    /// section, and the index of the symbol it names.
    #[test]
    fn concatenated_units_keep_their_references() {
        let mut object = Object::new(BinaryFormat::Elf, Architecture::X86_64, Endianness::Little);
        let mut symbol = |name: &str| {
            object.add_symbol(Symbol {
                name: name.as_bytes().to_vec(),
                value: 0,
                size: 0,
                kind: SymbolKind::Text,
                scope: SymbolScope::Linkage,
                weak: false,
                section: SymbolSection::Undefined,
                flags: object::SymbolFlags::None,
            })
        };
        let (a, b) = (symbol("a"), symbol("b"));
        let unit = |symbol: SymbolId, string_offset: i64| Encoded {
            symbols: vec![symbol],
            sections: vec![
                (
                    DebugInfo,
                    vec![0; 16],
                    vec![
                        reloc(4, RelocationTarget::Section(DebugStr), string_offset),
                        reloc(8, RelocationTarget::Symbol(0), 2),
                    ],
                ),
                (DebugStr, vec![1; 10], Vec::new()),
            ],
        };
        let all = Encoded::concat(vec![unit(a, 3), unit(b, 5)]);
        let (_, info, relocs) = &all.sections[0];

        assert_eq!(info.len(), 32);
        assert_eq!(all.sections[1].1.len(), 20);
        assert_eq!(all.symbols, [a, b]);
        assert_eq!(
            relocs
                .iter()
                .map(|r| (r.offset, r.addend))
                .collect::<Vec<_>>(),
            [(4, 3), (8, 2), (20, 15), (24, 2)]
        );
        assert!(matches!(relocs[3].target, RelocationTarget::Symbol(1)));
    }
}
