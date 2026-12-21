//! The identifier, name and receiver records of `IdeFacts`.
//! A mechanical split of `facts.rs`: the same items, re-exported from it.

use std::path::PathBuf;

use crate::ast;
use crate::diagnostics::Diagnostic;
use crate::fxhash::HashSet;
use crate::intern::Sym;
use crate::sema::ModuleId;
use crate::sema::scope::{EntityId, ScopeId};
use crate::sema::value::ProcId;
use crate::source::Span;
use crate::types::TypeId;


/// One identifier in the source and what it names.
#[derive(Clone, Debug)]
pub struct IdeRef {
    pub span: Span,
    pub what: IdeWhat,
    pub ty: TypeId,
    /// The name of a declaration (not a use).
    pub decl: bool,
    /// For a use of a constant written `X :: Y;`: the constant `X`. `what` is what it stands
    /// for (the procedures, the type), which signatures and inlay hints read; the name itself
    /// is `X`, which definition, references and rename follow.
    pub alias: Option<EntityId>,
}

/// What an `IdeRef` names.
#[derive(Clone, Debug)]
pub enum IdeWhat {
    Entity(EntityId),
    Member(Sym),
    Type(TypeId),
    Procs(Vec<ProcId>),
    Module(ModuleId),
}

impl IdeWhat {
    /// Which of two names recorded at the same span an answer takes: the facts come in the order
    /// the checks ran, which an edit changes, so the kind decides before the order does.
    pub(crate) fn rank(&self) -> u8 {
        match self {
            Self::Entity(_) => 0,
            Self::Procs(_) => 1,
            Self::Member(_) => 2,
            Self::Type(_) => 3,
            Self::Module(_) => 4,
        }
    }
}

impl IdeRef {
    /// The key the innermost of the names at a place is taken by: the smallest span, then the
    /// kind (`IdeWhat::rank`).
    pub(crate) fn innermost_key(&self) -> (u32, u8) {
        (self.span.end - self.span.start, self.what.rank())
    }
}

/// What kind of thing an `IdeName` is, for completion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IdeKind {
    Variable,
    Constant,
    Function,
    Type,
    Module,
    Field,
    EnumMember,
}

/// A name visible at a point, for completion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdeName {
    pub name: String,
    pub kind: IdeKind,
    pub detail: String,
    /// Where the name is declared (`Span::NONE` for builtins): doc comments are read from there.
    pub decl: Span,
    /// Where the docs are read from when that is not `decl`: what an alias without docs of its
    /// own names (`Compiler::ide_doc_site`).
    pub docs: Option<Span>,
    /// How a procedure is called, for completion to insert the call.
    pub call: Option<IdeCall>,
    /// The type of the value the name stands for, when it is a value whose type is known.
    pub ty: Option<TypeId>,
    /// The declaration carries `#deprecated`: completion marks it (`tags: [1]`).
    pub deprecated: bool,
    /// Offered, but not for every receiver the member name was checked with (a name only some
    /// call sites of a macro declare): completion lists it after the rest, or for a `Scope` value
    /// after the names every call site declares at the same nearness.
    pub partial: bool,
    /// How near the scope that declares a name of a `Scope` value is, smaller first: blocks
    /// from the innermost out, parameters, file names, imports. `0` when names are not ranked
    /// by it.
    pub near: u16,
}

/// The parameters of a procedure (every overload of a name) as far as inserting a call needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct IdeCall {
    /// No overload takes a parameter.
    pub parameterless: bool,
    /// The names of the leading parameters a call must pass (those before the first one with a
    /// default value or `..` variadic), for one procedure; `None` when the name is overloaded
    /// or its parameters are not known.
    pub required: Option<Vec<String>>,
}

impl IdeCall {
    /// A procedure whose parameters are not known (a builtin).
    pub fn unknown() -> Self {
        Self {
            parameterless: false,
            required: None,
        }
    }

    /// The call shape of a name that is both `self` and `other` (overloads).
    #[must_use]
    pub fn overloaded(&self, other: &Self) -> Self {
        Self {
            parameterless: self.parameterless && other.parameterless,
            required: None,
        }
    }

    /// Describes a call of the procedure with `headers`; `required` is known only for a single header.
    pub fn of_headers<'a>(headers: impl IntoIterator<Item = &'a ast::ProcHeader>) -> Self {
        let headers: Vec<&ast::ProcHeader> = headers.into_iter().collect();
        let required = match headers.as_slice() {
            [one] => Some(
                one.params
                    .iter()
                    .take_while(|p| p.default.is_none() && !p.variadic)
                    .map(|p| {
                        p.name
                            .as_ref()
                            .map_or_else(|| "arg".to_owned(), |n| n.name.as_str().to_owned())
                    })
                    .collect(),
            ),
            _ => None,
        };

        Self {
            parameterless: headers.iter().all(|h| h.params.is_empty()),
            required,
        }
    }
}

/// The receivers one owner saw left of a member name, in the order first seen, without repeats.
/// A macro called from many places records one per call site, so membership is a hash lookup.
#[derive(Clone, Debug, Default)]
pub(crate) struct ReceiverSet {
    pub(super) list: Vec<IdeReceiver>,
    pub(super) seen: HashSet<IdeReceiver>,
}

impl ReceiverSet {
    pub(super) fn of(receiver: IdeReceiver) -> Self {
        let mut set = Self::default();

        set.add(receiver);
        set
    }

    pub(super) fn add(&mut self, receiver: IdeReceiver) {
        if self.seen.insert(receiver) {
            self.list.push(receiver);
        }
    }
}

/// What `a.b.` refers to, for member completion.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum IdeReceiver {
    Value(TypeId),
    Type(TypeId),
    Module(ModuleId),
    /// A `Scope` value: `scope.name` looks `name` up as if written in that scope, among the
    /// locals that existed when the name was checked (entities numbered below the `u32`, the
    /// order the checker declared them in).
    Scope(ScopeId, u32),
}


pub(in crate::ide) type IdeMissingModuleEpoch = (usize, usize, usize, usize, u64);

pub(in crate::ide) struct IdeMissingModule {
    pub(in crate::ide) epoch: IdeMissingModuleEpoch,
    pub(in crate::ide) wanted: String,
    pub(in crate::ide) dir: PathBuf,
    pub(in crate::ide) import_paths: Vec<PathBuf>,
    pub(in crate::ide) preload: Option<PathBuf>,
    pub(in crate::ide) error: Box<Diagnostic>,
}

/// The same thing named (a polymorphic body checked again for another instance may not be).
pub(in crate::ide) fn same_what(a: &IdeWhat, b: &IdeWhat) -> bool {
    match (a, b) {
        (IdeWhat::Entity(x), IdeWhat::Entity(y)) => x == y,
        (IdeWhat::Member(x), IdeWhat::Member(y)) => x == y,
        (IdeWhat::Type(x), IdeWhat::Type(y)) => x == y,
        (IdeWhat::Procs(x), IdeWhat::Procs(y)) => x == y,
        (IdeWhat::Module(x), IdeWhat::Module(y)) => x == y,
        _ => false,
    }
}

/// What the checks of one thing agree on: `None` when there were none, `Some(None)` when two
/// gave different answers (or one did not know).
pub(super) fn agreed<T: PartialEq>(mut all: impl Iterator<Item = Option<T>>) -> Option<Option<T>> {
    let mut answer = all.next()?;

    for next in all {
        if answer != next {
            answer = None;
        }
    }

    Some(answer)
}
