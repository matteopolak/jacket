//! The record of what plain `#run`s call that not every machine can
//! (`interp::portability`): which code runs as which `#run`.
use super::Compiler;
use crate::ast;
use crate::interp::portability::UnportableCall;
use crate::source::Span;

impl Compiler {
    /// Record, for each plain `#run` this compile executes, the first foreign call it makes
    /// that some machine compiling the program could not make. Read it back with
    /// [`Compiler::unportable_calls`]. A compile that records lint facts does so anyway.
    ///
    /// ```ignore
    /// compiler.record_run_calls();
    /// compile(&mut compiler)?;
    ///
    /// for call in compiler.unportable_calls() {
    ///     println!("`{}` is not everywhere", call.symbol);
    /// }
    /// ```
    pub fn record_run_calls(&mut self) {
        self.ct.interp.run_calls.enabled = true;
    }

    /// What [`Compiler::record_run_calls`] recorded so far, in the order the runs made the calls.
    /// A call's file number is a `FileId` of this compiler's sources.
    pub fn unportable_calls(&self) -> &[UnportableCall] {
        &self.ct.interp.run_calls.found
    }

    /// Notes that the compile-time code at `executed` is the `#run` written at `run`: a
    /// `#run,host`, which describes this machine, or a plain one.
    pub(super) fn note_plain_run(&mut self, executed: Span, run: Span, flags: &[ast::Ident]) {
        if flags.iter().any(|f| f.name.as_str() == "host") {
            self.ct.host_runs.insert(executed);
            return;
        }

        if self.ct.interp.run_calls.enabled || self.ed.facts().is_some_and(|ide| ide.lint) {
            self.ct.plain_runs.insert(executed, run);
        }
    }
}
