//! Blocks, slots and functions, with their debug records.
use super::insts::{Callee, Inst, Sig, Term};
use super::{FuncId, GlobalId, Ty, Val};

/// A run of instructions that ends in one terminator.
#[derive(Clone, Debug, jaic_codec::Codec)]
pub struct Block {
    pub insts: Vec<Inst>,
    /// How control leaves the block. `Term::Unreachable` until a terminator is set.
    pub term: Term,
    /// Whether a builder set `term` on purpose, so that an explicit `Term::Unreachable` differs
    /// from a block nothing ended.
    pub(super) terminated: bool,
}

impl Block {
    /// A block holding `insts` that ends in `term`.
    ///
    /// ```
    /// use jaic::ir::{Block, Term};
    ///
    /// let block = Block::new(Vec::new(), Term::Unreachable);
    ///
    /// assert!(block.insts.is_empty());
    /// assert!(!block.terminated());
    /// ```
    pub fn new(insts: Vec<Inst>, term: Term) -> Self {
        Self {
            insts,
            term,
            terminated: false,
        }
    }

    /// Whether a [`Builder`](super::Builder) ended the block with a terminator, as opposed to
    /// leaving it open.
    pub fn terminated(&self) -> bool {
        self.terminated
    }
}

/// A stack allocation of `size` bytes, aligned to `align`, whose address `Inst::SlotAddr` takes.
#[derive(Clone, Copy, Debug, jaic_codec::Codec)]
pub struct Slot {
    pub size: u64,
    pub align: u64,
}

/// Whether a function is visible outside the program.
#[derive(Clone, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub enum Linkage {
    Internal,
    /// `#program_export "name"`
    Export(String),
}

/// A lowered procedure: its signature, stack slots and control-flow graph.
#[derive(Clone, Debug, jaic_codec::Codec)]
pub struct Func {
    /// The procedure's name. May be empty, in which case [`Func::listing`] names the function by its `origin`.
    pub name: String,
    /// What the function was made for: a procedure, or compile-time code the compiler wraps
    /// in one.
    pub origin: FuncOrigin,
    pub sig: Sig,
    pub linkage: Linkage,
    /// Stack slots, indexed by `SlotId`.
    pub slots: Vec<Slot>,
    /// Blocks, indexed by `BlockId`. Block 0 is the entry.
    pub blocks: Vec<Block>,
    /// Register class of each `Val`. The first `sig.params.len()` vals are the parameters, in
    /// order.
    pub vals: Vec<Ty>,
    /// Index into `Program::file_paths` of the file that declares the function.
    pub source_file: u32,
    /// Present for procedures that take a context: what a stack trace node says about it.
    pub trace: Option<TraceInfo>,
    /// An explicit `#no_debug` header hides unwind frames in the interpreter too.
    pub debug_hidden: bool,
    /// Native code checks every load, store and copy through a pointer that may be null
    /// (`Build_Options.null_pointer_check`, off for `#no_abc` procedures).
    pub null_checks: bool,
    /// The blocks reached only when a cast or overflow check failed, so the check can be turned
    /// off after lowering (`ir::turn_off_checks`).
    pub check_failures: Vec<(super::BlockId, super::CheckKind)>,
    /// Values known to hold a real (never null) address: the context pointer, the addresses
    /// of the stack trace bookkeeping, and the incoming addresses of aggregate parameters and
    /// results. Native code does not null-check loads and stores through
    /// them.
    pub trusted: Vec<Val>,
    /// The procedure was declared `inline` or `no_inline`: native code always or never inlines
    /// it.
    pub inline: InlineHint,
    /// Declared with the `@Cold` note: it runs when something has gone wrong (a failed assertion
    /// or check). Native code gives it, and what only it reaches, an unoptimized module
    /// of its own (`jaic-llvm/src/partition.rs`).
    pub cold: bool,
    /// The linker section the code is placed in (`@Section(".name")`), or the default one.
    pub section: Option<String>,
    /// CPU features (`"avx2,bmi2"`) this function's native code may use beyond the build's,
    /// from `#target_features`. The interpreter ignores them.
    pub target_features: Option<String>,
    /// Native debug information (named variables, lexical scopes), recorded only when the
    /// program is built with debug info. Boxed so the interpreter's hot data stays small.
    #[codec(skip)]
    pub debug: Option<Box<FuncDebug>>,
}

/// Whether native code inlines a function: `inline` and `no_inline` on its declaration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, jaic_codec::Codec)]
pub enum InlineHint {
    #[default]
    Default,
    Always,
    Never,
}

impl From<jaic_syntax::ast::CallHint> for InlineHint {
    fn from(hint: jaic_syntax::ast::CallHint) -> Self {
        use jaic_syntax::ast::CallHint;

        match hint {
            CallHint::Inline => Self::Always,
            CallHint::NoInline => Self::Never,
            CallHint::None => Self::Default,
        }
    }
}

/// What a function was made for. Compile-time code outside a procedure runs in a function of
/// its own, which reports name by what it is rather than by its `name`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, jaic_codec::Codec)]
pub enum FuncOrigin {
    #[default]
    Procedure,
    /// A `#run` directive's code.
    Run,
    /// A constant's initializer evaluated at compile time.
    ConstInit,
    /// The block of a `#modify`, run to choose the types of a polymorphic call.
    Modify,
}

impl Func {
    /// The function's name, or for a compile-time thunk, which has none, what it runs (`#run`,
    /// `#const`).
    pub fn display_name(&self) -> &str {
        if self.name.is_empty() {
            self.origin.thunk_name()
        } else {
            &self.name
        }
    }

    /// A readable listing of the function: signature, stack slots and each block's instructions
    /// and terminator, one per line (the text of a `DEBUG_DUMP` message). The operands are
    /// printed in the form the IR types derive `Debug` with, and the layout may change with
    /// the IR.
    pub fn listing(&self) -> String {
        use std::fmt::Write;
        let mut out = String::new();
        let name = self.display_name();
        let _ = writeln!(
            out,
            "{name}: ({:?}) -> ({:?})",
            self.sig.params, self.sig.returns
        );

        for (i, slot) in self.slots.iter().enumerate() {
            let _ = writeln!(out, "  slot{i}: {} bytes, align {}", slot.size, slot.align);
        }

        for (i, block) in self.blocks.iter().enumerate() {
            let _ = writeln!(out, "b{i}:");

            for inst in &block.insts {
                let _ = writeln!(out, "    {inst:?}");
            }

            let _ = writeln!(out, "    {:?}", block.term);
        }

        out
    }

    /// The first function this one calls directly, in block order.
    pub fn first_direct_callee(&self) -> Option<FuncId> {
        self.blocks
            .iter()
            .flat_map(|b| &b.insts)
            .find_map(|inst| match inst {
                Inst::Call(call) => match call.callee {
                    Callee::Func(f) => Some(f),
                    _ => None,
                },
                _ => None,
            })
    }
}

impl FuncOrigin {
    /// The function name for compile-time code (IR dumps, stack trace nodes).
    pub fn thunk_name(self) -> &'static str {
        match self {
            FuncOrigin::Procedure => "",
            FuncOrigin::Run => "#run",
            FuncOrigin::ConstInit => "#const",
            FuncOrigin::Modify => "modify",
        }
    }
}

/// Debug information of one procedure, for the native backend (`docs/targets/debug-info.md`).
#[derive(Clone, Debug, Default, jaic_codec::Codec)]
pub struct FuncDebug {
    /// Procedure name as written (polymorph instances share it).
    pub name: String,
    /// Index into `Program::file_paths`.
    pub file: u32,
    pub line: u32,
    /// Key into `Program::debug_types` of the result, the first of several: DWARF and `CodeView`
    /// give a procedure one. `None` for a procedure that returns nothing.
    pub result: Option<u32>,
    /// Lexical scopes. Entry 0 is the procedure body itself; `Inst::Loc::scope` and
    /// `DebugVar::scope` index this.
    pub scopes: Vec<DebugScope>,
    pub vars: Vec<DebugVar>,
}

/// A lexical scope of a procedure.
#[derive(Clone, Copy, Debug, jaic_codec::Codec)]
pub struct DebugScope {
    /// Enclosing scope (entry 0 is its own parent).
    pub parent: u32,
    pub line: u32,
    pub col: u32,
}

/// A named local variable or parameter.
#[derive(Clone, Debug, jaic_codec::Codec)]
pub struct DebugVar {
    pub name: String,
    /// Key into `Program::debug_types` (a `TypeId`).
    pub ty: u32,
    /// The variable's address: usually a `SlotAddr` result, or a parameter (aggregates
    /// arrive by pointer).
    pub addr: Val,
    /// 1-based parameter position; 0 for a local.
    pub arg: u32,
    /// `addr` is a slot that holds the variable's address, not the variable.
    pub indirect: bool,
    /// Index into `FuncDebug::scopes`.
    pub scope: u32,
    /// Declared or named by a `using` that takes all its members, which a debugger's expressions
    /// then find by their own names.
    pub lends: bool,
    /// Where it is declared, an index into `Program::file_paths`: not the procedure's for a
    /// local of another file's macro or of `#insert` text.
    pub file: u32,
    pub line: u32,
    pub col: u32,
}

impl DebugVar {
    /// The `ty` of the `context` variable until the program's `Context` is complete and
    /// `collect_debug_types` puts it in.
    pub const CONTEXT_TYPE: u32 = u32::MAX;
}

/// A global variable with debug information.
#[derive(Clone, Debug, jaic_codec::Codec)]
pub struct DebugGlobal {
    pub global: GlobalId,
    pub name: String,
    /// Key into `Program::debug_types`.
    pub ty: u32,
    /// Index into `Program::file_paths`.
    pub file: u32,
    pub line: u32,
}

/// Debug description of a Jai type, keyed by `TypeId` in `Program::debug_types`.
#[derive(Clone, Debug, jaic_codec::Codec)]
pub struct DebugType {
    /// The type's name, as [`crate::types::Types::debug_name`] spells it; for a struct declared
    /// inside another, its own name, written into `scope`.
    pub name: String,
    pub size: u64,
    pub align: u64,
    pub kind: DebugTypeKind,
    /// The struct that declares this one (`Table(string, s64)` for its `Entry`), a key in
    /// `Program::debug_types`. The backends nest the type inside it, so debuggers name it
    /// `Owner::Name` and never take two `Entry` structs for one.
    pub scope: Option<u32>,
}

/// The shape of a [`DebugType`]. Types it refers to are `Program::debug_types` keys.
#[derive(Clone, Debug, jaic_codec::Codec)]
pub enum DebugTypeKind {
    Void,
    Bool,
    Int {
        signed: bool,
    },
    Char,
    Float,
    /// Pointee key (a `Void` pointee is `*void`).
    Pointer(u32),
    /// Structs, unions and the built-in aggregates (`string`, `[] T`, `[..] T`, `Any`).
    Struct {
        fields: Vec<DebugField>,
        union: bool,
        /// For a tagged union.
        tags: Option<Box<DebugTags>>,
    },
    Array {
        elem: u32,
        count: u64,
    },
    /// `flags` marks an `enum_flags`: the backends make its base a typedef named
    /// `enum_flags <base>`, which the debugger visualizers read to show `A | B`.
    Enum {
        base: u32,
        members: Vec<(String, i64)>,
        flags: bool,
    },
    /// Another name for a type (`#type,distinct`, `Type`, procedure types).
    Typedef(u32),
}

/// Which member of a tagged union holds a value, by what its tag member holds.
#[derive(Clone, Debug, jaic_codec::Codec)]
pub struct DebugTags {
    /// The tag, an index into the struct's `fields`.
    pub tag: u32,
    /// Each tag value and the index of the member it selects. A value can select several.
    pub cases: Vec<(DebugTagValue, u32)>,
}

/// A value of a tagged union's tag.
#[derive(Clone, Copy, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub enum DebugTagValue {
    /// The value of an enum or integer tag.
    Int(i64),
    /// The type a `Type` tag holds, a key in `Program::debug_types`.
    Type(u32),
}

/// A member of a `DebugTypeKind::Struct`, at `offset` bytes.
#[derive(Clone, Debug, jaic_codec::Codec)]
pub struct DebugField {
    pub name: String,
    pub ty: u32,
    pub offset: u64,
    /// Declared `using`: the holder also reaches this member's members by their own names.
    pub using: bool,
}

/// Name and declaration site of a procedure, for `context.stack_trace` nodes.
#[derive(Clone, Debug, jaic_codec::Codec)]
pub struct TraceInfo {
    /// Empty for an anonymous procedure.
    pub name: String,
    /// Index into `Program::file_paths`.
    pub file: u32,
    pub line: u32,
    pub col: u32,
}

impl Func {
    /// Frees the stack slots, blocks and values, which only code generation reads. What debug
    /// information, linking and exports read (name, signature, linkage, source file and
    /// [`FuncDebug`]) stays; the function can no longer be run or compiled.
    ///
    /// ```
    /// use jaic::ir::{Builder, Conv, Linkage, Sig};
    ///
    /// let sig = Sig {
    ///     params: vec![],
    ///     returns: vec![],
    ///     conv: Conv::Jai,
    ///     c_varargs: false,
    ///     c_fixed: 0,
    ///     c_abi: None,
    /// };
    /// let mut b = Builder::new("f".into(), sig);
    /// let slot = b.slot(8, 8);
    ///
    /// b.slot_addr(slot);
    /// b.ret(vec![]);
    /// let mut func = b.finish();
    ///
    /// assert!(!func.blocks.is_empty() && !func.slots.is_empty());
    /// func.release_body();
    /// assert!(func.blocks.is_empty() && func.slots.is_empty());
    /// assert_eq!(func.name, "f");
    /// assert_eq!(func.linkage, Linkage::Internal);
    /// ```
    pub fn release_body(&mut self) {
        self.slots = Vec::new();
        self.blocks = Vec::new();
        self.vals = Vec::new();
        self.check_failures = Vec::new();
        self.trusted = Vec::new();
    }

    /// Returns parameter `i`, which is value `i`.
    pub fn param(&self, i: usize) -> Val {
        Val(i as u32)
    }
}
