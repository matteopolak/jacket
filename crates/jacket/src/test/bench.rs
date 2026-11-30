//! `jacket bench`: measuring the `@bench` procedures. See docs/tools/jacket-bench.md.
//!
//! Discovery, the build, the filters and `--format` are `jacket test`'s. What differs is the
//! run: benchmarks run one after another (a parallel run would measure the machine's load), each
//! in its own process of the optimized program, started as `PROGRAM --bench NAME`. The program
//! warms up, takes the samples and writes one `bench` record (JSON) with the raw measurements to
//! standard output. The statistics (`bench_stats.rs`), the report, the baselines and the exit
//! status are made here, not in the program.
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::time::Duration;

use serde_json::{Value, json};

use super::bench_stats::{self as stats, Analysis, Comparison, Interval, Rng, Samples, Verdict};
use super::build::{self, Toolchain};
use super::discover::Root;
use super::exec::{self, Demux, Invocation, Piece};
use super::options::Target;
use super::report::{color_enabled, paint};
use super::{Case, Settings};
use crate::cli::{BenchArgs, OutputFormat};
use crate::status::Verb;

/// The version of the JSON document (`schema` in it).
const SCHEMA: u32 = 2;

/// The seed of the bootstrap, so the same measurements always give the same report.
const SEED: u64 = 0x6a61_636b_6574;

/// The folder bench baselines live in (`keep/bench-baselines` of the output folder), held for
/// the run when a baseline flag reads or writes one.
pub(super) fn baselines(
    args: &BenchArgs,
    output: &crate::output::Session,
) -> Result<PathBuf, String> {
    if args.baseline.is_some() || args.save_baseline.is_some() {
        output.hold(jacket_output::Kind::Keep, "keep/bench-baselines")
    } else {
        Ok(output.root().join("keep").join("bench-baselines"))
    }
}

/// What a run needs from the planning in `test/mod.rs`.
pub(super) struct Run<'a> {
    pub cases: &'a [Case],
    pub roots: &'a [Root],
    pub built: &'a [Option<build::Built>],
    pub toolchain: &'a Toolchain,
    pub settings: &'a Settings,
    pub target: &'a Target,
    pub needs: &'a [String],
    pub project_dir: &'a Path,
    /// The folder of saved baselines: `keep/bench-baselines` in the output folder.
    pub baselines: &'a Path,
    pub args: &'a BenchArgs,
}

/// What the program measured for one benchmark, and what the statistics make of it; times are
/// nanoseconds per iteration.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Measure {
    pub name: String,
    pub file: String,
    pub line: u32,
    /// `linear` (sample k runs k * step iterations) or `flat` (a bench too slow for that).
    pub mode: String,
    pub step: u64,
    /// How many times the samples were taken: a take spoiled by other load is taken again.
    pub attempts: u64,
    /// The core the program pinned itself to, where the system allows it.
    pub cpu: Option<u64>,
    /// The benchmark pauses its clock inside the loop, so each iteration pays two clock reads.
    pub paused: bool,
    pub samples: Samples,
    pub analysis: Analysis,
    pub bytes: u64,
    pub items: u64,
    pub allocs: f64,
    pub alloc_bytes: f64,
}

/// Reads a list of whole numbers as floats.
fn number_list(value: &Value, key: &str) -> Result<Vec<f64>, String> {
    value[key]
        .as_array()
        .ok_or_else(|| format!("the record has no `{key}`"))?
        .iter()
        .map(|v| {
            v.as_f64()
                .ok_or_else(|| format!("`{key}` holds a non-number"))
        })
        .collect()
}

fn read_samples(value: &Value) -> Result<Samples, String> {
    let samples = Samples {
        iterations: number_list(value, "sample_iterations")?,
        nanoseconds: number_list(value, "sample_ns")?,
    };

    if samples.len() < 2 || samples.len() != samples.nanoseconds.len() {
        return Err("the record has fewer than two samples, or the lists differ in length".into());
    }

    if samples.iterations.iter().any(|&i| i < 1.0) {
        return Err("a sample ran no iterations".into());
    }

    Ok(samples)
}

impl Measure {
    /// The measure of `case` from the record its run printed. `file` is shown from `base`, the
    /// project folder, so a saved baseline names no machine's paths.
    fn from_record(
        text: &str,
        case: &Case,
        base: &Path,
        resamples: usize,
    ) -> Result<Measure, String> {
        let value: Value = serde_json::from_str(text).map_err(|e| format!("bad record: {e}"))?;
        let number = |key: &str| {
            value[key]
                .as_f64()
                .ok_or_else(|| format!("the record has no `{key}`"))
        };
        let samples = read_samples(&value)?;
        let analysis = stats::analyze(&samples, resamples, &mut Rng::new(SEED));

        Ok(Measure {
            name: case.name.clone(),
            file: crate::shown::path(&case.file, base),
            line: case.line,
            mode: value["mode"].as_str().unwrap_or("linear").to_string(),
            step: number("step")? as u64,
            attempts: value["attempts"].as_u64().unwrap_or(1),
            cpu: value["cpu"].as_i64().and_then(|c| u64::try_from(c).ok()),
            paused: value["paused"].as_bool().unwrap_or(false),
            samples,
            analysis,
            bytes: number("bytes_per_iteration")? as u64,
            items: number("items_per_iteration")? as u64,
            allocs: number("allocs_per_iteration")?,
            alloc_bytes: number("alloc_bytes_per_iteration")?,
        })
    }

    /// Megabytes (10^6 bytes) per second, when the benchmark set its bytes.
    pub(super) fn mb_per_s(&self) -> Option<f64> {
        let time = self.analysis.time.estimate;
        (self.bytes > 0 && time > 0.0).then_some(self.bytes as f64 / time * 1000.0)
    }

    /// Items per second, when the benchmark set its items.
    pub(super) fn items_per_s(&self) -> Option<f64> {
        let time = self.analysis.time.estimate;
        (self.items > 0 && time > 0.0).then_some(self.items as f64 * 1e9 / time)
    }

    fn json(&self) -> Value {
        let a = &self.analysis;

        json!({
            "name": self.name,
            "file": self.file,
            "line": self.line,
            "mode": self.mode,
            "samples": self.samples.len(),
            "step": self.step,
            "attempts": self.attempts,
            "cpu": self.cpu,
            "paused": self.paused,
            "estimator": a.estimator.name(),
            "time_ns": interval_json(a.time),
            "mean_ns": interval_json(a.mean),
            "median_ns": interval_json(a.median),
            "mad_ns": a.mad,
            "r_squared": a.r_squared,
            "overhead_ns": a.overhead,
            "outliers": {
                "low_severe": a.outliers.low_severe,
                "low_mild": a.outliers.low_mild,
                "high_mild": a.outliers.high_mild,
                "high_severe": a.outliers.high_severe,
            },
            "bytes_per_iteration": self.bytes,
            "items_per_iteration": self.items,
            "mb_per_s": self.mb_per_s(),
            "items_per_s": self.items_per_s(),
            "allocs_per_iteration": self.allocs,
            "alloc_bytes_per_iteration": self.alloc_bytes,
            "sample_iterations": self.samples.iterations,
            "sample_ns": self.samples.nanoseconds,
        })
    }
}

fn interval_json(i: Interval) -> Value {
    json!({ "low": i.low, "estimate": i.estimate, "high": i.high })
}

/// How a benchmark compares with the same one in a baseline.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Change {
    pub baseline_time: f64,
    pub comparison: Comparison,
}

impl Change {
    /// Whether this is a regression past `limit` percent: slower by that much, and a change the
    /// statistics stand behind.
    pub(super) fn regressed(&self, limit: f64) -> bool {
        self.comparison.verdict == Verdict::Regressed
            && self.comparison.change.estimate * 100.0 > limit
    }
}

/// `path` as messages show it: relative to the current folder when it is near it.
fn shown(path: &Path) -> String {
    std::env::current_dir().map_or_else(
        |_| path.display().to_string(),
        |cwd| jaic::display_path_from(&cwd, path),
    )
}

/// The samples of the benchmarks of an earlier run.
fn read_baseline(path: &Path) -> Result<Vec<(String, Samples)>, String> {
    let shown_path = shown(path);
    let text = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read the baseline {shown_path}: {e}"))?;
    let value: Value = serde_json::from_str(&text)
        .map_err(|e| format!("the baseline {shown_path} is not JSON: {e}"))?;

    if value["schema"].as_u64() != Some(u64::from(SCHEMA)) {
        return Err(format!(
            "the baseline {} was saved by an older jacket (schema {}, this is {SCHEMA}); save it again",
            shown_path, value["schema"]
        ));
    }

    let results = value["results"]
        .as_array()
        .ok_or_else(|| format!("the baseline {shown_path} has no `results`"))?;

    results
        .iter()
        .map(|result| {
            let name = result["name"]
                .as_str()
                .ok_or("a baseline result has no `name`")?
                .to_string();
            Ok((name, read_samples(result)?))
        })
        .collect()
}

/// The baseline called `name` in the folder of baselines.
pub(super) fn baseline_path(baselines: &Path, name: &str) -> PathBuf {
    baselines.join(format!("{name}.json"))
}

/// Runs the benchmarks of the plan and reports them.
pub(super) fn run(run: &Run) -> ExitCode {
    let args = run.args;
    let baseline = match &args.baseline {
        Some(name) => match read_baseline(&baseline_path(run.baselines, name)) {
            Ok(results) => Some(results),
            Err(error) => {
                let old = run
                    .project_dir
                    .join("target")
                    .join("bench-baselines")
                    .join(format!("{name}.json"));

                return super::fail(if old.is_file() {
                    format!(
                        "{error}\nnote: baselines moved to {}; move {} there",
                        shown(run.baselines),
                        shown(&old)
                    )
                } else {
                    error
                });
            }
        },
        None => None,
    };
    let resamples = args.resamples as usize;
    let noise = args.noise_threshold / 100.0;
    let color = color_enabled();
    let status = crate::status::Style::stderr();
    let mut failed = false;
    let mut results: Vec<(Measure, Option<Change>)> = Vec::new();

    for case in run.cases {
        if let Some(reason) = case.options.skip_reason(run.target, run.needs) {
            eprintln!(
                "{} {} {}",
                status.paint("1;33", &format!("{:>12}", "SKIP")),
                case.name,
                status.dim(&format!("({reason})"))
            );
            continue;
        }

        eprintln!("{}", status.line(Verb::Run, "Running", &case.name));

        match measure(run, case) {
            Ok(measure) => {
                let change = baseline
                    .as_ref()
                    .and_then(|b| b.iter().find(|(name, _)| *name == measure.name))
                    .and_then(|(_, old)| {
                        let comparison = stats::compare(
                            &measure.samples,
                            old,
                            resamples,
                            noise,
                            args.significance,
                            &mut Rng::new(SEED),
                        )?;
                        let baseline_time =
                            stats::analyze(old, 0, &mut Rng::new(SEED)).time.estimate;

                        Some(Change {
                            baseline_time,
                            comparison,
                        })
                    });

                results.push((measure, change));
            }
            Err(error) => {
                crate::status::error(format_args!("{}: {error}", case.name));
                failed = true;
            }
        }
    }

    if args.test.format == OutputFormat::Human && !results.is_empty() {
        println!();
        print!("{}", table(&results, baseline.is_some(), color));
    }

    let document = document(&results, run);

    if args.test.format == OutputFormat::Json {
        println!("{document:#}");
    }

    if let Some(name) = &args.save_baseline {
        let path = baseline_path(run.baselines, name);
        let saved = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|()| std::fs::write(&path, format!("{document:#}\n")));

        match saved {
            Ok(()) => {
                let cwd = std::env::current_dir().unwrap_or_default();

                eprintln!(
                    "{}",
                    status.line(
                        Verb::Progress,
                        "Saved",
                        &format!("baseline {}", crate::shown::path(&path, &cwd))
                    )
                );
            }
            Err(error) => return super::fail(format!("cannot write {}: {error}", path.display())),
        }
    }

    if let (Some(limit), Some(_)) = (args.max_regression, &baseline) {
        for (measure, change) in &results {
            if let Some(change) = change.as_ref().filter(|c| c.regressed(limit)) {
                eprintln!(
                    "{} {} is {:.1}% slower than the baseline (limit {limit}%)",
                    status.paint("1;31", "error:"),
                    measure.name,
                    change.comparison.change.estimate * 100.0
                );
                failed = true;
            }
        }
    }

    if failed {
        ExitCode::from(1)
    } else {
        ExitCode::SUCCESS
    }
}

/// Runs one benchmark in a process of its own.
fn measure(run: &Run, case: &Case) -> Result<Measure, String> {
    let built = run.built[case.root].as_ref().ok_or("it was not built")?;
    let mut words = vec!["--bench".to_string(), case.local.clone()];

    for (flag, value) in [
        ("--samples", run.args.samples),
        ("--warmup", run.args.warmup),
        ("--measure-ms", run.args.measure_ms),
    ] {
        if let Some(value) = value {
            words.extend([flag.to_string(), value.to_string()]);
        }
    }

    let (program, words) = build::program_and_args(&built.program, &run.toolchain.runner, &words);
    let invocation = Invocation {
        program,
        args: words,
        cwd: run.roots[run.root_of(case)].dir.clone(),
        env: Vec::new(),
        ..Invocation::default()
    };
    let limit = case.options.timeout.unwrap_or(run.settings.timeout);
    let ran = exec::run_bounded(&invocation, (limit > 0).then(|| Duration::from_secs(limit)))
        .map_err(|e| format!("could not run `{}`: {e}", invocation.program.display()))?;
    let Some(status) = ran.status else {
        return Err(format!(
            "timed out after {limit}s (`@timeout(SECONDS)` or `--timeout` raises the limit)"
        ));
    };
    let (stdout, stderr) = (ran.stdout, ran.stderr);
    let mut demux = Demux::default();
    let mut pieces = demux.feed(&stdout);
    let _ = demux.finish();
    let record = pieces.drain(..).find_map(|piece| match piece {
        Piece::Record(fields) if fields.first().is_some_and(|f| f == "bench") => {
            fields.get(1).cloned()
        }
        _ => None,
    });

    match record {
        Some(text) => {
            Measure::from_record(&text, case, run.project_dir, run.args.resamples as usize)
        }
        None => Err(format!(
            "the program wrote no result (exit status {status})\n{}",
            String::from_utf8_lossy(&stderr).trim_end()
        )),
    }
}

impl Run<'_> {
    fn root_of(&self, case: &Case) -> usize {
        case.root.min(self.roots.len().saturating_sub(1))
    }
}

/// The JSON document of a run, which is also what a baseline file holds.
fn document(results: &[(Measure, Option<Change>)], run: &Run) -> Value {
    let results: Vec<Value> = results
        .iter()
        .map(|(measure, change)| {
            let mut value = measure.json();

            if let Some(change) = change {
                let c = &change.comparison;

                value["baseline"] = json!({
                    "time_ns": change.baseline_time,
                    "change": interval_json(c.change),
                    "change_percent": c.change.estimate * 100.0,
                    "p_value": c.p_value,
                    "verdict": c.verdict.name(),
                    "regression": run.args.max_regression.map(|limit| change.regressed(limit)),
                });
            }

            value
        })
        .collect();

    json!({
        "schema": SCHEMA,
        "jacket": env!("CARGO_PKG_VERSION"),
        "os": run.target.os,
        "cpu": run.target.cpu,
        "confidence_level": stats::CONFIDENCE,
        "resamples": run.args.resamples,
        "noise_threshold_percent": run.args.noise_threshold,
        "significance_level": run.args.significance,
        "results": results,
    })
}

/// The unit that shows `ns` with a few digits, and the divisor to get there.
fn unit_of(ns: f64) -> (f64, &'static str) {
    if ns < 1e3 {
        (1.0, "ns")
    } else if ns < 1e6 {
        (1e3, "µs")
    } else if ns < 1e9 {
        (1e6, "ms")
    } else {
        (1e9, "s")
    }
}

/// Four significant digits.
fn digits(value: f64) -> String {
    if value >= 1000.0 {
        format!("{value:.0}")
    } else if value >= 100.0 {
        format!("{value:.1}")
    } else if value >= 10.0 {
        format!("{value:.2}")
    } else {
        format!("{value:.3}")
    }
}

/// A span of a table cell and the SGR code that paints it (`""` for none).
type Span = (String, &'static str);

/// One table cell: pieces that print side by side.
type Cell = Vec<Span>;

fn cell_width(cell: &Cell) -> usize {
    cell.iter().map(|(text, _)| text.chars().count()).sum()
}

/// `(value, unit)` of a time in the unit that shows it with a few digits.
fn time_parts(ns: f64) -> (String, &'static str) {
    let (divisor, unit) = unit_of(ns.max(0.0));

    (digits(ns.max(0.0) / divisor), unit)
}

/// The rate of one iteration's work as `(value, unit)`, when the benchmark declared any.
fn rate_parts(measure: &Measure) -> Option<(String, &'static str)> {
    let time = measure.analysis.time;

    if time.estimate <= 0.0 {
        return None;
    }

    let (work, scale): (f64, &[(f64, &str)]) = if measure.bytes > 0 {
        (
            measure.bytes as f64,
            &[(1e9, "GB/s"), (1e6, "MB/s"), (1e3, "kB/s"), (1.0, "B/s")],
        )
    } else if measure.items > 0 {
        (
            measure.items as f64,
            &[(1e9, "G/s"), (1e6, "M/s"), (1e3, "k/s"), (1.0, "/s")],
        )
    } else {
        return None;
    };
    let rate = work / time.estimate * 1e9;
    let &(divisor, unit) = scale
        .iter()
        .find(|(d, _)| rate >= *d)
        .unwrap_or(&scale[scale.len() - 1]);

    Some((digits(rate / divisor), unit))
}

/// Pads value and unit columns to the widest of each, so numbers line up on their last digit.
fn aligned(parts: &[Option<(String, &'static str)>]) -> Vec<Option<(String, String)>> {
    let value = parts
        .iter()
        .flatten()
        .map(|(v, _)| v.len())
        .max()
        .unwrap_or(0);
    let unit = parts
        .iter()
        .flatten()
        .map(|(_, u)| u.chars().count())
        .max()
        .unwrap_or(0);

    parts
        .iter()
        .map(|part| {
            part.as_ref()
                .map(|(v, u)| (format!("{v:>value$}"), format!("{u:<unit$}")))
        })
        .collect()
}

/// The results as a table sized to its content, then a note under it for each benchmark that
/// needs one: one row each with the time and its spread, throughput, allocations and, when a
/// baseline was given, the change. `color` paints it; widths count the text alone.
pub(super) fn table(results: &[(Measure, Option<Change>)], compared: bool, color: bool) -> String {
    let times = aligned(
        &results
            .iter()
            .map(|(m, _)| Some(time_parts(m.analysis.time.estimate)))
            .collect::<Vec<_>>(),
    );
    let rates = aligned(
        &results
            .iter()
            .map(|(m, _)| rate_parts(m))
            .collect::<Vec<_>>(),
    );
    let spreads: Vec<String> = results
        .iter()
        .map(|(m, _)| {
            let t = m.analysis.time;
            let (divisor, _) = unit_of(t.estimate.max(0.0));

            digits((t.high - t.low).max(0.0) / 2.0 / divisor)
        })
        .collect();
    let spread_width = spreads.iter().map(String::len).max().unwrap_or(0);
    let has_rate = rates.iter().any(Option::is_some);
    let has_allocs = results.iter().any(|(m, _)| m.allocs > 0.0);
    let mut header: Vec<Cell> = vec![
        vec![("Benchmark".into(), "2")],
        vec![("Time ± spread".into(), "2")],
    ];

    if has_rate {
        header.push(vec![("Throughput".into(), "2")]);
    }

    if has_allocs {
        header.push(vec![("Allocs".into(), "2")]);
    }

    if compared {
        header.push(vec![("Change".into(), "2")]);
    }

    let changes: Vec<Option<(String, &'static str, &'static str)>> = results
        .iter()
        .map(|(_, change)| {
            change.as_ref().map(|c| {
                let (word, code) = match c.comparison.verdict {
                    Verdict::Regressed => ("slower", "31"),
                    Verdict::Improved => ("faster", "32"),
                    Verdict::WithinNoise => ("within noise", "2"),
                    Verdict::NoChange => ("no change", "2"),
                };

                (
                    format!("{:+.1}%", c.comparison.change.estimate * 100.0),
                    word,
                    code,
                )
            })
        })
        .collect();
    let change_width = changes
        .iter()
        .flatten()
        .map(|(p, ..)| p.len())
        .max()
        .unwrap_or(0);
    let mut rows: Vec<Vec<Cell>> = Vec::new();

    for (i, (m, _)) in results.iter().enumerate() {
        let (value, unit) = times[i].clone().unwrap_or_default();
        let mut row: Vec<Cell> = vec![
            vec![(m.name.clone(), "1")],
            vec![
                (value, "1;36"),
                (format!(" {unit} "), ""),
                ("± ".into(), "2"),
                (format!("{:>spread_width$}", spreads[i]), "2"),
            ],
        ];

        if has_rate {
            row.push(match &rates[i] {
                Some((v, u)) => vec![(format!("{v} {u}"), "")],
                None => vec![("-".into(), "2")],
            });
        }

        if has_allocs {
            let a = m.allocs;

            row.push(vec![(
                if (a - a.round()).abs() < 0.005 {
                    format!("{a:.0}")
                } else {
                    format!("{a:.1}")
                },
                "",
            )]);
        }

        if compared {
            row.push(match &changes[i] {
                Some((pct, word, code)) => vec![(format!("{pct:>change_width$} {word}"), code)],
                None => vec![("new".into(), "2")],
            });
        }

        rows.push(row);
    }

    let columns = header.len();
    let widths: Vec<usize> = (0..columns)
        .map(|c| {
            std::iter::once(&header)
                .chain(rows.iter())
                .map(|row| cell_width(&row[c]))
                .max()
                .unwrap_or(0)
        })
        .collect();
    let mut out = String::new();

    for (n, row) in std::iter::once(&header).chain(rows.iter()).enumerate() {
        let mut line = String::new();

        for (c, cell) in row.iter().enumerate() {
            let pad = " ".repeat(widths[c] - cell_width(cell));
            // The name column, the header and the change read from the left; the numbers end
            // on a column of their own.
            let right = c > 0 && n > 0 && !(compared && c == columns - 1);

            if right {
                line.push_str(&pad);
            }

            for (text, code) in cell {
                line.push_str(&paint(color, code, text));
            }

            if !right && c + 1 < columns {
                line.push_str(&pad);
            }

            if c + 1 < columns {
                line.push_str("  ");
            }
        }

        out.push_str(line.trim_end());
        out.push('\n');
    }

    let notes = notes(results);

    if !notes.is_empty() {
        out.push('\n');

        for note in notes {
            out.push_str(&paint(color, "2", &note));
            out.push('\n');
        }
    }

    out
}

/// What to know about a result beyond its row: a fit that needed retakes, a paused clock,
/// outliers.
fn notes(results: &[(Measure, Option<Change>)]) -> Vec<String> {
    let mut notes = Vec::new();

    for (m, _) in results {
        let a = &m.analysis;
        let mut found = Vec::new();

        if m.attempts > 1 {
            let r = a.r_squared.map_or(String::new(), |r| format!("R² {r:.3} "));

            found.push(format!("{r}after {} attempts", m.attempts));
        }

        if m.paused {
            found.push("clock paused per iteration".to_string());
        }

        let o = &a.outliers;

        if o.total() > 0 {
            let kinds: Vec<String> = [
                (o.low_severe, "low severe"),
                (o.low_mild, "low mild"),
                (o.high_mild, "high mild"),
                (o.high_severe, "high severe"),
            ]
            .iter()
            .filter(|(n, _)| *n > 0)
            .map(|(n, kind)| format!("{n} {kind}"))
            .collect();

            found.push(format!(
                "{} of {} measurements are outliers ({})",
                o.total(),
                m.samples.len(),
                kinds.join(", ")
            ));
        }

        if !found.is_empty() {
            notes.push(format!("{}: {}", m.name, found.join("; ")));
        }
    }

    notes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn samples(per: f64, count: usize) -> Samples {
        Samples {
            iterations: (1..=count).map(|k| (k * 1000) as f64).collect(),
            nanoseconds: (1..=count)
                .map(|k| 400.0 + per * (k * 1000) as f64 + (k % 3) as f64)
                .collect(),
        }
    }

    fn measure(name: &str, per: f64) -> Measure {
        let samples = samples(per, 30);
        let analysis = stats::analyze(&samples, 500, &mut Rng::new(1));

        Measure {
            name: name.into(),
            file: String::new(),
            line: 1,
            mode: "linear".into(),
            step: 1000,
            attempts: 1,
            cpu: None,
            paused: false,
            samples,
            analysis,
            bytes: 0,
            items: 0,
            allocs: 0.0,
            alloc_bytes: 0.0,
        }
    }

    #[test]
    fn throughput_comes_from_the_time_and_the_work_per_iteration() {
        let mut m = measure("a", 1000.0);

        assert_eq!(m.mb_per_s(), None);
        m.bytes = 2000;
        assert!((m.mb_per_s().unwrap() - 2000.0).abs() < 1.0);
        m.items = 5;
        assert!((m.items_per_s().unwrap() - 5_000_000.0).abs() < 5_000.0);
    }

    #[test]
    fn times_show_four_digits_in_one_unit() {
        let t = |ns| {
            let (value, unit) = time_parts(ns);

            format!("{value} {unit}")
        };

        assert_eq!(t(37.5), "37.50 ns");
        assert_eq!(t(4310.0), "4.310 µs");
        assert_eq!(t(-3.0), "0.000 ns");
        assert_eq!(t(2.5e9), "2.500 s");
    }

    fn changed(per: f64, base: f64) -> (Measure, Change) {
        let m = measure("fnv1a", per);
        let old = samples(base, 30);
        let comparison =
            stats::compare(&m.samples, &old, 2000, 0.02, 0.05, &mut Rng::new(1)).unwrap();

        (
            m,
            Change {
                baseline_time: base,
                comparison,
            },
        )
    }

    fn strip(text: &str) -> String {
        let mut out = String::new();
        let mut skipping = false;

        for c in text.chars() {
            match (skipping, c) {
                (_, '\x1b') => skipping = true,
                (true, 'm') => skipping = false,
                (false, c) => out.push(c),
                _ => {}
            }
        }

        out
    }

    #[test]
    fn the_table_sizes_its_columns_to_the_content() {
        let mut short = measure("short_title", 120.0);
        let mut long = measure("long_title", 4000.0);

        short.attempts = 3;
        long.bytes = 60;
        let text = table(&[(short, None), (long, None)], false, false);
        let lines: Vec<&str> = text.lines().collect();

        assert_eq!(
            lines[0].find("Time"),
            lines[1].find(|c: char| c.is_ascii_digit())
        );
        assert!(lines[0].starts_with("Benchmark    Time"), "{text}");
        assert!(
            lines.iter().take(3).all(|l| l.chars().count() < 80),
            "{text}"
        );
        assert!(lines[1].starts_with("short_title"), "{text}");
        assert!(lines[2].starts_with("long_title "), "{text}");
        assert!(lines[2].contains("MB/s"), "{text}");
        assert!(lines[1].trim_end().ends_with('-'), "{text}");
        assert!(text.contains("short_title: R² "), "{text}");
        assert!(text.contains("after 3 attempts"), "{text}");
        assert!(!text.contains('\x1b'), "{text:?}");
    }

    #[test]
    fn colour_paints_the_words_and_leaves_the_columns_alone() {
        let (mut m, slower) = changed(40.0, 30.0);

        m.analysis.outliers.high_mild = 1;
        let rows = [(m, Some(slower))];
        let plain = table(&rows, true, false);
        let coloured = table(&rows, true, true);

        assert!(coloured.contains("\x1b[1mfnv1a\x1b[0m"), "{coloured:?}");
        assert!(coloured.contains("\x1b[1;36m40."), "{coloured:?}");
        assert!(coloured.contains("\x1b[31m+3"), "{coloured:?}");
        assert!(coloured.contains("slower\x1b[0m"), "{coloured:?}");
        assert_eq!(strip(&coloured), plain);

        let (m, faster) = changed(30.0, 40.0);
        let text = table(&[(m, Some(faster))], true, true);

        assert!(text.contains("\x1b[32m-"), "{text:?}");
        assert!(text.contains("faster"), "{text:?}");

        let (m, same) = changed(30.5, 30.0);
        let text = table(&[(m, Some(same))], true, true);

        assert!(text.contains("\x1b[2m"), "{text:?}");
    }

    #[test]
    fn a_benchmark_missing_from_the_baseline_is_new() {
        let text = table(&[(measure("a", 5.0), None)], true, false);

        assert!(
            text.lines().nth(1).unwrap().trim_end().ends_with("new"),
            "{text}"
        );
    }

    #[test]
    fn baselines_live_in_the_kept_folder() {
        assert_eq!(
            baseline_path(Path::new("/p/target/keep/bench-baselines"), "main"),
            PathBuf::from("/p/target/keep/bench-baselines/main.json")
        );
    }

    #[test]
    fn records_are_read_into_measures() {
        let case = super::super::tests::case("hash", super::super::Kind::Bench);
        let text = r#"{"name":"hash","mode":"linear","samples":4,"step":100,"cpu":-1,"bytes_per_iteration":16,"items_per_iteration":0,"allocs_per_iteration":0.0,"alloc_bytes_per_iteration":0.0,"sample_iterations":[100,200,300,400],"sample_ns":[1010,2005,3020,4010]}"#;
        let measure = Measure::from_record(text, &case, Path::new("/"), 200).unwrap();

        assert_eq!((measure.samples.len(), measure.step), (4, 100));
        assert_eq!(measure.file, "t.jai");
        assert_eq!(measure.cpu, None);
        assert!(!measure.paused);
        assert!(
            Measure::from_record(
                &text.replace("\"cpu\":-1", "\"cpu\":-1,\"paused\":true"),
                &case,
                Path::new("/p"),
                10
            )
            .unwrap()
            .paused
        );
        assert!((measure.analysis.time.estimate - 10.0).abs() < 0.1);
        assert!(Measure::from_record("{}", &case, Path::new("/p"), 10).is_err());
        let single = text
            .replace("[100,200,300,400]", "[100]")
            .replace("[1010,2005,3020,4010]", "[1010]");

        assert!(Measure::from_record(&single, &case, Path::new("/p"), 10).is_err());
    }

    #[test]
    fn an_old_baseline_is_refused_with_a_reason() {
        let dir = std::env::temp_dir().join(format!("jacket-bench-{}", std::process::id()));

        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("old.json");

        std::fs::write(&path, r#"{"schema":1,"results":[]}"#).unwrap();
        let error = read_baseline(&path).unwrap_err();

        assert!(error.contains("save it again"), "{error}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
