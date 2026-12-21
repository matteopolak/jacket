//! Who a failure or a question about a procedure's parameters belongs to, for `IdeFacts`.

use super::IdeFacts;
use crate::diagnostics::Diagnostic;
use crate::fxhash::HashSet;
use crate::ide::owned::Owner;
use crate::sema::value::ProcId;
use crate::source::Span;

/// Who asked about the parameters of a procedure, and which questions were worked out.
#[derive(Default)]
pub(crate) struct Probed {
    pub(super) askers: HashSet<Owner>,
    done: HashSet<Span>,
}

impl IdeFacts {
    /// The running unit asks about the parameter of `proc` whose type is written at `span`:
    /// whether the facts of the question have to be recorded, which they are for the first
    /// asker (they are taken back when the last one that asked goes).
    pub(crate) fn note_probe(&mut self, proc: ProcId, span: Span) -> bool {
        let owner = self.owner;
        let probed = self.probes.entry(proc).or_default();

        if probed.askers.insert(owner) {
            self.probed_by.entry(owner).or_default().push(proc);
        }

        probed.done.insert(span)
    }

    /// Takes back what the questions about the parameters of `proc` recorded.
    pub(super) fn forget_probe(&mut self, proc: ProcId) {
        self.probes.remove(&proc);
        self.retract(Owner::Probe(proc));
    }

    /// Notes that `owner` failed with `error`.
    pub(crate) fn note_failure(&mut self, owner: Owner, error: &Diagnostic) {
        let known = self.failures.iter().any(|(o, span, message)| {
            *o == owner && *span == error.span && **message == *error.message
        });

        if !known {
            self.failures
                .push((owner, error.span, error.message.as_str().into()));
        }
    }

    /// Who an error `owner` reports belongs to: the unit that failed with it, when `owner` only
    /// asked for that unit.
    pub(crate) fn owner_of_error(&self, owner: Owner, error: &Diagnostic) -> Owner {
        if !matches!(owner, Owner::Body(_) | Owner::Signature(_) | Owner::Top) {
            return owner;
        }

        self.failures
            .iter()
            .find(|(_, span, message)| *span == error.span && **message == *error.message)
            .map_or(owner, |(failed, ..)| *failed)
    }
}
