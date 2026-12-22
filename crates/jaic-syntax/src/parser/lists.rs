//! The lists of the tree, collected on stacks the whole parse shares and copied out at their
//! exact size, so the tree keeps no spare room.
use super::{PResult, Parser};
use crate::ast::{Arg, Case, EnumItem, Expr, Param, Return, Stmt};

/// The items of the lists being collected: those of each kind on one stack, the items of an
/// inner list above those of the list around it.
#[derive(Default)]
pub(super) struct Stacks {
    args: Vec<Arg>,
    cases: Vec<Case>,
    enum_items: Vec<EnumItem>,
    exprs: Vec<Expr>,
    params: Vec<Param>,
    returns: Vec<Return>,
    stmts: Vec<Stmt>,
}

/// What a list of the tree holds.
pub(super) trait Listed: Sized {
    fn stack(stacks: &mut Stacks) -> &mut Vec<Self>;
}

macro_rules! listed {
    ($($item:ty => $stack:ident),*) => {$(
        impl Listed for $item {
            fn stack(stacks: &mut Stacks) -> &mut Vec<Self> {
                &mut stacks.$stack
            }
        }
    )*};
}

listed!(
    Arg => args,
    Case => cases,
    EnumItem => enum_items,
    Expr => exprs,
    Param => params,
    Return => returns,
    Stmt => stmts
);

impl Parser<'_> {
    /// The list of the items `collect` gives to [`Parser::item`]. A list that `collect` fails
    /// on leaves nothing behind.
    pub(super) fn list<T: Listed>(
        &mut self,
        collect: impl FnOnce(&mut Self) -> PResult<()>,
    ) -> PResult<Vec<T>> {
        let start = T::stack(&mut self.lists).len();
        let collected = collect(self);
        let items = T::stack(&mut self.lists).drain(start..);

        collected.map(|()| items.collect())
    }

    /// Add `item` to the list of its kind being collected.
    pub(super) fn item<T: Listed>(&mut self, item: T) {
        T::stack(&mut self.lists).push(item);
    }
}
