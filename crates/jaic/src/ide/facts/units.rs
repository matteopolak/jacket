//! Who a failure or a question about a procedure's parameters belongs to, for `IdeFacts`.

use super::IdeFacts;
use crate::diagnostics::Diagnostic;
use crate::fxhash::HashSet;
use crate::ide::owned::Owner;
use crate::ide::rebase::{Rebase, rekey_set};
use crate::sema::value::ProcId;
use crate::source::Span;

/// Who asked about the parameters of a procedure, and which questions were worked out.
#[derive(Default)]
pub(crate) struct Probed {
    pub(super) askers: HashSet<Owner>,
    done: HashSet<Span>,
}

impl Probed {
    /// Moves the places of the questions answered. One in text replaced since is dropped: the
    /// question is asked of what is there now.
    pub(super) fn respan(&mut self, r: &mut Rebase<'_>) {
        rekey_set(&mut self.done, r);
    }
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
    /// For a compile that is not edited afterwards, as one lint run from the command line: the
    /// tables do not keep which keys each owner recorded, which only taking an owner's facts
    /// back needs. A table that is asked for it after all reads it out of its contributions, so
    /// `retract` still works.
    pub fn index_owners_when_asked(&mut self) {
        self.expansion_notes.index_owners_when_asked();
        self.insert_sources.index_owners_when_asked();
        self.call_spans.index_owners_when_asked();
        self.callees.index_owners_when_asked();
        self.passed.index_owners_when_asked();
        self.selected_polymorphs.index_owners_when_asked();
        self.tried_instances.index_owners_when_asked();
        self.struct_instances.index_owners_when_asked();
        self.needed_bodies.index_owners_when_asked();
        self.lookups.index_owners_when_asked();
        self.macro_returners.index_owners_when_asked();
        self.for_expansions.index_owners_when_asked();
        self.loop_hints.index_owners_when_asked();
        self.failed_runs.index_owners_when_asked();
        self.type_names.index_owners_when_asked();
        self.param_names.index_owners_when_asked();
        self.stand_ins.index_owners_when_asked();
        self.stand_in_members.index_owners_when_asked();
        self.expanded_macros.index_owners_when_asked();
        self.sketch_signatures.index_owners_when_asked();
        self.static_branches.index_owners_when_asked();
        self.ainfo_notes.index_owners_when_asked();
        self.assigned.index_owners_when_asked();
        self.addr_taken.index_owners_when_asked();
        self.body_evals.index_owners_when_asked();
        self.dead_runs.index_owners_when_asked();
        self.exprs.index_owners_when_asked();
        self.casts.index_owners_when_asked();
        self.operator_homes.index_owners_when_asked();
        self.used.index_owners_when_asked();
        self.failed_locals.index_owners_when_asked();
        self.used_imports.index_owners_when_asked();
        self.receivers.index_owners_when_asked();
        self.receiver_sets.index_owners_when_asked();
        self.instances.index_owners_when_asked();
        self.fields.index_owners_when_asked();
        self.member_uses.index_owners_when_asked();
        self.inferred_expected.index_owners_when_asked();
    }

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

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use crate::ide::{IdeFacts, IdeRoot};
    use crate::sema::{Compiler, Options, VirtualFs};
    use crate::source::{FileId, Span};

    const PATH: &str = "/units/main.jai";

    const TEXT: &str =
        "bad :: (a: Missing) {}\ngood :: (x: int) {}\nmain :: () { bad(1); good(2); }\n";

    /// A compile of `TEXT`, an open document, then the same file moved a line down.
    fn moved(places: impl Fn(&IdeFacts) -> Vec<Span>) -> (Vec<Span>, Vec<Span>) {
        let mut fs = VirtualFs::default();

        fs.insert(PATH, TEXT.as_bytes());
        let mut options = Options::host();

        options.runtime_support = false;
        options.stack_trace = false;
        let mut compiler = Compiler::new(options, Arc::new(fs));
        let facts = IdeFacts::new(vec![IdeRoot::under("/units/")]);

        compiler
            .ed
            .record(facts.with_files(vec![PathBuf::from(PATH)]));
        let _ = compiler.compile_program(Path::new(PATH));

        compiler.ide_check_all();
        let before = places(compiler.ed.facts().unwrap());
        let file: FileId = before[0].file;

        compiler
            .ide_rebase_file(file, format!("\n{TEXT}").into(), &|_, at| Some(at + 1))
            .unwrap();

        (before, places(compiler.ed.facts().unwrap()))
    }

    fn down(spans: &[Span]) -> Vec<Span> {
        spans
            .iter()
            .map(|&s| Span {
                start: s.start + 1,
                end: s.end + 1,
                ..s
            })
            .collect()
    }

    #[test]
    fn a_rebase_moves_the_places_of_failures() {
        let (before, after) = moved(|facts| facts.failures.iter().map(|f| f.1).collect());

        assert!(!before.is_empty());
        assert_eq!(after, down(&before));
    }

    #[test]
    fn a_rebase_moves_the_places_of_answered_questions_about_parameters() {
        let (before, after) = moved(|facts| {
            let mut spans: Vec<Span> = facts
                .probes
                .values()
                .flat_map(|p| p.done.iter().copied())
                .collect();

            spans.sort_unstable_by_key(|s| (s.file.0, s.start));
            spans
        });

        assert!(!before.is_empty());
        assert_eq!(after, down(&before));
    }
}
