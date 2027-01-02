//! DWARF for jaic's own code generator (`direct`): line tables,
//! procedures, lexical scopes, variables, globals and types, as LLVM's `-O0` debug information
//! describes them (`docs/targets/debug-info.md`), written by an encoder of our own
//! (DWARF 4: `.debug_info`, `.debug_abbrev`, `.debug_line`, `.debug_ranges`).
//!
//! A backend tags each instruction with an index into its function's [`SrcLoc`] table and
//! reports the code range of every tag, the function's size and the frame offset of each
//! variable it gives a home ([`FuncDebug`]). [`describe`] turns those into sections whose
//! relocations name the backend's own symbols; the backend writes them into its object.
use std::path::{Path, PathBuf};

use jaic::fxhash::HashMap;
use jaic::ir::{DebugTypeKind, Func, Inst, Program};

mod consts;
mod die;
mod line;

#[allow(
    clippy::wildcard_imports,
    reason = "the names are the DWARF specification's"
)]
use consts::*;
use die::{DieId, Tree, Val, sleb, uleb};
use line::{Lines, Row};


/// A debug section, by the part of the DWARF 4 specification that defines it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SectionId {
    /// `.debug_abbrev`.
    DebugAbbrev,
    /// `.debug_info`.
    DebugInfo,
    /// `.debug_line`.
    DebugLine,
    /// `.debug_ranges`.
    DebugRanges,
}

impl SectionId {
    /// The name of the section in an ELF object, with its dot.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            SectionId::DebugAbbrev => ".debug_abbrev",
            SectionId::DebugInfo => ".debug_info",
            SectionId::DebugLine => ".debug_line",
            SectionId::DebugRanges => ".debug_ranges",
        }
    }
}

/// What a relocation points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelocationTarget {
    /// A symbol of the backend, by its place in [`Encoded::symbols`].
    Symbol(usize),
    /// The start of another debug section.
    Section(SectionId),
}

/// A field of a section that holds the address of its target plus `addend`: the bytes in place
/// are zero.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Relocation {
    /// Where the field is in its section.
    pub offset: usize,
    /// Its size in bytes.
    pub size: u8,
    /// What it points at.
    pub target: RelocationTarget,
    /// Added to the target's address.
    pub addend: i64,
}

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
    /// The line of the code at the function's entry: its first statement's ([`first_line`]), or
    /// its declaration's. Read when the function is compiled, so that its body need not stay
    /// for the debug information.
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
    /// wasm: the local holding the frame's base, which variables are offsets from (the frame
    /// base is `DW_OP_WASM_location` of it). Other targets use their frame register.
    pub frame_local: Option<u32>,
}

/// A function or global's symbol, and whether it is visible outside its object
/// (`DW_AT_external`).
#[derive(Clone, Copy, Debug)]
pub struct Symbol<S> {
    pub symbol: S,
    pub external: bool,
}

/// Describe `funcs` (and the program's globals, at `globals[i]`; `None` for one that has no symbol and is left out) as DWARF sections whose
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
    globals: &[Option<Symbol<S>>],
) -> R<Encoded<S>> {
    describe_sized(program, arch, 8, producer, funcs, globals)
}

/// [`describe`] with addresses of `address_size` bytes: 4 for wasm32, 8 for every other target.
///
/// # Errors
/// When gimli cannot encode a section.
pub fn describe_sized<S: Copy + Send + Sync>(
    program: &Program,
    arch: jaic::abi::Arch,
    address_size: u8,
    producer: &str,
    funcs: &[(Symbol<S>, FuncDebug)],
    globals: &[Option<Symbol<S>>],
) -> R<Encoded<S>> {
    let name = CompileUnitName::of(program);
    let parts = split_by_weight(funcs, program.debug_globals.len() * GLOBAL_WEIGHT);
    let gate = Gate::new(MAX_ENCODING);
    let built = jaic::pool::units(
        parts.len(),
        |unit| {
            let _turn = gate.enter();
            let mut writer = Writer::new(program, &name, producer, address_size);

            for (place, f) in parts[unit] {
                writer.function(*place, f, arch);
            }

            if unit + 1 == parts.len() {
                for g in &program.debug_globals {
                    if let Some(&Some(place)) = globals.get(g.global.0 as usize) {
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
/// all of them at once hold the whole tree; four keep the pool busy and make the rest wait. With
/// two, `examples/editor` spent 28 ms in this step and with four 20 ms (8 threads), its peak
/// memory the same within 1% and that of `Jails` 2.4% higher (143.7 MB to 147.2 MB).
const MAX_ENCODING: usize = 4;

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
fn frame_register(arch: jaic::abi::Arch) -> u8 {
    match arch {
        // `rbp`.
        jaic::abi::Arch::X86_64 | jaic::abi::Arch::Win64 => 6,
        // `x29`.
        _ => 29,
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

/// The file and folder every compile unit is named by: those of `main`.
struct CompileUnitName {
    file: String,
    dir: String,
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
            dir: path
                .parent()
                .map_or_else(|| "/".to_string(), |d| d.to_string_lossy().into_owned()),
            file: path.to_string_lossy().into_owned(),
        }
    }
}

struct Writer<'a, S> {
    program: &'a Program,
    address_size: u8,
    tree: Tree<'a>,
    lines: Lines,
    /// Symbols that addresses name by their place.
    symbols: Vec<S>,
    /// The number of each source file in the line table.
    files: HashMap<u32, u32>,
    types: HashMap<u32, Option<DieId>>,
    /// The code ranges of the unit: its functions, as (symbol, length).
    cu_ranges: Vec<(u32, u32)>,
    /// `.debug_ranges` so far, and the lists in it by their ranges.
    ranges: Vec<u8>,
    range_relocs: Vec<Relocation>,
    range_lists: HashMap<Vec<(u32, i64, u32)>, u32>,
}

impl<'a, S> Writer<'a, S> {
    fn new(
        program: &'a Program,
        name: &'a CompileUnitName,
        producer: &'a str,
        address_size: u8,
    ) -> Self {
        let mut tree = Tree::new(DW_TAG_COMPILE_UNIT);
        let root = tree.root();

        tree.set(root, DW_AT_PRODUCER, Val::Str(producer));
        tree.set(root, DW_AT_LANGUAGE, Val::Udata(DW_LANG_C99));
        tree.set(root, DW_AT_NAME, Val::Str(&name.file));
        tree.set(root, DW_AT_COMP_DIR, Val::Str(&name.dir));

        Writer {
            program,
            address_size,
            tree,
            lines: Lines::new(&name.dir, &name.file, address_size),
            symbols: Vec::new(),
            files: HashMap::default(),
            types: HashMap::default(),
            cu_ranges: Vec::new(),
            ranges: Vec::new(),
            range_relocs: Vec::new(),
            range_lists: HashMap::default(),
        }
    }

    fn symbol(&mut self, symbol: S) -> u32 {
        self.symbols.push(symbol);
        (self.symbols.len() - 1) as u32
    }

    /// The line table number of source file `id`.
    fn file(&mut self, id: u32) -> u32 {
        if let Some(&f) = self.files.get(&id) {
            return f;
        }

        let path = absolute_path(self.program, id);
        let name = path.file_name().map_or_else(
            || "<unknown>.jai".to_string(),
            |n| n.to_string_lossy().into_owned(),
        );
        let dir = path
            .parent()
            .map(|d| d.to_string_lossy().into_owned())
            .filter(|d| !d.is_empty());
        let dir = match dir {
            Some(d) => self.lines.add_directory(&d),
            None => 0,
        };
        let f = self.lines.add_file(&name, dir);

        self.files.insert(id, f);
        f
    }

    fn function(&mut self, place: Symbol<S>, f: &'a FuncDebug, arch: jaic::abi::Arch) {
        let Some(func) = self.program.funcs[f.index].as_ref() else {
            return;
        };
        let debug = func.debug.as_deref();
        let symbol = self.symbol(place.symbol);
        let file = self.file(func.source_file);
        let first = f.first_line;
        let line = debug.map_or_else(|| first.unwrap_or(0), |d| d.line);
        let name = debug
            .map(|d| d.name.as_str())
            .filter(|n| !n.is_empty())
            .unwrap_or(f.name.as_str());

        self.cu_ranges.push((symbol, f.size));
        self.lines(f, symbol, file, first.unwrap_or(line));
        let root = self.tree.root();
        let sp = self.tree.add(root, DW_TAG_SUBPROGRAM);
        let frame_base = self.tree.expr(|e| match (arch, f.frame_local) {
            // The local's value is the frame base, as LLVM's wasm output says it.
            (jaic::abi::Arch::Wasm, Some(local)) => {
                e.push(DW_OP_WASM_LOCATION);
                e.push(0);
                uleb(e, u64::from(local));
                e.push(DW_OP_STACK_VALUE);
            }
            _ => op_reg(e, frame_register(arch)),
        });

        self.tree.set(sp, DW_AT_NAME, Val::Str(name));
        self.tree
            .set(sp, DW_AT_DECL_FILE, Val::Udata(u64::from(file)));
        self.tree
            .set(sp, DW_AT_DECL_LINE, Val::Udata(u64::from(line)));
        self.tree.set(sp, DW_AT_LOW_PC, Val::Addr(symbol, 0));
        self.tree
            .set(sp, DW_AT_HIGH_PC, Val::Udata(u64::from(f.size)));
        self.tree.set(sp, DW_AT_FRAME_BASE, frame_base);
        // Without it a debugger calls the procedure as C calls one with no prototype, and passes
        // a `float32` as a double.
        self.tree.set(sp, DW_AT_PROTOTYPED, Val::Flag);

        if place.external {
            self.tree.set(sp, DW_AT_EXTERNAL, Val::Flag);
        }

        let Some(debug) = debug else {
            return;
        };

        if let Some(result) = debug.result.and_then(|key| self.ty(key)) {
            self.tree.set(sp, DW_AT_TYPE, Val::Ref(result));
        }

        let scopes = self.scopes(debug, f, sp, symbol);

        for (var, home) in debug.vars.iter().zip(&f.vars) {
            let declared_in = self.file(var.file);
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
                DW_TAG_FORMAL_PARAMETER
            } else {
                DW_TAG_VARIABLE
            };
            let location = self.tree.expr(|e| {
                e.push(DW_OP_FBREG);
                sleb(e, offset);

                if deref {
                    e.push(DW_OP_DEREF);
                }
            });
            let v = self.tree.add(parent, tag);

            self.tree.set(v, DW_AT_NAME, Val::Str(&var.name));
            self.tree
                .set(v, DW_AT_DECL_FILE, Val::Udata(u64::from(declared_in)));
            self.tree
                .set(v, DW_AT_DECL_LINE, Val::Udata(u64::from(var.line)));
            self.tree.set(v, DW_AT_TYPE, Val::Ref(ty));
            self.tree.set(v, DW_AT_LOCATION, location);
        }
    }

    /// The function's line table sequence. Its prologue is at the line `first`
    /// (`FuncDebug::first_line`); code tagged with no position (stack-trace bookkeeping before the first statement) is
    /// line 0, which debuggers step over.
    fn lines(&mut self, f: &FuncDebug, symbol: u32, file: u32, first: u32) {
        let mut files = Vec::with_capacity(f.locs.len());

        for loc in &f.locs {
            files.push(self.file(loc.file));
        }

        let lines = &mut self.lines;

        lines.begin_sequence(symbol, 0);
        let mut row = Row {
            offset: 0,
            file,
            line: u64::from(first),
            column: 0,
            prologue_end: false,
        };

        lines.row(row);
        let mut end = 0;
        let mut prologue = true;
        let mut last = None;

        for &(from, to, loc) in &f.ranges {
            let Some(at) = f.locs.get(loc as usize) else {
                continue;
            };

            if from > end && end > 0 && last.is_some() {
                row.offset = u64::from(end);
                row.line = 0;
                row.column = 0;
                row.prologue_end = false;
                lines.row(row);
                last = None;
            }

            if last != Some((at.file, at.line, at.col)) {
                row.offset = u64::from(from);
                row.file = files[loc as usize];
                row.line = u64::from(at.line);
                row.column = u64::from(at.col);
                row.prologue_end = std::mem::take(&mut prologue);
                lines.row(row);
                row.prologue_end = false;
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
        sp: DieId,
        symbol: u32,
    ) -> Vec<Option<DieId>> {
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

        let mut entries: Vec<Option<DieId>> = vec![None; n];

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
        entries: &mut [Option<DieId>],
        s: usize,
        symbol: u32,
    ) -> Option<DieId> {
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
        let block = self.tree.add(parent, DW_TAG_LEXICAL_BLOCK);

        if let [(from, to)] = code[s][..] {
            self.tree
                .set(block, DW_AT_LOW_PC, Val::Addr(symbol, i64::from(from)));
            self.tree
                .set(block, DW_AT_HIGH_PC, Val::Udata(u64::from(to - from)));
        } else {
            let offset = self.range_list(
                code[s]
                    .iter()
                    .map(|&(from, to)| (symbol, i64::from(from), to - from)),
            );

            self.tree.set(
                block,
                DW_AT_RANGES,
                Val::Section(SectionId::DebugRanges, offset),
            );
        }

        entries[s] = Some(block);
        Some(block)
    }

    /// The offset in `.debug_ranges` of a list of (symbol, start, length) ranges, written there
    /// unless an equal list is.
    fn range_list(&mut self, list: impl Iterator<Item = (u32, i64, u32)>) -> u32 {
        let list: Vec<(u32, i64, u32)> = list.collect();

        if let Some(&offset) = self.range_lists.get(&list) {
            return offset;
        }

        let offset = self.ranges.len() as u32;
        let size = usize::from(self.address_size);

        for &(symbol, start, length) in &list {
            for end in [0, i64::from(length)] {
                self.range_relocs.push(Relocation {
                    offset: self.ranges.len(),
                    size: self.address_size,
                    target: RelocationTarget::Symbol(symbol as usize),
                    addend: start + end,
                });
                self.ranges.extend(std::iter::repeat_n(0, size));
            }
        }

        self.ranges.extend(std::iter::repeat_n(0, 2 * size));
        self.range_lists.insert(list, offset);
        offset
    }

    fn global(&mut self, place: Symbol<S>, g: &'a jaic::ir::DebugGlobal) {
        let Some(ty) = self.ty(g.ty) else {
            return;
        };
        let file = self.file(g.file);
        let symbol = self.symbol(place.symbol);
        let root = self.tree.root();
        let v = self.tree.add(root, DW_TAG_VARIABLE);

        self.tree.set(v, DW_AT_NAME, Val::Str(&g.name));
        self.tree.set(v, DW_AT_TYPE, Val::Ref(ty));
        self.tree
            .set(v, DW_AT_DECL_FILE, Val::Udata(u64::from(file)));
        self.tree
            .set(v, DW_AT_DECL_LINE, Val::Udata(u64::from(g.line)));

        if place.external {
            self.tree.set(v, DW_AT_EXTERNAL, Val::Flag);
        }

        self.tree.set(v, DW_AT_LOCATION, Val::ExprAddr(symbol, 0));
    }

    fn add(&mut self, tag: Tag, name: &'a str) -> DieId {
        let root = self.tree.root();

        self.add_in(root, tag, name)
    }

    /// An entry tagged `tag` and named `name` (unnamed when empty) inside `parent`.
    fn add_in(&mut self, parent: DieId, tag: Tag, name: &'a str) -> DieId {
        let id = self.tree.add(parent, tag);

        if !name.is_empty() {
            self.tree.set(id, DW_AT_NAME, Val::Str(name));
        }

        id
    }

    fn base(&mut self, name: &'a str, size: u64, encoding: u64) -> DieId {
        let id = self.add(DW_TAG_BASE_TYPE, name);

        self.tree.set(id, DW_AT_ENCODING, Val::Udata(encoding));
        self.tree.set(id, DW_AT_BYTE_SIZE, Val::Udata(size));
        id
    }

    /// A base type that debuggers show by its Jai name. LLDB names DWARF base types after the C
    /// type of the same encoding and size (`s64` would print as `long`), but keeps typedef names.
    fn named_base(&mut self, name: &'a str, size: u64, encoding: u64) -> DieId {
        let base = self.base(name, size, encoding);
        let id = self.add(DW_TAG_TYPEDEF, name);

        self.tree.set(id, DW_AT_TYPE, Val::Ref(base));
        id
    }

    /// The type entry for a `Program::debug_types` key (`None`: no storage, as `void`).
    fn ty(&mut self, key: u32) -> Option<DieId> {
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
            DebugTypeKind::Bool => Some(self.base(&t.name, size, DW_ATE_BOOLEAN)),
            DebugTypeKind::Int {
                signed,
            } => {
                let encoding = if *signed {
                    DW_ATE_SIGNED
                } else {
                    DW_ATE_UNSIGNED
                };
                Some(self.named_base(&t.name, size, encoding))
            }
            DebugTypeKind::Char => Some(self.base(&t.name, 1, DW_ATE_UNSIGNED_CHAR)),
            DebugTypeKind::Float => Some(self.named_base(&t.name, size, DW_ATE_FLOAT)),
            DebugTypeKind::Pointer(p) => {
                // Insert first: a pointer may lead back to a type that contains it.
                let id = self.add(DW_TAG_POINTER_TYPE, "");

                self.types.insert(key, Some(id));
                self.tree.set(id, DW_AT_BYTE_SIZE, Val::Udata(8));

                if let Some(pointee) = self.ty(*p) {
                    self.tree.set(id, DW_AT_TYPE, Val::Ref(pointee));
                }

                Some(id)
            }
            DebugTypeKind::Typedef(base) => {
                let id = self.add(DW_TAG_TYPEDEF, &t.name);

                self.types.insert(key, Some(id));

                if let Some(base) = self.ty(*base) {
                    self.tree.set(id, DW_AT_TYPE, Val::Ref(base));
                }

                Some(id)
            }
            DebugTypeKind::Array {
                elem,
                count,
            } => self.ty(*elem).map(|e| {
                let id = self.add(DW_TAG_ARRAY_TYPE, "");

                self.tree.set(id, DW_AT_TYPE, Val::Ref(e));
                let range = self.tree.add(id, DW_TAG_SUBRANGE_TYPE);

                self.tree.set(range, DW_AT_COUNT, Val::Udata(*count));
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
                    let id = self.tree.add(self.tree.root(), DW_TAG_TYPEDEF);
                    let name = self.tree.pooled(name);

                    self.tree.set(id, DW_AT_NAME, name);
                    self.tree.set(id, DW_AT_TYPE, Val::Ref(inner));
                    base = Some(id);
                }

                let id = self.add(DW_TAG_ENUMERATION_TYPE, &t.name);

                self.tree.set(id, DW_AT_BYTE_SIZE, Val::Udata(size));

                if let Some(base) = base {
                    self.tree.set(id, DW_AT_TYPE, Val::Ref(base));
                }

                for (name, value) in members {
                    let m = self.tree.add(id, DW_TAG_ENUMERATOR);
                    let value = if unsigned {
                        Val::Udata(*value as u64)
                    } else {
                        Val::Sdata(*value)
                    };

                    self.tree.set(m, DW_AT_NAME, Val::Str(name));
                    self.tree.set(m, DW_AT_CONST_VALUE, value);
                }

                Some(id)
            }
            DebugTypeKind::Struct {
                fields,
                union,
                ..
            } => {
                let tag = if *union {
                    DW_TAG_UNION_TYPE
                } else {
                    DW_TAG_STRUCTURE_TYPE
                };
                // A nested struct is a child of its owner's entry, so debuggers name it
                // `Owner::Name`. Describing the owner can reach this struct through the owner's
                // fields; then it is done.
                let parent = match t.scope.and_then(|owner| self.ty(owner)) {
                    Some(owner) => owner,
                    None => self.tree.root(),
                };

                if let Some(&done) = self.types.get(&key) {
                    return done;
                }

                let id = self.add_in(parent, tag, &t.name);

                // Insert first so that fields pointing back to the struct resolve.
                self.types.insert(key, Some(id));
                self.tree.set(id, DW_AT_BYTE_SIZE, Val::Udata(size));

                for field in fields {
                    let Some(fty) = self.ty(field.ty) else {
                        continue;
                    };
                    let m = self.tree.add(id, DW_TAG_MEMBER);

                    self.tree.set(m, DW_AT_NAME, Val::Str(&field.name));
                    self.tree.set(m, DW_AT_TYPE, Val::Ref(fty));
                    self.tree
                        .set(m, DW_AT_DATA_MEMBER_LOCATION, Val::Udata(field.offset));
                }

                Some(id)
            }
        };

        self.types.insert(key, id);
        id
    }

    /// Close the unit and encode it as sections.
    fn encode(mut self) -> R<Encoded<S>> {
        let list: Vec<(u32, i64, u32)> =
            self.cu_ranges.iter().map(|&(s, len)| (s, 0, len)).collect();
        let offset = self.range_list(list.into_iter());
        let root = self.tree.root();

        self.tree.set(root, DW_AT_LOW_PC, Val::Zero);
        self.tree.set(
            root,
            DW_AT_RANGES,
            Val::Section(SectionId::DebugRanges, offset),
        );
        let unit = self.tree.encode(self.address_size, 0);
        let (line, line_relocs) = self.lines.finish();
        let mut sections = vec![
            (SectionId::DebugAbbrev, unit.abbrev, Vec::new()),
            (SectionId::DebugLine, line, line_relocs),
            (SectionId::DebugRanges, self.ranges, self.range_relocs),
            (SectionId::DebugInfo, unit.info, unit.info_relocs),
        ];

        sections.retain(|(_, data, _)| !data.is_empty());
        Ok(Encoded {
            symbols: self.symbols,
            sections,
        })
    }
}

/// The DWARF register number of `reg` as the `DW_OP_reg` operator.
fn op_reg(out: &mut Vec<u8>, reg: u8) {
    if reg < 32 {
        out.push(DW_OP_REG0 + reg);
    } else {
        out.push(DW_OP_REGX);
        uleb(out, u64::from(reg));
    }
}

/// Debug sections as the encoder wrote them: each with the relocations its bytes need, which refer to
/// other sections and to `symbols` by position.
pub struct Encoded<S> {
    pub symbols: Vec<S>,
    pub sections: Vec<EncodedSection>,
}

/// A section's id, bytes and relocations.
pub type EncodedSection = (SectionId, Vec<u8>, Vec<Relocation>);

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
        let mut totals: Vec<(SectionId, usize, usize)> = Vec::new();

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
            let bases: Vec<(SectionId, usize)> = part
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
    use SectionId::{DebugInfo, DebugRanges as DebugStr};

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
