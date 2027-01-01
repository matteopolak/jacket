//! The object's symbols: one per function, global, foreign symbol and helper, declared before any
//! code is made so lowering only looks ids up.
use std::hash::{Hash, Hasher};

use jaic::fxhash::FxHasher;
use jaic::ir::{ForeignId, FuncId, GlobalId, Linkage, Program};
use jaic::target::{Target, TargetAbi};
use jaic_object::{Binding, ObjectSink, SymId, SymKind, text::asm_name};

/// How a symbol is reached from code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SymAccess {
    Direct,
    Got,
    /// Through `__imp_name` (Windows DLL imports).
    DllImport,
}

/// A routine the backend calls that is not in the program: C library entry points and the
/// support routines of `jaic`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Helper {
    Memcpy,
    Memmove,
    Memset,
    Memcmp,
    Abort,
    /// `write(fd, buffer, count)`.
    Write,
    Sin,
    SinF,
    Cos,
    CosF,
    Floor,
    FloorF,
    Ceil,
    CeilF,
    Round,
    RoundF,
    Trunc,
    TruncF,
    Nearbyint,
    NearbyintF,
    Fma,
    FmaF,
    /// The 128-bit routines of the C compiler's runtime library.
    Divti3,
    Udivti3,
    Modti3,
    Umodti3,
    Fixdfti,
    Fixunsdfti,
    Floattidf,
    Floatuntidf,
    Floattisf,
    Floatuntisf,
}

impl Helper {
    /// Every helper, in declaration order.
    pub const ALL: [Helper; 32] = [
        Helper::Memcpy,
        Helper::Memmove,
        Helper::Memset,
        Helper::Memcmp,
        Helper::Abort,
        Helper::Write,
        Helper::Sin,
        Helper::SinF,
        Helper::Cos,
        Helper::CosF,
        Helper::Floor,
        Helper::FloorF,
        Helper::Ceil,
        Helper::CeilF,
        Helper::Round,
        Helper::RoundF,
        Helper::Trunc,
        Helper::TruncF,
        Helper::Nearbyint,
        Helper::NearbyintF,
        Helper::Fma,
        Helper::FmaF,
        Helper::Divti3,
        Helper::Udivti3,
        Helper::Modti3,
        Helper::Umodti3,
        Helper::Fixdfti,
        Helper::Fixunsdfti,
        Helper::Floattidf,
        Helper::Floatuntidf,
        Helper::Floattisf,
        Helper::Floatuntisf,
    ];

    /// The symbol the helper is.
    pub fn name(self) -> &'static str {
        match self {
            Helper::Memcpy => "memcpy",
            Helper::Memmove => "memmove",
            Helper::Memset => "memset",
            Helper::Memcmp => "memcmp",
            Helper::Abort => "abort",
            Helper::Write => "write",
            Helper::Sin => "sin",
            Helper::SinF => "sinf",
            Helper::Cos => "cos",
            Helper::CosF => "cosf",
            Helper::Floor => "floor",
            Helper::FloorF => "floorf",
            Helper::Ceil => "ceil",
            Helper::CeilF => "ceilf",
            Helper::Round => "round",
            Helper::RoundF => "roundf",
            Helper::Trunc => "trunc",
            Helper::TruncF => "truncf",
            Helper::Nearbyint => "nearbyint",
            Helper::NearbyintF => "nearbyintf",
            Helper::Fma => "fma",
            Helper::FmaF => "fmaf",
            Helper::Divti3 => "__divti3",
            Helper::Udivti3 => "__udivti3",
            Helper::Modti3 => "__modti3",
            Helper::Umodti3 => "__umodti3",
            Helper::Fixdfti => "__fixdfti",
            Helper::Fixunsdfti => "__fixunsdfti",
            Helper::Floattidf => "__floattidf",
            Helper::Floatuntidf => "__floatuntidf",
            Helper::Floattisf => "__floattisf",
            Helper::Floatuntisf => "__floatuntisf",
        }
    }
}

/// What a symbol stands for, numbered as this compile numbers it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Entity<'a> {
    /// A function or global with no exported name, by id.
    Func(u32),
    Global(u32),
    /// The name of a source file, by id.
    File(u32),
    /// `jaic_fiber_prepare` (`true`) or `jaic_fiber_switch`.
    Fiber(bool),
    /// An export, a foreign symbol or a helper.
    Named(&'a str),
}

/// The linker names of the program's functions and globals, taken before the bodies and the
/// globals are released.
pub struct NameTable {
    pub funcs: NameList,
    pub globals: NameList,
    /// The number of the function behind each name of `funcs`.
    func_order: Vec<usize>,
    /// The number of the global behind each name of `globals` (`Program::output_globals`).
    global_order: Vec<usize>,
    /// The symbols of the source file names failed checks report.
    pub files: NameList,
    /// A number of the file behind each name of `files`, by path (`Program::files_by_path`).
    file_order: Vec<u32>,
    /// The place in `files` of the name of each file number.
    file_places: Vec<u32>,
}

/// Names in one string: no allocation per name.
#[derive(Default)]
pub struct NameList {
    text: String,
    ends: Vec<u32>,
}

impl NameList {
    pub fn len(&self) -> usize {
        self.ends.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ends.is_empty()
    }

    /// Ends the name written into `text` since the last one.
    fn end(&mut self) {
        self.ends.push(self.text.len() as u32);
    }
}

impl std::ops::Index<usize> for NameList {
    type Output = str;

    fn index(&self, i: usize) -> &str {
        let start = if i == 0 {
            0
        } else {
            self.ends[i - 1] as usize
        };

        &self.text[start..self.ends[i] as usize]
    }
}

/// Names a pool task spells at once.
const NAMES_PER_TASK: usize = 4096;

impl NameList {
    /// The list of `count` names, name `i` written by `spell(i, text)`, spelled in runs on the
    /// pool.
    fn spelled(count: usize, spell: impl Fn(usize, &mut String) + Sync) -> NameList {
        let runs = jaic::pool::units(
            count.div_ceil(NAMES_PER_TASK),
            |r| {
                let mut run = NameList::default();

                for i in r * NAMES_PER_TASK..((r + 1) * NAMES_PER_TASK).min(count) {
                    spell(i, &mut run.text);
                    run.end();
                }

                run
            },
            || {},
        );
        let mut list = NameList {
            text: String::with_capacity(runs.iter().map(|r| r.text.len()).sum()),
            ends: Vec::with_capacity(count),
        };

        for run in runs {
            let base = list.text.len() as u32;

            list.text.push_str(&run.text);
            list.ends.extend(run.ends.iter().map(|e| base + e));
        }

        list
    }
}

/// `value` in lower-case hex, padded with zeros to `width` digits.
fn push_hex(out: &mut String, value: u64, width: usize) {
    let digits = (16 - value.leading_zeros() as usize / 4).max(1).max(width);

    for k in (0..digits).rev() {
        let d = (value >> (4 * k) & 15) as u8;

        out.push(char::from(if d < 10 {
            b'0' + d
        } else {
            b'a' + d - 10
        }));
    }
}

impl NameTable {
    /// The names `program` gives its functions and globals: `Program::func_symbol` and
    /// `Program::global_symbol`, spelled here without a string each.
    ///
    /// ```
    /// use jaic::ir::Program;
    /// use jaic_direct::symbols::NameTable;
    ///
    /// let mut program = Program::default();
    /// program.reserve_func("f".into(), 0x2a);
    /// let names = NameTable::of(&program);
    /// assert_eq!(&names.funcs[0], program.func_symbol(0));
    /// ```
    pub fn of(program: &Program) -> NameTable {
        // Spelled on the pool in runs of names; the runs are joined in order.
        // Both kinds in the order of their keys: a build that took code from a cache numbers
        // them differently.
        let mut func_order: Vec<usize> = (0..program.funcs.len()).collect();

        func_order.sort_unstable_by_key(|&i| (program.func_keys[i], i));
        let funcs = NameList::spelled(func_order.len(), |n, text| {
            let i = func_order[n];

            text.push_str(program.funcs[i].as_ref().map_or("", |f| f.name.as_str()));
            text.push('.');
            push_hex(text, program.func_keys[i], 0);
        });
        let global_order = program.output_globals();
        let globals = NameList::spelled(global_order.len(), |n, text| {
            let i = global_order[n];

            text.push_str(&program.globals[i].name);
            text.push('.');
            push_hex(text, program.global_keys[i], 16);
        });

        let mut files = NameList::default();
        let mut file_order: Vec<u32> = Vec::new();
        let mut file_places = Vec::new();

        if program.check_failed.is_some() {
            file_places.resize(program.file_paths.len(), 0);

            for file in program.files_by_path(0..program.file_paths.len() as u32) {
                let path = &program.file_paths[file as usize];

                // A file that is loaded more than once has a number for each, and one name.
                if file_order
                    .last()
                    .is_none_or(|&last| program.file_paths[last as usize] != *path)
                {
                    let mut hash = FxHasher::default();

                    path.hash(&mut hash);
                    files.text.push_str("__jaic_file_");
                    push_hex(&mut files.text, hash.finish(), 16);
                    files.end();
                    file_order.push(file);
                }

                file_places[file as usize] = file_order.len() as u32 - 1;
            }
        }

        NameTable {
            funcs,
            globals,
            func_order,
            global_order,
            files,
            file_order,
            file_places,
        }
    }
}

/// Every symbol of the object, by the id of the program entity it is.
pub struct Symbols<'n> {
    funcs: Vec<SymId>,
    globals: Vec<SymId>,
    foreigns: Vec<Option<(SymId, SymAccess)>>,
    refptrs: Vec<(SymId, SymId)>,
    helpers: Vec<SymId>,
    /// The exports code reaches through the GOT, ascending.
    preemptible: Vec<SymId>,
    /// The first symbol of the file names and their count.
    files: (u32, u32),
    /// Which file names a failed check's report has asked for: only those are written
    /// ([`Symbols::used_files`]).
    files_used: Vec<std::sync::atomic::AtomicBool>,
    /// The fiber routines (switch, then prepare), when the program switches fibers.
    fibers: Option<SymId>,
    /// Symbols declared by name: (id, source-level name), ascending by id.
    named: Vec<(SymId, String)>,
    local_funcs: (u32, u32),
    local_globals: (u32, u32),
    names: &'n NameTable,
    spec: jaic_object::ObjectSpec,
}

impl<'n> Symbols<'n> {
    /// Declares every symbol in `sink`.
    pub fn declare<'a>(
        sink: &mut dyn ObjectSink<'a>,
        program: &Program,
        names: &'a NameTable,
        target: Target,
    ) -> Symbols<'a>
    where
        'n: 'a,
    {
        let mut named = Vec::new();
        // One symbol per name: a helper (`memmove`) the program also declares as a foreign or
        // defines as an export is the same symbol, as an assembler would make it.
        let mut by_name = std::collections::BTreeMap::new();
        let mut declare = |sink: &mut dyn ObjectSink<'a>, name: &str, kind| {
            *by_name.entry(name.to_string()).or_insert_with(|| {
                let id = sink.symbol(name, Binding::Global, kind);

                named.push((id, name.to_string()));
                id
            })
        };
        let count = names.funcs.len() as u32;
        let first = sink.local_symbols(
            count,
            SymKind::Func,
            Box::new(move |i, out| out.push_str(&names.funcs[i as usize])),
        );
        let mut funcs = vec![SymId(u32::MAX); program.funcs.len()];
        let mut named_exports = Vec::new();

        for (n, &i) in names.func_order.iter().enumerate() {
            funcs[i] = SymId(first.0 + n as u32);
        }

        // Declared in the order of the names and not of the program's numbers, which differ in a
        // build that took modules from a cache: the object's symbol table follows this order.
        for &i in &names.func_order {
            if let Some(Linkage::Export(name)) = program.funcs[i].as_ref().map(|f| &f.linkage) {
                funcs[i] = declare(sink, name, SymKind::Func);
                named_exports.push(funcs[i]);
            }
        }

        let gcount = names.globals.len() as u32;
        let gfirst = sink.local_symbols(
            gcount,
            SymKind::Data,
            Box::new(move |i, out| out.push_str(&names.globals[i as usize])),
        );
        // By global number; one that output leaves out has no symbol, and nothing asks for it.
        let mut globals = vec![SymId(u32::MAX); program.globals.len()];

        for (n, &i) in names.global_order.iter().enumerate() {
            globals[i] = SymId(gfirst.0 + n as u32);
        }

        for &i in &names.global_order {
            if let Some(name) = &program.globals[i].export {
                globals[i] = declare(sink, name, SymKind::Data);
                named_exports.push(globals[i]);
            }
        }

        // In an ELF shared library a program's own definition of the name takes an export's place,
        // so a linker refuses any other reference to its address. Every object may end up in one;
        // a freestanding program does not, and its linker script may place no GOT.
        let elf = sink.spec().format == jaic_object::Format::Elf;
        let mut preemptible: Vec<SymId> = if elf && target.os != jaic::target::TargetOs::None {
            named_exports
        } else {
            Vec::new()
        };

        preemptible.sort_unstable_by_key(|sym| sym.0);
        preemptible.dedup();

        let fcount = names.files.len() as u32;
        let ffirst = sink.local_symbols(
            fcount,
            SymKind::Data,
            Box::new(move |i, out| out.push_str(&names.files[i as usize])),
        );
        let fibers = uses_fibers(program).then(|| {
            sink.local_symbols(
                2,
                SymKind::Func,
                Box::new(|i, out| {
                    out.push_str([jaic::fiber::SWITCH, jaic::fiber::PREPARE][i as usize]);
                }),
            )
        });
        let used = program.referenced_foreigns();
        let mut foreign_order: Vec<usize> = (0..program.foreigns.len()).collect();

        foreign_order.sort_unstable_by_key(|&i| {
            let f = &program.foreigns[i];

            (&f.symbol, f.is_data, i)
        });
        let mut foreigns = vec![None; program.foreigns.len()];
        let mut refptrs: Vec<(SymId, SymId)> = Vec::new();
        let mut refptr_of = std::collections::BTreeMap::new();

        for &i in &foreign_order {
            let f = &program.foreigns[i];

            foreigns[i] = used.get(i).copied().unwrap_or(true).then(|| {
                let kind = if f.is_data {
                    SymKind::Data
                } else {
                    SymKind::Func
                };
                // A Windows DLL exports a variable only through the pointer `__imp_name`,
                // and there is no GOT in COFF. Which libraries are DLLs that export their
                // variables is the toolchain's to say, as for LLVM: the C runtime's `_HUGE`
                // is referenced by name.
                let windows = target.os == jaic::target::TargetOs::Windows;
                let dll = f
                    .library
                    .and_then(|l| program.libraries.get(l))
                    .is_some_and(|l| target.toolchain().imports_data(&l.name, l.system));

                match (f.is_data, windows) {
                    (true, true) if dll => (
                        declare(sink, &format!("__imp_{}", f.symbol), kind),
                        SymAccess::DllImport,
                    ),
                    (true, false) => (declare(sink, &f.symbol, kind), SymAccess::Got),
                    // MinGW may take any other variable from a DLL at link time ("auto-import"),
                    // which only its runtime can fill in, at any distance: the code reads the
                    // address from a pointer of its own, as GCC and LLVM do with `.refptr`.
                    (true, true) if target.abi == TargetAbi::Gnu => {
                        let slot = *refptr_of.entry(f.symbol.clone()).or_insert_with(|| {
                            let to = declare(sink, &f.symbol, kind);
                            let name = format!(".refptr.{}", f.symbol);
                            let slot = sink.symbol(&name, Binding::Local, kind);

                            refptrs.push((slot, to));
                            slot
                        });

                        (slot, SymAccess::DllImport)
                    }
                    _ => (declare(sink, &f.symbol, kind), SymAccess::Direct),
                }
            });
        }

        let helpers = Helper::ALL
            .iter()
            .map(|h| declare(sink, h.name(), SymKind::Func))
            .collect();

        Symbols {
            funcs,
            globals,
            foreigns,
            refptrs,
            helpers,
            preemptible,
            files: (ffirst.0, fcount),
            files_used: (0..fcount)
                .map(|_| std::sync::atomic::AtomicBool::new(false))
                .collect(),
            fibers,
            named,
            local_funcs: (first.0, count),
            local_globals: (gfirst.0, gcount),
            names,
            spec: sink.spec().clone(),
        }
        .keep(target)
    }

    fn keep(self, _target: Target) -> Self {
        self
    }

    /// The pointers this object defines to reach variables through: each slot and the symbol
    /// whose address it holds.
    pub fn refptrs(&self) -> &[(SymId, SymId)] {
        &self.refptrs
    }

    /// The symbol of function `id`.
    pub fn func(&self, id: FuncId) -> SymId {
        self.funcs[id.0 as usize]
    }

    /// The symbol of global `id`.
    pub fn global(&self, id: GlobalId) -> SymId {
        self.globals[id.0 as usize]
    }

    /// Whether code takes the address of `sym`, an export, from the GOT.
    pub fn through_got(&self, sym: SymId) -> bool {
        self.preemptible
            .binary_search_by_key(&sym.0, |s| s.0)
            .is_ok()
    }

    /// The symbol whose address `inst` gives when that is a fixed distance from the code.
    pub fn direct_address(&self, inst: &jaic::ir::Inst) -> Option<SymId> {
        let sym = match inst {
            jaic::ir::Inst::GlobalAddr {
                global, ..
            } => self.global(*global),
            jaic::ir::Inst::FuncAddr {
                func, ..
            } => self.func(*func),
            _ => return None,
        };

        (!self.through_got(sym)).then_some(sym)
    }

    /// The symbol of foreign `id` and how code reaches it.
    ///
    /// # Panics
    /// When the program does not use `id` (it was not declared).
    pub fn foreign(&self, id: ForeignId) -> (SymId, SymAccess) {
        self.foreigns[id.0 as usize].expect("a used foreign symbol is declared")
    }

    /// The symbol of `helper`.
    pub fn helper(&self, helper: Helper) -> SymId {
        self.helpers[Helper::ALL.iter().position(|&h| h == helper).unwrap()]
    }

    /// The symbol of the NUL-terminated name of source file `file`, when failed checks report.
    pub fn file(&self, file: u32) -> Option<SymId> {
        let place = *self.names.file_places.get(file as usize)?;

        self.files_used[place as usize].store(true, std::sync::atomic::Ordering::Relaxed);
        Some(SymId(self.files.0 + place))
    }

    /// The files whose names a report asked for ([`Symbols::file`]), with their symbols.
    pub fn used_files(&self) -> impl Iterator<Item = (u32, SymId)> + '_ {
        self.files_used
            .iter()
            .enumerate()
            .filter(|(_, used)| used.load(std::sync::atomic::Ordering::Relaxed))
            .map(|(i, _)| (self.names.file_order[i], SymId(self.files.0 + i as u32)))
    }

    /// The fiber routine `jaic_fiber_prepare` (`prepare`) or `jaic_fiber_switch`, when the
    /// program switches fibers: local functions whose code `data` writes.
    pub fn fiber(&self, prepare: bool) -> Option<SymId> {
        self.fibers.map(|f| SymId(f.0 + u32::from(prepare)))
    }

    /// What `sym` is, in the program's own numbering (`cache`).
    pub(crate) fn entity(&self, sym: SymId) -> Option<Entity<'_>> {
        let within = |(first, count): (u32, u32)| {
            (first..first + count)
                .contains(&sym.0)
                .then(|| sym.0 - first)
        };

        if let Some(i) = within(self.local_funcs)
            .map(|n| self.names.func_order[n as usize] as u32)
            .filter(|&i| self.funcs[i as usize] == sym)
        {
            Some(Entity::Func(i))
        } else if let Some(i) = within(self.local_globals)
            .map(|n| self.names.global_order[n as usize] as u32)
            .filter(|&i| self.globals[i as usize] == sym)
        {
            Some(Entity::Global(i))
        } else if let Some(n) = within(self.files) {
            Some(Entity::File(self.names.file_order[n as usize]))
        } else if let Some(f) = self.fibers.filter(|f| (f.0..f.0 + 2).contains(&sym.0)) {
            Some(Entity::Fiber(sym.0 != f.0))
        } else {
            self.name_of(sym).map(Entity::Named)
        }
    }

    /// The source-level name `sym` was declared by: an export, a foreign symbol or a helper.
    fn name_of(&self, sym: SymId) -> Option<&str> {
        let at = self
            .named
            .binary_search_by_key(&sym.0, |(id, _)| id.0)
            .ok()?;

        Some(&self.named[at].1)
    }

    /// The symbols declared by name, to find one again from its name.
    pub(crate) fn named(&self) -> impl Iterator<Item = (SymId, &str)> {
        self.named.iter().map(|(id, name)| (*id, name.as_str()))
    }

    /// The name function `id` is exported as, if it is.
    pub(crate) fn func_export(&self, id: u32) -> Option<&str> {
        self.name_of(*self.funcs.get(id as usize)?)
    }

    /// The name global `id` is exported as, if it is.
    pub(crate) fn global_export(&self, id: u32) -> Option<&str> {
        self.name_of(*self.globals.get(id as usize)?)
    }

    /// The symbol and access of foreign `id`, `None` for one the program does not use.
    pub(crate) fn used_foreign(&self, id: u32) -> Option<(SymId, SymAccess)> {
        *self.foreigns.get(id as usize)?
    }

    /// Writes the name of `sym` as assembly text spells it.
    pub fn write_name(&self, sym: SymId, out: &mut String) {
        let within = |(first, count): (u32, u32)| {
            (first..first + count)
                .contains(&sym.0)
                .then(|| (sym.0 - first) as usize)
        };

        // The names of functions and globals are in the order of their keys, not their numbers.
        let name = if let Some(n) =
            within(self.local_funcs).filter(|&n| self.funcs[self.names.func_order[n]] == sym)
        {
            &self.names.funcs[n]
        } else if let Some(n) =
            within(self.local_globals).filter(|&n| self.globals[self.names.global_order[n]] == sym)
        {
            &self.names.globals[n]
        } else if let Some(i) = (self.files.0..self.files.0 + self.files.1)
            .contains(&sym.0)
            .then(|| (sym.0 - self.files.0) as usize)
        {
            &self.names.files[i]
        } else if let Some(f) = self.fibers.filter(|f| (f.0..f.0 + 2).contains(&sym.0)) {
            [jaic::fiber::SWITCH, jaic::fiber::PREPARE][(sym.0 - f.0) as usize]
        } else if let Ok(at) = self.named.binary_search_by_key(&sym.0, |(id, _)| id.0) {
            self.named[at].1.as_str()
        } else {
            "?"
        };

        out.push_str(&asm_name(&self.spec, name));
    }
}

/// Whether a function of `program` prepares or switches fibers.
fn uses_fibers(program: &Program) -> bool {
    program.funcs.iter().flatten().any(|f| {
        f.blocks.iter().any(|b| {
            b.insts.iter().any(|i| {
                matches!(i, jaic::ir::Inst::Intrinsic(call)
                    if matches!(call.op, jaic::ir::Intrinsic::FiberInit | jaic::ir::Intrinsic::FiberSwitch))
            })
        })
    })
}
