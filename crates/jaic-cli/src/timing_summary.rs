//! The `Timings` block `-timings` prints: where the wall time of one run went, one row per stage.
//!
//! The rows are built from the phase clocks in `main.rs` (`timings`) by pure functions, so the
//! layout and the arithmetic are tested without running the compiler. See `docs/tools/cli.md`.

/// Seconds of wall time each phase of one run took; absent phases are `0.0`.
///
/// `front_end`, `workspaces` and `codegen` as the compiler clocks them include what ran inside
/// them: `interp` (compile-time code) ran inside the first two and `load_backend` inside
/// `codegen`. [`rows`] takes those out so every row is exclusive.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Phases {
    pub total: f64,
    pub front_end: f64,
    pub interp: f64,
    pub workspaces: f64,
    pub prepare_output: f64,
    pub load_backend: f64,
    pub codegen: f64,
    pub link: f64,
    pub debug_info: f64,
    pub run: f64,
}

/// One stage of code generation and the time every unit spent in it, added up.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct StageCpu {
    pub name: &'static str,
    pub summed: f64,
}

/// A row shows no stage that took less than this, so a build is not listed with `0%` rows.
const MIN_SECONDS: f64 = 0.0005;

/// The stages of a run that do not overlap, in order, with their wall seconds; they add up to
/// `phases.total`. Compile-time code is the time `#run` and metaprograms spent running, taken out
/// of the front end (and of `workspaces`, where a build program runs); `other` is what no phase
/// clocked (starting up, reading files before the front end, cleaning up).
///
/// ```text
/// let rows = rows(&Phases { total: 1.0, front_end: 0.6, interp: 0.1, codegen: 0.3, ..Phases::default() });
///
/// assert_eq!(rows[0], ("front end", 0.5));
/// assert_eq!(rows[1], ("compile-time code", 0.1));
/// ```
pub(crate) fn rows(phases: &Phases) -> Vec<(&'static str, f64)> {
    let in_front_end = phases.interp.min(phases.front_end);
    let in_workspaces = (phases.interp - in_front_end).min(phases.workspaces);
    let all = [
        ("front end", phases.front_end - in_front_end),
        ("compile-time code", in_front_end + in_workspaces),
        ("workspaces", phases.workspaces - in_workspaces),
        ("prepare output", phases.prepare_output),
        ("load backend", phases.load_backend),
        ("codegen", (phases.codegen - phases.load_backend).max(0.0)),
        ("link", phases.link),
        ("debug info", phases.debug_info),
        ("run", phases.run),
    ];
    let mut shown: Vec<_> = all
        .into_iter()
        .filter(|&(_, seconds)| seconds >= MIN_SECONDS)
        .collect();
    let clocked: f64 = all.iter().map(|&(_, seconds)| seconds).sum();
    let other = phases.total - clocked;

    if other >= MIN_SECONDS {
        shown.push(("other", other));
    }

    shown
}

/// `412 ms`, `4.2 ms`, `1.23 s`.
fn duration(seconds: f64) -> String {
    if seconds >= 1.0 {
        format!("{seconds:.2} s")
    } else if seconds >= 0.01 {
        format!("{:.0} ms", seconds * 1000.0)
    } else {
        format!("{:.1} ms", seconds * 1000.0)
    }
}

/// `61%`, or `<1%` for a share that rounds to nothing.
fn percent(part: f64, whole: f64) -> String {
    if whole <= 0.0 {
        return "0%".into();
    }

    let share = 100.0 * part / whole;

    if share > 0.0 && share < 0.5 {
        "<1%".into()
    } else {
        format!("{share:.0}%")
    }
}

/// The `Timings` block, without a trailing newline. The first line carries the noun
/// (right-aligned in 12 columns, painted when `color`); the rows below line up under it. Code
/// generation's stages follow `codegen` as CPU time: units run in parallel, so their sum can pass
/// the stage's wall time, and each share is of the CPU time all stages took.
///
/// ```text
/// let text = render(&Phases { total: 0.5, front_end: 0.5, ..Phases::default() }, &[], false);
///
/// assert_eq!(text, "     Timings total 500 ms\n             front end   500 ms  100%");
/// ```
pub(crate) fn render(phases: &Phases, stages: &[StageCpu], color: bool) -> String {
    let rows = rows(phases);
    let label_width = rows
        .iter()
        .map(|(label, _)| label.len())
        .chain(stages.iter().map(|s| s.name.len() + 2))
        .max()
        .unwrap_or(0);
    let head = format!("total {}", duration(phases.total));
    let mut out = jaic::progress::message_line(jaic::progress::Verb::Info, "Timings", &head, color);
    let indent = " ".repeat(13);
    let cpu_total: f64 = stages.iter().map(|s| s.summed).sum();

    for (label, seconds) in &rows {
        out.push_str(&format!(
            "\n{indent}{label:<label_width$} {:>8} {:>5}",
            duration(*seconds),
            percent(*seconds, phases.total)
        ));

        if *label == "codegen" {
            for stage in stages.iter().filter(|s| s.summed >= MIN_SECONDS) {
                out.push_str(&format!(
                    "\n{indent}{:<label_width$} {:>8} {:>5}  cpu",
                    format!("  {}", stage.name),
                    duration(stage.summed),
                    percent(stage.summed, cpu_total)
                ));
            }
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn phases() -> Phases {
        Phases {
            total: 1.0,
            front_end: 0.5,
            interp: 0.1,
            codegen: 0.25,
            load_backend: 0.05,
            link: 0.1,
            ..Phases::default()
        }
    }

    #[test]
    fn rows_are_exclusive_and_add_up_to_the_total() {
        let rows = rows(&phases());
        let names: Vec<_> = rows.iter().map(|r| r.0).collect();

        assert_eq!(
            names,
            [
                "front end",
                "compile-time code",
                "load backend",
                "codegen",
                "link",
                "other"
            ]
        );

        let sum: f64 = rows.iter().map(|r| r.1).sum();

        assert!((sum - 1.0).abs() < 1e-9, "{rows:?}");
        assert!((rows[0].1 - 0.4).abs() < 1e-9, "{rows:?}");
        assert!((rows[3].1 - 0.2).abs() < 1e-9, "{rows:?}");
    }

    #[test]
    fn compile_time_code_run_by_the_build_program_leaves_workspaces() {
        let rows = rows(&Phases {
            total: 1.0,
            front_end: 0.2,
            interp: 0.5,
            workspaces: 0.6,
            ..Phases::default()
        });

        assert_eq!(rows[0].0, "compile-time code");
        assert!((rows[0].1 - 0.5).abs() < 1e-9, "{rows:?}");
        assert!(
            rows.iter()
                .any(|r| r.0 == "workspaces" && (r.1 - 0.3).abs() < 1e-9)
        );
    }

    #[test]
    fn compile_time_code_is_never_more_than_the_phases_it_ran_in() {
        let rows = rows(&Phases {
            total: 1.0,
            front_end: 0.1,
            interp: 5.0,
            ..Phases::default()
        });
        let sum: f64 = rows.iter().map(|r| r.1).sum();

        assert!((sum - 1.0).abs() < 1e-9, "{rows:?}");
    }

    #[test]
    fn a_check_shows_only_the_front_end() {
        let text = render(
            &Phases {
                total: 0.5,
                front_end: 0.5,
                ..Phases::default()
            },
            &[],
            false,
        );

        assert_eq!(
            text,
            "     Timings total 500 ms\n             front end   500 ms  100%"
        );
    }

    #[test]
    fn rows_line_up_under_the_noun() {
        let text = render(
            &phases(),
            &[
                StageCpu {
                    name: "lower",
                    summed: 0.3,
                },
                StageCpu {
                    name: "emit",
                    summed: 0.1,
                },
            ],
            false,
        );
        let lines: Vec<_> = text.lines().collect();

        assert_eq!(lines[0], "     Timings total 1.00 s");
        assert!(lines[1..].iter().all(|l| l.starts_with(&" ".repeat(13))));
        assert!(text.contains("front end"), "{text}");
        assert!(text.contains("40%"), "{text}");
        // The stages come right after `codegen`, with CPU shares that add up.
        let codegen = lines.iter().position(|l| l.contains("codegen")).unwrap();

        assert!(lines[codegen + 1].contains("  lower"), "{text}");
        assert!(lines[codegen + 1].contains("75%"), "{text}");
        assert!(lines[codegen + 2].contains("25%"), "{text}");
    }

    #[test]
    fn color_paints_only_the_noun() {
        let text = render(&phases(), &[], true);

        assert!(text.starts_with("\x1b[1;36m     Timings\x1b[0m total 1.00 s"));
        assert_eq!(text.matches('\x1b').count(), 2);
    }

    #[test]
    fn durations_and_shares_read_at_a_glance() {
        assert_eq!(duration(1.234), "1.23 s");
        assert_eq!(duration(0.412), "412 ms");
        assert_eq!(duration(0.0042), "4.2 ms");
        assert_eq!(percent(0.61, 1.0), "61%");
        assert_eq!(percent(0.001, 1.0), "<1%");
        assert_eq!(percent(0.0, 0.0), "0%");
    }
}
