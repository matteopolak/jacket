//! Writing a workspace's output, custom link steps and finishing all workspaces.
use std::path::PathBuf;

use super::Workspaces;
use super::drive::{performance_event, step};
use super::meta_op::TOP_LEVEL_WORKSPACE;
use super::registry::phase;
use super::settings::{BuildSettings, PendingLink, ReportSeverity, shown_path};
use super::state::{
    EVENT_COMPLETE, EVENT_PHASE, Event, PHASE_ALL_TARGET_CODE_BUILT, PHASE_POST_WRITE_EXECUTABLE,
    PHASE_PRE_WRITE_EXECUTABLE, PHASE_READY_FOR_CUSTOM_LINK_COMMAND, SharedWorkspaces, Stage,
};
use crate::builtin_keys::OutputType;
use crate::sema::Compiler;

/// Append `output`, the path the backend finally wrote (with the platform's extension), to the
/// file `JAIC_REPORT_EXE` names, one absolute path per line, if it is set. `jacket run` reads
/// it because a metaprogram picks the name, so a file that cannot be written is an error: the
/// caller would otherwise run nothing, or an older program.
///
/// ```no_run
/// # let settings = jaic::build::BuildSettings::default();
/// jaic::build::report_executable(&settings, std::path::Path::new("game"))?;
/// # Ok::<(), String>(())
/// ```
pub fn report_executable(settings: &BuildSettings, output: &std::path::Path) -> Result<(), String> {
    use std::io::Write;

    if settings.output_type != OutputType::Executable {
        return Ok(());
    }

    let Some(file) = jacket_config::env::REPORT_EXE.non_empty() else {
        return Ok(());
    };
    let path = std::path::absolute(output).unwrap_or_else(|_| output.to_path_buf());

    std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&file)
        .and_then(|mut report| writeln!(report, "{}", path.display()))
        .map_err(|e| {
            format!(
                "cannot record the executable in {} (JAIC_REPORT_EXE): {}",
                std::path::Path::new(&file).display(),
                crate::io_reason(&e)
            )
        })
}

/// Refuses to write `path` over a source file `compiler` read: `-exe` with a module's name, or a
/// source file with no extension, whose program would be written under that same name.
pub fn check_not_a_source(compiler: &Compiler, path: &std::path::Path) -> Result<(), String> {
    // A path that does not exist yet is no file at all.
    let Ok(target) = crate::canonicalize(path) else {
        return Ok(());
    };
    let name = target.file_name().unwrap_or_default();
    let overwrites = compiler.read_files().any(|source| {
        // Resolving a path costs system calls: only a file of the same name can be the one.
        source
            .file_name()
            .is_some_and(|n| n.eq_ignore_ascii_case(name))
            && crate::canonicalize(source).is_ok_and(|source| source == target)
    });

    if overwrites {
        return Err(format!(
            "`{}` is a source file of this program, which writing it would overwrite\n\
             help: choose another name for the output",
            crate::display_path(path)
        ));
    }

    Ok(())
}

/// What [`write_output`] did.
pub(super) enum Written {
    /// Whether the output was written (or not wanted).
    Done(bool),
    /// Objects are written and `READY_FOR_CUSTOM_LINK_COMMAND` queued: the metaprogram links.
    AwaitingLink,
    /// `PRE_WRITE_EXECUTABLE` is queued for the intercepting metaprogram; the workspace's next
    /// step writes the output ([`write_now`]).
    AwaitingWrite,
}

/// A build file has nothing of its own to run, so what it builds is run: chooses whether
/// workspace `id` is that program ([`Workspaces::run_built_program`]).
fn keep_to_run(
    shared: &SharedWorkspaces,
    id: i64,
    settings: &BuildSettings,
    compiler: &Compiler,
) -> Result<(), String> {
    {
        let reg = shared.borrow();

        if reg.run_built.is_none()
            || reg.top_has_entry != Some(false)
            || settings.output_type != OutputType::Executable
            || compiler.misses_main()
        {
            return Ok(());
        }
    }

    let output = output_file(shared, settings, compiler)?;
    let mut reg = shared.borrow_mut();
    let Some(run) = &mut reg.run_built else {
        return Ok(());
    };

    run.built.push(output.clone());
    let wanted = run.bin.as_ref().is_none_or(|bin| {
        jacket_config::run_bin::name_of(&output) == *bin || shown_built(&output) == *bin
    });

    if wanted && reg.run_target.is_none() {
        reg.run_target = Some(id);
    }

    Ok(())
}

/// A built program's path as a choice between two of one name spells it.
pub(super) fn shown_built(path: &std::path::Path) -> String {
    let cwd = std::env::current_dir().unwrap_or_default();

    crate::display_path(path.strip_prefix(&cwd).unwrap_or(path))
}

/// Code generation is done: queue the write phases and call the backend. `-check` (no
/// backend) writes nothing, so it sends no write phases: that is how a metaprogram tells it
/// from a build.
pub(super) fn write_output(
    shared: &SharedWorkspaces,
    id: i64,
    compiler: &mut Compiler,
    events: &mut Vec<Event>,
) -> Result<Written, String> {
    events.push(phase(PHASE_ALL_TARGET_CODE_BUILT));
    let settings = shared.borrow_mut().ws(id)?.settings.clone();

    if !settings.do_output || settings.output_type == OutputType::NoOutput {
        return Ok(Written::Done(true));
    }

    keep_to_run(shared, id, &settings, compiler)?;

    if shared.borrow().run_target == Some(id) {
        // The embedder runs this program once the metaprogram is done.
        shared.borrow_mut().run_ready = true;
        return Ok(Written::Done(true));
    }

    if settings.output_type == OutputType::Executable && compiler.misses_main() {
        let mut reg = shared.borrow_mut();
        let name = reg.ws(id)?.name.clone();

        (reg.env.report)(
            ReportSeverity::Error,
            &format!(
                "error: workspace `{name}` has no `main` procedure, so there is no executable to \
                 write\n\
                 help: add `main :: () {{ ... }}` to its sources, or set its `output_type` to a \
                 library"
            ),
        );

        return Ok(Written::Done(false));
    }

    let output = output_file(shared, &settings, compiler)?;

    if shared.borrow().env.backend.is_none() {
        let mut reg = shared.borrow_mut();

        if let Some(hint) = reg.env.unwritten_output_hint.clone() {
            let name = reg.ws(id)?.name.clone();
            let kind = match settings.output_type {
                OutputType::DynamicLibrary => "a dynamic library",
                OutputType::StaticLibrary => "a static library",
                OutputType::ObjectFile => "an object file",
                _ => "an executable",
            };

            let main = crate::display_path(std::path::Path::new(&hint.main_file));
            let report = crate::render::Report::from_text(
                crate::diagnostics::Code::UnwrittenOutput,
                &format!(
                    "`jaic -check` does not write {} (workspace `{name}` asks for {kind})\n\
                     help: run `{}` to write it",
                    shown_path(&output),
                    jacket_config::driver::Driver::Jaic.build(&main),
                ),
            );

            (reg.env.report)(ReportSeverity::Warning, report.render().trim_end());
        }

        return Ok(Written::Done(true));
    }

    events.push(Event {
        kind: EVENT_PHASE,
        // The phase, then the four file-list counts the metaprogram's reader asks for (none yet).
        ints: vec![PHASE_PRE_WRITE_EXECUTABLE, 0, 0, 0, 0],
        strings: vec![output.display().to_string().into_bytes()],
    });
    {
        let mut reg = shared.borrow_mut();
        let ws = reg.ws(id)?;

        if ws.intercepted {
            ws.awaiting_write = true;
            return Ok(Written::AwaitingWrite);
        }
    }
    write_now(shared, id, compiler, events)
}

/// Write the output `PRE_WRITE_EXECUTABLE` announced, then queue `POST_WRITE_EXECUTABLE` (or
/// `READY_FOR_CUSTOM_LINK_COMMAND` when the metaprogram links).
pub(super) fn write_now(
    shared: &SharedWorkspaces,
    id: i64,
    compiler: &mut Compiler,
    events: &mut Vec<Event>,
) -> Result<Written, String> {
    let settings = shared.borrow_mut().ws(id)?.settings.clone().for_output();
    let output = output_file(shared, &settings, compiler)?;
    let name = output.display().to_string().into_bytes();

    if let Err(message) = check_not_a_source(compiler, &output) {
        (shared.borrow_mut().env.report)(ReportSeverity::Error, &format!("error: {message}"));
        return Ok(Written::Done(false));
    }

    super::profile::turn_off_checks(compiler, &settings);
    // Output preparation prunes checked-but-unreferenced bodies and freezes runtime globals for
    // emission.
    let caps = shared
        .borrow()
        .env
        .backend
        .as_ref()
        .map_or(crate::ir::Capabilities::ALL, |backend| {
            backend.capabilities(&settings)
        });

    compiler
        .prepare_compiled_output_for(&caps)
        .map_err(|error| compiler.render(&error))?;
    let links = matches!(
        settings.output_type,
        OutputType::Executable | OutputType::DynamicLibrary
    );

    if settings.use_custom_link_command && links {
        let mut reg = shared.borrow_mut();

        if let Some(backend) = reg.env.backend.as_mut() {
            let objects = backend.write_objects(&mut compiler.out.program, &settings, &output);

            return match objects {
                Ok(o) => {
                    crate::progress::output_written(settings.is_optimized());
                    let mut strings: Vec<Vec<u8>> = Vec::new();

                    for list in [&o.objects, &o.system_libraries, &o.user_libraries] {
                        strings.extend(list.iter().map(|s| s.clone().into_bytes()));
                    }

                    strings.push(name);
                    events.push(Event {
                        kind: EVENT_PHASE,
                        ints: vec![
                            PHASE_READY_FOR_CUSTOM_LINK_COMMAND,
                            o.objects.len() as i64,
                            0,
                            o.system_libraries.len() as i64,
                            o.user_libraries.len() as i64,
                        ],
                        strings,
                    });
                    reg.ws(id)?.link = Some(PendingLink {
                        exit_code: None,
                        output: output.display().to_string(),
                    });
                    Ok(Written::AwaitingLink)
                }
                Err(message) => {
                    (reg.env.report)(
                        ReportSeverity::Error,
                        &format!("error: writing {}: {message}", output.display()),
                    );
                    Ok(Written::Done(false))
                }
            };
        }
    }

    let written = {
        let mut reg = shared.borrow_mut();
        let backend = reg
            .env
            .backend
            .as_mut()
            .expect("only a backend writes output");

        backend.write_output(&mut compiler.out.program, &settings, &output)
    };

    match &written {
        Ok(()) => {
            crate::progress::output_written(settings.is_optimized());
            Workspaces::note_output_written(shared, id);
        }
        Err(message) => (shared.borrow_mut().env.report)(
            ReportSeverity::Error,
            &format!("error: writing {}: {message}", output.display()),
        ),
    }

    events.push(Event {
        kind: EVENT_PHASE,
        ints: vec![PHASE_POST_WRITE_EXECUTABLE, written.is_err() as i64, 0],
        strings: vec![name],
    });
    Ok(Written::Done(written.is_ok()))
}

/// End a workspace whose metaprogram links it (`use_custom_link_command`): the linker's exit
/// code decides whether it failed. A metaprogram that waits for the next message without
/// saying the link is done gets an error instead of a workspace that never finishes.
pub(super) fn finish_custom_link(shared: &SharedWorkspaces, id: i64) -> Result<(), String> {
    let (link, compiler) = {
        let mut reg = shared.borrow_mut();
        let ws = reg.ws(id)?;

        (ws.link.take().expect("a pending link"), ws.compiler.take())
    };
    let failed = match link.exit_code {
        Some(0) => {
            Workspaces::note_output_written(shared, id);
            false
        }
        Some(code) => {
            (shared.borrow_mut().env.report)(
                ReportSeverity::Error,
                &format!(
                    "error: the custom link command for {} failed with exit code {code}",
                    link.output
                ),
            );
            true
        }
        None => {
            (shared.borrow_mut().env.report)(
                ReportSeverity::Error,
                &format!(
                    "error: the metaprogram did not link {} after READY_FOR_CUSTOM_LINK_COMMAND\n\
                 help: once its link command has run, set `linker_exit_code` on the phase message \
                 and call `compiler_custom_link_command_is_complete(workspace)`",
                    link.output
                ),
            );
            true
        }
    };
    let mut compiler = compiler;
    let report = compiler
        .as_mut()
        .and_then(|compiler| performance_event(shared, id, compiler));

    {
        let mut reg = shared.borrow_mut();
        let ws = reg.ws(id)?;

        ws.events.push_back(Event {
            kind: EVENT_PHASE,
            ints: vec![
                PHASE_POST_WRITE_EXECUTABLE,
                failed as i64,
                link.exit_code.unwrap_or(-1),
            ],
            strings: vec![link.output.into_bytes()],
        });
        ws.events.extend(report);
        ws.events.push_back(Event {
            kind: EVENT_COMPLETE,
            ints: vec![failed as i64],
            strings: Vec::new(),
        });
        ws.failed |= failed;
        ws.stage = Stage::Done;
    }
    let observer = shared.borrow_mut().env.observer.take();

    if let (Some(mut o), Some(compiler)) = (observer, compiler) {
        o.finished(compiler, failed);
        shared.borrow_mut().env.observer = Some(o);
    }

    Ok(())
}

/// Where a workspace's output goes: `output_path/output_executable_name`
/// (default name: the first source file's stem).
pub(super) fn output_path(settings: &BuildSettings, compiler: &Compiler) -> PathBuf {
    let name = if settings.output_executable_name.is_empty() {
        compiler
            .ns
            .main_module
            .and_then(|m| compiler.src.files.iter().find(|f| f.module == m))
            .and_then(|f| f.path.as_file()?.file_stem())
            .map_or_else(|| "output".into(), |s| s.to_string_lossy().into_owned())
    } else {
        settings.output_executable_name.clone()
    };
    // A program for another system writes a drive's folder `/C:/...`.
    settings.output_dir().join(name)
}

/// The file the backend writes for the workspace: [`output_path`] with the extension the target
/// expects. Messages and the write both use this path.
fn output_file(
    shared: &SharedWorkspaces,
    settings: &BuildSettings,
    compiler: &Compiler,
) -> Result<PathBuf, String> {
    let output = output_path(settings, compiler);

    match shared.borrow().env.backend.as_ref() {
        Some(backend) => backend.output_file(settings, &output),
        None => Ok(output),
    }
}

/// Give the observer the compilers of finished workspaces that were kept for
/// `get_type_table` after `COMPLETE`.
pub fn hand_over_kept(shared: &SharedWorkspaces) {
    let mut id = TOP_LEVEL_WORKSPACE + 1;

    while id < shared.borrow().list.len() as i64 {
        let kept = {
            let mut reg = shared.borrow_mut();
            let running = reg.run_target == Some(id) && reg.run_ready;
            let ws = &mut reg.list[id as usize];

            if ws.stage == Stage::Done && !running {
                let failed = ws.failed;
                ws.compiler.take().map(|c| (c, failed))
            } else {
                None
            }
        };

        if let Some((compiler, failed)) = kept {
            let observer = shared.borrow_mut().env.observer.take();

            if let Some(mut o) = observer {
                o.finished(compiler, failed);
                shared.borrow_mut().env.observer = Some(o);
            }
        }

        id += 1;
    }
}

/// Say why the build fails where only the metaprogram's `compiler_set_workspace_status` does:
/// nothing else has been printed, and until now the metaprogram could still set it back to OK.
fn report_marked_failed(shared: &SharedWorkspaces) {
    let mut reg = shared.borrow_mut();

    if reg.list.iter().any(|ws| ws.failed && ws.status_failed) {
        (reg.env.report)(
            ReportSeverity::Error,
            "error: the metaprogram marked the workspace as failed",
        );
    }
}

/// Compile every workspace created but never driven by a message loop
/// (Jai compiles them after the metaprogram's `#run` returns). Their compile-time code draws
/// from `budget`, the top-level compiler's interpreter budget.
pub fn finish_all(shared: &SharedWorkspaces, budget: &mut Option<u64>) -> Result<(), String> {
    let mut id = TOP_LEVEL_WORKSPACE + 1;

    while id < shared.borrow().list.len() as i64 {
        // A workspace nobody added a file or string to has nothing to compile; building it
        // would link an executable without `main`.
        {
            let mut reg = shared.borrow_mut();
            let ws = &mut reg.list[id as usize];

            if ws.stage == Stage::Open && ws.pending.is_empty() {
                ws.stage = Stage::Done;
            }
        }

        while shared.borrow().list[id as usize].stage != Stage::Done {
            step(shared, id, budget, false)?;
        }

        shared.borrow_mut().list[id as usize].events.clear();
        id += 1;
    }

    report_marked_failed(shared);
    hand_over_kept(shared);
    Ok(())
}
