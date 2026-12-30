//! What each operation does to the values a candidate follows. The index, the sweep and the
//! witnesses all read this one table, so an operation means the same to each of them.
use jaic::intern::Sym;
use jaic::sema::{ProcId, ScopeId};
use jaic::source::Span;

use super::{Mutation, Op, Origin, Part, tasks};

/// What a candidate asks about the storage it points into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Question {
    /// Whether it moved, and with `elements` whether the element there is still the same one.
    Moved {
        elements: bool,
    },
    /// Whether it was released, or the scope that holds it ended.
    Released,
}

/// The candidates an effect concerns.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Who {
    Both,
    Moved,
    Released,
}

impl Who {
    pub(super) fn asks(self, question: Question) -> bool {
        match self {
            Self::Both => true,
            Self::Moved => question != Question::Released,
            Self::Released => question == Question::Released,
        }
    }
}

/// What ends.
#[derive(Clone, Debug)]
pub(super) enum What {
    /// The buffer of the dynamic array at this place: it is allocated again elsewhere.
    Buffer(usize),
    /// Whatever code nobody can see reaches from this place.
    Reachable(usize),
    /// Elements of the array at this place, which move or go.
    Elements(usize, Box<Mutation>),
    /// What a value points to.
    Value(Release),
    /// What a place owns, through the values of `cells`.
    Owned {
        region: usize,
        cells: Vec<usize>,
        /// The callee frees this place and then replaces it, so the release is of what the place
        /// held before the call and comes before the replacement.
        first: bool,
    },
    /// All of temporary storage.
    Temporary,
    /// Temporary storage allocated since the watermark in this cell.
    Since(usize),
    /// What this procedure returned the last time.
    Until(ProcId),
    Scope(ScopeId),
    Statement(Span),
}

#[derive(Clone, Debug)]
pub(super) struct Release {
    pub(super) cell: usize,
    pub(super) callee: ProcId,
    /// Only what the value owns is released, so the value itself stays usable.
    pub(super) contents: bool,
    /// With `contents`, the member chains holding the released storage; `None` means unknown.
    pub(super) fields: Option<Vec<Vec<Sym>>>,
    /// The release of a dynamic array's data pointer, made up beside the release of its
    /// storage (`Origin::Released`): it says nothing about any other value.
    pub(super) data: bool,
}

impl Release {
    pub(super) fn whole(cell: usize, callee: ProcId) -> What {
        What::Value(Self {
            cell,
            callee,
            contents: false,
            fields: None,
            data: false,
        })
    }
}

impl What {
    pub(super) fn who(&self) -> Who {
        match self {
            Self::Buffer(_) | Self::Reachable(_) | Self::Elements(..) => Who::Moved,
            _ => Who::Released,
        }
    }

    /// The cells whose values it is released through.
    pub(super) fn cells(&self) -> &[usize] {
        match self {
            Self::Value(release) => std::slice::from_ref(&release.cell),
            Self::Owned {
                cells, ..
            } => cells,
            _ => &[],
        }
    }
}

/// The end of a life, or where not `sure`, one that only strict mode counts.
#[derive(Clone, Debug)]
pub(super) struct End {
    pub(super) what: What,
    pub(super) sure: bool,
    pub(super) span: Span,
}

impl Op {
    pub(super) fn ends(what: What, span: Span) -> Self {
        Self::End(End {
            what,
            sure: true,
            span,
        })
    }

    pub(super) fn may_end(what: What, span: Span) -> Self {
        Self::End(End {
            what,
            sure: false,
            span,
        })
    }
}

impl Op {
    /// The value an operation looks at, and where: what a finding is about.
    pub(super) fn observed(&self) -> Option<(usize, Span)> {
        match self {
            Self::Use(cell, span)
            | Self::ObserveValue(cell, span)
            | Self::Read {
                cell,
                span,
                ..
            }
            | Self::Return {
                cell,
                span,
                ..
            }
            | Self::Escape {
                cell,
                span,
                ..
            } => Some((*cell, *span)),
            Self::End(end) if end.sure => Some((*end.what.cells().first()?, end.span)),
            _ => None,
        }
    }
}

/// The one kind of candidate a start concerns.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Only {
    /// Those that follow a logical entry rather than an address.
    Entry,
    /// Those of a dynamic array's released data.
    Data,
}

/// One thing an operation does, to one cell, those under a place or all of them.
#[derive(Clone, Copy)]
pub(super) enum Effect<'a> {
    /// The cell takes a pointer whose life starts here.
    Starts(usize, Option<Only>),
    /// The first cell takes what the second, a place in memory, holds.
    Loads(usize, usize),
    /// The first cell of each pair takes what the second held, all at once.
    Copies(&'a [(usize, usize)]),
    Forgets(usize),
    /// The cells of a place and of everything under it are forgotten.
    ForgetsUnder(usize),
    ForgetsAll,
    /// A place, and so the storage under it, is replaced: pointers into the old storage no
    /// longer follow it, but dead ones stay dead.
    Renews(usize),
    /// The cell still points into its storage, at an element nobody can tell.
    Displaces(usize),
    Ends(&'a End),
    /// The cell takes the watermark of temporary storage.
    Marks(usize),
    Borrower(&'a tasks::Op),
    /// The values of the cells matter here.
    Reads(&'a [usize]),
}

impl Op {
    /// The table: each operation's effects, in order, and the candidates each concerns.
    pub(super) fn effects(&self) -> impl Iterator<Item = (Who, Effect<'_>)> {
        use std::slice::from_ref;

        use Effect::{
            Borrower, Copies, Displaces, Ends, Forgets, ForgetsAll, ForgetsUnder, Loads, Marks,
            Reads, Renews, Starts,
        };
        use Who::{Both, Moved, Released};

        let one = |who, effect| [Some((who, effect)), None];
        let row = match self {
            Self::Borrow(b) if matches!(b.part, Part::Entry(_)) => {
                one(Moved, Starts(b.cell, Some(Only::Entry)))
            }
            Self::Borrow(b) => one(Both, Starts(b.cell, None)),
            Self::Seed {
                cell,
                origin: Origin::Released,
                ..
            } => one(Released, Starts(*cell, Some(Only::Data))),
            Self::Seed {
                cell, ..
            } => one(Released, Starts(*cell, None)),
            Self::PointerLoad(to, from, ..) => one(Both, Loads(*to, *from)),
            Self::Copy(pairs) => one(Both, Copies(pairs)),
            Self::Inherit(pair) => one(Released, Copies(from_ref(pair))),
            Self::Define(cell) => one(Both, Forgets(*cell)),
            Self::Select(place) => one(Released, ForgetsUnder(*place)),
            Self::Replace(place) => [
                Some((Released, ForgetsUnder(*place))),
                Some((Both, Renews(*place))),
            ],
            Self::Barrier => one(Both, ForgetsAll),
            Self::ForgetElement(cell) => one(Moved, Displaces(*cell)),
            Self::Mark(cell) => one(Released, Marks(*cell)),
            Self::End(end) => [
                Some((end.what.who(), Ends(end))),
                end.sure.then(|| (Released, Reads(end.what.cells()))),
            ],
            Self::Task(task) => [
                Some((Released, Borrower(task))),
                Some((Released, Reads(task.borrowed()))),
            ],
            Self::Use(cell, _)
            | Self::Read {
                cell, ..
            } => one(Both, Reads(from_ref(cell))),
            Self::ObserveValue(cell, _) => one(Moved, Reads(from_ref(cell))),
            Self::Return {
                cell, ..
            }
            | Self::Escape {
                cell, ..
            } => one(Released, Reads(from_ref(cell))),
            _ => [None, None],
        };

        row.into_iter().flatten()
    }

    /// The effects that concern a candidate that asks `question`.
    pub(super) fn effects_on(&self, question: Question) -> impl Iterator<Item = Effect<'_>> {
        self.effects()
            .filter_map(move |(who, effect)| who.asks(question).then_some(effect))
    }
}
