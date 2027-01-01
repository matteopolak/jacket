//! Operands and the per-procedure lowering context.
pub(crate) use super::frames::{
    CleanupMark, DeferAction, DeferEntry, InsertReplacements, LoopFrame, LoopRemove,
};
pub(crate) use super::origin::Origin;
use super::scope::BuiltinProc;
use super::value::{LibraryId, PolyStructId};
use super::{
    Arc, Compiler, FileId, HashMap, HashSet, ModuleId, ProcId, ProcTypeParams, Result, ScopeId,
    Span, Sym, TypeId, Value, ast, err, ir, procs,
};
use crate::diagnostics::{Code, Diagnostic};
use crate::ir::{Builder, Ty, Val};
use crate::types::{ArrayKind, TypeKind};

/// Result of checking an expression.
#[derive(Clone, Debug)]
pub enum Operand {
    /// A callable value/place paired with its selected lexical header. This
    /// annotation is compile-time information and does not change the ABI.
    Callable {
        operand: Box<Operand>,
        parameters: Arc<ProcTypeParams>,
    },
    /// A runtime value. Scalars live in the register; memory-class types
    /// (structs, arrays, strings, Any) are represented by the address of a
    /// read-only copy.
    Value {
        ty: TypeId,
        val: Val,
    },
    /// An addressable location.
    Place {
        ty: TypeId,
        addr: Val,
    },
    /// A compile-time constant. `untyped` literals adapt to their context.
    Const {
        ty: TypeId,
        value: Value,
        untyped: bool,
        origin: Origin,
    },
    Type(TypeId),
    /// Candidates for a call (overload set).
    Procs(Vec<ProcId>),
    PolyStruct(PolyStructId),
    Module(ModuleId),
    Builtin(BuiltinProc),
    Library(LibraryId),
    /// Results of a multi-value call.
    Multi(Vec<Operand>),
    Void,
}

impl Operand {
    pub(super) fn with_callable(self, parameters: Option<Arc<ProcTypeParams>>) -> Self {
        match parameters {
            Some(parameters) => Self::Callable {
                operand: Box::new(self.without_callable()),
                parameters,
            },
            None => self,
        }
    }

    pub(crate) fn without_callable(self) -> Self {
        match self {
            Self::Callable {
                operand, ..
            } => *operand,
            other => other,
        }
    }

    pub fn ty(&self) -> TypeId {
        match self {
            Operand::Callable {
                operand, ..
            } => operand.ty(),
            Operand::Value {
                ty, ..
            }
            | Operand::Place {
                ty, ..
            }
            | Operand::Const {
                ty, ..
            } => *ty,
            Operand::Type(_) => TypeId::TYPE,
            Operand::Multi(v) => v.first().map_or(TypeId::VOID, Operand::ty),
            Operand::Void => TypeId::VOID,
            _ => TypeId::COMPILE_TIME,
        }
    }

    pub fn is_const(&self) -> bool {
        if let Operand::Callable {
            operand, ..
        } = self
        {
            return operand.is_const();
        }

        matches!(self, Operand::Const { .. } | Operand::Type(_))
    }

    pub fn const_value(&self) -> Option<Value> {
        match self {
            Operand::Callable {
                operand, ..
            } => operand.const_value(),
            Operand::Const {
                value, ..
            } => Some(value.clone()),
            Operand::Type(t) => Some(Value::Type(*t)),
            _ => None,
        }
    }

    pub fn int(value: i128, ty: TypeId) -> Operand {
        Operand::Const {
            ty,
            value: Value::Int(value),
            untyped: false,
            origin: Origin::Computed,
        }
    }

    /// A constant integer read through a name keeps no spelling, but a named constant may be
    /// written to say which bits it holds. A negative one is a plain signed value, range-checked
    /// like the literal (`X :: -1; cast(u64) X` fails as `cast(u64) -1` does).
    pub(super) fn named_constant(self) -> Operand {
        match self {
            Operand::Const {
                ty,
                value: value @ Value::Int(0..),
                untyped,
                origin: Origin::Run,
            } => Operand::Const {
                ty,
                value,
                untyped,
                origin: Origin::NamedRun,
            },
            Operand::Const {
                ty,
                value: value @ Value::Int(0..),
                untyped,
                origin: Origin::Computed,
            } => Operand::Const {
                ty,
                value,
                untyped,
                origin: Origin::Named,
            },
            other => other,
        }
    }

    /// An untyped `~` of a constant, whether written here or read by name.
    pub(crate) fn is_complement(&self) -> bool {
        matches!(
            self,
            Operand::Const {
                untyped: true,
                origin,
                ..
            } if origin.is_complement()
        )
    }

    /// An untyped integer constant compile-time code computed (see [`Origin::Run`]).
    pub fn has_own_type(&self) -> bool {
        matches!(
            self,
            Operand::Const {
                untyped: true,
                origin: Origin::Run | Origin::NamedRun,
                ..
            }
        )
    }

    /// The operand is a constant that may stand for a bit pattern (see [`Origin::bit_pattern`]).
    pub fn bit_pattern(&self) -> bool {
        match self {
            Operand::Callable {
                operand, ..
            } => operand.bit_pattern(),
            Operand::Const {
                origin, ..
            } => origin.bit_pattern(),
            _ => false,
        }
    }

    /// The same for an explicit `cast` (see [`Origin::cast_bit_pattern`]).
    pub fn cast_bit_pattern(&self) -> bool {
        match self {
            Operand::Callable {
                operand, ..
            } => operand.cast_bit_pattern(),
            Operand::Const {
                origin, ..
            } => origin.cast_bit_pattern(),
            _ => false,
        }
    }

    pub fn untyped_int(value: i128) -> Operand {
        Operand::Const {
            ty: TypeId::S64,
            value: Value::Int(value),
            untyped: true,
            origin: Origin::Computed,
        }
    }

    pub fn bool(value: bool) -> Operand {
        Operand::Const {
            ty: TypeId::BOOL,
            value: Value::Bool(value),
            untyped: false,
            origin: Origin::Computed,
        }
    }
}

/// Why a local cannot be assigned to.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Immutable {
    /// An aggregate procedure argument.
    Argument,
    /// The iterator of a by-value `for` over aggregate elements.
    Iterator,
}

/// State for lowering one procedure body (or a compile-time thunk).
pub struct FnCtx {
    pub b: Builder,
    /// `inline` or `no_inline` written before the call being lowered, until its instruction
    /// takes it.
    pub(in crate::sema) call_hint: ir::InlineHint,
    /// The arguments of the call being resolved that are evaluated once it is chosen
    /// (`calls/order.rs`).
    pub(in crate::sema) postponed_args: Vec<usize>,
    /// The removal flags of the loops being lowered that a `remove` reads.
    pub(in crate::sema) removes: Vec<ir::Val>,
    pub(crate) lifetimes: Option<Box<crate::ide::lifetimes::LifetimeRecording>>,
    pub(crate) lifetime_nonuses: [Option<Span>; 2],
    pub(crate) lifetime_comparing: bool,
    pub(crate) lifetime_metadata_base: Option<Span>,
    pub proc: Option<ProcId>,
    /// While a macro used in a struct body is expanded: the members it adds.
    pub(in crate::sema) struct_members: Option<Box<super::structs::ExpandedMembers>>,
    /// Lexical owner of checked compile-time expressions outside a procedure body.
    pub expression_scope: Option<ScopeId>,
    pub(in crate::sema) expression_code: Option<usize>,
    /// Where the typed tree records what is checked now; `None`: the unit's own first frame
    /// (`Compiler::typed_place`).
    pub(in crate::sema) typed: Option<super::typed::Place>,
    /// While a `` `defer `` of a macro runs after the macro: the macro, whose body it is part of.
    pub(in crate::sema) deferred_macro: Option<ProcId>,
    /// While a deferred statement is checked: how many macro expansions it started inside. A
    /// `return` that leaves it, from that level or above, is refused.
    pub(in crate::sema) deferred_level: Option<usize>,
    pub runtime_storage_constants: Vec<i64>,
    /// The stack copies lowering made to give a constant an address (`Compiler::spill_temporary`),
    /// with the expression each holds: their addresses must not leave the procedure
    /// (`Compiler::check_temporaries`).
    pub temporaries: Vec<(ir::SlotId, Span)>,
    /// Current `context` pointer (absent in #`c_call/#no_context` code).
    context: Option<Val>,
    /// The slot the running context lives in, made on first use (`context_slot`).
    context_slot: Option<Val>,
    /// The context the slot holds on entry, when it arrives as a parameter
    /// (`take_context_param`): a body that never reads or replaces it needs no slot.
    entry_context: Option<Val>,
    pub return_types: Vec<TypeId>,
    /// Set while a block lambda's body is checked to find its result type: the type of the
    /// first value it returns.
    pub(super) inferred_return: Option<Option<TypeId>>,
    /// Out-pointers for aggregate results, by result index.
    pub return_outs: Vec<Option<Val>>,
    /// Named result slots (`-> (x: int)`), by result index.
    pub named_results: Vec<Option<Val>>,
    pub defers: Vec<DeferEntry>,
    /// Live cleanup marks by serial, with the scope each is the lifetime of; serial 0 stands for
    /// the body itself and has no entry.
    cleanup_marks: Vec<(
        usize,
        Option<ScopeId>,
        std::sync::Weak<std::sync::atomic::AtomicUsize>,
    )>,
    next_cleanup_mark: usize,
    pub loops: Vec<LoopFrame>,
    /// Locals that cannot be assigned to, by storage address.
    pub immutable: Vec<(Val, Immutable)>,
    pub file: FileId,
    /// Set when the body runs only at compile time.
    pub compile_time: bool,
    /// Set while a constant is being evaluated: reading a variable is an error, with this
    /// text as the start of the message (`#run` bodies get their own context and may read).
    pub constant_only: Option<&'static str>,
    /// Macro expansion stack: (caller scope, return block, result slots, defer depth).
    pub macros: Vec<MacroFrame>,
    /// An expansion went too deep: every expansion fails at once until the outermost one
    /// returns, so a body that expands itself twice cannot keep a recovering check busy for
    /// 2^depth expansions.
    pub macro_overflow: bool,
    /// `#insert (break=..., continue=..., remove=...) body` of `for_expansion` macros being
    /// expanded (innermost last).
    pub insert_replacements: Vec<InsertReplacements>,
    /// Loop body handed to the next `for_expansion` macro expansion.
    pub pending_for_body: Option<ForBody>,
    /// The procedure the last resolved call chose, for the type of its callee expression.
    pub(crate) last_called: Option<ProcId>,
    /// An expression (by address) that is used twice and runs once: what checking it the first
    /// time gave, for the second use (the `ifx` without `then`).
    pub(in crate::sema) reused: Option<(usize, Option<Operand>)>,
    /// Checking only for the type of an expression (`type_of`, `size_of`): no code is kept, so
    /// names that only exist as types, such as the fields of a struct being laid out, resolve.
    pub type_only: bool,
    /// Scope backtick names resolve in outside a macro (while a `` `defer `` runs).
    pub backtick_scope: Option<ScopeId>,
    /// Block constants already declared ahead of their statement (`check_block_stmts`), per block scope (a
    /// macro body expanded twice declares its constants in each expansion).
    pub hoisted_consts: crate::fxhash::HashSet<(ScopeId, ast::AstId)>,
    /// The checks turned off by `#no_abc` / `#no_aoc` on the procedure, an enclosing block or a loop.
    pub checks_off: ast::CheckBits,
    /// Debug scope index of each sema scope seen so far (`debug_info.rs`).
    pub debug_scopes: crate::fxhash::HashMap<ScopeId, u32>,
    /// The scope each macro expansion was called from, so its lexical block nests in the caller's.
    pub debug_macro_callers: crate::fxhash::HashMap<ScopeId, ScopeId>,
    /// The branch each `#if` statement of the body took, by statement span (`flow.rs`).
    /// A macro expanded in the body returned from it (a backtick `return`): the shape of the
    /// body no longer says whether every path returns.
    pub macro_returned: bool,
    /// The macro depth at which code written in the macro's caller is being inserted: a
    /// `return` there leaves the caller, like a backtick `return`.
    pub caller_code_macros: Option<usize>,
    pub static_taken: crate::fxhash::HashMap<Span, bool>,
}

#[derive(Clone)]
pub struct MacroFrame {
    pub caller_scope: ScopeId,
    pub exit_block: ir::BlockId,
    pub result_slots: Vec<(TypeId, Val)>,
    /// The result's name and the local that holds it, for the results the header names: a
    /// procedure's named results. `return` values go to `result_slots`, not here.
    pub named_results: Vec<Option<(Sym, Val)>>,
    pub defer_depth: CleanupMark,
    pub caller_cleanup_serial: usize,
    pub loop_depth: usize,
    /// Caller's macro depth for nested backticks.
    pub caller_macro_depth: usize,
    /// For loop bodies inserted from `for_expansion`: name bindings of the loop.
    pub for_body: Option<ForBody>,
    /// What its `return` statements gave so far; `Some(Some(m))`: the macro `m`.
    pub returned: Option<Option<ProcId>>,
    /// The macro being expanded.
    pub proc: ProcId,
    /// The macro's body.
    pub body: Span,
    /// The scope of the statements of the macro's body.
    pub body_scope: ScopeId,
    /// The call being expanded.
    pub call: Span,
}

#[derive(Clone)]
pub struct ForBody {
    /// The actual custom-loop call site; overload selection may record its keyword.
    pub call_span: Span,
    /// The `Code` value standing for the loop body.
    pub code: super::value::CodeId,
    pub body: Arc<ast::Stmt>,
    pub scope: ScopeId,
    pub it_name: Sym,
    pub index_name: Sym,
    /// Where the loop names `it_name` / `index_name`, when it renames them.
    pub name_spans: [Option<Span>; 2],
    /// The iterated expression, where the loop's implicit names are hinted.
    pub iterated: Span,
    /// For a loop inside a macro whose names are written with a backtick
    /// (``for c, `it_index: text``): the macro caller's scope, and which of the two names
    /// the inserted body also declares there.
    pub caller_names: Option<(ScopeId, [bool; 2])>,
    pub label: Option<Sym>,
}

impl FnCtx {
    pub fn context_binding(&self) -> Option<Val> {
        self.context
    }

    /// Restore lexical availability while compiling another control-flow path.
    /// Runtime restoration is emitted by the cleanup action, not this method.
    pub fn restore_context_binding(&mut self, binding: Option<Val>) {
        self.context = binding;
    }

    /// Context selection is runtime state: caller-owned macros can push a
    /// context on only one arm of a branch. SSA pointers chosen while walking
    /// the syntax cannot represent that join.
    pub fn current_context(&mut self) -> Option<Val> {
        self.context?;
        let slot = self.context_slot();

        Some(self.b.load(Ty::Ptr, slot))
    }

    /// The context slot, made in the entry block holding the entry context (null when the
    /// procedure takes none) the first time it is needed.
    fn context_slot(&mut self) -> Val {
        *self
            .context_slot
            .get_or_insert_with(|| self.b.entry_slot(Ty::Ptr, 8, 8, self.entry_context))
    }

    /// The context arrives in the parameter `param` (the first one): it is current from the
    /// procedure's entry on. Call it before any code is emitted.
    pub fn take_context_param(&mut self, param: Val) {
        debug_assert!(self.context_slot.is_none() && self.context.is_none());
        self.entry_context = Some(param);
        self.context = Some(param);

        if !self.type_only
            && let Some(record) = &mut self.lifetimes
        {
            record.push(
                self.b.current,
                crate::ide::lifetimes::LifetimeEvent::ContextSet {
                    value: param,
                },
            );
        }
    }

    /// Capture an address used as a semantic place or saved for runtime restoration.
    /// Ordinary implicit ABI context arguments need no additional sidecar event.
    pub fn lifetime_current_context(&mut self) -> Option<Val> {
        let value = self.current_context()?;

        if !self.type_only
            && let Some(record) = &mut self.lifetimes
        {
            record.push(
                self.b.current,
                crate::ide::lifetimes::LifetimeEvent::ContextRead {
                    value,
                },
            );
        }

        Some(value)
    }

    pub fn set_context(&mut self, context: Option<Val>) {
        let slot = self.context_slot();
        let value = context.unwrap_or_else(|| self.b.iconst(Ty::Ptr, 0));

        self.b.store(Ty::Ptr, slot, value);

        if !self.type_only
            && let Some(record) = &mut self.lifetimes
        {
            record.push(
                self.b.current,
                crate::ide::lifetimes::LifetimeEvent::ContextSet {
                    value,
                },
            );
        }

        self.context = context;
    }

    /// Open a cleanup region; `scope` is the scope it is the lifetime of, if it opens one.
    pub fn mark_defers(&mut self, scope: Option<ScopeId>) -> CleanupMark {
        self.cleanup_marks
            .retain(|(_, _, mark)| mark.strong_count() != 0);
        let mark = CleanupMark {
            position: Arc::new(std::sync::atomic::AtomicUsize::new(self.defers.len())),
            serial: self.next_cleanup_mark,
        };

        self.next_cleanup_mark += 1;
        self.cleanup_marks
            .push((mark.serial, scope, Arc::downgrade(&mark.position)));
        mark
    }

    pub fn current_cleanup_serial(&self) -> usize {
        self.cleanup_marks
            .iter()
            .rev()
            .find(|(_, _, m)| m.strong_count() != 0)
            .map_or(0, |(s, ..)| *s)
    }

    /// The serial of the outermost open cleanup region that is the lifetime of `scope`.
    pub fn cleanup_region_of(&self, scope: ScopeId) -> Option<usize> {
        self.cleanup_marks
            .iter()
            .find(|(_, s, m)| *s == Some(scope) && m.strong_count() != 0)
            .map(|(serial, ..)| *serial)
    }

    /// Where cleanup owned by the region `serial` goes: after that region's own entries,
    /// before those of every open region inside it.
    pub fn cleanup_end_of(&self, serial: usize) -> usize {
        self.cleanup_marks
            .iter()
            .filter(|(s, ..)| *s > serial)
            .find_map(|(_, _, m)| m.upgrade())
            .map_or(self.defers.len(), |m| {
                m.load(std::sync::atomic::Ordering::Relaxed)
            })
    }

    /// Caller-owned cleanup is inserted before an expansion's local cleanups.
    /// All active nested boundaries move with that prefix; the caller's own
    /// boundary stays before the inserted entry. Raw depth snapshots lose this
    /// distinction when a macro inserts cleanup inside a nested block.
    pub fn insert_caller_defer(&mut self, at: usize, caller_serial: usize, entry: DeferEntry) {
        for (serial, _, weak) in &self.cleanup_marks {
            if *serial > caller_serial
                && let Some(mark) = weak.upgrade()
                && mark.load(std::sync::atomic::Ordering::Relaxed) >= at
            {
                mark.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            }
        }

        self.defers.insert(at, entry);
    }

    /// Leave a lexical cleanup region while compiling the following source.
    /// Runtime exit paths emit the same restoration in cleanup order; this
    /// updates the compiler's current context without emitting duplicate code.
    pub fn truncate_defers(&mut self, depth: usize) {
        for entry in self.defers.iter().skip(depth).rev() {
            if let DeferAction::RestoreContext {
                previous, ..
            } = entry.action
            {
                self.context = previous;
            }
        }

        self.defers.truncate(depth);
    }

    pub fn new(name: String, sig: ir::Sig, file: FileId) -> Self {
        Self::around(Builder::new(name, sig), file)
    }

    /// A context for a new function that reuses the lists of `spare`, which is finished with.
    pub fn recycled(spare: FnCtx, name: String, sig: ir::Sig, file: FileId) -> Self {
        Self::around(Builder::recycled(spare.b, name, sig), file)
    }

    fn around(mut b: Builder, file: FileId) -> Self {
        // The file its lines are in, for debug info and coverage.
        b.func.source_file = file.0;
        Self {
            b,
            lifetimes: None,
            lifetime_nonuses: [None; 2],
            lifetime_comparing: false,
            lifetime_metadata_base: None,
            proc: None,
            struct_members: None,
            expression_scope: None,
            expression_code: None,
            typed: None,
            deferred_macro: None,
            deferred_level: None,
            runtime_storage_constants: Vec::new(),
            temporaries: Vec::new(),
            context: None,
            context_slot: None,
            entry_context: None,
            return_types: Vec::new(),
            inferred_return: None,
            return_outs: Vec::new(),
            named_results: Vec::new(),
            defers: Vec::new(),
            cleanup_marks: Vec::new(),
            next_cleanup_mark: 1,
            loops: Vec::new(),
            immutable: Vec::new(),
            file,
            compile_time: false,
            constant_only: None,
            macros: Vec::new(),
            macro_overflow: false,
            insert_replacements: Vec::new(),
            pending_for_body: None,
            last_called: None,
            reused: None,
            call_hint: ir::InlineHint::Default,
            postponed_args: Vec::new(),
            removes: Vec::new(),
            type_only: false,
            backtick_scope: None,
            hoisted_consts: HashSet::default(),
            checks_off: ast::CheckBits::NONE,
            debug_scopes: HashMap::default(),
            debug_macro_callers: HashMap::default(),
            macro_returned: false,
            caller_code_macros: None,
            static_taken: HashMap::default(),
        }
    }
}

impl Compiler {
    /// A stack slot for one `string` or view, sized and aligned for the target.
    pub fn view_slot(&self, f: &mut FnCtx) -> Val {
        let view = self.ty.types.builtins().view;
        f.b.alloca(view.size, view.align)
    }

    /// A stack slot holding the empty view: no count and a null data pointer.
    pub fn empty_view(&self, f: &mut FnCtx) -> Val {
        let at = self.view_slot(f);

        f.b.zero(at, self.ty.types.builtins().view.size);
        at
    }

    /// The address of the data pointer of the `string` or view at `view`.
    pub fn view_data_at(&self, f: &mut FnCtx, view: Val) -> Val {
        f.b.ptr_offset(view, self.ty.types.builtins().view.data)
    }

    /// The address of the data pointer of the array at `array`, whose length is held as `kind`:
    /// a view's and a resizable array's layouts agree today, but each names its own.
    pub fn array_data_at(&self, f: &mut FnCtx, array: Val, kind: ArrayKind) -> Val {
        let builtins = self.ty.types.builtins();
        let data = match kind {
            ArrayKind::Resizable => builtins.resizable.data,
            ArrayKind::View | ArrayKind::Fixed(_) => builtins.view.data,
        };

        f.b.ptr_offset(array, data)
    }

    /// Scalar register class of a type, or `None` for memory-class types.
    pub fn ir_ty(&self, ty: TypeId) -> Option<Ty> {
        match self.ty.types.kind(ty) {
            TypeKind::Bool => Some(Ty::I8),
            TypeKind::Int {
                bits, ..
            } => Some(Ty::int(*bits as u64 / 8)),
            TypeKind::Float {
                bits: 32,
            } => Some(Ty::F32),
            TypeKind::Float {
                ..
            } => Some(Ty::F64),
            TypeKind::Pointer(_)
            | TypeKind::Proc(_)
            | TypeKind::Null
            | TypeKind::Type
            | TypeKind::Code => Some(Ty::Ptr),
            TypeKind::Enum(e) => {
                let base = self.ty.types.enum_info(*e).base;
                self.ir_ty(base)
            }
            TypeKind::Distinct(d) => self.ir_ty(self.ty.types.distincts[d.0 as usize].base),
            TypeKind::Void
            | TypeKind::CompileTimeOnly
            | TypeKind::Scope
            | TypeKind::PolyParam
            | TypeKind::PolyStruct {
                ..
            } => None,
            TypeKind::String
            | TypeKind::WideFloat(_)
            | TypeKind::WideInt {
                ..
            }
            | TypeKind::Any
            | TypeKind::Array {
                ..
            }
            | TypeKind::Struct(_) => None,
        }
    }

    /// Returns whether values of `ty` live in memory and travel by pointer: `ty` has no scalar IR class and is not `void`.
    pub fn is_memory_type(&self, ty: TypeId) -> bool {
        self.ir_ty(ty).is_none() && ty != TypeId::VOID
    }

    /// Size/alignment, laying out structs on demand.
    pub fn size_of(&mut self, ty: TypeId, span: Span) -> Result<u64> {
        self.ensure_complete(ty, span)?;
        Ok(self.ty.types.size_of(ty))
    }

    /// Returns the alignment of `ty` in bytes, laying out the structs it contains first.
    pub fn align_of(&mut self, ty: TypeId, span: Span) -> Result<u64> {
        self.ensure_complete(ty, span)?;
        Ok(self.ty.types.align_of(ty))
    }

    /// Make sure every struct contained by value in `ty` is laid out. A `Scope` has no
    /// runtime form, so nothing holding one by value can be laid out.
    pub fn ensure_complete(&mut self, ty: TypeId, span: Span) -> Result<()> {
        match self.ty.types.kind(ty).clone() {
            TypeKind::Scope => scope_at_runtime(span),
            TypeKind::Struct(s) => self.layout_struct(s, span),
            TypeKind::Array {
                elem,
                kind: ArrayKind::Fixed(n),
            } => {
                self.ensure_complete(elem, span)?;
                let size = self.ty.types.size_of(elem).checked_mul(n);

                if size.is_none_or(|size| size > crate::types::MAX_SIZE) {
                    return err(
                        Code::ArrayTypeToo,
                        span,
                        format!(
                            "array type {} is too large (the limit is {} bytes)",
                            self.ty.types.name(ty),
                            crate::types::MAX_SIZE
                        ),
                    );
                }

                Ok(())
            }
            TypeKind::Distinct(d) => {
                let base = self.ty.types.distincts[d.0 as usize].base;
                self.ensure_complete(base, span)
            }
            _ => Ok(()),
        }
    }

    /// Turn an operand into a runtime value (loading places, materializing constants).
    pub fn rvalue(&mut self, f: &mut FnCtx, op: Operand, span: Span) -> Result<(TypeId, Val)> {
        if self.is_register_operand_type(op.ty(), span) {
            return err(
                Code::AsmSimdRegisterOperand,
                span,
                "a SIMD register operand cannot be loaded as a scalar; extract a lane in #asm",
            );
        }

        match op {
            Operand::Callable {
                operand, ..
            } => self.rvalue(f, *operand, span),
            Operand::Value {
                ty,
                val,
            } => {
                if self.ir_ty(ty).is_none()
                    && !f.type_only
                    && let Some(record) = &mut f.lifetimes
                {
                    record.push(
                        f.b.current,
                        crate::ide::lifetimes::LifetimeEvent::Load {
                            place: val,
                            value: val,
                            ty,
                            span,
                        },
                    );
                }

                Ok((ty, val))
            }
            Operand::Place {
                ty,
                addr,
            } => {
                let value = match self.ir_ty(ty) {
                    Some(t) => f.b.load(t, addr),
                    // Code that gets a value's address reads it as aligned, so an under-aligned
                    // member is handed on as a copy.
                    None if f.b.is_under_aligned(addr) => self.aligned_copy(f, ty, addr, span)?,
                    None => addr,
                };

                if !f.type_only
                    && let Some(record) = &mut f.lifetimes
                {
                    record.push(
                        f.b.current,
                        crate::ide::lifetimes::LifetimeEvent::Load {
                            place: addr,
                            value,
                            ty,
                            span,
                        },
                    );
                }

                Ok((ty, value))
            }
            Operand::Const {
                ty,
                value,
                untyped,
                ..
            } => {
                let ty = if untyped {
                    self.ty.default_untyped(ty, &value)
                } else {
                    ty
                };
                let val = self.materialize(f, &value, ty, span)?;

                Ok((ty, val))
            }
            Operand::Type(t) => {
                self.require_value_type(t, span)?;
                let val = self.materialize(f, &Value::Type(t), TypeId::TYPE, span)?;
                Ok((TypeId::TYPE, val))
            }
            Operand::Procs(procs) => {
                if procs.len() != 1 {
                    return Err(Box::new(
                        crate::diagnostics::Diagnostic::new(Code::AmbiguousProcedureValue, span, "ambiguous overloaded procedure used as a value")
                            .with_label("two or more overloads of this name fit")
                            .with_help("name the overload you mean: give it its own name and use that, or declare the variable with the procedure type you want"),
                    ));
                }

                let proc = procs[0];
                let ty = self.proc_type(proc, span)?;
                let val = self.materialize(f, &Value::Proc(proc), ty, span)?;

                Ok((ty, val))
            }
            Operand::Multi(values) => self.rvalue(f, values[0].clone(), span),
            Operand::Void => crate::sema::err_help(
                Code::ExpressionNoValue,
                span,
                "expression has no value",
                "use a procedure that returns a value, or call this one as a statement",
            ),
            Operand::Module(_) => crate::sema::err_help(
                Code::ModuleNotValue,
                span,
                "a module is not a value",
                "write `Module.name` to use a member of the module, or `using Module;` to bring its names into scope",
            ),
            Operand::PolyStruct(ps) => {
                let t = self.ty.poly_struct_type(ps);
                let val = self.materialize(f, &Value::Type(t), TypeId::TYPE, span)?;

                Ok((TypeId::TYPE, val))
            }
            Operand::Builtin(_) => crate::sema::err_help(
                Code::BuiltinProcedure,
                span,
                "builtin procedure is not a value",
                "call the procedure instead, or write a procedure of your own that calls it to use it as a value",
            ),
            Operand::Library(_) => crate::sema::err_help(
                Code::LibraryNotValue,
                span,
                "a library is not a value",
                "name the library in a `#foreign` declaration: `f :: () #foreign lib;`",
            ),
        }
    }

    /// Whether `pattern` names a type variable (`$T`) that nothing around `scope` gives a type.
    pub(in crate::sema) fn introduces_type_variables(
        &mut self,
        scope: ScopeId,
        pattern: &ast::Expr,
    ) -> bool {
        let mut unbound = false;

        procs::for_poly_binders(pattern, &mut |name| {
            unbound |= self.lookup(scope, name).is_ok_and(|found| found.is_empty());
        });
        unbound
    }

    /// `#type (value: *$T)` names a shape that matches types: it is not itself a value, nor the
    /// type of one.
    pub(in crate::sema) fn require_value_type(&self, ty: TypeId, span: Span) -> Result<()> {
        if let TypeKind::Pointer(inner)
        | TypeKind::Array {
            elem: inner, ..
        } = self.ty.types.kind(ty)
        {
            return self.require_value_type(*inner, span);
        }

        if self.ty.poly_aliases.contains(&ty) {
            return crate::sema::err_help(
                Code::PolymorphicTypePattern,
                span,
                format!(
                    "the polymorphic type `{}` is a pattern, not a value: its type variables stand for any type",
                    self.ty.types.name(ty)
                ),
                "use it to describe a parameter that matches many types; to name one type, write a concrete type",
            );
        }

        Ok(())
    }

    /// Emit IR producing `value` of type `ty`.
    pub fn materialize(
        &mut self,
        f: &mut FnCtx,
        value: &Value,
        ty: TypeId,
        span: Span,
    ) -> Result<Val> {
        if !matches!(value, Value::Bytes(_)) {
            let bytes = match self.ty.wide(ty) {
                Some(crate::sema::wide::Wide::Float(fmt)) => self.wide_const(fmt, value),
                Some(crate::sema::wide::Wide::Int(signed)) => self.wide_int_const(signed, value),
                None => None,
            };

            if let Some(bytes) = bytes {
                return self.materialize(f, &bytes, ty, span);
            }
        }

        match value {
            Value::Int(v) => {
                if let Some(t) = self.ir_ty(ty) {
                    if t.is_float() {
                        return Ok(f.b.fconst(t, *v as f64));
                    }

                    return Ok(f.b.iconst(t, *v as u64));
                }

                err(
                    Code::ConstantOutOfRange,
                    span,
                    format!(
                        "integer constant cannot have type {}",
                        self.ty.types.name(ty)
                    ),
                )
            }
            Value::Float(v) => {
                let Some(t) = self.ir_ty(ty).filter(|t| t.is_float()) else {
                    return err(
                        Code::ConstantOutOfRange,
                        span,
                        format!("float constant cannot have type {}", self.ty.types.name(ty)),
                    );
                };
                Ok(f.b.fconst(t, v.value()))
            }
            Value::Bool(v) => Ok(f.b.iconst(Ty::I8, *v as u64)),
            Value::Null => Ok(f.b.iconst(Ty::Ptr, 0)),
            // A string constant declared as a `*u8` is the NUL-terminated copy of its bytes.
            Value::String(bytes) if self.ty.types.pointee(ty) == Some(TypeId::U8) => {
                let data = self.out.string_global(bytes);

                Ok(f.b.global_addr(data))
            }
            Value::String(bytes) => {
                let addr = self.view_slot(f);
                let count = f.b.iconst(Ty::I64, bytes.len() as u64);

                f.b.store(Ty::I64, addr, count);
                // `""` has a null data pointer (so e.g. `free("")` is a no-op).
                let ptr = if bytes.is_empty() {
                    f.b.iconst(Ty::Ptr, 0)
                } else {
                    let data = self.out.string_global(bytes);
                    f.b.global_addr(data)
                };
                let field = self.view_data_at(f, addr);

                f.b.store(Ty::Ptr, field, ptr);

                if bytes.is_empty()
                    && !f.type_only
                    && let Some(record) = &mut f.lifetimes
                {
                    record.push(
                        f.b.current,
                        crate::ide::lifetimes::LifetimeEvent::EmptyDescriptor {
                            value: addr,
                            ty,
                        },
                    );
                }

                Ok(addr)
            }
            Value::Type(t) => {
                let global = self.type_info_global(*t, span)?;
                Ok(f.b.global_addr(global))
            }
            Value::Proc(p) => {
                let func = self.proc_func(*p, span)?;
                let value = match func {
                    procs::ProcTarget::Func(id) => f.b.func_addr(id),
                    procs::ProcTarget::Foreign(id) => f.b.foreign_addr(id),
                };

                if !f.type_only
                    && let Some(record) = &mut f.lifetimes
                {
                    record.push(
                        f.b.current,
                        crate::ide::lifetimes::LifetimeEvent::Procedure {
                            value,
                            callee: *p,
                            ty,
                            span,
                        },
                    );
                }

                Ok(value)
            }
            Value::Bytes(agg) => {
                let size = self.size_of(ty, span)?;
                let align = self.align_of(ty, span)?;
                let global = self.out.const_global(size, align, agg);

                if let Some(t) = self.ir_ty(ty) {
                    let addr = f.b.global_addr(global);
                    return Ok(f.b.load(t, addr));
                }

                let address = f.b.global_addr(global);

                if matches!(
                    self.ty.types.kind(ty),
                    TypeKind::String
                        | TypeKind::Array {
                            kind: crate::types::ArrayKind::View,
                            ..
                        }
                ) && agg.bytes.iter().all(|&b| b == 0)
                    && agg.relocs.is_empty()
                    && !f.type_only
                    && let Some(record) = &mut f.lifetimes
                {
                    record.push(
                        f.b.current,
                        crate::ide::lifetimes::LifetimeEvent::EmptyDescriptor {
                            value: address,
                            ty,
                        },
                    );
                }

                Ok(address)
            }
            Value::Code(c) => {
                // The number is this compile's: the body cannot be kept for another.
                self.effects_taint();

                Ok(f.b.iconst(Ty::Ptr, c.0 as u64))
            }
            Value::Scope(_) => scope_at_runtime(span),
            Value::Void => crate::sema::err_help(
                Code::ExpressionNoValue,
                span,
                "expression has no value",
                "use a procedure that returns a value, or call this one as a statement",
            ),
        }
    }

    /// Store a runtime value of `ty` into memory at `addr`.
    pub fn store_value(
        &mut self,
        f: &mut FnCtx,
        ty: TypeId,
        addr: Val,
        val: Val,
        span: Span,
    ) -> Result<()> {
        f.lifetime_store(addr, val, ty, span);

        if let Some(t) = self.ir_ty(ty) {
            f.b.store(t, addr, val);
        } else {
            let size = self.size_of(ty, span)?;

            if addr != val {
                f.b.copy(addr, val, size);
            }
        }

        Ok(())
    }

    /// Spill a value into a fresh stack slot, returning its address.
    pub fn spill(&mut self, f: &mut FnCtx, ty: TypeId, val: Val, span: Span) -> Result<Val> {
        let size = self.size_of(ty, span)?;
        let align = self.align_of(ty, span)?;
        let addr = f.b.alloca(size.max(1), align);

        self.store_value(f, ty, addr, val, span)?;
        Ok(addr)
    }

    /// Address of the static storage of an aggregate constant: one writable global per type and
    /// value, so every `*CONST`, `*CONST[i]` and `*CONST.field` names the same bytes in every call.
    ///
    /// ```jai
    /// TABLE :: u8.[1, 2];
    /// first :: () -> *u8 { return *TABLE[0]; }
    /// assert(first() == first());
    /// ```
    pub fn constant_storage(
        &mut self,
        f: &mut FnCtx,
        ty: TypeId,
        agg: &super::value::Aggregate,
        span: Span,
    ) -> Result<Val> {
        let key = (ty, agg.bytes.clone(), agg.relocs.clone());
        let found = self.out.const_addr_globals.get(&key).copied();

        let global = if let Some(g) = found {
            g
        } else {
            let g = self.constant_global(ty, agg, span)?;

            self.out.const_addr_globals.insert(key, g);
            self.effects_const_addr(g);
            g
        };

        Ok(f.b.global_addr(global))
    }

    /// Address of static storage of its own, holding an aggregate constant: a literal whose
    /// address is taken where it is evaluated once (see `address_of_literal`).
    pub fn literal_storage(
        &mut self,
        f: &mut FnCtx,
        ty: TypeId,
        agg: &super::value::Aggregate,
        span: Span,
    ) -> Result<Val> {
        let global = self.constant_global(ty, agg, span)?;

        Ok(f.b.global_addr(global))
    }

    /// A writable global initialized with an aggregate constant's bytes.
    fn constant_global(
        &mut self,
        ty: TypeId,
        agg: &super::value::Aggregate,
        span: Span,
    ) -> Result<ir::GlobalId> {
        let size = self.size_of(ty, span)?;
        let align = self.align_of(ty, span)?;
        let name = "const".to_string();

        Ok(self.out.program.add_global(ir::Global {
            name,
            size,
            align,
            init: agg.bytes.clone(),
            relocs: agg.relocs.clone(),
            read_only: false,
            export: None,
            section: None,
        }))
    }

    /// Address of the storage an indexed or member access reads: an aggregate constant's static
    /// storage, else [`Self::address_of`].
    pub fn storage_address(
        &mut self,
        f: &mut FnCtx,
        op: Operand,
        span: Span,
    ) -> Result<(TypeId, Val)> {
        match op {
            Operand::Const {
                value: Value::Bytes(agg),
                ty,
                ..
            } => Ok((ty, self.constant_storage(f, ty, &agg, span)?)),
            other => self.address_of(f, other, span),
        }
    }

    /// Address of an operand, spilling values into temporaries.
    pub fn address_of(&mut self, f: &mut FnCtx, op: Operand, span: Span) -> Result<(TypeId, Val)> {
        match op {
            Operand::Callable {
                operand, ..
            } => self.address_of(f, *operand, span),
            Operand::Place {
                ty,
                addr,
            } => Ok((ty, addr)),
            // A copy, also of a memory value, so the callee/user may not alias a read-only
            // constant. The copy of a computed value is the temporary the language gives it;
            // a constant has lasting storage, so where its address may outlive the procedure
            // lowering must use that storage (`storage_address`) instead of this copy.
            other @ Operand::Const {
                ..
            } => {
                let (ty, val) = self.rvalue(f, other, span)?;

                Ok((ty, self.spill_temporary(f, ty, val, span)?))
            }
            other => {
                let (ty, val) = self.rvalue(f, other, span)?;

                Ok((ty, self.spill(f, ty, val, span)?))
            }
        }
    }

    /// [`Self::spill`] for a copy of a constant that only lowering knows about: its address must
    /// not outlive the procedure, which [`Self::check_temporaries`] verifies once the body is
    /// lowered.
    pub fn spill_temporary(
        &mut self,
        f: &mut FnCtx,
        ty: TypeId,
        val: Val,
        span: Span,
    ) -> Result<Val> {
        let size = self.size_of(ty, span)?;
        let align = self.align_of(ty, span)?;
        let slot = f.b.slot(size.max(1), align);
        let addr = f.b.slot_addr(slot);

        f.temporaries.push((slot, span));
        self.store_value(f, ty, addr, val, span)?;
        Ok(addr)
    }

    /// An internal compiler error when the address of a stack copy lowering made
    /// ([`Self::spill_temporary`]) is returned, written to result memory or stored in a global:
    /// the program would read a dead stack frame. `outs` are the procedure's incoming result
    /// pointers.
    ///
    /// ```jai
    /// TABLE :: s64.[1, 2];
    /// // `TABLE[i]` reads the constant's static storage, never a stack copy of it.
    /// entry :: (i: s64) -> *s64 { return *TABLE[i]; }
    /// ```
    pub fn check_temporaries(&self, f: &FnCtx, outs: &[Val]) -> Result<()> {
        let temps: Vec<ir::SlotId> = f.temporaries.iter().map(|t| t.0).collect();
        let Some(escaping) = ir::escaping_temporary(&f.b.func, &temps, outs) else {
            return Ok(());
        };
        let span = f
            .temporaries
            .iter()
            .find(|t| t.0 == escaping.slot)
            .map(|t| t.1)
            .expect("an escaping temporary is one of `temps`");
        let way = match escaping.how {
            ir::Escape::Returned => "returns",
            ir::Escape::ResultMemory => "returns, in its result,",
            ir::Escape::Global => "stores in a global",
        };

        Err(Box::new(
            Diagnostic::new(
                Code::InternalError,
                span,
                format!(
                    "internal compiler error: `{}` {way} the address of a stack copy the compiler made of this constant",
                    f.b.func.display_name()
                ),
            )
            .with_label("copied to the procedure's stack here, which is gone once it returns")
            .with_help(format!(
                "this is a bug in jaic, not in your program; please report it at {}/issues with the program that triggers it",
                env!("CARGO_PKG_REPOSITORY")
            )),
        ))
    }
}

/// The error for a `Scope` value that would need a runtime form: stored, returned, laid out or
/// turned into a runtime value.
pub(in crate::sema) fn scope_at_runtime<T>(span: Span) -> Result<T> {
    err(
        Code::ScopeAtRuntime,
        span,
        "a `Scope` exists only at compile time: it cannot be stored, returned or used as a runtime value",
    )
}
