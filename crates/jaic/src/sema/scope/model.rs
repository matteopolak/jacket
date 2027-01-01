//! Scopes, entities and the kinds of things a name can resolve to.
use crate::sema::using::filter_target;
use crate::sema::{
    Arc, Diagnostic, FileId, HashMap, ModuleId, ProcId, Span, Sym, Value, ast, ir, value,
};
use crate::types::TypeId;

/// Index into `Namespaces::scopes`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct ScopeId(pub u32);

/// Index into `Namespaces::entities`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, PartialOrd, Ord)]
pub struct EntityId(pub u32);

/// Result of a full name lookup.
pub enum Found {
    /// The name is bound to these entities.
    Entities(crate::few::Few<EntityId>),
    /// The name is a member reached through a `using` entry.
    Using(UsingEntry, Sym),
}

/// What a scope belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ScopeKind {
    Root,
    Module,
    File,
    Struct(TypeId),
    /// Polymorphic struct parameter scope (before instantiation).
    StructParams,
    Proc,
    Block,
    /// Macro expansion body: lookups for backticked names go to the caller.
    Macro,
}

/// How far a pending item has got in its expansion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PendingState {
    /// Not started, or put back to retry after a name it needs is declared.
    Waiting,
    /// Being expanded: a re-entrant lookup does not start it again.
    Expanding,
    Done,
}

/// A conditional or generated top-level item whose declarations are not yet known.
pub struct Pending {
    pub stmt: ast::Stmt,
    /// Whether the declarations the item produces are exported.
    pub exported: bool,
    /// File scope used for `#scope_file` declarations inside the item.
    pub file_scope: ScopeId,
    pub state: PendingState,
    /// Why a `Waiting` conditional could not be decided: its condition reads a constant that is
    /// still being computed. A lookup for a name the conditional declares reports this as a cycle.
    pub blocked: Option<Box<crate::diagnostics::Diagnostic>>,
    /// Set when a `Waiting` item failed for want of a name nothing declares yet: the
    /// `declaration_generation` it failed at. Until that changes no name it could read is new,
    /// so another try would fail the same way.
    pub stalled_at: Option<u64>,
    /// The misses on undefined `#placeholder`s its failed try made (`Epochs::placeholder_misses`):
    /// skipping the retry counts them again, so what waits on this item still sees a miss.
    pub stalled_misses: u64,
    /// Where the item sits among the declarations around it ([`Entity::order`]). `push_pending`
    /// sets it; the value a caller gives is ignored.
    pub order: u32,
    /// How many `#insert`s produced the item, one inside another. Set by `push_pending`, as
    /// `order` is.
    pub code_insert_depth: u32,
}

/// A bit a lookup sets with one store, for the lint rules that ask afterwards whether it ever
/// was. A copy of the scope it belongs to starts with the bit it had.
#[derive(Default)]
pub struct UseFlag(std::sync::atomic::AtomicBool);

impl UseFlag {
    pub fn set(&self) {
        self.0.store(true, std::sync::atomic::Ordering::Relaxed);
    }

    pub fn get(&self) -> bool {
        self.0.load(std::sync::atomic::Ordering::Relaxed)
    }
}

impl Clone for UseFlag {
    fn clone(&self) -> Self {
        Self(std::sync::atomic::AtomicBool::new(self.get()))
    }
}

/// An import written in a scope: a named `#import`, or a `using` of one.
#[derive(Clone)]
pub struct ImportEntry {
    /// A lookup found a name through this import while the compile kept marks (`ide::marks`).
    pub used: UseFlag,
    pub import: Arc<ast::Import>,
    /// The imported module; `None` until it is resolved.
    pub module: Option<ModuleId>,
    /// Set while the import's module is being resolved, so that a recursive reference sees no module yet instead of recursing.
    pub loading: bool,
    /// An editor analysis that failed to resolve this import and the state it failed in (the
    /// program's progress and the module search paths): asked again before either changed, it fails the same way without evaluating its arguments
    /// (and every struct their lookups lay out) once more.
    pub failed: Option<(u64, Box<crate::diagnostics::Diagnostic>)>,
    /// The entry file of the module, while the import waits for a lookup of a name the module may
    /// declare (`modules::deferred`).
    pub(in crate::sema) deferred: Option<crate::sema::modules::EntryPath>,
    /// The file that wrote the import (for relative paths and parameter evaluation).
    pub from_scope: ScopeId,
    /// `using,only(..)` / `using,except(..)` on a named import that also brings its names in.
    pub filter: ast::UsingFilter,
}

impl ImportEntry {
    /// Whether the names of this import come from a `using,map` mapper that has not run yet.
    pub fn is_mapped(&self) -> bool {
        matches!(
            self.filter,
            ast::UsingFilter::Computed {
                kind: ast::UsingFilterKind::Map,
                ..
            }
        )
    }
}

/// What a `using` reads a name from, to tell two of them apart.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum UsingProvider {
    Variable(EntityId),
    Type(TypeId),
}

/// `using x;` inside a body/struct: names are looked up as members of `value`.
#[derive(Clone)]
pub enum UsingEntry {
    /// Members of a struct value at a place (address held in the current function).
    Place {
        ty: TypeId,
        entity: EntityId,
    },
    /// Constants of a type (struct constants, enum members).
    Type(TypeId),
    /// A module's names, minus those an `only`/`except` filter hides.
    Module(ModuleId, Option<Arc<ast::UsingFilter>>),
    /// A resolved aggregate name filter; the target retains its original storage.
    Filtered(Box<UsingEntry>, Arc<ast::UsingFilter>),
}

impl UsingEntry {
    /// The variable whose members this entry brings in, when it is a place.
    pub fn place_entity(&self) -> Option<EntityId> {
        match self {
            Self::Place {
                entity, ..
            } => Some(*entity),
            Self::Filtered(entry, _) => entry.place_entity(),
            Self::Type(_) | Self::Module(..) => None,
        }
    }

    /// Returns the type whose members this entry brings in, or `None` for a module.
    pub fn member_type(&self) -> Option<TypeId> {
        match self {
            Self::Place {
                ty, ..
            }
            | Self::Type(ty) => Some(*ty),
            Self::Filtered(entry, _) => entry.member_type(),
            Self::Module(..) => None,
        }
    }

    /// `member_type`, when `name` is what the member is called there too: a filter that maps
    /// names can bring it in under another one.
    pub fn owner_of(&self, name: Sym) -> Option<TypeId> {
        match self {
            Self::Filtered(entry, filter) if filter_target(filter, name) == Some(name) => {
                entry.owner_of(name)
            }
            Self::Filtered(..) => None,
            Self::Place {
                ..
            }
            | Self::Type(_)
            | Self::Module(..) => self.member_type(),
        }
    }
}

/// A lexical scope: the names declared in it, its imports, its pending items and its `using` entries.
pub struct Scope {
    pub kind: ScopeKind,
    pub parent: Option<ScopeId>,
    /// A Code insertion's synthetic lookup scope declares into this lexical
    /// scope. Its parent still supplies captured-name lookup; real blocks have
    /// no such link and retain their own declaration boundary.
    pub inserted_into: Option<ScopeId>,
    pub module: ModuleId,
    pub file: Option<FileId>,
    /// Entities declared in the scope, by name. [`Scope::declared`] lists them in a stable order.
    names: HashMap<Sym, crate::few::Few<EntityId>>,
    pub imports: Vec<ImportEntry>,
    /// Conditional or generated top-level items whose declarations are not known yet.
    pub pending: Vec<Pending>,
    /// How many leading `pending` items are `Done`: a done item never changes again, so
    /// scans start after them (every name lookup into the scope asks).
    pub pending_done: usize,
    /// What expansion has worked out about `pending`; made when the first pass needs it, because most
    /// scopes never have a pending item.
    pub index: Option<Box<PendingIndex>>,
    /// The `using` entries in effect in the scope.
    pub usings: Vec<UsingEntry>,
    /// Where each `using` of a variable is written, by the variable it brings members in from.
    pub using_sites: Vec<(EntityId, Span)>,
    /// Procedure whose body this scope belongs to (locals are only visible inside it).
    pub proc_depth: u32,
    /// The procedure whose parameters and body a `Proc` scope holds (for `#this`), or the macro
    /// a `Macro` scope expands.
    pub proc: Option<ProcId>,
    /// Scopes consulted for names nothing else binds (code made by `compiler_get_code`
    /// falls back on the scopes its nodes were written in).
    pub fallbacks: Vec<ScopeId>,
}

/// What expansion has worked out about a scope's `pending` list.
#[derive(Default)]
pub struct PendingIndex {
    /// How many leading `pending` items are known to be `Done`, at least `pending_done`: the
    /// items that finished since an expansion last counted them are included, so an expansion
    /// inside another one's passes them once, not again for each.
    pub cleared: usize,
    /// Indexes into `pending` of the plain conditionals (`#if` and `#if ==` on names and constants) among
    /// the first `scanned` items: the only ones `expand_plain_ifs` can decide ahead of ordinary
    /// expansion, so it looks at no others.
    pub plain_items: Vec<usize>,
    pub scanned: usize,
    /// Indexes into `pending` of the `using` items among the first `scanned` items.
    pub using_items: Vec<usize>,
}

impl Scope {
    /// An empty scope.
    pub(super) fn new(
        kind: ScopeKind,
        parent: Option<ScopeId>,
        module: ModuleId,
        file: Option<FileId>,
        proc_depth: u32,
    ) -> Self {
        Self {
            kind,
            parent,
            inserted_into: None,
            module,
            file,
            names: HashMap::default(),
            imports: Vec::new(),
            pending: Vec::new(),
            pending_done: 0,
            index: None,
            usings: Vec::new(),
            using_sites: Vec::new(),
            proc_depth,
            proc: None,
            fallbacks: Vec::new(),
        }
    }

    /// The entities bound to `name` in this scope itself. Callers go through `Compiler::scope_names`.
    pub(super) fn names_get(&self, name: Sym) -> Option<&crate::few::Few<EntityId>> {
        self.names.get(&name)
    }

    /// The entities bound to `name`, to be changed. Callers go through `Compiler::scope_names_mut`.
    pub(super) fn names_get_mut(&mut self, name: Sym) -> Option<&mut crate::few::Few<EntityId>> {
        self.names.get_mut(&name)
    }

    /// Every name bound in this scope. Callers go through `Compiler::scope_all_names`.
    pub(super) fn names_all(&self) -> &HashMap<Sym, crate::few::Few<EntityId>> {
        &self.names
    }

    /// Every name bound in this scope, to be changed.
    pub(in crate::sema) fn names_all_mut(
        &mut self,
    ) -> &mut HashMap<Sym, crate::few::Few<EntityId>> {
        &mut self.names
    }

    /// How many leading `pending` items are known to be finished.
    pub fn finished_items(&self) -> usize {
        self.pending_done
            .max(self.index.as_ref().map_or(0, |i| i.cleared))
    }

    /// Indexes into `pending` of the plain conditionals among the items indexed so far.
    pub fn plain_items(&self) -> &[usize] {
        self.index.as_ref().map_or(&[], |i| &i.plain_items)
    }

    /// Indexes into `pending` of the `using` items among the items indexed so far.
    pub fn using_items(&self) -> &[usize] {
        self.index.as_ref().map_or(&[], |i| &i.using_items)
    }

    /// The index of the pending list, made empty on first use.
    pub fn pending_index(&mut self) -> &mut PendingIndex {
        self.index.get_or_insert_with(Box::default)
    }
}

/// A name the compiler defines itself.
#[derive(Clone, Debug)]
pub enum Builtin {
    Type(TypeId),
    /// `size_of`, `type_of`, ... handled specially by the call checker.
    Proc(BuiltinProc),
    /// Compiler-defined constants that depend on Preload (`OS`, `CPU`, ...).
    TargetConstant(Sym),
}

/// A procedure the call checker handles itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BuiltinProc {
    SizeOf,
    TypeOf,
    TypeInfo,
    InitializerOf,
    IsConstant,
    AlignOf,
    OffsetOf,
    IsValueType,
    CodeOf,
}

impl BuiltinProc {
    /// The name the procedure is called by.
    pub fn name(self) -> &'static str {
        match self {
            Self::SizeOf => "size_of",
            Self::TypeOf => "type_of",
            Self::TypeInfo => "type_info",
            Self::InitializerOf => "initializer_of",
            Self::IsConstant => "is_constant",
            Self::AlignOf => "align_of",
            Self::OffsetOf => "offset_of",
            Self::IsValueType => "is_value_type",
            Self::CodeOf => "code_of",
        }
    }
}

/// What an entity was declared as.
#[derive(Clone, Debug)]
pub enum EntityKind {
    /// Global or struct-level constant/variable from source.
    Decl {
        decl: Arc<ast::Decl>,
        /// Position of the entity's name in `decl.names`.
        index: usize,
    },
    /// `Name :: #import "X"`.
    Import(Arc<ast::Import>),
    Builtin(Builtin),
    /// A runtime local living at `addr` in the procedure being lowered.
    Local {
        ty: TypeId,
        /// Address of the variable in the function being lowered.
        addr: ir::Val,
        /// The `proc_depth` of the scope of the procedure that owns the variable.
        depth: u32,
    },
    /// A known constant (polymorphic bindings, module parameters, enum members...).
    Const {
        value: Value,
        ty: TypeId,
    },
    EnumMember {
        ty: TypeId,
        initializer: crate::sema::enums::Initializer,
    },
    /// `#placeholder` name awaiting a later definition.
    Placeholder,
    /// A generic declaration parameter before an instance supplies its value.
    UnboundGenericParameter,
}

/// What a resolved entity names.
#[derive(Clone, Debug)]
pub enum Resolved {
    Const {
        value: Value,
        ty: TypeId,
    },
    Proc(ProcId),
    /// An alias of an overload set (`dot :: dot_product;`).
    ProcSet(Vec<ProcId>),
    Global {
        storage: ir::Storage,
        ty: TypeId,
    },
    Module(ModuleId),
    Library(value::LibraryId),
    PolyStruct(value::PolyStructId),
}

/// How far an entity's resolution has got.
#[derive(Clone, Debug)]
pub enum EntityState {
    Unresolved,
    Resolving,
    Done(Resolved),
    /// Its compile-time code ran and failed (an assertion, a trap). It is not run again: the
    /// run may have had effects, and a retry would repeat them (and see state the failed run
    /// left behind, such as `context.handling_assertion_failure`).
    Failed(Box<Diagnostic>),
}

/// A named declaration and the state of its resolution.
pub struct Entity {
    pub name: Sym,
    pub span: Span,
    pub scope: ScopeId,
    /// Scope declarations are resolved in (the declaring file's scope for module-level names).
    pub home: ScopeId,
    pub exported: bool,
    pub kind: EntityKind,
    pub state: EntityState,
    /// Declared after `#scope_file` in a module file.
    pub file_private: bool,
    /// A constant declared without a type whose value is an untyped literal (`X :: 5`):
    /// uses of it convert like the literal would.
    pub untyped_const: bool,
    /// The untyped constant is an integer with a type of its own (`Origin::Run`).
    pub own_type: bool,
    /// An untyped constant declared as a complement, which stays one when read by name.
    pub complement: bool,
    /// The second number of a constant that has one (`Origin::Unsigned`).
    pub written: Option<crate::sema::origin::Written>,
    /// A parameter `#bake_arguments` fixed, bound as a constant in the copy's scope. The copy's
    /// body is the original's source, so its uses of the name are those of the parameter.
    pub baked_argument: bool,
    /// Where the declaration sits in the source relative to the others of its scope. A
    /// declaration made by expanding a conditional takes the place of the conditional, so the
    /// order does not depend on when the condition is decided. Ties (declarations of one
    /// conditional) are broken by position in the file.
    pub order: u32,
    /// Some name resolved to it. Kept only while the compile keeps marks for the lint rules
    /// `jaic` owns (`ide::marks`); an atomic, so resolving a name does not borrow the table for
    /// change.
    pub used: std::sync::atomic::AtomicBool,
}

#[cfg(test)]
mod tests {
    use super::{Entity, Pending, Scope};

    /// Entities and scopes live in vectors that double as they grow, so every byte of one is
    /// allocated about twice, for each of the tens of thousands a program makes. A field that
    /// most of them do not use belongs behind a box, or in a type narrow enough to fit the
    /// padding.
    #[test]
    fn the_per_item_records_stay_small() {
        assert!(size_of::<Entity>() <= 144, "{}", size_of::<Entity>());
        assert!(size_of::<Scope>() <= 216, "{}", size_of::<Scope>());
        assert!(size_of::<Pending>() <= 136, "{}", size_of::<Pending>());
    }
}
