//! Globals, foreigns, libraries and the program that owns them.
use super::func::{DebugGlobal, DebugType, Func};
use super::insts::{Callee, Inst, Sig};
use super::{ForeignId, FuncId, GlobalId};

/// Where a global variable lives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Storage {
    /// Program data (`x: T;`).
    Data(GlobalId),
    /// A symbol of a foreign library (`x: T #elsewhere lib;`).
    Foreign(ForeignId),
}

/// A relocation inside a global's initial bytes: a pointer slot (the target's pointer width) at
/// `offset` that must hold the address of `target` plus `addend`.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct Reloc {
    pub offset: u64,
    pub target: RelocTarget,
    pub addend: i64,
}

/// What a relocation points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RelocTarget {
    Global(GlobalId),
    Func(FuncId),
    Foreign(ForeignId),
}

/// A global variable's storage and initial contents.
#[derive(Clone, Debug)]
pub struct Global {
    pub name: String,
    pub size: u64,
    pub align: u64,
    /// Initial bytes (empty = zero-initialized).
    pub init: Vec<u8>,
    /// Pointer fixups applied to `init`.
    pub relocs: Vec<Reloc>,
    pub read_only: bool,
    /// `#program_export` name, if any.
    pub export: Option<String>,
    /// The linker section the variable is placed in (`@Section(".name")`), or the default one.
    pub section: Option<String>,
}

/// A symbol imported from a library: a function, or a variable when `is_data` is set.
#[derive(Clone, Debug)]
pub struct Foreign {
    /// Symbol name in the library.
    pub symbol: String,
    /// Library handle index (`Program::libraries`); `None` for symbols found in the process.
    pub library: Option<usize>,
    pub sig: Sig,
    /// A foreign *variable* (`x: T #elsewhere lib`) rather than a function.
    pub is_data: bool,
}

/// A library that foreign symbols resolve against.
#[derive(Clone, Debug)]
pub struct Library {
    /// Name as written (`"libc"`, `"SDL2"`, path...).
    pub name: String,
    /// Declared with `#system_library` rather than `#library`.
    pub system: bool,
    /// Linked even when no foreign procedure names it (`#library,link_always`).
    pub link_always: bool,
    /// Has no dynamic form (`#library,no_dll`), like Windows' `uuid.lib`: the linker takes it
    /// statically and the interpreter never loads it.
    pub no_dll: bool,
    /// Directory of the declaring source file (for relative library paths).
    pub base_dir: String,
}

/// `context.stack_trace` and the Preload types it links, as byte offsets read from their
/// declarations (`Compiler::enable_stack_traces`). The interpreter and the stack trace pass
/// (`stack_trace.rs`) write nodes with it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraceLayout {
    /// `stack_trace` in the Context.
    pub context: u64,
    pub node: TraceNodeLayout,
    pub info: TraceInfoLayout,
}

/// `Stack_Trace_Node`: `next` and `info` are pointers, `hash` a `u64`, `call_depth` and
/// `line_number` `u32`s.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraceNodeLayout {
    pub size: u64,
    pub next: u64,
    pub info: u64,
    pub hash: u64,
    pub call_depth: u64,
    pub line_number: u64,
}

/// `Stack_Trace_Procedure_Info`: `name` and the location's path are strings, its line and
/// column `s64`s, `procedure_address` a pointer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TraceInfoLayout {
    pub size: u64,
    pub name: u64,
    pub path: u64,
    pub line: u64,
    pub column: u64,
    pub procedure_address: u64,
}

/// All lowered code. Functions are lowered on demand, so slots may be empty.
#[derive(Clone, Default)]
pub struct Program {
    /// Target OS/CPU differ from the compiler host. Target link requirements
    /// must not initialize during an unrelated compile-time host foreign call.
    pub cross_target: bool,
    /// The OS the program is built for (`None` in a program made outside a compiler). Native
    /// compile-time evaluation backs Windows API calls with host files on other OSes, and
    /// refuses C library calls whose ABI differs between the target and the host.
    pub target_os: Option<crate::target::TargetOs>,
    /// The CPU it is built for, whose C library records and system call numbers compile-time
    /// code of another OS than the host's is answered with (`None` outside a compiler).
    pub target_cpu: Option<crate::target::TargetCpu>,
    /// Functions, indexed by `FuncId`. `None` until the body is lowered.
    pub funcs: Vec<Option<Func>>,
    /// The name each function was reserved with, indexed by `FuncId`. Set before the body exists.
    pub func_names: Vec<String>,
    /// Each function's symbolic key, indexed by `FuncId`: a hash of what the function is (its
    /// module, source position and instance), never of where it was numbered. Symbol names,
    /// stack trace hashes and the order partitions are made in follow it, so none of them
    /// changes when the ids are handed out in another order. Unique within a program.
    pub func_keys: Vec<u64>,
    /// The keys in `func_keys`, for the check that each is taken once.
    pub used_func_keys: crate::fxhash::HashSet<u64>,
    /// Each function's signature as soon as it is reserved for a procedure, before its body
    /// is lowered (`reserve_func_with_sig`); `None` for functions reserved without one.
    pub reserved_sigs: Vec<Option<Sig>>,
    /// Globals, indexed by `GlobalId`.
    pub globals: Vec<Global>,
    /// Each global's key, indexed by `GlobalId` (`add_global`). Linker names follow it.
    pub global_keys: Vec<u64>,
    /// The keys in `global_keys`, for the check that each is taken once.
    pub used_global_keys: crate::fxhash::HashSet<u64>,
    /// How many globals have been made after the first with the same content key.
    pub alike_globals: crate::fxhash::HashMap<u64, u64>,
    /// Globals holding the text of one note each, with where the note is written: an editor
    /// compile watches what compile-time code reads them (`interp::note_watch`).
    pub note_globals: crate::fxhash::HashMap<GlobalId, crate::interp::note_watch::NotePlace>,
    /// Assembly for the whole module (`@Module_Asm` on a string constant), in source order:
    /// reset code and the like, which the program's own symbols name.
    pub module_asm: Vec<String>,
    /// Foreign symbols, indexed by `ForeignId`.
    pub foreigns: Vec<Foreign>,
    /// Libraries, indexed by `Foreign::library`.
    pub libraries: Vec<Library>,
    /// Variables whose compile-time state is discarded when the program runs
    /// (every user global except those declared `#no_reset`).
    pub reset_globals: Vec<GlobalId>,
    /// Path of each source file by `FileId`, for stack trace nodes.
    pub file_paths: Vec<String>,
    /// Where `context.stack_trace` is and how its nodes are laid out (`None`: stack traces
    /// are off).
    pub stack_trace: Option<TraceLayout>,
    /// Types named by debug information (`FuncDebug`, `debug_globals`), by key.
    pub debug_types: crate::fxhash::HashMap<u32, DebugType>,
    pub debug_globals: Vec<DebugGlobal>,
    /// `Runtime_Support`'s `__jaic_check_failed(reason, a, b, fatal, line, filename)`,
    /// which native code calls when a check fails (bounds, casts, `#complete` switches, a
    /// missing return) to say which one and where, before it traps.
    pub check_failed: Option<FuncId>,
}

impl Program {
    /// Reserves an id and a name for a function whose body is lowered later, with no signature
    /// recorded. `key` says what the function is (`func_keys`); a key another function has is
    /// mixed again until it is free, which only a hash collision causes.
    pub fn reserve_func(&mut self, name: String, key: u64) -> FuncId {
        // Under `JAIC_PROC_SCRAMBLE`, unused slots come first: nothing may follow function
        // numbers rather than functions.
        if let Some(seed) = crate::knobs::proc_scramble() {
            let at = self.funcs.len() as u64;

            for _ in 0..crate::knobs::scramble_gap(seed ^ 0xf00d, at, 3) {
                self.funcs.push(None);
                self.func_names.push(String::new());
                self.func_keys.push(0);
                self.reserved_sigs.push(None);
            }
        }

        let mut key = key;

        while !self.used_func_keys.insert(key) {
            key = key.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29) ^ 1;
        }

        self.funcs.push(None);
        self.func_names.push(name);
        self.func_keys.push(key);
        self.reserved_sigs.push(None);
        FuncId(self.funcs.len() as u32 - 1)
    }

    /// `reserve_func` for a function whose signature is already known.
    pub fn reserve_func_with_sig(&mut self, name: String, sig: Sig, key: u64) -> FuncId {
        let id = self.reserve_func(name, key);

        self.reserved_sigs[id.0 as usize] = Some(sig);
        id
    }

    /// [`Func::listing`] with each `FuncId(n)` written as the symbol of function `n` instead
    /// (`FuncId(@twice#0.1f3a)`): a number says nothing about the function and changes with the
    /// order functions were met in.
    pub fn listing(&self, func: &Func) -> String {
        const MARK: &str = "FuncId(";
        let text = func.listing();
        let mut out = String::with_capacity(text.len());
        let mut rest = text.as_str();

        while let Some(at) = rest.find(MARK) {
            let (before, after) = rest.split_at(at + MARK.len());
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();
            let symbol = after[..digits]
                .parse::<usize>()
                .ok()
                .filter(|&id| after[digits..].starts_with(')') && id < self.funcs.len())
                .map(|id| {
                    let name = self.funcs[id]
                        .as_ref()
                        .map_or(self.func_names[id].as_str(), |f| f.name.as_str());

                    format!("@{name}.{:x}", self.func_keys[id])
                });

            out.push_str(before);

            if let Some(symbol) = symbol {
                out.push_str(&symbol);
                rest = &after[digits..];
            } else {
                rest = after;
            }
        }

        out.push_str(rest);
        out
    }

    /// The linker symbol of the internal function `id`: its name and its key.
    pub fn func_symbol(&self, id: usize) -> String {
        let name = self.funcs[id].as_ref().map_or("", |f| f.name.as_str());

        format!("{name}.{:x}", self.func_keys[id])
    }

    /// Function `id`'s signature: its lowered body's, or the one it was reserved with.
    pub fn func_sig(&self, id: FuncId) -> Option<&Sig> {
        let i = id.0 as usize;

        match self.funcs.get(i) {
            Some(Some(f)) => Some(&f.sig),
            _ => self.reserved_sigs.get(i)?.as_ref(),
        }
    }

    /// Returns the lowered body of `id`, or `None` while it is only reserved. Panics if `id` was never reserved.
    pub fn func(&self, id: FuncId) -> Option<&Func> {
        self.funcs[id.0 as usize].as_ref()
    }

    /// Appends `global` and returns its id. The global's key comes from what it is (its name,
    /// layout, bytes and what the bytes point at), never from its number; two globals that are
    /// alike in all of it are told apart by the order they were made in.
    pub fn add_global(&mut self, global: Global) -> GlobalId {
        let key = self.claim_global_key(self.global_content_key(&global));

        self.globals.push(global);
        self.global_keys.push(key);
        GlobalId(self.globals.len() as u32 - 1)
    }

    /// Points global `id` at `relocs` and names it again by them. For a global copied from
    /// another program: its pointers can be remapped only after the globals they name are
    /// copied too, which needs `id` already, so it is added with none (`add_global` reads the
    /// keys of the globals its pointers name, and these would be the other program's).
    pub fn set_global_relocs(&mut self, id: GlobalId, relocs: Vec<Reloc>) {
        self.globals[id.0 as usize].relocs = relocs;
        self.rekey_globals(&[id]);
    }

    /// Names `ids` again from their current bytes and pointers, for globals whose content
    /// changed after `add_global` (a pointer the compiler's memory held became a relocation).
    /// A global that points at another of `ids` is keyed after it, so the keys do not depend on
    /// the order of `ids`; one in a cycle sees the other's key as 0.
    pub fn rekey_globals(&mut self, ids: &[GlobalId]) {
        for id in ids {
            self.used_global_keys
                .remove(&self.global_keys[id.0 as usize]);
            self.global_keys[id.0 as usize] = 0;
        }

        let mut seen = crate::fxhash::HashSet::default();

        for &id in ids {
            self.rekey_global(id, &mut seen);
        }
    }

    /// `rekey_globals` for one global, after the globals it points at that are not keyed yet.
    fn rekey_global(&mut self, id: GlobalId, seen: &mut crate::fxhash::HashSet<GlobalId>) {
        if !seen.insert(id) {
            return;
        }

        let targets: Vec<GlobalId> = self.globals[id.0 as usize]
            .relocs
            .iter()
            .filter_map(|reloc| match reloc.target {
                RelocTarget::Global(target) => Some(target),
                _ => None,
            })
            .collect();

        for target in targets {
            if self.global_keys[target.0 as usize] == 0 {
                self.rekey_global(target, seen);
            }
        }

        let content = self.global_content_key(&self.globals[id.0 as usize]);

        self.global_keys[id.0 as usize] = self.claim_global_key(content);
    }

    /// The key for a global whose content key is `content`: that key, or the next free one
    /// when an alike global has it.
    fn claim_global_key(&mut self, content: u64) -> u64 {
        let mut key = content;

        if !self.used_global_keys.insert(key) {
            // Alike globals are counted, so the nth is found in one step, not n.
            let alike = self.alike_globals.entry(content).or_insert(0);

            loop {
                *alike += 1;
                key = content.wrapping_add(alike.wrapping_mul(0x9e37_79b9_7f4a_7c15));

                if self.used_global_keys.insert(key) {
                    break;
                }
            }
        }

        key
    }

    fn global_content_key(&self, g: &Global) -> u64 {
        use std::hash::Hasher;

        let mut h = crate::fxhash::FxHasher::default();

        h.write(g.name.as_bytes());
        h.write_u64(g.size);
        h.write_u64(g.align);
        // Large data is sampled (its length, the ends and a stride): the key only has to make
        // alike globals rare, and `add_global` separates the ones it does not.
        h.write_u64(g.init.len() as u64);

        if g.init.len() <= 256 {
            h.write(&g.init);
        } else {
            let (head, rest) = g.init.split_at(96);
            let (_, tail) = rest.split_at(rest.len() - 96);

            h.write(head);
            h.write(tail);

            for word in g.init.chunks(g.init.len() / 8).take(8) {
                h.write(&word[..word.len().min(8)]);
            }
        }

        h.write_u8(u8::from(g.read_only));
        h.write(g.export.as_deref().unwrap_or("").as_bytes());
        h.write(g.section.as_deref().unwrap_or("").as_bytes());

        for reloc in &g.relocs {
            h.write_u64(reloc.offset);

            match reloc.target {
                RelocTarget::Global(id) => h.write_u64(self.global_keys[id.0 as usize]),
                RelocTarget::Func(id) => h.write_u64(self.func_keys[id.0 as usize]),
                RelocTarget::Foreign(id) => {
                    h.write(self.foreigns[id.0 as usize].symbol.as_bytes());
                }
            }

            h.write_i64(reloc.addend);
        }

        h.finish()
    }

    /// The linker name of global `id` unless it is exported: `{name}.{key}`.
    pub fn global_symbol(&self, id: usize) -> String {
        format!("{}.{:016x}", self.globals[id].name, self.global_keys[id])
    }

    /// Appends `foreign` and returns its id.
    pub fn add_foreign(&mut self, foreign: Foreign) -> ForeignId {
        self.foreigns.push(foreign);
        ForeignId(self.foreigns.len() as u32 - 1)
    }

    /// Which foreign symbols a function calls or takes the address of, or a global's initializer
    /// points at. A backend declares only these: the Microsoft linkers fail on an undefined
    /// symbol nothing refers to when no library defines it.
    pub fn referenced_foreigns(&self) -> Vec<bool> {
        let mut used = vec![false; self.foreigns.len()];
        let mut mark = |id: ForeignId| {
            if let Some(u) = used.get_mut(id.0 as usize) {
                *u = true;
            }
        };

        for inst in self
            .funcs
            .iter()
            .flatten()
            .flat_map(|f| &f.blocks)
            .flat_map(|b| &b.insts)
        {
            match inst {
                Inst::Call(call) => {
                    if let Callee::Foreign(id) = call.callee {
                        mark(id);
                    }
                }
                Inst::ForeignAddr {
                    foreign, ..
                } => mark(*foreign),
                _ => {}
            }
        }

        for reloc in self.globals.iter().flat_map(|g| &g.relocs) {
            if let RelocTarget::Foreign(id) = reloc.target {
                mark(id);
            }
        }

        used
    }
}
