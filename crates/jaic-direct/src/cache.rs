//! Compiled functions kept between builds (`jaic_native::CodeStore`).
//!
//! A function's machine code depends on its legalized IR, on what the IR names (signatures,
//! foreign symbols, exported names, source paths, the check reporter) and on the target, the
//! register allocator and whether there is debug information. [`CodeCache::key`] hashes that,
//! with this compile's function, global and file numbers replaced by what they stand for, so
//! compiles that numbered the program differently make the same key. The compiler's own build is
//! not in the key: the store's folder is named by it. A hit holds the code bytes, the relocations
//! with each target named by what it is, the frame the unwind tables are made from and, with debug
//! information, the source positions with the files as paths and where the variables live. The
//! bytes put in the object are those a lowering would have made.
//!
//! Only the binary path keeps functions; assembly text and wasm are lowered every time.
use std::hash::Hash;
use std::sync::{Arc, OnceLock};

use jaic::fingerprint::Fingerprint;
use jaic::fxhash::HashMap;
use jaic::ir::{Func, Program, RefKind};
use jaic_asm::CodeReloc;
use jaic_codec::{Codec, Encode};
use jaic_object::{Epilogue, FrameDesc, RelocKind, SymId};

use crate::func::alloc::Choice;
use crate::func::lower::{Debug, Env};
use crate::symbols::{Entity, Symbols};

/// A source file in terms that mean the same in every compile: its path, and how many files of
/// that path come before it (two instances of a module load one path under two numbers).
type File = (String, u32);

/// What a relocation's target is, in terms that mean the same in every compile.
#[derive(Clone, PartialEq, Eq, Hash, Codec)]
enum Ident {
    /// A function with no exported name (`Program::func_identities`).
    Func(u64),
    /// A global with no exported name, by `Program::global_keys`.
    Global(u64),
    /// The data naming a source file.
    File(File),
    /// `jaic_fiber_prepare` or `jaic_fiber_switch`.
    Fiber(bool),
    /// An export, a foreign symbol or a helper, by name.
    Named(String),
}

#[derive(Codec)]
struct StoredReloc {
    at: u32,
    kind: RelocKind,
    /// Index into `Stored::targets`.
    target: u32,
    addend: i64,
}

/// For the fuzz targets: a cache entry that reads writes again as it was read, and no bytes make
/// the reader fail otherwise than by saying `None`.
pub(crate) fn check_entry_bytes(bytes: &[u8]) {
    let Some(stored) = jaic_codec::from_bytes::<Stored>(bytes) else {
        return;
    };
    let written = jaic_codec::to_bytes(&stored);
    let Some(back) = jaic_codec::from_bytes::<Stored>(&written) else {
        panic!("a cache entry does not read again from what it was written as");
    };

    assert_eq!(
        jaic_codec::to_bytes(&back),
        written,
        "writing it again gives other bytes"
    );
}

/// `FrameDesc` without the function's symbol.
#[derive(Codec)]
struct StoredFrame {
    code_len: u32,
    after_push: u8,
    after_set_fp: u8,
    prologue_len: u8,
    frame_size: u32,
    saved: Vec<(u8, u32)>,
    frameless: bool,
    epilogues: Vec<Epilogue>,
}

/// What `func::lower::Debug` holds, with the files as paths.
#[derive(Codec)]
struct StoredDebug {
    files: Vec<File>,
    /// (index into `files`, line, column, scope) of each position.
    locs: Vec<(u32, u32, u32, u32)>,
    ranges: Vec<(u32, u32, u32)>,
    vars: Vec<Option<(i64, bool)>>,
}

/// A compiled function as it is kept.
#[derive(Codec)]
struct Stored {
    code: Arc<[u8]>,
    targets: Vec<Ident>,
    relocs: Vec<StoredReloc>,
    frame: StoredFrame,
    debug: Option<StoredDebug>,
}

/// A kept function put together for this compile.
pub(crate) struct Hit {
    pub code: Arc<[u8]>,
    pub relocs: Vec<CodeReloc>,
    pub frame: FrameDesc,
    pub debug: Option<Debug>,
}

/// What finding this compile's symbols by identity needs, made at the first hit.
struct Resolver {
    funcs: HashMap<u64, u32>,
    globals: HashMap<u64, u32>,
    files: HashMap<File, u32>,
    named: HashMap<String, SymId>,
}

/// Finds the functions an earlier build kept and keeps the ones this build lowers.
pub(crate) struct CodeCache {
    store: jaic_native::CodeStore,
    /// What every key starts with.
    session: u128,
    /// What each function is, by number.
    funcs: Vec<u64>,
    /// Each global's key, by number: the globals are freed before any function is lowered.
    globals: Vec<u64>,
    /// Each source file, by number.
    files: Vec<File>,
    resolver: OnceLock<Resolver>,
}

impl CodeCache {
    /// The cache of a build of `program` for `env`'s target and options. Made while the program
    /// still has its functions and globals.
    pub(crate) fn new(
        store: jaic_native::CodeStore,
        program: &Program,
        symbols: &Symbols<'_>,
        target: jaic::target::Target,
        allocator: Choice,
        debug: bool,
    ) -> CodeCache {
        let funcs = program.func_identities();
        let mut session = Fingerprint::new("direct code");

        format!("{target:?}").hash(&mut session);
        format!("{allocator:?}").hash(&mut session);
        debug.hash(&mut session);
        // Every failed check calls the reporter with its signature's locations.
        program
            .check_failed
            .map(|id| (funcs[id.0 as usize], symbols.func_export(id.0)))
            .hash(&mut session);

        let mut seen: HashMap<&str, u32> = HashMap::default();
        let files = program
            .file_paths
            .iter()
            .map(|path| {
                let nth = seen.entry(path).or_insert(0);
                let file = (path.clone(), *nth);

                *nth += 1;
                file
            })
            .collect();

        CodeCache {
            store,
            session: session.finish128(),
            funcs,
            globals: program.global_keys.clone(),
            files,
            resolver: OnceLock::new(),
        }
    }

    /// The key of `func` (the legalized function about to be lowered), `original` being the
    /// function as the front end made it when there is debug information. `None` when the
    /// function names something this cannot key.
    pub(crate) fn key(
        &self,
        env: &Env<'_>,
        func: &Func,
        original: Option<&Func>,
    ) -> Option<String> {
        let program = env.program;
        let symbols = env.symbols;
        let mut print = Fingerprint::new("direct function");
        let mut index: HashMap<(RefKind, u32), u32> = HashMap::default();
        // What each outside number stands for, in the order the function meets them: the first
        // is 0, the next new one 1, so the instructions hash the same whatever the numbers were.
        let mut order: Vec<(RefKind, u32)> = Vec::new();
        let mut number = |kind, id| {
            let next = order.len() as u32;
            let n = *index.entry((kind, id)).or_insert(next);

            if n == next {
                order.push((kind, id));
            }

            n
        };

        self.session.hash(&mut print);
        func.hash_code(&mut print, &mut number);
        // Where a function has no position of its own, a failed check names its file.
        number(RefKind::File, func.source_file).hash(&mut print);
        func.target_features.hash(&mut print);

        if let Some(original) = original {
            // Variables of one name, scope and place are described once, and each gets its home
            // in the frame from the function as it was before legalization.
            if let Some(debug) = original.debug.as_deref() {
                for var in &debug.vars {
                    var.name.hash(&mut print);
                }
            }

            if !std::ptr::eq(original, func) {
                original.hash_with_refs(&mut print, &mut number);
            }
        }

        for &(kind, id) in &order {
            match kind {
                RefKind::Func => {
                    (self.funcs.get(id as usize)?, symbols.func_export(id)).hash(&mut print);
                }
                RefKind::Global => {
                    (self.globals.get(id as usize)?, symbols.global_export(id)).hash(&mut print);
                }
                RefKind::Foreign => {
                    let foreign = program.foreigns.get(id as usize)?;
                    let access = symbols.used_foreign(id).map(|(_, access)| access as u8);

                    (&foreign.symbol, &foreign.sig, foreign.is_data, access).hash(&mut print);
                }
                RefKind::File => self.files.get(id as usize)?.hash(&mut print),
            }
        }

        Some(format!("{:032x}", print.finish128()))
    }

    /// The function kept under `key`, as the function whose symbol is `sym`: `None` when nothing
    /// is kept or it cannot be used here.
    pub(crate) fn hit(&self, env: &Env<'_>, key: &str, sym: SymId) -> Option<Hit> {
        let bytes = self.store.get(key)?;
        let stored: Stored = jaic_codec::from_bytes(&bytes)?;
        let resolver = self.resolver.get_or_init(|| self.resolve(env));
        let debug = match stored.debug {
            Some(d) if env.debug => {
                let files: Vec<u32> = d
                    .files
                    .iter()
                    .map(|file| resolver.files.get(file).copied())
                    .collect::<Option<_>>()?;
                let locs = d
                    .locs
                    .iter()
                    .map(|&(file, line, col, scope)| {
                        Some(jaic_dwarf::SrcLoc {
                            file: *files.get(file as usize)?,
                            line,
                            col,
                            scope,
                        })
                    })
                    .collect::<Option<_>>()?;

                Some(Debug {
                    locs,
                    ranges: d.ranges,
                    vars: d.vars,
                })
            }
            None if !env.debug => None,
            _ => return None,
        };
        let relocs = stored
            .relocs
            .iter()
            .map(|r| {
                let target = stored.targets.get(r.target as usize)?;

                Some(CodeReloc {
                    at: r.at,
                    kind: r.kind,
                    sym: resolver.symbol(env.symbols, target)?,
                    addend: r.addend,
                })
            })
            .collect::<Option<_>>()?;
        let f = stored.frame;

        Some(Hit {
            code: stored.code,
            relocs,
            frame: FrameDesc {
                func: sym,
                code_len: f.code_len,
                after_push: f.after_push,
                after_set_fp: f.after_set_fp,
                prologue_len: f.prologue_len,
                frame_size: f.frame_size,
                saved: f.saved,
                frameless: f.frameless,
                epilogues: f.epilogues,
            },
            debug,
        })
    }

    /// Keeps a lowered function for a later build. One with a relocation against something this
    /// cannot name is not kept.
    pub(crate) fn keep(
        &self,
        env: &Env<'_>,
        key: &str,
        code: &[u8],
        relocs: &[CodeReloc],
        frame: &FrameDesc,
        debug: Option<&Debug>,
    ) {
        let Some(stored) = self.stored(env, code, relocs, frame, debug) else {
            return;
        };
        let mut out = Vec::with_capacity(code.len() + 128);

        stored.encode(&mut out);
        self.store.put(key, &out);
    }

    fn stored(
        &self,
        env: &Env<'_>,
        code: &[u8],
        relocs: &[CodeReloc],
        frame: &FrameDesc,
        debug: Option<&Debug>,
    ) -> Option<Stored> {
        let mut targets: Vec<Ident> = Vec::new();
        let mut stored_relocs = Vec::with_capacity(relocs.len());

        for r in relocs {
            let ident = match env.symbols.entity(r.sym)? {
                Entity::Func(i) => Ident::Func(*self.funcs.get(i as usize)?),
                Entity::Global(i) => Ident::Global(*self.globals.get(i as usize)?),
                Entity::File(i) => Ident::File(self.files.get(i as usize)?.clone()),
                Entity::Fiber(prepare) => Ident::Fiber(prepare),
                Entity::Named(name) => Ident::Named(name.to_string()),
            };

            stored_relocs.push(StoredReloc {
                at: r.at,
                kind: r.kind,
                target: index_of(&mut targets, ident) as u32,
                addend: r.addend,
            });
        }

        let debug = match debug {
            Some(d) => {
                let mut files = Vec::new();
                let mut locs = Vec::with_capacity(d.locs.len());

                for l in &d.locs {
                    let file = self.files.get(l.file as usize)?;
                    let at = index_of(&mut files, file.clone());

                    locs.push((at as u32, l.line, l.col, l.scope));
                }

                Some(StoredDebug {
                    files,
                    locs,
                    ranges: d.ranges.clone(),
                    vars: d.vars.clone(),
                })
            }
            None => None,
        };

        Some(Stored {
            code: code.into(),
            targets,
            relocs: stored_relocs,
            frame: StoredFrame {
                code_len: frame.code_len,
                after_push: frame.after_push,
                after_set_fp: frame.after_set_fp,
                prologue_len: frame.prologue_len,
                frame_size: frame.frame_size,
                saved: frame.saved.clone(),
                frameless: frame.frameless,
                epilogues: frame.epilogues.clone(),
            },
            debug,
        })
    }

    fn resolve(&self, env: &Env<'_>) -> Resolver {
        let invert = |list: &[u64]| {
            list.iter()
                .enumerate()
                .map(|(i, &key)| (key, i as u32))
                .collect()
        };

        Resolver {
            funcs: invert(&self.funcs),
            globals: invert(&self.globals),
            files: self
                .files
                .iter()
                .enumerate()
                .map(|(i, file)| (file.clone(), i as u32))
                .collect(),
            named: env
                .symbols
                .named()
                .map(|(sym, name)| (name.to_string(), sym))
                .collect(),
        }
    }
}

impl Resolver {
    fn symbol(&self, symbols: &Symbols<'_>, ident: &Ident) -> Option<SymId> {
        Some(match ident {
            Ident::Func(key) => symbols.func(jaic::ir::FuncId(*self.funcs.get(key)?)),
            Ident::Global(key) => symbols.global(jaic::ir::GlobalId(*self.globals.get(key)?)),
            // Asking for a file's name is what has it written.
            Ident::File(file) => symbols.file(*self.files.get(file)?)?,
            Ident::Fiber(prepare) => symbols.fiber(*prepare)?,
            Ident::Named(name) => *self.named.get(name)?,
        })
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
