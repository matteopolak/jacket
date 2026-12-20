//! The rows a build prints as each phase finishes: where its wall time goes.
//!
//! The phase clocks are in `main.rs` (`timings`); this turns a finished phase into rows by pure
//! functions, so the naming and the arithmetic are tested without running the compiler. Every
//! row is exclusive: compile-time code is taken out of the front end (or the workspaces, where a
//! build program runs it), the backend's load out of code generation, so the rows add up to
//! the build. See `docs/tools/cli.md`.
use jaic::progress::programs::ProgramRun;
use jaic::progress::{Line, WorkspaceTime};

/// One stage of code generation and the time every unit spent in it, added up.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct StageCpu {
    pub name: &'static str,
    pub summed: f64,
}

/// A row shows no phase that took less than this, so a build is not listed with `0%` rows.
pub(crate) const MIN_SECONDS: f64 = 0.0005;

/// What the rows need to know besides the phase's own time.
#[derive(Clone, Debug, Default)]
pub(crate) struct Context {
    /// Seconds compile-time code has run so far, over every phase.
    pub interp_total: f64,
    /// Workspaces a build program created.
    pub workspaces: usize,
    /// What each of those workspaces took of the build so far, by phase.
    pub workspace_times: Vec<WorkspaceTime>,
    /// The programs compile-time code ran and waited for so far, with the wall time of each that
    /// no workspace step covers.
    pub programs: Vec<ProgramRun>,
    /// Seconds from the start of the front end to the first run of compile-time code: what the
    /// build program's own parse and check took, when it is a build program.
    pub script_compile: Option<f64>,
    /// The build program's file name: the name of its group of rows.
    pub script: Option<String>,
    /// What `tool` reported: `cranelift 0.134.4`.
    pub backend: Option<String>,
    pub linker: Option<String>,
    pub threads: usize,
    pub stages: Vec<StageCpu>,
}

/// Remembers what earlier phases already took out of later ones. A phase's `seconds` are its
/// own: the phases that ran inside it are already taken out (`timings::time`).
#[derive(Debug, Default)]
pub(crate) struct Tracker {
    /// Compile-time code already shown in a row.
    interp_taken: f64,
    /// Workspace time already taken out of the build script's rows.
    workspaces_taken: f64,
    /// How many of the programs in `Context::programs` a row already shows.
    programs_shown: usize,
    /// Whether the build program's compile is already a row.
    script_compile_shown: bool,
}

impl Tracker {
    pub(crate) const fn new() -> Tracker {
        Tracker {
            interp_taken: 0.0,
            workspaces_taken: 0.0,
            programs_shown: 0,
            script_compile_shown: false,
        }
    }

    /// The rows for `phase` that just finished after `seconds` of wall time.
    ///
    /// ```text
    /// let mut tracker = Tracker::default();
    /// let rows = tracker.finished("front end", 0.5, &Context { interp_total: 0.1, ..Context::default() });
    ///
    /// // `front end` 0.4 s, then `compile-time code` 0.1 s.
    /// assert_eq!(rows.len(), 2);
    /// ```
    pub(crate) fn finished(&mut self, phase: &str, seconds: f64, ctx: &Context) -> Vec<Line> {
        let mut rows = Vec::new();

        match phase {
            "front end" if ctx.workspaces > 0 || !ctx.workspace_times.is_empty() => {
                self.with_workspaces(&mut rows, phase, seconds, ctx);
            }
            "workspaces" if !ctx.workspace_times.is_empty() => {
                self.with_workspaces(&mut rows, phase, seconds, ctx);
            }
            "front end" | "workspaces" => {
                let mut inside = (ctx.interp_total - self.interp_taken).max(0.0).min(seconds);

                self.interp_taken += inside;

                let (label, note) = names(phase, ctx);
                let programs = self.programs(ctx, seconds, &mut inside);

                push(&mut rows, label, seconds - inside - programs.seconds, note);
                programs.push_flat(&mut rows);
                push(&mut rows, "compile-time code", inside, Vec::new());
            }
            "prepare output" | "debug info" | "load backend" => {
                self.output_row(&mut rows, ctx, phase, seconds, Vec::new());
            }
            "codegen" => {
                let note = [
                    ctx.backend.clone(),
                    (ctx.threads > 1).then(|| format!("{} threads", ctx.threads)),
                ]
                .into_iter()
                .flatten()
                .collect();

                self.output_row(&mut rows, ctx, "codegen", seconds, note);

                if rows.is_empty() {
                    return rows;
                }

                rows.extend(stage_rows(&ctx.stages, seconds));
            }
            "link" => self.output_row(
                &mut rows,
                ctx,
                "link",
                seconds,
                ctx.linker.iter().cloned().collect(),
            ),
            _ => {}
        }

        rows
    }
}

impl Tracker {
    /// A row of what writes the output: a member of the group of the workspace that was built
    /// (the last one stepped) when a build program made it, else a row of its own.
    fn output_row(
        &self,
        rows: &mut Vec<Line>,
        ctx: &Context,
        label: &str,
        seconds: f64,
        note: Vec<String>,
    ) {
        match ctx.workspace_times.last() {
            Some(last) => member(rows, &last.name, "", label, seconds, note),
            None => push(rows, label, seconds, note),
        }
    }

    /// The programs that ended since the last row, at most `available` seconds of them. They ran
    /// inside compile-time code, so `own` (what the phase's compile-time code ran by itself)
    /// gives up what they took; the rest comes out of the residual row the caller computes.
    fn programs(&mut self, ctx: &Context, available: f64, own: &mut f64) -> Programs {
        let new = ctx.programs.get(self.programs_shown..).unwrap_or_default();

        self.programs_shown = ctx.programs.len();

        let seconds = new
            .iter()
            .map(|run| run.seconds)
            .sum::<f64>()
            .min(available);
        let from_own = seconds.min(*own);

        *own -= from_own;

        Programs {
            seconds,
            note: program_note(new),
        }
    }

    /// The rows of the front end when a build program created workspaces. What the workspaces'
    /// steps did not take is the build program's own, in the group named for its file: its
    /// `compile` (up to the first run of compile-time code), the `programs run` it waited for,
    /// and its `run`, the rest of its execution. Each workspace's time shows in a group of its
    /// own under the phase it was in (`parse`, `type check`, `compile-time code`). The
    /// workspaces' rows come with the `workspaces` phase, which ends after the last step.
    fn with_workspaces(&mut self, rows: &mut Vec<Line>, phase: &str, seconds: f64, ctx: &Context) {
        let total: f64 = ctx.workspace_times.iter().map(WorkspaceTime::total).sum();
        let inside = (total - self.workspaces_taken).clamp(0.0, seconds);

        self.workspaces_taken += inside;

        if phase == "front end" {
            // Compile-time code the build program ran itself, not what its workspaces ran.
            let theirs: f64 = ctx.workspace_times.iter().map(|w| w.run).sum();
            let mut own = (ctx.interp_total - theirs - self.interp_taken)
                .max(0.0)
                .min(seconds - inside);

            self.interp_taken += own;

            let programs = self.programs(ctx, seconds - inside, &mut own);
            let compile = if self.script_compile_shown {
                0.0
            } else {
                ctx.script_compile
                    .unwrap_or(0.0)
                    .clamp(0.0, seconds - inside - programs.seconds)
            };
            let (group, tag) = match &ctx.script {
                Some(name) => (name.as_str(), "build script"),
                None => ("build script", ""),
            };

            self.script_compile_shown |= ctx.script_compile.is_some();
            member(rows, group, tag, "compile", compile, Vec::new());
            member(
                rows,
                group,
                tag,
                "run",
                seconds - inside - programs.seconds - compile,
                Vec::new(),
            );
            programs.push(rows, group, tag);

            return;
        }

        let mut none = 0.0;
        let programs = self.programs(ctx, seconds - inside, &mut none);
        let (group, tag) = match &ctx.script {
            Some(name) => (name.as_str(), "build script"),
            None => ("build script", ""),
        };

        // Time of the phase outside every step: nothing measures it further.
        push(
            rows,
            "unaccounted",
            seconds - inside - programs.seconds,
            Vec::new(),
        );
        programs.push(rows, group, tag);
        workspace_rows(rows, &ctx.workspace_times);
    }
}

/// The `programs run` row: the seconds and what to say of the programs behind them.
struct Programs {
    seconds: f64,
    note: Vec<String>,
}

impl Programs {
    /// The row: in a build script's group when there is one, else on its own.
    fn push(self, rows: &mut Vec<Line>, group: &str, tag: &str) {
        member(rows, group, tag, "programs run", self.seconds, self.note);
    }

    fn push_flat(self, rows: &mut Vec<Line>) {
        push(rows, "programs run", self.seconds, self.note);
    }
}

/// The slowest program by name with its time, and how many other runs there were:
/// `hdiutil (5.6 s)`, `3 more`. A program that ran several times is one name.
fn program_note(runs: &[ProgramRun]) -> Vec<String> {
    let mut by_name: Vec<(&str, f64)> = Vec::new();

    for run in runs {
        match by_name.iter_mut().find(|(name, _)| *name == run.name) {
            Some((_, seconds)) => *seconds += run.seconds,
            None => by_name.push((&run.name, run.seconds)),
        }
    }

    let Some(&(name, seconds)) = by_name.iter().max_by(|a, b| a.1.total_cmp(&b.1)) else {
        return Vec::new();
    };
    let more = runs.len() - runs.iter().filter(|run| run.name == name).count();
    let mut note = vec![format!(
        "{name} ({})",
        jaic::progress::view::duration(seconds)
    )];

    if more > 0 {
        note.push(format!("{more} more"));
    }

    note
}

/// The phases of every workspace, each workspace's in a group named for it.
fn workspace_rows(rows: &mut Vec<Line>, times: &[WorkspaceTime]) {
    for time in times {
        for (label, seconds) in [
            ("parse", time.parse),
            ("type check", time.check),
            ("compile-time code", time.run),
        ] {
            member(rows, &time.name, "", label, seconds, Vec::new());
        }
    }
}

/// The label and note of a phase's row when no workspace was stepped: what a build program
/// created is the front end of the program being built.
fn names(phase: &str, ctx: &Context) -> (&'static str, Vec<String>) {
    match (phase, ctx.workspaces) {
        ("front end", 0) => ("front end", Vec::new()),
        (_, 0) => ("workspaces", Vec::new()),
        (_, 1) => ("front end", Vec::new()),
        (_, n) => ("front end", vec![format!("{n} workspaces")]),
    }
}

/// A row of the group `group`, left out when it took no time.
fn member(
    rows: &mut Vec<Line>,
    group: &str,
    tag: &str,
    label: &str,
    seconds: f64,
    note: Vec<String>,
) {
    if seconds >= MIN_SECONDS {
        rows.push(Line::Member {
            group: group.into(),
            tag: tag.into(),
            label: label.into(),
            seconds,
            note,
        });
    }
}

fn push(rows: &mut Vec<Line>, label: &str, seconds: f64, note: Vec<String>) {
    if seconds >= MIN_SECONDS {
        rows.push(Line::Phase {
            label: label.into(),
            seconds,
            note,
        });
    }
}

/// Rows for the stages of code generation: each stage's share of the summed CPU time, applied to
/// the wall time of the phase, so they add up to the `codegen` row.
///
/// ```text
/// let rows = stage_rows(&[StageCpu { name: "lower", summed: 3.0 }, StageCpu { name: "emit", summed: 1.0 }], 0.4);
///
/// assert_eq!(rows.len(), 2);
/// ```
pub(crate) fn stage_rows(stages: &[StageCpu], wall: f64) -> Vec<Line> {
    let shown: Vec<_> = stages
        .iter()
        .filter(|stage| stage.summed >= MIN_SECONDS)
        .collect();
    let cpu: f64 = shown.iter().map(|stage| stage.summed).sum();

    if cpu <= 0.0 {
        return Vec::new();
    }

    shown
        .iter()
        .map(|stage| Line::Detail {
            label: stage.name.into(),
            seconds: wall * stage.summed / cpu,
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The rows as `label`, a member as `group: label`, a detail as `  label`.
    fn labels(rows: &[Line]) -> Vec<String> {
        rows.iter()
            .map(|row| match row {
                Line::Phase {
                    label, ..
                }
                | Line::Info {
                    label, ..
                } => label.clone(),
                Line::Detail {
                    label, ..
                } => format!("  {label}"),
                Line::Member {
                    group,
                    label,
                    ..
                } => format!("{group}: {label}"),
            })
            .collect()
    }

    fn seconds(row: &Line) -> f64 {
        match row {
            Line::Phase {
                seconds, ..
            }
            | Line::Detail {
                seconds, ..
            }
            | Line::Member {
                seconds, ..
            } => *seconds,
            Line::Info {
                ..
            } => 0.0,
        }
    }

    fn timed(name: &str, parse: f64, check: f64, run: f64) -> WorkspaceTime {
        WorkspaceTime {
            name: name.into(),
            parse,
            check,
            run,
        }
    }

    fn ran(name: &str, seconds: f64) -> ProgramRun {
        ProgramRun {
            name: name.into(),
            seconds,
        }
    }

    fn note(row: &Line) -> &[String] {
        match row {
            Line::Phase {
                note, ..
            }
            | Line::Member {
                note, ..
            } => note,
            _ => &[],
        }
    }

    fn near(row: &Line, expected: f64) {
        assert!((seconds(row) - expected).abs() < 1e-9, "{row:?}");
    }

    #[test]
    fn compile_time_code_comes_out_of_the_front_end() {
        let ctx = Context {
            interp_total: 0.1,
            ..Context::default()
        };
        let rows = Tracker::default().finished("front end", 0.5, &ctx);

        assert_eq!(labels(&rows), ["front end", "compile-time code"]);
        near(&rows[0], 0.4);
        near(&rows[1], 0.1);
    }

    #[test]
    fn compile_time_code_is_shown_once_and_never_exceeds_its_phase() {
        let mut tracker = Tracker::default();
        let ctx = Context {
            interp_total: 5.0,
            workspaces: 1,
            ..Context::default()
        };
        let first = tracker.finished("front end", 0.1, &ctx);
        let second = tracker.finished("workspaces", 0.6, &ctx);

        // All of the build script's 0.1 s was it running.
        assert_eq!(labels(&first), ["build script: run"]);
        // The whole 0.6 s was compile-time code, so nothing is left for a front end row.
        assert_eq!(labels(&second), ["compile-time code"]);
        near(&second[0], 0.6);
        // 5.0 s of compile-time code was clocked: 0.1 s in the build script, 0.6 s after.
        assert!((tracker.interp_taken - 0.7).abs() < 1e-9);
    }

    #[test]
    fn a_build_program_and_its_workspaces_are_named_by_what_they_are() {
        let one = Context {
            workspaces: 1,
            ..Context::default()
        };
        let two = Context {
            workspaces: 2,
            ..Context::default()
        };

        assert_eq!(
            labels(&Tracker::default().finished("workspaces", 0.2, &one)),
            ["front end"]
        );

        let rows = Tracker::default().finished("workspaces", 0.2, &two);

        assert_eq!(
            rows,
            [Line::Phase {
                label: "front end".into(),
                seconds: 0.2,
                note: vec!["2 workspaces".into()],
            }]
        );
        assert_eq!(
            labels(&Tracker::default().finished("workspaces", 0.2, &Context::default())),
            ["workspaces"]
        );
    }

    #[test]
    fn the_build_script_is_a_group_named_for_its_file() {
        let ctx = Context {
            workspaces: 1,
            script: Some("first.jai".into()),
            script_compile: Some(0.05),
            ..Context::default()
        };
        let rows = Tracker::default().finished("front end", 0.2, &ctx);

        assert_eq!(
            labels(&rows),
            ["first.jai: compile", "first.jai: run"],
            "{rows:?}"
        );
        assert!(matches!(&rows[0], Line::Member { tag, .. } if tag == "build script"));
        near(&rows[0], 0.05);
        near(&rows[1], 0.15);
    }

    #[test]
    fn the_build_script_is_only_what_its_workspaces_did_not_take() {
        let mut tracker = Tracker::default();
        let ctx = Context {
            interp_total: 0.3,
            workspaces: 1,
            workspace_times: vec![timed("app", 0.2, 0.5, 0.1)],
            ..Context::default()
        };
        let front = tracker.finished("front end", 1.2, &ctx);

        // 1.2 s, of which the workspace took 0.8 s: the build program ran the other 0.4 s.
        assert_eq!(labels(&front), ["build script: run"]);
        near(&front[0], 0.4);

        let after = tracker.finished("workspaces", 0.1, &ctx);

        // The 0.1 s after the build program ran was outside every step, and the workspace's own
        // phases show once its last step is done.
        assert_eq!(
            labels(&after),
            [
                "unaccounted",
                "app: parse",
                "app: type check",
                "app: compile-time code"
            ],
            "{after:?}"
        );
        near(&after[0], 0.1);
        near(&after[1], 0.2);
        near(&after[2], 0.5);
        near(&after[3], 0.1);
    }

    #[test]
    fn programs_the_build_script_ran_are_named_and_taken_out_of_it() {
        let mut tracker = Tracker::default();
        let ctx = Context {
            interp_total: 6.0,
            workspaces: 1,
            workspace_times: vec![timed("app", 0.1, 0.2, 0.1)],
            programs: vec![
                ran("hdiutil", 5.5),
                ran("mkdir", 0.01),
                ran("ln", 0.02),
                ran("rm", 0.03),
            ],
            script_compile: Some(0.3),
            ..Context::default()
        };
        let rows = tracker.finished("front end", 7.0, &ctx);

        assert_eq!(
            labels(&rows),
            [
                "build script: compile",
                "build script: run",
                "build script: programs run"
            ],
            "{rows:?}"
        );
        // The workspace took 0.4 s, the programs 5.56 s and the compile 0.3 s.
        near(&rows[0], 0.3);
        near(&rows[1], 0.74);
        near(&rows[2], 5.56);
        assert_eq!(note(&rows[2]), ["hdiutil (5.50 s)", "3 more"]);

        let sum: f64 = rows.iter().map(seconds).sum();

        assert!((sum - 6.6).abs() < 1e-9, "{sum}: {rows:?}");
    }

    #[test]
    fn programs_are_taken_from_the_run_when_compile_time_code_did_not_hold_them() {
        let ctx = Context {
            workspaces: 1,
            workspace_times: vec![timed("app", 0.0, 0.5, 0.0)],
            programs: vec![ran("hdiutil", 2.0)],
            ..Context::default()
        };
        let rows = Tracker::default().finished("front end", 3.0, &ctx);

        assert_eq!(
            labels(&rows),
            ["build script: run", "build script: programs run"],
            "{rows:?}"
        );
        near(&rows[0], 0.5);
        assert_eq!(note(&rows[1]), ["hdiutil (2.00 s)"]);
    }

    #[test]
    fn no_programs_no_row_and_each_program_shows_once() {
        let mut tracker = Tracker::default();
        let mut ctx = Context {
            workspaces: 1,
            workspace_times: vec![timed("app", 0.0, 0.1, 0.0)],
            ..Context::default()
        };

        assert!(
            !labels(&tracker.finished("front end", 1.0, &ctx))
                .iter()
                .any(|label| label.ends_with("programs run"))
        );

        ctx.programs = vec![ran("sleep", 0.4), ran("sleep", 0.3)];

        let after = tracker.finished("workspaces", 0.8, &ctx);

        // Two runs of one program are one name: no `more`.
        assert_eq!(
            labels(&after),
            [
                "unaccounted",
                "build script: programs run",
                "app: type check"
            ]
        );
        assert_eq!(note(&after[1]), ["sleep (700 ms)"]);
        near(&after[0], 0.1);
        assert!(
            !labels(&tracker.finished("workspaces", 0.1, &ctx))
                .iter()
                .any(|label| label.ends_with("programs run"))
        );
    }

    #[test]
    fn the_build_programs_compile_shows_once_and_never_exceeds_what_is_left() {
        let mut tracker = Tracker::default();
        let ctx = Context {
            workspaces: 2,
            workspace_times: vec![timed("a", 0.0, 0.5, 0.0)],
            script_compile: Some(9.0),
            ..Context::default()
        };
        let rows = tracker.finished("front end", 1.0, &ctx);

        assert_eq!(labels(&rows), ["build script: compile"], "{rows:?}");
        near(&rows[0], 0.5);
        assert!(
            !labels(&tracker.finished("front end", 1.0, &ctx))
                .iter()
                .any(|label| label.ends_with("compile"))
        );
    }

    #[test]
    fn programs_without_workspaces_come_out_of_compile_time_code() {
        let ctx = Context {
            interp_total: 1.0,
            programs: vec![ran("git", 0.6), ran("sh", 0.1)],
            ..Context::default()
        };
        let rows = Tracker::default().finished("front end", 1.5, &ctx);

        assert_eq!(
            labels(&rows),
            ["front end", "programs run", "compile-time code"]
        );
        near(&rows[0], 0.5);
        near(&rows[1], 0.7);
        near(&rows[2], 0.3);
        assert_eq!(note(&rows[1]), ["git (600 ms)", "1 more"]);
    }

    #[test]
    fn programs_under_the_minimum_are_left_out() {
        let ctx = Context {
            programs: vec![ran("true", MIN_SECONDS / 2.0)],
            ..Context::default()
        };

        assert_eq!(
            labels(&Tracker::default().finished("front end", 0.2, &ctx)),
            ["front end"]
        );
    }

    #[test]
    fn several_workspaces_each_have_a_group_of_their_own() {
        let mut tracker = Tracker::default();
        let ctx = Context {
            workspaces: 2,
            workspace_times: vec![timed("app", 0.2, 0.4, 0.0), timed("tests", 0.0, 0.3, 0.1)],
            ..Context::default()
        };

        tracker.finished("front end", 1.2, &ctx);

        let rows = tracker.finished("workspaces", 0.3, &ctx);

        assert_eq!(
            labels(&rows),
            [
                "unaccounted",
                "app: parse",
                "app: type check",
                "tests: type check",
                "tests: compile-time code"
            ]
        );
        // All 1.0 s of steps fell in the front end, so the 0.3 s of the `workspaces` phase was
        // outside every step.
        near(&rows[0], 0.3);
    }

    #[test]
    fn the_output_rows_belong_to_the_last_workspace() {
        let ctx = Context {
            workspaces: 2,
            workspace_times: vec![timed("tests", 0.0, 0.3, 0.0), timed("app", 0.1, 0.1, 0.0)],
            backend: Some("llvm 23".into()),
            stages: vec![StageCpu {
                name: "lower",
                summed: 0.2,
            }],
            ..Context::default()
        };
        let mut tracker = Tracker::default();
        let codegen = tracker.finished("codegen", 0.4, &ctx);
        let link = tracker.finished("link", 0.1, &ctx);

        assert_eq!(labels(&codegen), ["app: codegen", "  lower"]);
        assert_eq!(labels(&link), ["app: link"]);
    }

    #[test]
    fn rows_of_a_build_with_workspaces_add_up_to_its_wall_time() {
        let mut tracker = Tracker::default();
        let ctx = Context {
            interp_total: 0.25,
            workspaces: 2,
            workspace_times: vec![timed("a", 0.1, 0.2, 0.05), timed("b", 0.0, 0.3, 0.0)],
            programs: vec![ran("sleep", 0.1)],
            ..Context::default()
        };
        let mut rows = tracker.finished("front end", 1.0, &ctx);

        rows.extend(tracker.finished("workspaces", 0.2, &ctx));

        // Every row but the details: a group's row is only the total of its members.
        let sum: f64 = rows
            .iter()
            .filter(|row| !matches!(row, Line::Detail { .. }))
            .map(seconds)
            .sum();

        // The workspaces took 0.65 s, so the 1.2 s of the two phases is all accounted for.
        assert!((sum - 1.2).abs() < 1e-9, "{sum}: {rows:?}");
    }

    #[test]
    fn codegen_names_the_backend_and_splits_into_its_stages() {
        let mut tracker = Tracker::default();
        let ctx = Context {
            backend: Some("cranelift 0.134.4".into()),
            threads: 8,
            stages: vec![
                StageCpu {
                    name: "lower",
                    summed: 0.3,
                },
                StageCpu {
                    name: "emit",
                    summed: 0.1,
                },
            ],
            ..Context::default()
        };

        assert_eq!(
            labels(&tracker.finished("load backend", 0.05, &ctx)),
            ["load backend"]
        );

        let rows = tracker.finished("codegen", 0.2, &ctx);

        assert_eq!(labels(&rows), ["codegen", "  lower", "  emit"]);
        assert!((seconds(&rows[0]) - 0.2).abs() < 1e-9);
        assert!((seconds(&rows[1]) - 0.15).abs() < 1e-9);
        assert!((seconds(&rows[2]) - 0.05).abs() < 1e-9);
        assert!((seconds(&rows[1]) + seconds(&rows[2]) - seconds(&rows[0])).abs() < 1e-9);
        assert!(matches!(
            &rows[0],
            Line::Phase { note, .. } if *note == ["cranelift 0.134.4", "8 threads"]
        ));
    }

    #[test]
    fn phases_that_took_no_time_or_have_no_row_are_left_out() {
        let ctx = Context::default();
        let mut tracker = Tracker::default();

        assert!(tracker.finished("link", 0.0001, &ctx).is_empty());
        assert!(tracker.finished("run", 3.0, &ctx).is_empty());
        assert!(tracker.finished("total", 3.0, &ctx).is_empty());
        assert_eq!(labels(&tracker.finished("link", 0.047, &ctx)), ["link"]);
    }

    #[test]
    fn the_linker_goes_on_the_link_row() {
        let ctx = Context {
            linker: Some("ld64".into()),
            ..Context::default()
        };
        let rows = Tracker::default().finished("link", 0.047, &ctx);

        assert_eq!(
            rows,
            [Line::Phase {
                label: "link".into(),
                seconds: 0.047,
                note: vec!["ld64".into()],
            }]
        );
    }
}
