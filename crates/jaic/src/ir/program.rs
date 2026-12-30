//! Globals, foreigns, libraries and the program that owns them.
use std::path::{Path, PathBuf};

use super::func::{DebugGlobal, DebugType, Func, FuncOrigin};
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
#[derive(Clone, Debug, PartialEq, Eq, Hash, jaic_codec::Codec)]
pub struct Reloc {
    pub offset: u64,
    pub target: RelocTarget,
    pub addend: i64,
}

/// What a relocation points at.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, jaic_codec::Codec)]
pub enum RelocTarget {
    Global(GlobalId),
    Func(FuncId),
    Foreign(ForeignId),
}

/// A global variable's storage and initial contents.
#[derive(Clone, Debug, jaic_codec::Codec)]
pub struct Global {
    pub name: String,
    pub size: u64,
    pub align: u64,
    /// Initial bytes (empty = zero-initialized).
    pub init: Vec<u8>,
    /// Pointer fixups applied to `init`.
    pub relocs: Vec<Reloc>,
    pub read_only: bool,
    /// `#program_export` name, if any: the symbol, visible outside the output.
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

impl Library {
    /// The static archive or object next to the declaring file (`name.a`, `libname.a`, `name.o`), for the
    /// targets that link no shared libraries: wasm and freestanding. `None` for a system library.
    #[must_use]
    pub fn static_file(&self) -> Option<PathBuf> {
        if self.system {
            return None;
        }

        let path = Path::new(&self.name);
        let file = path.file_name()?.to_string_lossy().into_owned();
        let dir = Path::new(&self.base_dir).join(path.parent().unwrap_or(Path::new("")));

        [
            format!("{file}.a"),
            format!("lib{file}.a"),
            format!("{file}.o"),
        ]
        .into_iter()
        .map(|name| dir.join(name))
        .find(|p| p.is_file())
    }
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
    /// For a key several functions have asked for, the one the last of them got: where the next
    /// one carries on from. Thousands of `#run`s can ask for one.
    pub alike_funcs: crate::fxhash::HashMap<u64, u64>,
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
    /// Emptied globals, which nothing the program runs uses: output leaves them out
    /// (`output_globals`). Compile-time code makes some that a build reading a cache does not.
    pub omitted_globals: crate::fxhash::HashSet<u32>,
    /// Globals holding the text of one note each, with where the note is written: an editor
    /// compile watches what compile-time code reads them (`interp::note_watch`).
    pub note_globals: crate::fxhash::HashMap<GlobalId, crate::interp::note_watch::NotePlace>,
    /// Globals the compiler makes for its own compile-time work (a run's result, the variables of
    /// a `#modify`, temporary storage) and those of the default allocator. What they hold says
    /// nothing about what the program's code left behind (`Interp::state_changed`).
    pub scratch_globals: crate::fxhash::HashSet<GlobalId>,
    /// Assembly for the whole module (`@Module_Asm` on a string constant), in source order:
    /// reset code and the like, which the program's own symbols name.
    pub module_asm: Vec<String>,
    /// The soft-numbers procedures instantiated for the `float16`, `float128` and `long double`
    /// operations the backend lacks, by name (`ir::soft_routine`): `ir::legalize_func` calls
    /// them in place of the operations.
    pub soft_float_routines: crate::fxhash::HashMap<String, FuncId>,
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
    /// What [`Program::referenced_foreigns`] found before [`Program::take_funcs`] took
    /// the code that says it.
    pub released_references: Option<Vec<bool>>,
}

impl Program {
    /// Takes every function out of the program, to be compiled and put back with
    /// [`Program::restore_funcs`] once [`Func::release_body`] has freed what the compiled code
    /// no longer needs. Which foreign symbols the program uses is read first
    /// ([`Program::referenced_foreigns`] answers as it did from then on), as the bodies say it.
    /// The program cannot be run or compiled from while they are out.
    pub fn take_funcs(&mut self) -> Vec<Option<Func>> {
        self.released_references = Some(self.referenced_foreigns());
        std::mem::take(&mut self.funcs)
    }

    /// Puts back the functions [`Program::take_funcs`] took, in the same order.
    pub fn restore_funcs(&mut self, funcs: Vec<Option<Func>>) {
        self.funcs = funcs;
    }

    /// Frees the globals and the tables that name them, which a backend that has written them
    /// all is the last to read; run [`Program::take_funcs`] first, as the bodies and the
    /// globals' pointers say which foreign symbols the program uses. Nothing reads a global
    /// afterwards, so a [`GlobalId`] no longer names anything.
    pub fn release_globals(&mut self) {
        self.globals = Vec::new();
        self.global_keys = Vec::new();
        self.used_global_keys = crate::fxhash::HashSet::default();
        self.alike_globals = crate::fxhash::HashMap::default();
    }

    /// Gives each function in `keys` (its number and its new key) that key, and names every global
    /// again after the functions it points at. The keys must differ from each other; a key that a
    /// function not in the list has is taken from it, so list every function that has code.
    pub fn rename_funcs(&mut self, keys: Vec<(usize, u64)>) {
        self.used_func_keys = keys.iter().map(|&(_, key)| key).collect();
        self.alike_funcs.clear();

        for (i, key) in keys {
            self.func_keys[i] = key;
        }

        let globals: Vec<GlobalId> = (0..self.globals.len() as u32).map(GlobalId).collect();

        self.alike_globals.clear();
        self.rekey_globals(&globals);
    }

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

        let asked = key;
        let mut key = key;

        if !self.used_func_keys.insert(key) {
            key = self.alike_funcs.get(&asked).copied().unwrap_or(asked);

            while !self.used_func_keys.insert(key) {
                key = key.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29) ^ 1;
            }

            self.alike_funcs.insert(asked, key);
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

    /// What each function is, in terms that mean the same in every compile: its name,
    /// its signature, and which of the functions that have both it is in the order they were made.
    /// `Program::func_keys` would do as an identity, but it holds the position of the declaration, so
    /// an edit above a function would make it, and every function that calls it, a different one.
    /// The same function in another compile may be another number, which only costs a hit; two
    /// functions of one compile are never the same number.
    pub fn func_identities(&self) -> Vec<u64> {
        use std::hash::Hash;

        let mut made: crate::fxhash::HashMap<u128, u64> = crate::fxhash::HashMap::default();

        (0..self.funcs.len())
            .map(|i| {
                let mut print = crate::fingerprint::Fingerprint::new("function identity");

                self.func_names[i].hash(&mut print);
                self.func_sig(FuncId(i as u32)).hash(&mut print);

                let count = made.entry(print.finish128()).or_insert(0);

                if self.funcs[i].is_some() {
                    *count += 1;
                }

                // A function reserved and never lowered is not the one of its name that was.
                (*count, self.funcs[i].is_some()).hash(&mut print);
                print.finish128() as u64
            })
            .collect()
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

    /// Names the globals that are alike in all of their content by what uses them, not by the
    /// order they were made in. `add_global` tells such globals apart by creation order, which a
    /// cache that makes things in another order would change; once every function is lowered,
    /// the members of each class are put in the order of the keys of the functions (and globals)
    /// that refer to them and named again in that order. Members that nothing tells apart (the
    /// same content, the same users) are interchangeable, so their order shows nowhere. The
    /// globals that point at no global are settled first; one that holds a pointer is keyed by
    /// the keys of the globals it points at, so those are named again, layer by layer, once
    /// what they point at is settled.
    pub fn settle_global_keys(&mut self) {
        if self.alike_globals.is_empty() {
            return;
        }

        let (depth, deepest) = self.global_depths();
        let classes = self.pointer_free_classes();
        let mut wanted: Vec<bool> = depth.iter().map(|&d| d > 0).collect();

        for member in classes.values().flatten() {
            wanted[*member] = true;
        }

        if !wanted.contains(&true) {
            return;
        }

        let users = self.global_users(&depth, &wanted);

        self.settle_pointer_free_globals(classes, &users);
        self.settle_pointing_globals(&depth, deepest, &users);
    }

    /// How far each global is from a global that points at nothing: 0 for one with no pointer to a
    /// global, one more than its deepest target otherwise (a cycle ends where it is met again).
    /// And the greatest depth.
    fn global_depths(&self) -> (Vec<usize>, usize) {
        let count = self.globals.len();
        let mut depth = vec![0usize; count];
        // 0: not looked at, 1: being looked at (a cycle ends here), 2: done.
        let mut state = vec![0u8; count];

        for start in 0..count {
            if state[start] != 0 {
                continue;
            }

            let mut stack = vec![(start, 0usize)];

            state[start] = 1;

            while let Some(&mut (g, ref mut next)) = stack.last_mut() {
                if let Some(reloc) = self.globals[g].relocs.get(*next) {
                    *next += 1;

                    let RelocTarget::Global(t) = reloc.target else {
                        continue;
                    };
                    let t = t.0 as usize;

                    if state[t] == 0 {
                        state[t] = 1;
                        stack.push((t, 0));
                    } else if state[t] == 2 {
                        depth[g] = depth[g].max(depth[t] + 1);
                    }
                } else {
                    state[g] = 2;
                    stack.pop();

                    if let Some(&(parent, _)) = stack.last() {
                        depth[parent] = depth[parent].max(depth[g] + 1);
                    }
                }
            }
        }

        let deepest = depth.iter().copied().max().unwrap_or(0);

        (depth, deepest)
    }

    /// What tells each global that `wanted` marks apart from the globals alike in all of its
    /// content, whatever order they were made in, as one hash: the functions that use it, and
    /// where, and the hash of every global that points at it, with the place of the pointer. 0
    /// for a global without users. A global's own key is no help, since the keys of alike
    /// globals are what is being settled. `depth` is [`Program::global_depths`]; a pointer back
    /// up a cycle is not followed.
    fn global_users(&self, depth: &[usize], wanted: &[bool]) -> Vec<u64> {
        use std::hash::{Hash, Hasher};

        let mut users = self.global_users_from_code(wanted);
        let mut hashes = vec![0; self.globals.len()];
        let mut order: Vec<usize> = (0..self.globals.len()).filter(|&g| wanted[g]).collect();

        // A global's list is complete once every global above it has been passed down.
        order.sort_by_key(|&g| std::cmp::Reverse(depth[g]));

        for g in order {
            let mut list = std::mem::take(&mut users[g]);

            if list.is_empty() {
                continue;
            }

            list.sort_unstable();
            list.dedup();

            let mut h = crate::fxhash::FxHasher::default();

            list.hash(&mut h);
            hashes[g] = h.finish();

            for reloc in &self.globals[g].relocs {
                let RelocTarget::Global(target) = reloc.target else {
                    continue;
                };
                let t = target.0 as usize;

                if !wanted[t] || depth[t] >= depth[g] {
                    continue;
                }

                let mut h = crate::fxhash::FxHasher::default();

                h.write_u64(reloc.offset);
                h.write_i64(reloc.addend);
                users[t].push((hashes[g], h.finish()));
            }
        }

        hashes
    }

    /// The keys of the functions that refer to each global that `wanted` marks. Code that only ran at compile time
    /// is not part of the output, and a body kept from an earlier compile does not make it
    /// again: it does not tell globals apart.
    fn global_users_from_code(&self, wanted: &[bool]) -> Vec<Vec<(u64, u64)>> {
        let mut users: Vec<Vec<(u64, u64)>> = vec![Vec::new(); self.globals.len()];

        for (f, func) in self.funcs.iter().enumerate() {
            let Some(func) = func else {
                continue;
            };

            if func.origin != FuncOrigin::Procedure {
                continue;
            }

            // Where in the function it is used tells apart two globals that one function uses.
            for (b, block) in func.blocks.iter().enumerate() {
                for (i, inst) in block.insts.iter().enumerate() {
                    if let Inst::GlobalAddr {
                        global, ..
                    } = inst
                        && wanted[global.0 as usize]
                    {
                        users[global.0 as usize]
                            .push((self.func_keys[f], ((b as u64) << 32) | i as u64));
                    }
                }
            }
        }

        users
    }

    /// The globals that point at no global, by content: the classes of more than one, and a lone
    /// global that does not hold its content's own key.
    fn pointer_free_classes(&self) -> crate::fxhash::HashMap<u64, Vec<usize>> {
        let mut classes: crate::fxhash::HashMap<u64, Vec<usize>> =
            crate::fxhash::HashMap::default();

        for (i, g) in self.globals.iter().enumerate() {
            if !g
                .relocs
                .iter()
                .any(|r| matches!(r.target, RelocTarget::Global(_)))
            {
                classes
                    .entry(self.global_content_key(g))
                    .or_default()
                    .push(i);
            }
        }

        // A lone global is left alone only while it holds its content's own key; one that was
        // told apart from a twin that has since gone must take that key.
        classes.retain(|content, members| {
            members.len() > 1 || self.global_keys[members[0]] != *content
        });
        classes
    }

    fn settle_pointer_free_globals(
        &mut self,
        mut classes: crate::fxhash::HashMap<u64, Vec<usize>>,
        users: &[u64],
    ) {
        if classes.is_empty() {
            return;
        }

        let mut contents: Vec<u64> = classes.keys().copied().collect();

        contents.sort_unstable();

        for content in contents {
            let mut members = classes.remove(&content).unwrap_or_default();

            members.sort_by(|&a, &b| users[a].cmp(&users[b]).then(a.cmp(&b)));

            for &m in &members {
                self.used_global_keys.remove(&self.global_keys[m]);
            }

            self.alike_globals.remove(&content);

            for &m in &members {
                self.global_keys[m] = self.claim_global_key(content);
            }
        }
    }

    /// Names the globals that hold pointers to other globals again, the ones that point at
    /// nothing but data first: a global's key is made of its targets' keys, so it is only right
    /// once they are. Members of a class are told apart by the functions that use them.
    fn settle_pointing_globals(&mut self, depth: &[usize], deepest: usize, users: &[u64]) {
        let count = self.globals.len();

        if deepest == 0 {
            return;
        }

        for layer in 1..=deepest {
            let mut classes: crate::fxhash::HashMap<u64, Vec<usize>> =
                crate::fxhash::HashMap::default();

            for i in (0..count).filter(|&i| depth[i] == layer) {
                classes
                    .entry(self.global_content_key(&self.globals[i]))
                    .or_default()
                    .push(i);
            }

            let mut contents: Vec<u64> = classes.keys().copied().collect();

            contents.sort_unstable();

            for content in &contents {
                for &m in &classes[content] {
                    self.used_global_keys.remove(&self.global_keys[m]);
                }
            }

            for content in contents {
                let mut members = classes.remove(&content).unwrap_or_default();

                members.sort_by(|&a, &b| users[a].cmp(&users[b]).then(a.cmp(&b)));
                self.alike_globals.remove(&content);

                for &m in &members {
                    self.global_keys[m] = self.claim_global_key(content);
                }
            }
        }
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

    /// [`Self::add_global`] for one in `scratch_globals`.
    pub fn add_scratch_global(&mut self, global: Global) -> GlobalId {
        let id = self.add_global(global);

        self.scratch_globals.insert(id);
        id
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
    /// Gives up the keys of the globals `live` does not mark, so a live twin can take one.
    pub fn release_dead_global_keys(&mut self, live: &[bool]) {
        for (id, _) in live.iter().enumerate().filter(|(_, live)| !**live) {
            self.used_global_keys.remove(&self.global_keys[id]);
            self.global_keys[id] = 0;
        }
    }

    /// Names the globals `live` does not mark again from what they hold now, after they were
    /// emptied.
    pub fn name_emptied_globals(&mut self, live: &[bool]) {
        for (id, _) in live.iter().enumerate().filter(|(_, live)| !**live) {
            let content = self.global_content_key(&self.globals[id]);

            self.global_keys[id] = self.claim_global_key(content);
        }
    }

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

    /// The numbers of the globals that output holds, in the order to declare and lay them out:
    /// by key. A build that takes code from a cache numbers its globals differently from the
    /// build that made it, but keys them alike, so both write the same bytes.
    #[must_use]
    pub fn output_globals(&self) -> Vec<usize> {
        let mut order: Vec<usize> = (0..self.globals.len())
            .filter(|&i| !self.omitted_globals.contains(&(i as u32)))
            .collect();

        order.sort_unstable_by_key(|&i| (self.global_keys.get(i).copied().unwrap_or(0), i));
        order
    }

    /// Whether `#program_export` marks a procedure or variable of the program.
    #[must_use]
    pub fn exports_symbols(&self) -> bool {
        self.globals.iter().any(|g| g.export.is_some())
            || self
                .funcs
                .iter()
                .flatten()
                .any(|f| matches!(f.linkage, super::Linkage::Export(_)))
    }

    /// The variable exported as `name`.
    #[must_use]
    pub fn exported_global(&self, name: &str) -> Option<GlobalId> {
        self.globals
            .iter()
            .position(|g| g.export.as_deref() == Some(name))
            .map(|i| GlobalId(i as u32))
    }

    /// Makes `#elsewhere` data of a name the program itself exports that variable, as a linker
    /// would: a backend could only declare one symbol of the name.
    pub fn bind_exported_globals(&mut self) {
        let bound: Vec<Option<GlobalId>> = self
            .foreigns
            .iter()
            .map(|f| f.is_data.then(|| self.exported_global(&f.symbol)).flatten())
            .collect();

        if bound.iter().all(Option::is_none) {
            return;
        }

        for inst in self
            .funcs
            .iter_mut()
            .flatten()
            .flat_map(|f| &mut f.blocks)
            .flat_map(|b| &mut b.insts)
        {
            if let Inst::ForeignAddr {
                dst,
                foreign,
            } = *inst
                && let Some(global) = bound[foreign.0 as usize]
            {
                *inst = Inst::GlobalAddr {
                    dst,
                    global,
                };
            }
        }

        for reloc in self.globals.iter_mut().flat_map(|g| &mut g.relocs) {
            if let RelocTarget::Foreign(foreign) = reloc.target
                && let Some(global) = bound[foreign.0 as usize]
            {
                reloc.target = RelocTarget::Global(global);
            }
        }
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
        if let Some(used) = &self.released_references {
            return used.clone();
        }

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::{Block, Builder, Conv, Inst, Sig};

    #[test]
    fn functions_asking_for_one_key_get_the_keys_of_its_chain() {
        let mut program = Program::default();
        let mut expected = 7_u64;

        for i in 0..100 {
            let id = program.reserve_func(format!("f{i}"), 7);

            assert_eq!(program.func_keys[id.0 as usize], expected);
            // The next one starts here rather than walking the chain from its beginning.
            assert_eq!(
                program.alike_funcs.get(&7).copied(),
                (i > 0).then_some(expected)
            );
            expected = expected.wrapping_mul(0x9e37_79b9_7f4a_7c15).rotate_left(29) ^ 1;
        }
    }

    /// A program of a hundred thousand lines holds millions of instructions, a block for each few
    /// of them and a global for each string literal, all until the backend has written the object.
    /// A change that grows one of these needs to say what it costs per line of source.
    #[test]
    fn the_nodes_of_a_program_stay_small() {
        assert!(
            size_of::<Inst>() <= 24,
            "Inst is {} bytes",
            size_of::<Inst>()
        );
        assert!(
            size_of::<Block>() <= 72,
            "Block is {} bytes",
            size_of::<Block>()
        );
        assert!(
            size_of::<Global>() <= 144,
            "Global is {} bytes",
            size_of::<Global>()
        );
    }

    fn table() -> Global {
        Global {
            name: "table".into(),
            size: 8,
            align: 8,
            init: vec![1, 2, 3, 4, 5, 6, 7, 8],
            relocs: Vec::new(),
            read_only: false,
            export: None,
            section: None,
        }
    }

    /// Adds function `i`, which uses `global`.
    fn add_user(program: &mut Program, i: usize, global: GlobalId) {
        let sig = Sig {
            params: Vec::new(),
            returns: Vec::new(),
            conv: Conv::Jai,
            c_varargs: false,
            c_fixed: 0,
            c_abi: None,
        };
        let id = program.reserve_func(format!("f{i}"), 0x1000 + i as u64);
        let mut b = Builder::new(format!("f{i}"), sig);

        b.global_addr(global);
        b.ret(Vec::new());
        program.funcs[id.0 as usize] = Some(b.finish());
    }

    /// Two functions, each with a table of its own that is alike in name, size and bytes. The
    /// tables are made in `order` (`[0, 1]`: the first function's first). Returns the key each
    /// function's table has.
    fn keys_of_tables(order: [usize; 2]) -> [u64; 2] {
        let mut program = Program::default();
        let mut ids = [GlobalId(0); 2];

        for i in order {
            ids[i] = program.add_global(table());
        }

        for (i, global) in ids.into_iter().enumerate() {
            add_user(&mut program, i, global);
        }

        program.settle_global_keys();
        [
            program.global_keys[ids[0].0 as usize],
            program.global_keys[ids[1].0 as usize],
        ]
    }

    /// Globals alike in all of their content are named by who uses them, so the table of a
    /// function is called the same whichever table was made first.
    #[test]
    fn alike_globals_are_named_by_their_users_not_by_creation_order() {
        let forward = keys_of_tables([0, 1]);
        let backward = keys_of_tables([1, 0]);

        assert_ne!(forward[0], forward[1], "the two tables are told apart");
        assert_eq!(forward, backward);
    }

    /// Two functions, each using an `outer` global that points at a `table` of its own. The
    /// tables are alike in everything, and so are the outers apart from what they point at: only
    /// the functions tell the chains apart. Made in `order`; returns the key of each chain's
    /// table and outer.
    fn keys_of_chains(order: [usize; 2]) -> [[u64; 2]; 2] {
        let mut program = Program::default();
        let mut tables = [GlobalId(0); 2];
        let mut outers = [GlobalId(0); 2];

        for i in order {
            tables[i] = program.add_global(table());
        }

        for i in order {
            outers[i] = program.add_global(Global {
                name: "outer".into(),
                size: 8,
                align: 8,
                init: vec![0; 8],
                relocs: vec![Reloc {
                    offset: 0,
                    target: RelocTarget::Global(tables[i]),
                    addend: 0,
                }],
                read_only: false,
                export: None,
                section: None,
            });
        }

        for (i, global) in outers.into_iter().enumerate() {
            add_user(&mut program, i, global);
        }

        program.settle_global_keys();
        [0, 1].map(|i| {
            [
                program.global_keys[tables[i].0 as usize],
                program.global_keys[outers[i].0 as usize],
            ]
        })
    }

    /// A global that holds a pointer is named by the functions that use it, or that use the globals
    /// pointing at it, and not by the order it was made in.
    #[test]
    fn alike_globals_that_hold_pointers_are_named_by_their_users_not_by_creation_order() {
        let forward = keys_of_chains([0, 1]);
        let backward = keys_of_chains([1, 0]);

        assert_ne!(forward[0], forward[1], "the two chains are told apart");
        assert_ne!(
            forward[0][0], forward[1][0],
            "the two tables are told apart"
        );
        assert_ne!(
            forward[0][1], forward[1][1],
            "the two outers are told apart"
        );
        assert_eq!(forward, backward);
    }

    /// Sixty-four layers of two globals, both of a layer pointing at both of the next, have 2^64
    /// paths to the last layer; naming them takes one step for each pointer.
    #[test]
    fn globals_reached_by_many_paths_are_named_once_for_each_pointer() {
        let mut program = Program::default();
        let mut below = [0, 1].map(|_| program.add_global(table()));

        for _ in 0..64 {
            below = [0, 1].map(|_| {
                program.add_global(Global {
                    size: 16,
                    init: vec![0; 16],
                    relocs: [0, 1]
                        .map(|i| Reloc {
                            offset: i as u64 * 8,
                            target: RelocTarget::Global(below[i]),
                            addend: 0,
                        })
                        .to_vec(),
                    ..table()
                })
            });
        }

        for (i, global) in below.into_iter().enumerate() {
            add_user(&mut program, i, global);
        }

        program.settle_global_keys();

        let keys: crate::fxhash::HashSet<u64> = program.global_keys.iter().copied().collect();

        assert_eq!(keys.len(), program.globals.len());
    }
}
