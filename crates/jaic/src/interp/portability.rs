//! Which calls a plain `#run` made that some machine compiling the program could not make, with
//! the calls that led to each: what jailint's `unportable_run` reports.
//!
//! The record is of calls made, so code under an `#if` or a branch the target does not take is
//! never in it, and a `#run,host` is not recorded. Whether a machine can make a call is asked of
//! the interpreter's own table (`foreign/reach.rs`), whichever machine is compiling.
//!
//! A linter turns it on (`Compiler::record_run_calls`), the compiler names the plain `#run` it
//! is executing, `Interp::call_foreign` adds what that run calls, and
//! `Compiler::unportable_calls` reads the record back.
use super::Interp;
pub use super::foreign::Machine;
use super::foreign::machines_without;
use crate::fxhash::HashSet;
use crate::ir::{ForeignId, Program};
use crate::source::Span;

/// A call on the way from a `#run` to a procedure some machine lacks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CallSite {
    /// The file (`Program::file_paths`), line and column of the statement making the call.
    pub at: Option<(u32, u32, u32)>,
    /// The name of the procedure called there.
    pub callee: String,
}

#[derive(Clone, Debug)]
pub struct UnportableCall {
    /// The `#run`.
    pub run: Span,
    /// The foreign procedure's name in its library.
    pub symbol: String,
    /// The machines that cannot make the call.
    pub machines: Vec<Machine>,
    /// From the `#run`'s own statement to the one calling `symbol`.
    pub path: Vec<CallSite>,
}

#[derive(Default)]
pub(crate) struct RunCalls {
    pub enabled: bool,
    /// The plain `#run` executing, and how many calls were on the stack when it started.
    pub run: Option<(Span, usize)>,
    /// The first such call of each `#run`.
    pub found: Vec<UnportableCall>,
    /// Foreign procedures every machine can call.
    portable: HashSet<u32>,
}

impl Interp {
    /// How many calls are on the stack.
    pub(crate) fn call_depth(&self) -> usize {
        self.calls.len()
    }

    /// Record the call of foreign procedure `id` the current `#run` is making, when it is the
    /// run's first that some machine cannot make.
    #[cold]
    pub(super) fn note_run_call(&mut self, program: &Program, id: ForeignId) {
        let Some((run, base)) = self.run_calls.run else {
            return;
        };

        if self.run_calls.portable.contains(&id.0)
            || self.run_calls.found.iter().any(|call| call.run == run)
        {
            return;
        }

        let machines = machines_without(program, id);

        if machines.is_empty() {
            self.run_calls.portable.insert(id.0);
            return;
        }

        let symbol = &program.foreigns[id.0 as usize].symbol;
        // Frame k runs `calls[k]` and calls frame k + 1 from the location kept with it; the
        // innermost frame is at the current statement, calling the foreign procedure. Frame
        // `base` is the `#run`'s own.
        let mut path: Vec<CallSite> = self
            .calls
            .iter()
            .skip(base + 1)
            .map(|call| CallSite {
                at: call.1,
                callee: program
                    .func_names
                    .get(call.0.0 as usize)
                    .cloned()
                    .unwrap_or_default(),
            })
            .collect();

        path.push(CallSite {
            at: self.loc,
            callee: symbol.clone(),
        });
        self.run_calls.found.push(UnportableCall {
            run,
            symbol: symbol.clone(),
            machines,
            path,
        });
    }
}
