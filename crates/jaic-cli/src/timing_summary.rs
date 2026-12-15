//! The rows a build prints as each phase finishes: where its wall time goes.
//!
//! The phase clocks are in `main.rs` (`timings`); this turns a finished phase into rows by pure
//! functions, so the naming and the arithmetic are tested without running the compiler. Every
//! row is exclusive: compile-time code is taken out of the front end (or the workspaces, where a
//! build program runs it), the backend's load out of code generation, so the rows add up to
//! the build. See `docs/tools/cli.md`.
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
}

impl Tracker {
    pub(crate) const fn new() -> Tracker {
        Tracker {
            interp_taken: 0.0,
            workspaces_taken: 0.0,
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
            "front end" | "workspaces" if !ctx.workspace_times.is_empty() => {
                self.with_workspaces(&mut rows, phase, seconds, ctx);
            }
            "front end" | "workspaces" => {
                let inside = (ctx.interp_total - self.interp_taken).max(0.0).min(seconds);

                self.interp_taken += inside;
                let (label, note) = names(phase, ctx);

                push(&mut rows, label, seconds - inside, note);
                push(&mut rows, "compile-time code", inside, Vec::new());
            }
            "prepare output" | "debug info" => push(&mut rows, phase, seconds, Vec::new()),
            "load backend" => push(&mut rows, phase, seconds, Vec::new()),
            "codegen" => {
                let note = [
                    ctx.backend.clone(),
                    (ctx.threads > 1).then(|| format!("{} threads", ctx.threads)),
                ]
                .into_iter()
                .flatten()
                .collect();

                push(&mut rows, "codegen", seconds, note);

                if rows.is_empty() {
                    return rows;
                }

                rows.extend(stage_rows(&ctx.stages, seconds));
            }
            "link" => push(
                &mut rows,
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
    /// The rows of the front end when a build program created workspaces. The build program's
    /// own compile and run is whatever the workspaces' steps did not take, so `build script`
    /// counts only that; each workspace's time shows under the phase it was in (`parse`, `check`,
    /// `compile-time code`), grouped under its name when there are several. The workspaces' rows
    /// come with the `workspaces` phase, which ends after the last step.
    fn with_workspaces(&mut self, rows: &mut Vec<Line>, phase: &str, seconds: f64, ctx: &Context) {
        let total: f64 = ctx.workspace_times.iter().map(WorkspaceTime::total).sum();
        let inside = (total - self.workspaces_taken).clamp(0.0, seconds);

        self.workspaces_taken += inside;

        if phase == "front end" {
            // Compile-time code the build program ran itself, not what its workspaces ran.
            let theirs: f64 = ctx.workspace_times.iter().map(|w| w.run).sum();
            let own = (ctx.interp_total - theirs - self.interp_taken)
                .max(0.0)
                .min(seconds - inside);

            self.interp_taken += own;
            push(rows, "build script", seconds - inside - own, Vec::new());
            push(rows, "compile-time code", own, Vec::new());

            return;
        }

        push(rows, "workspaces", seconds - inside, Vec::new());
        workspace_rows(rows, &ctx.workspace_times);
    }
}

/// One row per phase of a lone workspace, or a row per workspace with its phases under it.
fn workspace_rows(rows: &mut Vec<Line>, times: &[WorkspaceTime]) {
    let phases = |time: &WorkspaceTime| {
        [
            ("parse", time.parse),
            ("check", time.check),
            ("compile-time code", time.run),
        ]
    };

    if let [only] = times {
        for (label, seconds) in phases(only) {
            let note = if label == "compile-time code" {
                vec![only.name.clone()]
            } else {
                Vec::new()
            };

            push(rows, label, seconds, note);
        }

        return;
    }

    for time in times {
        if time.total() < MIN_SECONDS {
            continue;
        }

        push(rows, &time.name, time.total(), Vec::new());

        for (label, seconds) in phases(time) {
            if seconds >= MIN_SECONDS {
                rows.push(Line::Detail {
                    label: label.into(),
                    seconds,
                });
            }
        }
    }
}

/// The label and note of the front end's row: a build program's own compile is the `build
/// script`, and what it created is the front end of the program being built.
fn names(phase: &str, ctx: &Context) -> (&'static str, Vec<String>) {
    match (phase, ctx.workspaces) {
        ("front end", 0) => ("front end", Vec::new()),
        ("front end", _) => ("build script", Vec::new()),
        (_, 0) => ("workspaces", Vec::new()),
        (_, 1) => ("front end", Vec::new()),
        (_, n) => ("front end", vec![format!("{n} workspaces")]),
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

    fn labels(rows: &[Line]) -> Vec<&str> {
        rows.iter()
            .map(|row| match row {
                Line::Phase {
                    label, ..
                }
                | Line::Detail {
                    label, ..
                }
                | Line::Info {
                    label, ..
                } => label.as_str(),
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
            } => *seconds,
            Line::Info {
                ..
            } => 0.0,
        }
    }

    #[test]
    fn compile_time_code_comes_out_of_the_front_end() {
        let ctx = Context {
            interp_total: 0.1,
            ..Context::default()
        };
        let rows = Tracker::default().finished("front end", 0.5, &ctx);

        assert_eq!(labels(&rows), ["front end", "compile-time code"]);
        assert!((seconds(&rows[0]) - 0.4).abs() < 1e-9);
        assert!((seconds(&rows[1]) - 0.1).abs() < 1e-9);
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

        // All of the build script's 0.1 s was compile-time code, so only that row shows.
        assert_eq!(labels(&first), ["compile-time code"]);
        // The whole 0.6 s was compile-time code, so nothing is left for a front end row.
        assert_eq!(labels(&second), ["compile-time code"]);
        assert!((seconds(&second[0]) - 0.6).abs() < 1e-9);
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
            labels(&Tracker::default().finished("front end", 0.2, &one)),
            ["build script"]
        );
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

    fn timed(name: &str, parse: f64, check: f64, run: f64) -> WorkspaceTime {
        WorkspaceTime {
            name: name.into(),
            parse,
            check,
            run,
        }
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

        // 1.2 s, of which the workspace took 0.8 s; the build program ran 0.2 s of its own.
        assert_eq!(labels(&front), ["build script", "compile-time code"]);
        assert!((seconds(&front[0]) - 0.2).abs() < 1e-9, "{front:?}");
        assert!((seconds(&front[1]) - 0.2).abs() < 1e-9, "{front:?}");

        let after = tracker.finished("workspaces", 0.1, &ctx);

        // The 0.1 s after the build program ran was outside every step, and the workspace's own
        // phases show once its last step is done.
        assert_eq!(
            labels(&after),
            ["workspaces", "parse", "check", "compile-time code"],
            "{after:?}"
        );
        assert!((seconds(&after[0]) - 0.1).abs() < 1e-9);
        assert!((seconds(&after[1]) - 0.2).abs() < 1e-9);
        assert!((seconds(&after[2]) - 0.5).abs() < 1e-9);
        assert!((seconds(&after[3]) - 0.1).abs() < 1e-9);
    }

    #[test]
    fn several_workspaces_show_their_phases_under_their_names() {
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
                "workspaces",
                "app",
                "parse",
                "check",
                "tests",
                "check",
                "compile-time code"
            ]
        );
        // All 1.0 s of steps fell in the front end, so the 0.3 s of the `workspaces` phase was
        // outside every step. Each workspace shows its own total.
        assert!((seconds(&rows[1]) - 0.6).abs() < 1e-9);
        assert!((seconds(&rows[4]) - 0.4).abs() < 1e-9);
    }

    #[test]
    fn rows_of_a_build_with_workspaces_add_up_to_its_wall_time() {
        let mut tracker = Tracker::default();
        let ctx = Context {
            interp_total: 0.25,
            workspaces: 2,
            workspace_times: vec![timed("a", 0.1, 0.2, 0.05), timed("b", 0.0, 0.3, 0.0)],
            ..Context::default()
        };
        let mut rows = tracker.finished("front end", 1.0, &ctx);

        rows.extend(tracker.finished("workspaces", 0.2, &ctx));

        // Top-level rows only: details are inside their workspace's row.
        let sum: f64 = rows
            .iter()
            .filter_map(|row| match row {
                Line::Phase {
                    seconds, ..
                } => Some(*seconds),
                _ => None,
            })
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

        assert_eq!(labels(&rows), ["codegen", "lower", "emit"]);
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
