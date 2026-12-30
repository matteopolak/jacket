//! Released resources and escaping storage: the operations that end or let out storage, and
//! the findings about it.
use jaic::fxhash::HashSet;
use jaic::ide::lifetimes::{LifetimeBody, LifetimeEvent as Event, LifetimeOperand};
use jaic::sema::{ProcId, ScopeId};
use jaic::source::Span;

use super::{Built, Cell, DEAD, End, LIVE, Op, Release, Sweep, What};
use crate::rules::lifetime_summary::Root;
use crate::{Finding, syntax::Cx};

mod diagnostics;
mod retained;
use diagnostics::Proof;

use super::region::States;

#[derive(Clone, Copy, Debug)]
pub(super) enum Origin {
    /// A dynamic array's data pointer, at the release of the array's storage.
    Released,
    Heap,
    Temporary,
    Stack(ScopeId),
    Statement(Span),
    Incoming,
    Until(ProcId),
}

#[derive(Default)]
pub(crate) struct Reports {
    pub use_after_free: Vec<Finding>,
    pub double_free: Vec<Finding>,
    pub returned_local_address: Vec<Finding>,
    pub temp_storage_escape: Vec<Finding>,
}

impl Reports {
    pub(super) fn sorted(mut self) -> Self {
        for findings in [
            &mut self.use_after_free,
            &mut self.double_free,
            &mut self.returned_local_address,
            &mut self.temp_storage_escape,
        ] {
            findings.sort_by_key(|f| f.start);
            findings.dedup_by_key(|f| f.start);
        }

        self
    }
}

/// The findings of a candidate that was followed to `states`.
pub(super) fn emit(sweep: &Sweep<'_>, body: &LifetimeBody, states: &States<'_>, out: &mut Reports) {
    let candidate = sweep.candidate;
    let index = &sweep.built.index;
    // Where the pointer a load reads came from. Only labels use it; the proof is unchanged.
    let site = match sweep.built.blocks[candidate.block].op {
        Op::PointerLoad(_, source, ..) => index.allocation_site(source),
        _ => None,
    };
    let proof = Proof {
        cx: sweep.cx,
        body,
        sweep,
        built: sweep.built,
        kind: candidate.origin,
        origin: site.unwrap_or(candidate.span),
        states,
    };

    proof.emit(out);
    retained::emit(proof, out);
}
