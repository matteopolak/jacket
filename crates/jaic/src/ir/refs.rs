//! The numbers inside a function that mean something outside it: the functions, globals and
//! foreign symbols it names and the files its line markers point at.
//!
//! They are dense numbers of one program, so a function kept for another compile has to have
//! each one written again. The matches here list every instruction, so an instruction that
//! gains such a number cannot be missed.
use super::func::Func;
use super::insts::{Callee, Inst};
use super::{ForeignId, FuncId, Global, GlobalId, RelocTarget};

/// One number of a function that names something outside it.
pub enum Ref<'a> {
    Func(&'a mut FuncId),
    Global(&'a mut GlobalId),
    Foreign(&'a mut ForeignId),
    /// An index into `Program::file_paths`.
    File(&'a mut u32),
}

impl Global {
    /// Adds the functions and globals its value points at to `funcs` and `globals`, once for each
    /// pointer.
    pub fn each_use(&self, funcs: &mut Vec<FuncId>, globals: &mut Vec<u32>) {
        for reloc in &self.relocs {
            match reloc.target {
                RelocTarget::Func(func) => funcs.push(func),
                RelocTarget::Global(global) => globals.push(global.0),
                RelocTarget::Foreign(_) => {}
            }
        }
    }
}

impl Func {
    /// Adds the functions and globals the code names to `funcs` and `globals`, once for each use.
    pub fn each_use(&self, funcs: &mut Vec<FuncId>, globals: &mut Vec<u32>) {
        for inst in self.blocks.iter().flat_map(|block| &block.insts) {
            match inst {
                Inst::Call(call) => {
                    if let Callee::Func(func) = call.callee {
                        funcs.push(func);
                    }
                }
                Inst::FuncAddr {
                    func, ..
                } => funcs.push(*func),
                Inst::GlobalAddr {
                    global, ..
                } => globals.push(global.0),
                _ => {}
            }
        }
    }

    /// Calls `visit` with each outside number of the function, to read or write. Stops at the
    /// first `false` and answers it. A function with native debug information is not
    /// visited: its records name types by key, which this does not map, so it answers `false`.
    pub fn visit_refs(&mut self, mut visit: impl FnMut(Ref<'_>) -> bool) -> bool {
        if self.debug.is_some() {
            return false;
        }

        if !visit(Ref::File(&mut self.source_file)) {
            return false;
        }

        if let Some(trace) = &mut self.trace
            && !visit(Ref::File(&mut trace.file))
        {
            return false;
        }

        for block in &mut self.blocks {
            for inst in &mut block.insts {
                let kept = match inst {
                    Inst::GlobalAddr {
                        global, ..
                    } => visit(Ref::Global(global)),
                    Inst::FuncAddr {
                        func, ..
                    } => visit(Ref::Func(func)),
                    Inst::ForeignAddr {
                        foreign, ..
                    } => visit(Ref::Foreign(foreign)),
                    Inst::Call(call) => match &mut call.callee {
                        Callee::Func(f) => visit(Ref::Func(f)),
                        Callee::Foreign(f) => visit(Ref::Foreign(f)),
                        Callee::Indirect(..) => true,
                    },
                    Inst::Loc {
                        file, ..
                    } => visit(Ref::File(file)),
                    Inst::IConst {
                        ..
                    }
                    | Inst::FConst {
                        ..
                    }
                    | Inst::Bin {
                        ..
                    }
                    | Inst::Un {
                        ..
                    }
                    | Inst::Cmp {
                        ..
                    }
                    | Inst::Conv {
                        ..
                    }
                    | Inst::SlotAddr {
                        ..
                    }
                    | Inst::Load {
                        ..
                    }
                    | Inst::Store {
                        ..
                    }
                    | Inst::PtrAdd {
                        ..
                    }
                    | Inst::Copy {
                        ..
                    }
                    | Inst::Zero {
                        ..
                    }
                    | Inst::Vector {
                        ..
                    }
                    | Inst::Intrinsic(_)
                    | Inst::Asm(_) => true,
                };

                if !kept {
                    return false;
                }
            }
        }

        true
    }

    /// Calls `visit` with the kind and number of each function, global, foreign symbol and file
    /// the instructions name, without changing the function. Answers `false`, visiting nothing,
    /// for a function with native debug information, as [`Func::visit_refs`] does.
    ///
    /// ```ignore
    /// let mut calls = Vec::new();
    /// func.each_ref(|kind, n| if kind == RefKind::Func { calls.push(n) });
    /// ```
    pub fn each_ref(&self, mut visit: impl FnMut(RefKind, u32)) -> bool {
        /// A hasher that keeps nothing.
        struct Nothing;

        impl std::hash::Hasher for Nothing {
            fn write(&mut self, _: &[u8]) {
            }

            fn finish(&self) -> u64 {
                0
            }
        }

        if self.debug.is_some() {
            return false;
        }

        self.hash_with_refs(&mut Nothing, |kind, n| {
            visit(kind, n);
            n
        });
        true
    }

    /// Hashes everything of the function that its native code depends on, for a backend's
    /// function cache: the signature, the slots, the body ([`Func::hash_with_refs`], which
    /// `number` is for), and the positions debug information is made from. The names, types and
    /// files of variables are not hashed: a cache keeps where each variable lives, and the rest
    /// is written from the function of this compile. Nor is anything that says where the
    /// function was numbered.
    pub fn hash_code<H: std::hash::Hasher>(
        &self,
        state: &mut H,
        number: impl FnMut(RefKind, u32) -> u32,
    ) {
        use std::hash::Hash;

        self.sig.hash(state);

        for slot in &self.slots {
            (slot.size, slot.align).hash(state);
        }

        self.vals.hash(state);
        self.null_checks.hash(state);
        self.trusted.hash(state);
        self.hash_with_refs(state, number);

        if let Some(debug) = self.debug.as_deref() {
            debug.scopes.len().hash(state);

            for scope in &debug.scopes {
                (scope.parent, scope.line, scope.col).hash(state);
            }

            for var in &debug.vars {
                (
                    var.addr,
                    var.arg,
                    var.indirect,
                    var.scope,
                    var.line,
                    var.col,
                )
                    .hash(state);
            }
        }
    }

    /// Writes the function's instructions and terminators to `state` as `Hash` would, with each
    /// number outside the function replaced by what `number` says for it, so the same function
    /// in a program that numbered things otherwise writes the same bytes. Unlike
    /// [`Func::visit_refs`] it changes nothing, so the function need not be copied, and it
    /// reads the function with native debug information too.
    pub fn hash_with_refs<H: std::hash::Hasher>(
        &self,
        state: &mut H,
        number: impl FnMut(RefKind, u32) -> u32,
    ) {
        self.hash_body(state, true, number);
    }

    /// [`Func::hash_with_refs`] with the line markers left out, so code that only moved in its
    /// file writes the same bytes.
    pub fn hash_without_lines<H: std::hash::Hasher>(
        &self,
        state: &mut H,
        number: impl FnMut(RefKind, u32) -> u32,
    ) {
        self.hash_body(state, false, number);
    }

    fn hash_body<H: std::hash::Hasher>(
        &self,
        state: &mut H,
        lines: bool,
        mut number: impl FnMut(RefKind, u32) -> u32,
    ) {
        use std::hash::Hash;

        for block in &self.blocks {
            for inst in &block.insts {
                match inst {
                    Inst::GlobalAddr {
                        dst,
                        global,
                    } => {
                        std::mem::discriminant(inst).hash(state);
                        dst.hash(state);
                        number(RefKind::Global, global.0).hash(state);
                    }
                    Inst::FuncAddr {
                        dst,
                        func,
                    } => {
                        std::mem::discriminant(inst).hash(state);
                        dst.hash(state);
                        number(RefKind::Func, func.0).hash(state);
                    }
                    Inst::ForeignAddr {
                        dst,
                        foreign,
                    } => {
                        std::mem::discriminant(inst).hash(state);
                        dst.hash(state);
                        number(RefKind::Foreign, foreign.0).hash(state);
                    }
                    Inst::Call(call) => {
                        std::mem::discriminant(inst).hash(state);
                        call.results.hash(state);

                        match &call.callee {
                            Callee::Func(f) => (0_u8, number(RefKind::Func, f.0)).hash(state),
                            Callee::Foreign(f) => (1_u8, number(RefKind::Foreign, f.0)).hash(state),
                            Callee::Indirect(value, sig) => (2_u8, value, sig).hash(state),
                        }

                        call.args.hash(state);
                    }
                    Inst::Loc {
                        ..
                    } if !lines => {}
                    Inst::Loc {
                        line,
                        col,
                        file,
                        scope,
                    } => {
                        std::mem::discriminant(inst).hash(state);
                        (line, col, number(RefKind::File, *file), scope).hash(state);
                    }
                    Inst::IConst {
                        ..
                    }
                    | Inst::FConst {
                        ..
                    }
                    | Inst::Bin {
                        ..
                    }
                    | Inst::Un {
                        ..
                    }
                    | Inst::Cmp {
                        ..
                    }
                    | Inst::Conv {
                        ..
                    }
                    | Inst::SlotAddr {
                        ..
                    }
                    | Inst::Load {
                        ..
                    }
                    | Inst::Store {
                        ..
                    }
                    | Inst::PtrAdd {
                        ..
                    }
                    | Inst::Copy {
                        ..
                    }
                    | Inst::Zero {
                        ..
                    }
                    | Inst::Vector {
                        ..
                    }
                    | Inst::Intrinsic(_)
                    | Inst::Asm(_) => inst.hash(state),
                }
            }

            block.term.hash(state);
        }
    }
}

/// What kind of thing a number outside a function names (`Func::hash_with_refs`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RefKind {
    Func,
    Global,
    Foreign,
    /// An index into `Program::file_paths`.
    File,
}
