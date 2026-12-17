//! DWARF for jaic's own code generators (Cranelift and TPDE): line tables,
//! procedures, lexical scopes, variables, globals and types, written with `gimli` as LLVM's `-O0`
//! debug information describes them (`docs/targets/debug-info.md`).
//!
//! A backend tags each instruction with an index into its function's [`SrcLoc`] table and
//! reports the code range of every tag, the function's size and the frame offset of each
//! variable it gives a home ([`FuncDebug`]). [`describe`] turns those into sections whose
//! relocations name the backend's own symbols; the backend writes them into its object.
use std::path::{Path, PathBuf};

use gimli::write::{
    Address, AttributeValue, DirectoryId, Dwarf, EndianVec, Expression, FileId, LineProgram,
    LineString, Range, RangeList, RelocateWriter, Relocation, RelocationTarget, Sections, Unit,
    UnitEntryId,
};
use gimli::{Encoding, Format, LineEncoding, RunTimeEndian, constants as dw};
use jaic::fxhash::HashMap;
use jaic::ir::{DebugTypeKind, Func, Inst, Program};

type R<T> = Result<T, String>;

/// A source position the lowering tags code with (`Inst::Loc`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SrcLoc {
    /// Index into `Program::file_paths`.
    pub file: u32,
    pub line: u32,
    pub col: u32,
    /// Index into `FuncDebug::scopes`.
    pub scope: u32,
}

/// What the debug information of one compiled function needs.
pub struct FuncDebug {
    /// Index into `Program::funcs`.
    pub index: usize,
    pub name: String,
    /// The line of the function's first statement ([`first_line`]), read when the function is
    /// compiled so that its body need not stay for the debug information.
    pub first_line: Option<u32>,
    pub locs: Vec<SrcLoc>,
    /// Code ranges `[start, end)` and the `locs` entry each is at, in address order.
    pub ranges: Vec<(u32, u32, u32)>,
    /// Per `FuncDebug::vars` entry: its frame-pointer offset and whether that holds its address
    /// rather than the variable.
    pub vars: Vec<Option<(i64, bool)>>,
    pub size: u32,
    /// Bytes from the stack pointer after the prologue up to the frame pointer.
    pub frame_size: u32,
}

/// A function or global's symbol, and whether it is visible outside its object
/// (`DW_AT_external`).
#[derive(Clone, Copy, Debug)]
pub struct Symbol<S> {
    pub symbol: S,
    pub external: bool,
}

/// Describe `funcs` (and the program's globals, at `globals[i]`) as DWARF sections whose
/// relocations name the symbols by their place in [`Encoded::symbols`]. `producer` is the
/// compile unit's `DW_AT_producer`.
///
/// Consecutive runs of functions of about equal weight are compile units of their own, described
/// and encoded in parallel and then joined; the last also describes the globals. Each unit
/// repeats the types its variables use, which is what lets them be built without sharing
/// anything. (A unit without functions has no code ranges, and lldb then finds no breakpoint
/// locations in any unit of the object.)
///
/// # Errors
/// When gimli cannot encode a section.
pub fn describe<S: Copy + Send + Sync>(
    program: &Program,
    arch: jaic::abi::Arch,
    producer: &str,
    funcs: &[(Symbol<S>, FuncDebug)],
    globals: &[Symbol<S>],
) -> R<Encoded<S>> {
    let name = CompileUnitName::of(program);
    let parts = split_by_weight(funcs, program.debug_globals.len() * GLOBAL_WEIGHT);
    let gate = Gate::new(MAX_ENCODING);
    let built = jaic::pool::units(
        parts.len(),
        |unit| {
            let _turn = gate.enter();
            let mut writer = Writer::new(program, &name, producer);

            for (place, f) in parts[unit] {
                writer.function(*place, f, arch);
            }

            if unit + 1 == parts.len() {
                for g in &program.debug_globals {
                    if let Some(&place) = globals.get(g.global.0 as usize) {
                        writer.global(place, g);
                    }
                }
            }

            writer.encode()
        },
        || {},
    );

    Ok(Encoded::concat(built.into_iter().collect::<R<Vec<_>>>()?))
}

/// Units built at the same moment. Each holds its share of the debug tree until it is encoded, so
/// all of them at once hold the whole tree; two keep the pool busy and make the rest wait.
const MAX_ENCODING: usize = 2;

/// Lets a few callers in at a time.
struct Gate {
    open: std::sync::Mutex<usize>,
    freed: std::sync::Condvar,
}

/// Held while a unit is built; gives its place back when dropped.
struct Turn<'a>(&'a Gate);

impl Gate {
    fn new(places: usize) -> Self {
        Gate {
            open: std::sync::Mutex::new(places),
            freed: std::sync::Condvar::new(),
        }
    }

    fn enter(&self) -> Turn<'_> {
        let lock = self
            .open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut open = self
            .freed
            .wait_while(lock, |open| *open == 0)
            .unwrap_or_else(std::sync::PoisonError::into_inner);

        *open -= 1;
        Turn(self)
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        *self
            .0
            .open
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) += 1;
        self.0.freed.notify_one();
    }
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

/// How much one global adds to the work of its unit, in the units of [`split_by_weight`].
const GLOBAL_WEIGHT: usize = 8;

/// `funcs` as consecutive runs, one per [`FUNCS_PER_UNIT`] functions up to [`MAX_UNITS`], each
/// with about the same share of the debug information (lines and variables) to write; the last
/// run is shorter by `tail`, the weight of what is written after it.
fn split_by_weight<S>(
    funcs: &[(Symbol<S>, FuncDebug)],
    tail: usize,
) -> Vec<&[(Symbol<S>, FuncDebug)]> {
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

struct Writer<'p, S> {
    program: &'p Program,
    dwarf: Dwarf,
    unit: gimli::write::UnitId,
    /// Symbols that `Address::Symbol` indexes.
    symbols: Vec<S>,
    files: HashMap<u32, FileId>,
    types: HashMap<u32, Option<UnitEntryId>>,
    cu_ranges: RangeList,
}

impl<'p, S> Writer<'p, S> {
    fn new(program: &'p Program, name: &CompileUnitName, producer: &str) -> Self {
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
            AttributeValue::String(producer.as_bytes().to_vec()),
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

    fn symbol(&mut self, symbol: S) -> usize {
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

    fn function(&mut self, place: Symbol<S>, f: &FuncDebug, arch: jaic::abi::Arch) {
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
        let first = f.first_line;
        let line = debug.map_or_else(|| first.unwrap_or(0), |d| d.line);
        let name = debug
            .map(|d| d.name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or(f.name.as_str())
            .as_bytes()
            .to_vec();
        let external = place.external;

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

    fn global(&mut self, place: Symbol<S>, g: &jaic::ir::DebugGlobal) {
        let Some(ty) = self.ty(g.ty) else {
            return;
        };
        let file = self.file(g.file);
        let external = place.external;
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

                // An `enum_flags` names its base `enum_flags <base>` (docs/targets/debugger-visualizers.md).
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
    fn encode(mut self) -> R<Encoded<S>> {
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
pub struct Encoded<S> {
    pub symbols: Vec<S>,
    pub sections: Vec<EncodedSection>,
}

/// A section's id, bytes and relocations.
pub type EncodedSection = (gimli::SectionId, Vec<u8>, Vec<Relocation>);

impl<S> Encoded<S> {
    /// The sections of `parts` one after another, so their units sit side by side in one
    /// `.debug_info`: every reference to another section or to a symbol moves by where its part
    /// begins.
    fn concat(parts: Vec<Encoded<S>>) -> Encoded<S> {
        let mut all = Encoded {
            symbols: Vec::with_capacity(parts.iter().map(|p| p.symbols.len()).sum()),
            sections: Vec::new(),
        };
        // What each section grows to, so the joined buffers are made once at their size and not
        // grown by doubling beside the parts they take from.
        let mut totals: Vec<(gimli::SectionId, usize, usize)> = Vec::new();

        for (id, data, relocs) in parts.iter().flat_map(|p| &p.sections) {
            match totals.iter_mut().find(|(have, ..)| have == id) {
                Some((_, bytes, count)) => {
                    *bytes += data.len();
                    *count += relocs.len();
                }
                None => totals.push((*id, data.len(), relocs.len())),
            }
        }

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

                if let Some((_, whole, all_relocs)) =
                    all.sections.iter_mut().find(|(have, ..)| *have == id)
                {
                    whole.extend(data);
                    all_relocs.extend(moved);
                } else {
                    let &(_, bytes, count) = totals
                        .iter()
                        .find(|(have, ..)| *have == id)
                        .expect("counted");
                    let mut whole = Vec::with_capacity(bytes);
                    let mut all_relocs = Vec::with_capacity(count);

                    whole.extend(data);
                    all_relocs.extend(moved);
                    all.sections.push((id, whole, all_relocs));
                }
            }
        }

        all
    }
}

/// A debug section's bytes and the relocations they need.
#[derive(Clone)]
pub struct SectionWriter {
    pub data: EndianVec<RunTimeEndian>,
    pub relocs: Vec<Relocation>,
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

pub fn absolute_path(program: &Program, id: u32) -> PathBuf {
    let path = program
        .file_paths
        .get(id as usize)
        .map_or("<unknown>.jai", |p| p.as_str());
    std::path::absolute(path).unwrap_or_else(|_| Path::new(path).to_path_buf())
}

/// Line of the first statement of a function (blocks are not in source order).
pub fn first_line(func: &Func) -> Option<u32> {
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

    use super::*;

    /// With eight units due and two places, never more than two are built at once.
    #[test]
    fn units_are_built_two_at_a_time() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};

        let (inside, most) = (AtomicUsize::new(0), AtomicUsize::new(0));
        let gate = Gate::new(MAX_ENCODING);

        std::thread::scope(|scope| {
            for _ in 0..8 {
                scope.spawn(|| {
                    let _turn = gate.enter();
                    let now = inside.fetch_add(1, SeqCst) + 1;

                    most.fetch_max(now, SeqCst);
                    std::thread::sleep(std::time::Duration::from_millis(5));
                    inside.fetch_sub(1, SeqCst);
                });
            }
        });

        assert_eq!(inside.load(SeqCst), 0);
        assert!((1..=MAX_ENCODING).contains(&most.load(SeqCst)));
    }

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
        let (a, b) = (7_u32, 9_u32);
        let unit = |symbol: u32, string_offset: i64| Encoded {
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

    /// Joined sections are allocated at the size of their parts, not grown by doubling, which
    /// left up to as much again unused beside the parts it was copied from.
    #[test]
    fn joined_sections_hold_no_spare_room() {
        let unit = |bytes: usize, relocations: usize| Encoded {
            symbols: vec![0_u32],
            sections: vec![(
                DebugInfo,
                vec![0; bytes],
                (0..relocations)
                    .map(|i| reloc(i, RelocationTarget::Section(DebugInfo), 0))
                    .collect(),
            )],
        };
        let all = Encoded::concat(vec![unit(1000, 30), unit(3000, 50), unit(70, 3)]);
        let (_, data, relocs) = &all.sections[0];

        assert_eq!((data.len(), relocs.len()), (4070, 83));
        assert_eq!((data.capacity(), relocs.capacity()), (4070, 83));
        assert_eq!(all.symbols.capacity(), 3);
    }
}
