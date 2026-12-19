//! Compiled functions kept between builds.
//!
//! A function's machine code depends only on its IR and on what its IR names (the other
//! functions' signatures, the foreign symbols, the globals' identities) and on the build's
//! options. [`CodeCache::key`] hashes exactly that, with the numbers this compile gave
//! functions, globals and files replaced by what they stand for, so two compiles that numbered
//! the program differently make the same key. What a hit gives is a [`Stored`]: the code bytes,
//! the relocations with each target named by what it is (never by a module's id), the source
//! positions with the files as paths, and the unwind information. It is put in the object the
//! way a function that was just compiled is, with the targets resolved to this compile's ids.
//!
//! Nothing here knows Cranelift's IR, so a backend that makes code in another way can keep and
//! replay it with the same record.
use std::hash::Hash;
use std::sync::{Arc, OnceLock};

use cranelift_codegen::binemit::Reloc;
use cranelift_codegen::ir::LibCall;
use cranelift_module::{DataId, FuncId, ModuleReloc, ModuleRelocTarget};
use jaic::fingerprint::Fingerprint;
use jaic::fxhash::HashMap;
use jaic::ir::{Func, Program, RefKind};
use jaic_codec::Codec;

use super::debuginfo::{FuncDebug, SrcLoc, first_line};
use super::function::GLOBAL_NAMESPACE;
use super::{Compiled, Shared, unwind};

/// What a relocation's target is, in terms that mean the same in every compile.
#[derive(Clone, PartialEq, Eq, Hash, Debug, Codec)]
pub(crate) enum Ident {
    /// A function of the program (`func_identities`).
    Func(u64),
    /// A global of the program, by `Program::global_keys`; the module's own data object and the
    /// offset in it are found when the function is put in the module.
    Global(u64),
    /// The path of a source file, as the data a failed check reports is named.
    CheckFile(String),
    /// A foreign function, by the symbol the object imports.
    ForeignFunc(String),
    /// A foreign variable, by the symbol the object imports.
    ForeignData(String),
    /// A C library function the lowering calls itself (`Helper`), by its symbol.
    Helper(String),
    /// A function the code generator calls without being asked (`memcpy`).
    LibCall(String),
    /// A place in the function itself, at this offset.
    Offset(u32),
}

/// The module's functions and data objects by what they are, for the functions and data objects
/// the relocations of compiled code can name.
#[derive(Default)]
pub(crate) struct Idents {
    pub(crate) funcs: Vec<Option<Ident>>,
    pub(crate) data: Vec<Option<Ident>>,
}

impl Idents {
    /// Notes that function `id` is `ident` (the first name an id is given stays).
    pub(crate) fn func(&mut self, id: FuncId, ident: Ident) {
        set(&mut self.funcs, id.as_u32() as usize, ident);
    }

    /// Notes that data object `id` is `ident`.
    pub(crate) fn data(&mut self, id: DataId, ident: Ident) {
        set(&mut self.data, id.as_u32() as usize, ident);
    }
}

fn set(table: &mut Vec<Option<Ident>>, at: usize, ident: Ident) {
    if table.len() <= at {
        table.resize(at + 1, None);
    }

    table[at].get_or_insert(ident);
}

/// The relocation kinds a stored function may hold: one byte each, so a kind this build does
/// not know is a function that is not stored.
const KINDS: [Reloc; 12] = [
    Reloc::Abs4,
    Reloc::Abs8,
    Reloc::X86PCRel4,
    Reloc::X86CallPCRel4,
    Reloc::X86CallPLTRel4,
    Reloc::X86GOTPCRel4,
    Reloc::X86SecRel,
    Reloc::Arm64Call,
    Reloc::Aarch64AdrGotPage21,
    Reloc::Aarch64Ld64GotLo12Nc,
    Reloc::Aarch64AdrPrelPgHi21,
    Reloc::Aarch64AddAbsLo12Nc,
];

/// One relocation of a stored function.
#[derive(Codec)]
struct StoredReloc {
    offset: u32,
    kind: u8,
    /// Index into `Stored::targets`.
    target: u32,
    addend: i64,
}

/// A compiled function, as it is kept.
#[derive(Codec)]
struct Stored {
    alignment: u64,
    code: Arc<[u8]>,
    targets: Vec<Ident>,
    relocs: Vec<StoredReloc>,
    /// The debug information, when the build has it.
    debug: Option<StoredDebug>,
    unwind: Option<Arc<[u8]>>,
}

/// What `FuncDebug` holds of the compile, with the files as paths.
#[derive(Codec)]
struct StoredDebug {
    files: Vec<String>,
    /// (index into `files`, line, column, scope) of each position.
    locs: Vec<(u32, u32, u32, u32)>,
    ranges: Vec<(u32, u32, u32)>,
    vars: Vec<Option<(i64, bool)>>,
    size: u32,
    frame_size: u32,
}

/// What a lookup of the module's ids by identity needs, made when a function is first found.
struct Resolver {
    funcs: HashMap<Ident, FuncId>,
    data: HashMap<Ident, DataId>,
    globals: HashMap<u64, u32>,
    files: HashMap<String, u32>,
}

/// What each function of `program` is, in terms that mean the same in every compile: its name,
/// its signature, and which of the functions that have both it is in the order they were made.
/// `Program::func_keys` would do as an identity, but it holds the position of the declaration, so
/// an edit above a function would make it, and every function that calls it, a different one.
/// The same function in another compile may be another number, which only costs a hit; two
/// functions of one compile are never the same number.
pub(crate) fn func_identities(program: &Program) -> Vec<u64> {
    let mut made: HashMap<u128, u64> = HashMap::default();

    (0..program.funcs.len())
        .map(|i| {
            let mut print = Fingerprint::new("function identity");

            program.func_names[i].hash(&mut print);
            program
                .func_sig(jaic::ir::FuncId(i as u32))
                .hash(&mut print);

            let count = made.entry(print.finish128()).or_insert(0);

            if program.funcs[i].is_some() {
                *count += 1;
            }

            count.hash(&mut print);
            print.finish128() as u64
        })
        .collect()
}

/// The tables of one key: the number each outside thing was given, and the things in order.
#[derive(Default)]
struct Numbers(HashMap<(RefKind, u32), u32>, Vec<(RefKind, u32)>);

/// Keeps the compiled functions of a build and finds those a later build can use.
pub(crate) struct CodeCache {
    store: jaic_native::CodeStore,
    /// What every key starts with: the target, the options that change code, the backend's
    /// version and what lowering reads of the program as a whole.
    session: Fingerprint,
    /// What each function is (`func_identities`), by number.
    funcs: Vec<u64>,
    /// Each global's key, size and alignment, by number.
    globals: Vec<(u64, u64, u64)>,
    resolver: OnceLock<Resolver>,
}

impl CodeCache {
    /// The cache for a build of `program` with the options in `session`. Made before the
    /// program's functions and globals are taken out of it.
    pub(crate) fn new(
        store: jaic_native::CodeStore,
        program: &Program,
        funcs: Vec<u64>,
        mut session: Fingerprint,
    ) -> CodeCache {
        let globals = program
            .globals
            .iter()
            .zip(&program.global_keys)
            .map(|(g, &key)| (key, g.size, g.align))
            .collect();

        // The report of a failed check is a call every check makes.
        program
            .check_failed
            .map(|id| funcs[id.0 as usize])
            .hash(&mut session);

        CodeCache {
            store,
            session,
            funcs,
            globals,
            resolver: OnceLock::new(),
        }
    }

    /// The key of `func`, which the code generator is about to lower as it is: everything its
    /// code depends on, and nothing about where this compile numbered things. `None` when the
    /// function names something this cannot key.
    pub(crate) fn key(&self, sh: &Shared, func: &Func) -> Option<String> {
        thread_local! {
            /// The tables of one key, kept between functions so each starts with room.
            static NUMBERS: std::cell::RefCell<Numbers> = std::cell::RefCell::new(Numbers::default());
        }

        NUMBERS.with_borrow_mut(|n| {
            n.0.clear();
            n.1.clear();
            self.key_with(sh, func, &mut n.0, &mut n.1)
        })
    }

    fn key_with(
        &self,
        sh: &Shared,
        func: &Func,
        index: &mut HashMap<(RefKind, u32), u32>,
        // What each outside number stands for, in the order the function meets them: the first
        // is 0, the next new one 1, so the instructions hash the same whatever the numbers were.
        order: &mut Vec<(RefKind, u32)>,
    ) -> Option<String> {
        let program = sh.program;
        let mut print = Fingerprint::new("function");

        self.session.finish128().hash(&mut print);
        func.sig.hash(&mut print);

        for slot in &func.slots {
            (slot.size, slot.align).hash(&mut print);
        }

        func.vals.hash(&mut print);
        func.null_checks.hash(&mut print);
        func.trusted.hash(&mut print);
        func.hash_with_refs(&mut print, |kind, id| {
            let next = order.len() as u32;
            let n = *index.entry((kind, id)).or_insert(next);

            if n == next {
                order.push((kind, id));
            }

            n
        });

        // The names and types of the variables are the debug information's, not the code's.
        if let Some(debug) = func.debug.as_deref() {
            debug.scopes.len().hash(&mut print);

            for scope in &debug.scopes {
                (scope.parent, scope.line, scope.col).hash(&mut print);
            }

            for var in &debug.vars {
                (var.addr, var.arg, var.scope, var.line, var.col).hash(&mut print);
            }
        }

        for &(kind, id) in order.iter() {
            let id = id as usize;

            match kind {
                RefKind::Func => {
                    (self.funcs.get(id)?, sh.symbols.funcs.get(id)?.is_some()).hash(&mut print);
                }
                RefKind::Global => self.globals.get(id)?.hash(&mut print),
                RefKind::Foreign => {
                    let foreign = program.foreigns.get(id)?;

                    (&foreign.symbol, &foreign.sig, foreign.is_data).hash(&mut print);
                }
                RefKind::File => program.file_paths.get(id)?.hash(&mut print),
            }
        }

        // The file the function is in is named by its path as well.
        program
            .file_paths
            .get(func.source_file as usize)?
            .hash(&mut print);
        Some(format!("{:032x}", print.finish128()))
    }

    /// What `key` was kept as, put together as the function `id` of this build: `None` when
    /// nothing is kept or it cannot be used here.
    pub(crate) fn hit(
        &self,
        sh: &Shared,
        key: &str,
        func: &Func,
        index: usize,
        id: FuncId,
        name: &str,
    ) -> Option<Compiled> {
        let bytes = self.store.get(key)?;
        let stored = Stored::from_bytes(&bytes)?;
        let resolver = self.resolver.get_or_init(|| Resolver::new(sh));
        let mut relocs = Vec::with_capacity(stored.relocs.len());

        for r in &stored.relocs {
            let target = resolver.target(stored.targets.get(r.target as usize)?, id)?;

            relocs.push(ModuleReloc {
                offset: r.offset,
                kind: *KINDS.get(usize::from(r.kind))?,
                name: target,
                addend: r.addend,
            });
        }

        let debug = match stored.debug {
            Some(d) if sh.debug_info => {
                let files: Vec<u32> = d
                    .files
                    .iter()
                    .map(|path| resolver.files.get(path).copied())
                    .collect::<Option<_>>()?;
                let locs = d
                    .locs
                    .iter()
                    .map(|&(file, line, col, scope)| {
                        Some(SrcLoc {
                            file: *files.get(file as usize)?,
                            line,
                            col,
                            scope,
                        })
                    })
                    .collect::<Option<_>>()?;

                Some(FuncDebug {
                    index,
                    name: name.to_string(),
                    first_line: first_line(func),
                    locs,
                    ranges: d.ranges,
                    vars: d.vars,
                    size: d.size,
                    frame_size: d.frame_size,
                    frame_local: None,
                })
            }
            None if !sh.debug_info => None,
            _ => return None,
        };
        let unwind = match stored.unwind {
            Some(bytes) => Some(unwind::from_bytes(&bytes)?),
            None => None,
        };

        Some(Compiled {
            id,
            name: name.to_string(),
            alignment: stored.alignment,
            code: stored.code.to_vec(),
            relocs,
            debug,
            unwind,
        })
    }

    /// Keeps `compiled`, made by compiling the function with `key`, for a later build. A
    /// function with a relocation or an unwind form that cannot be named is not kept.
    pub(crate) fn keep(&self, sh: &Shared, key: &str, compiled: &Compiled) {
        thread_local! {
            /// Where each function is written before it goes to the store, kept between functions.
            static SCRATCH: std::cell::RefCell<Vec<u8>> = const { std::cell::RefCell::new(Vec::new()) };
        }

        SCRATCH.with_borrow_mut(|out| {
            out.clear();

            if Stored::encode_from(sh, compiled, out).is_some() {
                self.store.put(key, out);
            }
        });
    }
}

/// Where `item` is in `list`, after adding it if it was not there.
fn index_of<T: PartialEq>(list: &mut Vec<T>, item: T) -> usize {
    if let Some(at) = list.iter().position(|t| *t == item) {
        return at;
    }

    list.push(item);
    list.len() - 1
}

impl Stored {
    fn from_bytes(bytes: &[u8]) -> Option<Stored> {
        jaic_codec::from_bytes(bytes)
    }

    /// Writes what `from_bytes` reads back as `compiled`, without making the record first. Writes
    /// nothing when the function cannot be kept.
    fn encode_from(sh: &Shared, compiled: &Compiled, out: &mut Vec<u8>) -> Option<()> {
        use jaic_codec::Encode;

        let idents = &sh.symbols.idents;
        let mut targets: Vec<Ident> = Vec::new();
        let mut relocs = Vec::with_capacity(compiled.relocs.len());

        for r in &compiled.relocs {
            let ident = match &r.name {
                ModuleRelocTarget::User {
                    namespace: 0,
                    index,
                } => idents.funcs.get(*index as usize)?.clone()?,
                ModuleRelocTarget::User {
                    namespace: 1,
                    index,
                } => idents.data.get(*index as usize)?.clone()?,
                ModuleRelocTarget::User {
                    namespace: GLOBAL_NAMESPACE,
                    index,
                } => Ident::Global(sh.symbols.global_keys.get(*index as usize).copied()?),
                ModuleRelocTarget::LibCall(lib) => Ident::LibCall(lib.to_string()),
                ModuleRelocTarget::FunctionOffset(_, offset) => Ident::Offset(*offset),
                _ => return None,
            };
            let target = index_of(&mut targets, ident);

            relocs.push(StoredReloc {
                offset: r.offset,
                kind: u8::try_from(KINDS.iter().position(|k| *k == r.kind)?).ok()?,
                target: target as u32,
                addend: r.addend,
            });
        }

        let debug = match &compiled.debug {
            Some(d) => {
                let mut files: Vec<&String> = Vec::new();
                let mut locs = Vec::with_capacity(d.locs.len());

                for l in &d.locs {
                    let path = sh.program.file_paths.get(l.file as usize)?;
                    let at = index_of(&mut files, path);

                    locs.push((at as u32, l.line, l.col, l.scope));
                }

                Some((files, locs, d))
            }
            None => None,
        };
        let unwind = match &compiled.unwind {
            Some(info) => Some(unwind::to_bytes(info)?),
            None => None,
        };

        // The layout of `Stored`, field by field.
        compiled.alignment.encode(out);
        (compiled.code.len() as u64).encode(out);
        out.extend_from_slice(&compiled.code);
        targets.encode(out);
        relocs.encode(out);

        match debug {
            Some((files, locs, d)) => {
                out.push(1);
                files.encode(out);
                locs.encode(out);
                d.ranges.encode(out);
                d.vars.encode(out);
                d.size.encode(out);
                d.frame_size.encode(out);
            }
            None => out.push(0),
        }

        match unwind {
            Some(bytes) => {
                out.push(1);
                (bytes.len() as u64).encode(out);
                out.extend_from_slice(&bytes);
            }
            None => out.push(0),
        }

        Some(())
    }
}

impl Resolver {
    fn new(sh: &Shared) -> Resolver {
        let invert = |table: &[Option<Ident>]| -> Vec<(Ident, u32)> {
            table
                .iter()
                .enumerate()
                .filter_map(|(i, ident)| Some((ident.clone()?, i as u32)))
                .collect()
        };
        let idents = &sh.symbols.idents;
        let mut files: HashMap<String, u32> = HashMap::default();

        for (i, path) in sh.program.file_paths.iter().enumerate().rev() {
            files.insert(path.clone(), i as u32);
        }

        Resolver {
            funcs: invert(&idents.funcs)
                .into_iter()
                .map(|(ident, i)| (ident, FuncId::from_u32(i)))
                .collect(),
            data: invert(&idents.data)
                .into_iter()
                .map(|(ident, i)| (ident, DataId::from_u32(i)))
                .collect(),
            globals: sh
                .symbols
                .global_keys
                .iter()
                .enumerate()
                .map(|(i, &key)| (key, i as u32))
                .collect(),
            files,
        }
    }

    /// The module relocation target `ident` is in this build; `own` is the function the code is
    /// put in.
    fn target(&self, ident: &Ident, own: FuncId) -> Option<ModuleRelocTarget> {
        Some(match ident {
            Ident::Global(key) => {
                ModuleRelocTarget::user(GLOBAL_NAMESPACE, *self.globals.get(key)?)
            }
            Ident::LibCall(name) => ModuleRelocTarget::LibCall(name.parse::<LibCall>().ok()?),
            Ident::Offset(offset) => ModuleRelocTarget::FunctionOffset(own, *offset),
            Ident::CheckFile(_) | Ident::ForeignData(_) => {
                ModuleRelocTarget::user(1, self.data.get(ident)?.as_u32())
            }
            Ident::Func(_) | Ident::ForeignFunc(_) | Ident::Helper(_) => {
                ModuleRelocTarget::user(0, self.funcs.get(ident)?.as_u32())
            }
        })
    }
}
