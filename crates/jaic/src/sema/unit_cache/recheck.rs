//! What a compile takes from the cache spares it the types that checking and running would have
//! made, and code can list them (`get_type_table`). A compile whose sources name the type table
//! takes nothing (`Compiler::its_work_is_listed`), but such a source may come after something was
//! taken: a file that an `#if` or an `#insert` loads. So a compile notes what it takes, and when
//! the table is read it checks and runs that as a compile with no cache would have.
use std::sync::Arc;

use super::StoredValue;
use super::runs::StoredModify;
use crate::diagnostics::{Code, Diagnostic, Severity};
use crate::ir;
use crate::sema::lower::FnCtx;
use crate::sema::modify::TakenModify;
use crate::sema::{Compiler, ProcId, Result};
use crate::source::Span;
use crate::types::TypeId;

/// Something the cache answered in place of checking or running it.
pub(in crate::sema) enum Taken {
    /// The body of a procedure.
    Body(ProcId),
    Run(Box<TakenRun>),
    /// A `#modify` block, and what it gave.
    Modify(Box<TakenModify>, Arc<StoredModify>),
}

/// What the cache answered, in order, each with how many files the compile had then.
pub(in crate::sema) type TakenList = Vec<(u32, Taken)>;

/// A run, ready to be made.
pub(in crate::sema) struct TakenRun {
    pub thunk: FnCtx,
    /// The type of each result, and the global the run leaves it in.
    pub results: Vec<(TypeId, ir::GlobalId)>,
    pub answer: Arc<Vec<StoredValue>>,
    pub span: Span,
}

impl Compiler {
    /// Notes that the cache answered `taken`.
    pub(in crate::sema) fn note_taken(&mut self, taken: Taken) {
        self.ty.taken.push((self.src.sources.len() as u32, taken));
    }

    /// Checks and runs what the cache answered so far, so that the types this makes exist. The
    /// results are the ones there are already, so nothing is said or counted a second time, and
    /// an error is the compiler's own. Nothing is taken from the cache from here on.
    pub(in crate::sema) fn recheck_taken(&mut self) -> Result<()> {
        if self.ty.taken.is_empty() {
            return Ok(());
        }

        // A run was answered because no global had changed: it starts from there again.
        let before = self.ct.interp.rewind(&self.out.program);
        let context = before.as_ref().and_then(|_| self.rewind_context());
        let (state, changed_runs) = (self.ct.state_changed.take(), self.ct.changed_runs);
        let warnings = self.diag.warnings.len();
        let runs = self.meta.perf.runs.len();
        let mut result = Ok(());

        while result.is_ok() && !self.ty.taken.is_empty() {
            for (files, taken) in std::mem::take(&mut self.ty.taken) {
                let around = self.ns.files_then.replace(files);

                result = self.recheck(taken, before.is_some());
                self.ns.files_then = around;

                if result.is_ok()
                    && let Some(error) = self.diag.warnings[warnings..]
                        .iter()
                        .find(|d| d.severity == Severity::Error)
                {
                    result = Err(Box::new(error.clone()));
                }

                if result.is_err() {
                    break;
                }
            }
        }

        self.diag.warnings.truncate(warnings);
        self.meta.perf.runs.truncate(runs);
        self.ct.changed_runs = changed_runs;
        self.ct.state_changed = state.map(|(_, changed)| (self.ct.executions, changed));

        if let Some((start, changed)) = context {
            self.ct.temporary.restart(start, changed);
        }

        if let Some(before) = before {
            self.ct.interp.put_back(&before);
        }

        result
    }

    /// Has the runs of a recheck start with the context as compile-time code first finds it.
    fn rewind_context(&mut self) -> Option<(Vec<u8>, bool)> {
        let context = self.ct.context?;
        let size = self.ct.temporary.record.as_ref()?.context;

        if !self.ct.temporary.running() {
            return None;
        }

        let start = self.ct.interp.read(context, size)?;

        Some(self.ct.temporary.restart(start, false))
    }

    /// Makes `taken`. `rewound`: the globals hold what they did when the cache answered, so a run
    /// gives that answer again.
    fn recheck(&mut self, taken: Taken, rewound: bool) -> Result<()> {
        let (what, span, result) = match taken {
            Taken::Body(id) => {
                let result = self.with_open_block(|c| c.lower_body_code(id, None));
                let proc = self.proc(id);

                (
                    format!("the body of `{}`", proc.name),
                    proc.span,
                    result.map(|()| true),
                )
            }
            Taken::Run(run) => {
                let span = run.span;

                (
                    format!("`{}`", self.run_label(span)),
                    span,
                    self.recheck_run(*run),
                )
            }
            Taken::Modify(block, answer) => {
                let (what, span) = (block.what.clone(), block.span);
                let again = self.rerun_modify(*block);
                let same = self.modify_answer(&again, &what).as_ref() == Some(&*answer);

                // A block that rejects its arguments is an answer too.
                let result = if same {
                    Ok(true)
                } else {
                    again.map(|_| false)
                };

                (format!("the `#modify` of {what}"), span, result)
            }
        };
        let problem = match result {
            Ok(same) if same || !rewound => return Ok(()),
            Ok(_) => "it gives another answer".to_string(),
            Err(error) => error.message.clone(),
        };

        Err(Box::new(Diagnostic::new(
            Code::InternalError,
            span,
            format!(
                "internal compiler error: {what} was taken from the module cache, and making it again for the type table failed: {problem}"
            ),
        )))
    }

    /// Whether `run` gives the answer the cache gave.
    fn recheck_run(&mut self, run: TakenRun) -> Result<bool> {
        self.call_thunk(run.thunk, run.span)?;

        let mut again = Vec::with_capacity(run.results.len());

        for (ty, global) in run.results {
            let address = self
                .ct
                .interp
                .global_addr(&self.out.program, global)
                .map_err(|t| {
                    Box::new(Diagnostic::new(
                        Code::RuntimeTrap,
                        run.span,
                        t.into_message(),
                    ))
                })?;

            again.extend(StoredValue::of_value(
                &self.read_value(address, ty, run.span)?,
            ));
        }

        Ok(again == *run.answer)
    }
}
