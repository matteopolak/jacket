//! Advancing a workspace one step at a time and resuming failed loads.
use std::sync::Arc;

use super::output::{Written, finish_custom_link, write_now, write_output};
use super::registry::{new_compiler, phase, record_event, wasi_runtime_import};
use super::settings::ReportSeverity;
use super::state::{
    EVENT_COMPLETE, EVENT_DEBUG_DUMP, EVENT_ERROR, EVENT_FAILED_IMPORT, EVENT_FILE, EVENT_IMPORT,
    EVENT_PERFORMANCE_REPORT, EVENT_PHASE, EVENT_TYPECHECKED, Event, FailedLoad,
    INTERCEPT_REPORT_POLYMORPHS, INTERCEPT_REPORT_RUNS, PHASE_ALL_SOURCE_CODE_PARSED,
    PHASE_TYPECHECKED_ALL_WE_CAN, SharedWorkspaces, Stage,
};
use crate::diagnostics::Diagnostic;
use crate::ide::Recorder;
use crate::records::Records;
use crate::sema::{Compiler, Contents, Modification, ProgramSource};

/// Advance workspace `id` by one step, queueing the messages it produces:
/// Open → (load, run directives) Checked → (more sources, or generate code
/// and write output) Done. An intercepted workspace stops after loading its sources (Parsed):
/// the metaprogram sees their `FILE` and `IMPORT` messages and may add sources before any
/// compile-time code runs. Errors are reported and end in a failed COMPLETE.
///
/// `budget` is the interpreter block budget of whoever drives the workspace (the metaprogram's
/// interpreter, or the top-level compiler). The workspace's compile-time code draws from it
/// and hands back what is left, so one budget bounds the whole compilation however many
/// workspaces a metaprogram creates.
pub(super) fn step(
    shared: &SharedWorkspaces,
    id: i64,
    budget: &mut Option<u64>,
    nested: bool,
) -> Result<(), String> {
    // The metaprogram that asked for the step waits for it.
    let _clock = crate::interp::spent::compiler_works();

    if shared.borrow().current.contains(&id) {
        return Err(format!(
            "compile-time workspace dependency cycle: workspace {id} is already active"
        ));
    }

    if shared.borrow_mut().ws(id)?.link.is_some() {
        return finish_custom_link(shared, id);
    }

    if shared.borrow_mut().ws(id)?.awaiting_write {
        return finish_write(shared, id);
    }

    if shared.borrow_mut().ws(id)?.failed_load.is_some() && resume_failed_load(shared, id)? {
        return Ok(());
    }

    let Some(StepInputs {
        stage,
        compiler,
        pending,
        modifications,
    }) = take_step_inputs(shared, id)?
    else {
        return Ok(());
    };
    let mut compiler = match compiler {
        Some(c) => c,
        None => new_compiler(shared, id)?,
    };

    {
        let mut reg = shared.borrow_mut();
        let ws = reg.ws(id)?;

        compiler.epochs.code_may_arrive = ws.intercepted;
        compiler.meta.perf.track_polys = ws.intercepted
            && ws.intercept_flags & (INTERCEPT_REPORT_RUNS | INTERCEPT_REPORT_POLYMORPHS) != 0;
        compiler.epochs.checking_is_reported =
            ws.intercepted && (compiler.meta.perf.track_polys || typechecked_named(&compiler));
    }
    compiler.ct.interp.step_budget = *budget;
    compiler.ct.interp.nested_eval = nested;
    // The registry borrow is released while the compiler runs: its
    // compile-time code may call back into the registry.
    shared.borrow_mut().current.push(id);
    let name = shared.borrow_mut().ws(id)?.name.clone();
    let span = crate::progress::workspace_span(id, &name);
    let original_sources = if stage == Stage::Parsed {
        let mut all = std::mem::take(&mut shared.borrow_mut().ws(id)?.parsed_sources);

        all.extend(pending.iter().cloned());
        all
    } else {
        pending.clone()
    };
    let mut events = Vec::new();
    let (result, lowering) = advance(
        shared,
        id,
        &mut compiler,
        stage,
        (pending, modifications),
        &mut events,
    );
    // Read after the compiler ran: its compile-time code may have asked for interception.
    let intercepted = shared.borrow_mut().ws(id)?.intercepted;
    let (mut file_events, reported) =
        export_checked_events(shared, &mut compiler, &result, intercepted, &mut events);
    let result = finish_lowering(
        shared,
        &mut compiler,
        result,
        (lowering, reported, intercepted),
        &mut events,
    );

    count_waiting(&compiler, &mut events);

    shared.borrow_mut().current.pop();
    *budget = compiler.ct.interp.step_budget;
    let outcome = settle(
        shared,
        id,
        &mut compiler,
        (result, stage, intercepted),
        &mut events,
    )?;

    drop(span);
    file_events.extend(events);
    store_step(shared, id, compiler, outcome, file_events, original_sources)
}

/// The step after `PRE_WRITE_EXECUTABLE`: write the output the metaprogram was told about and
/// end the workspace (or wait for its custom link).
fn finish_write(shared: &SharedWorkspaces, id: i64) -> Result<(), String> {
    let mut compiler = {
        let mut reg = shared.borrow_mut();
        let ws = reg.ws(id)?;

        ws.awaiting_write = false;
        ws.compiler
            .take()
            .expect("the compiler of a workspace being written")
    };
    let mut events = Vec::new();
    let (next, failed) = match write_now(shared, id, &mut compiler, &mut events)? {
        Written::Done(ok) => (Stage::Done, !ok),
        Written::AwaitingLink => (Stage::Checked, false),
        Written::AwaitingWrite => unreachable!("the output was announced already"),
    };

    if next == Stage::Done {
        events.extend(performance_event(shared, id, &mut compiler));
        events.push(Event {
            kind: EVENT_COMPLETE,
            ints: vec![failed as i64],
            strings: Vec::new(),
        });
    }

    let outcome = Outcome {
        next,
        failed,
        held: None,
    };
    store_step(shared, id, compiler, outcome, events, Vec::new())
}

/// What the compiler of one step produced once its result was settled.
struct Outcome {
    next: Stage,
    failed: bool,
    /// The error text of a load that failed on imports a metaprogram may still provide.
    held: Option<String>,
}

/// What a step takes out of the registry: the workspace's stage, its compiler (none before the
/// first step), the sources queued since the last step and its procedure modifications.
struct StepInputs {
    stage: Stage,
    compiler: Option<Box<Compiler>>,
    pending: Vec<ProgramSource>,
    modifications: Vec<Modification>,
}

/// `None` when the workspace is finished.
fn take_step_inputs(shared: &SharedWorkspaces, id: i64) -> Result<Option<StepInputs>, String> {
    let mut reg = shared.borrow_mut();
    let ws = reg.ws(id)?;

    if ws.stage == Stage::Done {
        return Ok(None);
    }

    Ok(Some(StepInputs {
        stage: ws.stage,
        compiler: ws.compiler.take(),
        pending: std::mem::take(&mut ws.pending),
        modifications: std::mem::take(&mut ws.modifications),
    }))
}

/// Apply the modifications and move the compiler through `stage`. The flag says the compiler
/// ran out of sources and lowered what is reachable, so the program may now be complete.
fn advance(
    shared: &SharedWorkspaces,
    id: i64,
    compiler: &mut Compiler,
    stage: Stage,
    (mut pending, modifications): (Vec<ProgramSource>, Vec<Modification>),
    events: &mut Vec<Event>,
) -> (Result<Stage, Box<Diagnostic>>, bool) {
    let modified = modifications
        .into_iter()
        .try_for_each(|m| compiler.modify_procedure(m));

    if stage == Stage::Open {
        let reg = shared.borrow();
        let settings = &reg.list[id as usize].settings;

        if let Some(import) = wasi_runtime_import(settings.llvm_target) {
            pending.push(ProgramSource::Generated(import.into()));
        }
    }

    let intercepted = shared.borrow_mut().ws(id).is_ok_and(|ws| ws.intercepted);
    let mut lowering = false;
    let result = modified.and_then(|()| match stage {
        Stage::Open if intercepted => compiler.parse_sources(&pending).map(|()| {
            events.push(phase(PHASE_ALL_SOURCE_CODE_PARSED));
            Stage::Parsed
        }),
        Stage::Parsed => pending
            .iter()
            .try_for_each(|source| compiler.add_source(source))
            .and_then(|()| compiler.settle_parsed())
            .and_then(|()| {
                // Settling loaded modules the metaprogram has not heard of: it answers their
                // `IMPORT` and `FILE` messages (it may add code to them) before anything is decided.
                // One that stopped intercepting reads none, so nothing waits for it.
                if intercepted && compiler.has_unannounced_files() {
                    return Ok(Stage::Parsed);
                }

                settle_for_metaprogram(compiler)?;
                events.push(phase(PHASE_TYPECHECKED_ALL_WE_CAN));
                Ok(Stage::Checked)
            }),
        Stage::Open => compiler.begin_sources(&pending).map(|()| {
            lower_for_metaprogram(compiler);
            events.push(phase(PHASE_ALL_SOURCE_CODE_PARSED));
            events.push(phase(PHASE_TYPECHECKED_ALL_WE_CAN));
            Stage::Checked
        }),
        Stage::Checked if !pending.is_empty() => pending
            .iter()
            .try_for_each(|source| compiler.add_source(source))
            .and_then(|()| compiler.settle_relowering())
            .and_then(|()| settle_for_metaprogram(compiler))
            .map(|()| {
                events.push(phase(PHASE_TYPECHECKED_ALL_WE_CAN));
                Stage::Checked
            }),
        // Out of sources: lower what is reachable first; what that reports may make
        // the metaprogram add more before the program is generated.
        Stage::Checked => compiler.relower_modified().map(|()| {
            compiler.lower_reachable();

            if intercepted && typechecked_named(compiler) {
                compiler.check_unnamed_structs();
            }

            lowering = true;
            Stage::Checked
        }),
        Stage::Done => unreachable!(),
    });

    if let Ok(mut reg) = shared.try_borrow_mut()
        && reg.record_files
    {
        reg.read_files
            .extend(compiler.read_files().map(std::path::Path::to_path_buf));
    }

    (result, lowering)
}

/// Before `TYPECHECKED_ALL_WE_CAN`: the metaprogram gets the bodies that can be lowered with the
/// code it has added (`lower_for_metaprogram`). What still waits for a name only a metaprogram
/// could add (`#exists`) is decided then, as nothing else can progress, and the bodies that
/// depended on it are lowered too: the phase says everything that could be checked was.
fn settle_for_metaprogram(compiler: &mut Compiler) -> crate::sema::Result<()> {
    lower_for_metaprogram(compiler);

    if compiler.epochs.code_may_arrive {
        compiler.decide_waiting_exists()?;
        lower_for_metaprogram(compiler);
    }

    Ok(())
}

/// A metaprogram that reads `TYPECHECKED` messages gets every body of the program's own sources
/// that can be lowered before `TYPECHECKED_ALL_WE_CAN`, not only those reached from the entry
/// point: it adds code at that phase, so a body reported after it is reported too late. A body
/// that needs code the metaprogram adds stays queued and is reported once lowered. A workspace
/// no metaprogram intercepts has no one to report to, so its bodies are lowered when reached.
fn lower_for_metaprogram(compiler: &mut Compiler) {
    if !compiler.epochs.code_may_arrive || !typechecked_named(compiler) {
        return;
    }

    compiler.lower_source_bodies();
}

/// Whether a source of another workspace names the `TYPECHECKED` message at all.
fn typechecked_named(compiler: &Compiler) -> bool {
    // Only the sources of the build's other workspaces can read this one's messages.
    compiler.src.sources.typechecked_use_outside() & crate::source::TYPECHECKED_NAMED != 0
}

/// What `TYPECHECKED` records carry: nothing unless a source names the message, and no
/// procedure bodies unless checked code of another workspace reads one (`procedure_bodies`,
/// `all`, `body_or_null`, the nodes under an item, or reflection over their types). It also hands
/// the export what that code reads of code records, so what only an unread member holds is not
/// built.
fn contents_to_export(shared: &SharedWorkspaces, compiler: &mut Compiler) -> Contents {
    let mut reads = compiler.src.sources.node_reads_outside();
    let mut registry = shared.borrow_mut();
    let workspace = registry.ws(compiler.meta.workspace).ok();

    if let Some(flags) = workspace.as_ref().map(|ws| ws.intercept_flags) {
        super::public_api::read_by_filter(flags, &mut reads);
    }

    let contents = if !typechecked_named(compiler) {
        Contents::Nothing
    } else if reads.reads_bodies() {
        Contents::Everything
    } else {
        Contents::WithoutBodies
    };

    if let Some(workspace) = workspace {
        workspace.node_reads = Some(Arc::new(reads.clone()));
    }

    compiler.set_node_reads(reads);
    contents
}

fn file_event(kind: i64, record: i64) -> Event {
    record_event(
        if kind == crate::sema::code_export::message_kind::IMPORT {
            EVENT_IMPORT
        } else {
            EVENT_FILE
        },
        record,
    )
}

/// For a workspace the metaprogram intercepts: the file and import events the step loaded,
/// and the `TYPECHECKED` message (inserted before the last phase event). Returns the file
/// events, which go out first, and whether `TYPECHECKED` was sent.
fn export_checked_events(
    shared: &SharedWorkspaces,
    compiler: &mut Compiler,
    result: &Result<Stage, Box<Diagnostic>>,
    intercepted: bool,
    events: &mut Vec<Event>,
) -> (Vec<Event>, bool) {
    let mut file_events = Vec::new();
    let mut reported = false;

    if !intercepted {
        return (file_events, reported);
    }

    // The registry's records are taken out while the compiler exports:
    // resolving declarations may run compile-time code.
    let mut records = Records::lend(&mut shared.borrow_mut().records);

    for (kind, record) in compiler.export_file_events(&mut records) {
        file_events.push(file_event(kind, record));
    }

    let contents = contents_to_export(shared, compiler);

    // After the final lowering too: procedure bodies are reported once lowered.
    if matches!(result, Ok(Stage::Checked | Stage::Done))
        && let Some(message) = compiler.export_typechecked_with(&mut records, contents)
    {
        reported = true;

        // Before TYPECHECKED_ALL_WE_CAN, after any files the export loaded.
        for (kind, record) in compiler.export_file_events(&mut records) {
            file_events.push(file_event(kind, record));
        }

        let at = events.len().saturating_sub(1);

        events.insert(at, record_event(EVENT_TYPECHECKED, message));
    }

    Records::give_back(&mut shared.borrow_mut().records, records);
    (file_events, reported)
}

/// Puts `num_items_waiting_to_typecheck` on the `TYPECHECKED_ALL_WE_CAN` messages of a step,
/// once everything the step could check has been.
fn count_waiting(compiler: &Compiler, events: &mut [Event]) {
    let waiting = i64::try_from(compiler.items_waiting()).unwrap_or(i64::MAX);

    for event in events {
        if event.kind == EVENT_PHASE && event.ints.first() == Some(&PHASE_TYPECHECKED_ALL_WE_CAN) {
            event.ints[1] = waiting;
        }
    }
}

/// After lowering what is reachable: if that reported more, the metaprogram gets another
/// `TYPECHECKED_ALL_WE_CAN` to add code; otherwise the program is generated.
fn finish_lowering(
    shared: &SharedWorkspaces,
    compiler: &mut Compiler,
    result: Result<Stage, Box<Diagnostic>>,
    (lowering, reported, intercepted): (bool, bool, bool),
    events: &mut Vec<Event>,
) -> Result<Stage, Box<Diagnostic>> {
    match result {
        Ok(_) if lowering && reported => {
            events.push(phase(PHASE_TYPECHECKED_ALL_WE_CAN));
            Ok(Stage::Checked)
        }
        Ok(_) if lowering => {
            let finished = compiler.finish_program().map(|()| Stage::Done);

            // Checking what nothing reaches lowered more bodies: they are reported too, as the
            // last TYPECHECKED message.
            if finished.is_ok() && intercepted {
                let contents = contents_to_export(shared, compiler);
                let mut records = Records::lend(&mut shared.borrow_mut().records);

                if let Some(message) = compiler.export_typechecked_with(&mut records, contents) {
                    events.push(record_event(EVENT_TYPECHECKED, message));
                }

                Records::give_back(&mut shared.borrow_mut().records, records);
            }

            finished
        }
        other => other,
    }
}

/// Turn the step's result into the next stage: write the output of a finished program, or
/// report the error (or hold it back for imports the metaprogram may still provide).
fn settle(
    shared: &SharedWorkspaces,
    id: i64,
    compiler: &mut Compiler,
    (result, stage, intercepted): (Result<Stage, Box<Diagnostic>>, Stage, bool),
    events: &mut Vec<Event>,
) -> Result<Outcome, String> {
    let mut failed = false;
    let mut held = None;
    let mut compiled = false;
    let next = match result {
        Ok(Stage::Done) if !observe_checked(shared, compiler, true) => {
            failed = true;

            if intercepted {
                events.push(Event {
                    kind: EVENT_ERROR,
                    ints: Vec::new(),
                    strings: Vec::new(),
                });
            }

            Stage::Done
        }
        Ok(Stage::Done) => {
            // The procedures declared `#dump` are lowered; their listings go out before the
            // program is written.
            if intercepted {
                for text in compiler.debug_dumps() {
                    events.push(Event {
                        kind: EVENT_DEBUG_DUMP,
                        ints: Vec::new(),
                        strings: vec![text.into_bytes()],
                    });
                }
            }

            match write_output(shared, id, compiler, events)? {
                Written::Done(ok) => {
                    failed = !ok;
                    compiled = true;
                    Stage::Done
                }
                // The metaprogram links; `finish_custom_link` ends the workspace.
                Written::AwaitingLink => Stage::Checked,
                // The metaprogram sees `PRE_WRITE_EXECUTABLE` first; `finish_write` writes.
                Written::AwaitingWrite => Stage::Checked,
            }
        }
        Ok(next) => next,
        Err(d) => {
            let text = compiler.render(&d);

            // An editor compile (see `WorkspaceObserver`) keeps the error with its facts.
            compiler.ed.error(&d);
            let mut imports = Vec::new();

            if intercepted {
                // The imports that found nothing, then the error itself.
                let mut records = Records::lend(&mut shared.borrow_mut().records);

                imports = compiler.export_failed_imports(&mut records);
                Records::give_back(&mut shared.borrow_mut().records, records);

                for &record in &imports {
                    events.push(record_event(EVENT_FAILED_IMPORT, record));
                }
            }

            if !imports.is_empty() && matches!(stage, Stage::Open | Stage::Parsed) {
                // The metaprogram may `provide_import` what was missing: the error waits for
                // its answer (`resume_failed_load`).
                held = Some(text);
                Stage::Open
            } else {
                observe_checked(shared, compiler, false);
                (shared.borrow_mut().env.report)(ReportSeverity::Error, &text);
                failed = true;

                if intercepted {
                    events.push(Event {
                        kind: EVENT_ERROR,
                        ints: Vec::new(),
                        strings: Vec::new(),
                    });
                }

                Stage::Done
            }
        }
    };

    if next == Stage::Done {
        if compiled {
            events.extend(performance_event(shared, id, compiler));
        }

        events.push(Event {
            kind: EVENT_COMPLETE,
            ints: vec![failed as i64],
            strings: Vec::new(),
        });
    }

    Ok(Outcome {
        next,
        failed,
        held,
    })
}

/// Lets the observer judge a workspace's compile (see [`WorkspaceObserver::checked`]).
fn observe_checked(shared: &SharedWorkspaces, compiler: &mut Compiler, compiled: bool) -> bool {
    let observer = shared.borrow_mut().env.observer.take();
    let Some(mut observer) = observer else {
        return true;
    };
    let accepted = observer.checked(compiler, compiled);

    shared.borrow_mut().env.observer = Some(observer);
    accepted
}

/// Put the step's events and stage back in the registry, and the compiler with them unless the
/// workspace is finished (an observer takes a finished compiler).
fn store_step(
    shared: &SharedWorkspaces,
    id: i64,
    compiler: Box<Compiler>,
    outcome: Outcome,
    file_events: Vec<Event>,
    original_sources: Vec<ProgramSource>,
) -> Result<(), String> {
    let Outcome {
        next,
        failed,
        held,
        ..
    } = outcome;

    {
        let mut reg = shared.borrow_mut();
        // A metaprogram that asks for type tables may ask after `COMPLETE`: a finished
        // workspace keeps its compiler then; an observer gets it when the metaprogram is done
        // (`hand_over_kept`).
        let keep = reg.type_table_used;
        let ws = reg.ws(id)?;

        ws.events.extend(file_events);
        ws.failed |= failed;
        // The errors of this step say why it fails.
        ws.status_failed &= !failed;
        ws.stage = next;

        if next == Stage::Parsed {
            ws.parsed_sources.clone_from(&original_sources);
        }

        if let Some(text) = held {
            let offers = ws.provided.len();

            ws.failed_load = Some(FailedLoad {
                text,
                sources: original_sources,
                compiler,
                offers,
            });

            return Ok(());
        }

        // The program the embedder runs keeps its compiler.
        let run = reg.run_target == Some(id) && reg.run_ready && !failed;
        let ws = reg.ws(id)?;

        if next != Stage::Done || keep || run {
            ws.compiler = Some(compiler);
            return Ok(());
        }
    }
    let observer = shared.borrow_mut().env.observer.take();

    if let Some(mut o) = observer {
        o.finished(compiler, failed);
        shared.borrow_mut().env.observer = Some(o);
    }

    Ok(())
}

/// The `PERFORMANCE_REPORT` message of a workspace that compiled, when its metaprogram asked for
/// one with `DO_PERFORMANCE_REPORT_RUNS` or `_POLYMORPHS`: sent after everything else and right
/// before `COMPLETE`.
pub(super) fn performance_event(
    shared: &SharedWorkspaces,
    id: i64,
    compiler: &mut Compiler,
) -> Option<Event> {
    let flags = {
        let mut reg = shared.borrow_mut();
        let ws = reg.ws(id).ok()?;

        if !ws.intercepted {
            return None;
        }

        ws.intercept_flags
    };
    let runs = flags & INTERCEPT_REPORT_RUNS != 0;
    let polymorphs = flags & INTERCEPT_REPORT_POLYMORPHS != 0;

    if !runs && !polymorphs {
        return None;
    }

    let mut records = Records::lend(&mut shared.borrow_mut().records);
    let record = compiler.export_performance_report(&mut records, runs, polymorphs);

    Records::give_back(&mut shared.borrow_mut().records, records);
    Some(record_event(EVENT_PERFORMANCE_REPORT, record))
}

/// A workspace held back by a failed import (see [`FailedLoad`]) is asked for its answer: when the
/// metaprogram has offered anything since, the load is tried again from scratch (true if it
/// was not and the workspace is finished instead); otherwise the error is reported and
/// followed by `ERROR` and `COMPLETE`.
fn resume_failed_load(shared: &SharedWorkspaces, id: i64) -> Result<bool, String> {
    let held = {
        let mut reg = shared.borrow_mut();
        let ws = reg.ws(id)?;

        match ws.failed_load.take() {
            Some(held) if ws.provided.len() > held.offers => {
                ws.pending = held.sources;
                ws.compiler = None;

                return Ok(false);
            }
            other => other,
        }
    };
    let Some(held) = held else {
        return Ok(false);
    };

    (shared.borrow_mut().env.report)(ReportSeverity::Error, &held.text);
    {
        let mut reg = shared.borrow_mut();
        let ws = reg.ws(id)?;

        ws.events.push_back(Event {
            kind: EVENT_ERROR,
            ints: Vec::new(),
            strings: Vec::new(),
        });
        ws.events.push_back(Event {
            kind: EVENT_COMPLETE,
            ints: vec![1],
            strings: Vec::new(),
        });
        ws.failed = true;
        ws.stage = Stage::Done;
    }
    let observer = shared.borrow_mut().env.observer.take();

    if let Some(mut o) = observer {
        o.finished(held.compiler, true);
        shared.borrow_mut().env.observer = Some(o);
    }

    Ok(true)
}
