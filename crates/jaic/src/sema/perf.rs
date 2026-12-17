//! What a workspace's `PERFORMANCE_REPORT` message reports, and the text of `DEBUG_DUMP` messages.
//!
//! The compiler counts as it goes: how long each compile-time run took and how often it had to
//! start over, how long lowering procedure bodies took, and how often a call asked for an
//! instance of a polymorphic procedure. `Compiler::export_performance_report` (in
//! `code_export.rs`) turns the counts into the message's records when the workspace finishes.
use std::time::Duration;

use super::procs::{BodyState, ProcTarget};
use super::{Compiler, HashMap, HashSet, ProcId, Span, ir};
use crate::platform::Stopwatch;
use crate::sema::Output;

/// One execution of compile-time code (a `#run`, or a constant that needed the interpreter).
#[derive(Clone)]
pub struct RunStat {
    /// Where the run is written.
    pub span: Span,
    /// The first procedure the code calls directly, which is the one `#run f()` runs.
    pub callee: Option<ir::FuncId>,
    /// How many times the run stopped for something that was not compiled yet and started over.
    pub stalls: u64,
    /// Wall time of the run, including any compile-time runs nested in it.
    pub elapsed: Duration,
    /// Steps of the execution budget the code used, when the interpreter counts them (it has a budget).
    pub steps: Option<u64>,
    /// Not inside another compile-time run: nested runs are part of the cost of the one
    /// around them, so a table of costs lists only the outermost.
    pub outermost: bool,
}

/// The requests for instances of one polymorphic procedure.
#[derive(Clone, Default)]
pub struct PolyStat {
    /// Where the requests came from, once each: a body lowered again after a failed attempt asks
    /// again from the same place.
    sites: HashSet<Span>,
    /// How many places asked.
    pub call_sites: u64,
    /// Requests answered by an instance made earlier for the same constants.
    pub by_constants: u64,
    /// The instances made, with where the request that made each came from.
    pub instances: Vec<(ProcId, Span)>,
}

/// The counts behind a workspace's `PERFORMANCE_REPORT` message.
#[derive(Default)]
pub struct PerfStats {
    /// Every compile-time run so far.
    pub runs: Vec<RunStat>,
    /// Time the interpreter spent in compile-time code. Runs inside runs count once.
    pub run_time: Duration,
    run_depth: u32,
    /// Time spent lowering procedure bodies to IR, without the compile-time code they ran.
    pub lowering: Duration,
    /// Requests for instances, by the polymorphic procedure asked.
    pub polys: HashMap<ProcId, PolyStat>,
    /// The polymorphic procedures in the order they were first asked for.
    pub poly_order: Vec<ProcId>,
    /// How many instances were made in answer to requests.
    pub solves_used: u64,
    /// Plain `#run`s of a cross build that the host twin ran instead of this compiler.
    pub twin_runs: u64,
    /// The metaprogram asked for the report's `#run` or polymorph sections, so uses of
    /// polymorphic procedures are recorded. Few builds ask, and the record costs a map entry
    /// and a set insert on every call.
    pub track_polys: bool,
}

impl PerfStats {
    /// Compile-time code is running (a `#run` is in progress).
    pub fn running(&self) -> bool {
        self.run_depth > 0
    }

    /// The interpreter is about to execute compile-time code.
    pub fn start_run(&mut self) -> Stopwatch {
        self.run_depth += 1;
        Stopwatch::start()
    }

    /// The execution that began at `since` is over.
    pub fn finish_run(&mut self, since: Stopwatch) -> Duration {
        self.run_depth -= 1;
        let elapsed = since.elapsed();

        if self.run_depth == 0 {
            self.run_time += elapsed;
        }

        elapsed
    }

    /// A procedure body at depth 0 starts lowering; returns the mark `finish_lowering` takes.
    pub fn start_lowering(&mut self) -> (Stopwatch, Duration) {
        (Stopwatch::start(), self.run_time)
    }

    /// The outermost body that began at `mark` is lowered: its time counts as lowering, less the
    /// compile-time code it ran, which counts as running.
    pub fn finish_lowering(&mut self, mark: (Stopwatch, Duration)) {
        let ran = self.run_time.saturating_sub(mark.1);

        self.lowering += mark.0.elapsed().saturating_sub(ran);
    }

    /// A use of polymorphic procedure `source` at `span` asked for an instance.
    pub fn poly_request(&mut self, source: ProcId, existing: bool, span: Span) {
        if !self.track_polys {
            return;
        }

        let stat = self.polys.entry(source).or_insert_with(|| {
            self.poly_order.push(source);
            PolyStat::default()
        });

        if !stat.sites.insert(span) {
            return;
        }

        stat.call_sites += 1;

        if existing {
            stat.by_constants += 1;
        }
    }

    /// The request made `instance`.
    pub fn poly_instance(&mut self, source: ProcId, instance: ProcId, span: Span) {
        self.solves_used += 1;

        if !self.track_polys {
            return;
        }

        if let Some(stat) = self.polys.get_mut(&source) {
            stat.instances.push((instance, span));
        }
    }

    /// How many requests there were in all.
    pub fn solves_invoked(&self) -> u64 {
        self.polys.values().map(|s| s.call_sites).sum()
    }
}

impl Compiler {
    /// The `DEBUG_DUMP` texts: one for each lowered procedure declared `#dump`, in the order the
    /// compiler made the procedures. Each is a heading and the listing of the procedure's IR.
    pub fn debug_dumps(&self) -> Vec<String> {
        let mut dumps = Vec::new();

        for (_, info) in self.pr.iter() {
            let dump = info
                .lit
                .header
                .flags
                .other
                .iter()
                .any(|flag| flag.name.as_str() == "dump");

            if !dump || info.is_poly || info.is_macro || info.body_state != BodyState::Done {
                continue;
            }

            let Some(ProcTarget::Func(func)) = info.target else {
                continue;
            };
            let Some(Some(body)) = self.out.program.funcs.get(func.0 as usize) else {
                continue;
            };
            let (line, _) = self
                .src
                .sources
                .try_get(info.span.file)
                .map_or((0, 0), |f| f.line_col(info.span.start));
            let path = self
                .src
                .sources
                .try_get(info.span.file)
                .map_or_else(String::new, |f| f.path.to_string());

            dumps.push(format!(
                "Dump of {} ({path}:{line}), jaic IR:\n{}",
                info.name.as_str(),
                self.out.program.listing(body)
            ));
        }

        dumps
    }
}

impl Output {
    /// The instructions and direct calls in the program lowered so far, for `Bytecode_Report`.
    pub fn instruction_counts(&self) -> (u64, u64) {
        let (mut calls, mut instructions) = (0, 0);

        for func in self.program.funcs.iter().flatten() {
            for block in &func.blocks {
                instructions += block.insts.len() as u64 + 1;
                calls += block
                    .insts
                    .iter()
                    .filter(|i| matches!(i, ir::Inst::Call(_)))
                    .count() as u64;
            }
        }

        (calls, instructions)
    }
}
