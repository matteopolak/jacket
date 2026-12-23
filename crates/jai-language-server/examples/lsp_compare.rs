//! Language-server comparison: the compiler decides what the server must answer on files
//! `jaic -check` accepts (see `tools/lsp/compare.py`; `tools/lsp/compare.py` picks the files).
//!
//! ```sh
//! cargo run --release -p jai-language-server --example lsp_compare -- [--jaifmt PATH] FILE...
//! ```
//!
//! For each file: (a) no error diagnostics, and its unreachable regions listed for a run check;
//! (b) every identifier the compiler resolved gets a hover and, where it is declared in a file, a
//! definition there; (c) blank lines and `jaifmt` change nothing beyond positions, and editing the
//! session into such a text equals opening it fresh; (d) completion at member accesses and struct
//! literals lists what the code uses. One JSON object per file on stdout.
use std::path::{Path, PathBuf};

use jai_language_server::{DocumentUri, Limits, Position, Session};
use serde::Serialize;

#[allow(
    dead_code,
    reason = "each includer uses only some helpers of the shared file"
)]
#[path = "support/typing_files.rs"]
mod typing_files;

#[path = "lsp_compare/checks.rs"]
mod checks;
#[path = "lsp_compare/compiled.rs"]
mod compiled;
#[path = "lsp_compare/metamorphic.rs"]
mod metamorphic;

#[derive(Serialize)]
pub struct Finding {
    pub check: &'static str,
    /// 1-based, as editors show it.
    pub line: u32,
    pub character: u32,
    pub name: String,
    pub detail: String,
}

impl Finding {
    pub fn new(check: &'static str, at: Position, name: &str, detail: String) -> Self {
        Self {
            check,
            line: at.line + 1,
            character: at.character,
            name: name.to_owned(),
            detail,
        }
    }
}

#[derive(Serialize, Default)]
struct Counts {
    resolved: usize,
    probed_resolutions: usize,
    probed_completions: usize,
    literals: usize,
    variants: usize,
    read_notes: usize,
}

#[derive(Serialize)]
struct FileReport {
    path: String,
    /// `checked`, or why the file was left out (`compile`: the compiler rejected it).
    status: String,
    detail: Option<String>,
    findings: Vec<Finding>,
    dead: Vec<checks::Dead>,
    counts: Counts,
    millis: u128,
}

pub fn pos_of(text: &str, byte: usize) -> Position {
    let before = &text[..byte];

    Position {
        line: before.bytes().filter(|&b| b == b'\n').count() as u32,
        character: before
            .rsplit('\n')
            .next()
            .map_or(0, jaic::source::utf16_len),
    }
}

pub fn byte_of(text: &str, position: Position) -> Option<usize> {
    let mut start = 0;

    for _ in 0..position.line {
        start += text[start..].find('\n')? + 1;
    }

    let line = &text[start..];
    let line = &line[..line.find('\n').unwrap_or(line.len())];
    let mut units = 0;

    for (byte, ch) in line.char_indices() {
        if units == position.character {
            return Some(start + byte);
        }

        units += ch.len_utf16() as u32;
    }

    (units == position.character).then_some(start + line.len())
}

struct Args {
    stdlib: PathBuf,
    jaifmt: Option<PathBuf>,
    checks: String,
    probes: usize,
    /// `LINE:COL` (1-based line, as findings print): print what the server answers there.
    probe: Option<(u32, u32)>,
    files: Vec<PathBuf>,
}

fn parse_args() -> Result<Args, String> {
    let mut parsed = Args {
        stdlib: PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../stdlib"),
        jaifmt: None,
        checks: "abcde".into(),
        probes: 300,
        probe: None,
        files: Vec::new(),
    };
    let mut args = std::env::args().skip(1);

    while let Some(arg) = args.next() {
        let mut value = || args.next().ok_or_else(|| format!("{arg} needs a value"));

        match arg.as_str() {
            "--stdlib" => parsed.stdlib = PathBuf::from(value()?),
            "--jaifmt" => parsed.jaifmt = Some(PathBuf::from(value()?)),
            "--checks" => parsed.checks = value()?,
            "--probes" => parsed.probes = value()?.parse().map_err(|_| "--probes N")?,
            "--probe" => {
                let v = value()?;
                let (l, c) = v.split_once(':').ok_or("--probe LINE:COL")?;

                parsed.probe = Some((
                    l.parse().map_err(|_| "--probe LINE:COL")?,
                    c.parse().map_err(|_| "--probe LINE:COL")?,
                ));
            }
            "--list" => {
                let list = std::fs::read_to_string(value()?).map_err(|e| e.to_string())?;

                parsed
                    .files
                    .extend(list.lines().filter(|l| !l.is_empty()).map(PathBuf::from));
            }
            "--help" => {
                return Err("lsp_compare [--stdlib DIR] [--jaifmt PATH] [--checks abcde] [--probes N] [--probe LINE:COL] [--list FILE] FILE...".into());
            }
            _ if arg.starts_with('-') => return Err(format!("unknown option {arg}")),
            _ => parsed.files.push(PathBuf::from(arg)),
        }
    }

    parsed.stdlib = jaic::paths::canonicalize_or_absolute(&parsed.stdlib)
        .map_err(|e| format!("stdlib: {e}"))?;
    Ok(parsed)
}

/// The settings an editor opening `path` as a project's main file has: the nearest `jacket.toml`
/// above it, with `[project] entry` naming `path`, so `[lint]` excludes and overrides apply as in
/// the project. Without a `jacket.toml` the settings are only the entry, beside the file. `None`
/// when the nearest one already has a `[project]` table, which this cannot extend.
fn project_settings(path: &Path) -> Option<(PathBuf, String)> {
    let dir = path.parent()?;
    let base = dir
        .ancestors()
        .find(|d| d.join("jacket.toml").is_file())
        .unwrap_or(dir);
    let existing = std::fs::read_to_string(base.join("jacket.toml")).unwrap_or_default();

    if existing.lines().any(|l| l.trim() == "[project]") {
        return None;
    }

    let entry = serde_json::to_string(path.strip_prefix(base).ok()?.to_str()?).ok()?;
    let text = format!("{existing}\n[project]\nentry = [{entry}]\n");

    Some((base.join("jacket.toml"), text))
}

/// A session with `text` open as `path`, made the entry as an editor opening a project's main
/// file has it (see [`project_settings`]).
fn open(args: &Args, path: &Path, uri: &DocumentUri, text: &str) -> Option<Session> {
    let mut session = Session::new(
        Limits::default(),
        typing_files::native_environment(args.stdlib.clone()),
    );

    // A wall-clock limit on a check would make answers depend on how busy the machine is.
    session.set_check_time_limit(0.0);
    let (location, settings) = project_settings(path)?;
    let config = DocumentUri::from_path(&location).ok()?;

    session.open(config, 1, settings).ok()?;
    session.set_auto_import(false);
    session.open(uri.clone(), 1, text.to_owned()).ok()?;
    Some(session)
}

fn check_file(args: &Args, path: &Path) -> FileReport {
    let started = std::time::Instant::now();
    let mut report = FileReport {
        path: path.display().to_string(),
        status: "checked".into(),
        detail: None,
        findings: Vec::new(),
        dead: Vec::new(),
        counts: Counts::default(),
        millis: 0,
    };
    let skip = |mut report: FileReport, status: &str, detail: String| {
        report.status = status.into();
        report.detail = Some(detail);
        report.millis = started.elapsed().as_millis();
        report
    };
    let Ok(path) = jaic::paths::canonicalize_or_absolute(path) else {
        return skip(report, "missing", String::new());
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return skip(report, "unreadable", String::new());
    };
    let env = typing_files::native_environment(args.stdlib.clone());
    let compiled = match compiled::compile((env.options)(&path), &path, &text) {
        Ok(o) => o,
        Err(e) => return skip(report, "compile", e),
    };

    report.counts.resolved = compiled.refs.len();
    report.counts.literals = compiled.literals.len();
    report.counts.read_notes = compiled.notes.len();
    let Ok(uri) = DocumentUri::from_path(&path) else {
        return skip(report, "uri", String::new());
    };
    let Some(mut session) = open(args, &path, &uri, &text) else {
        return skip(report, "open", String::new());
    };

    if let Some((line, character)) = args.probe {
        let at = Position {
            line: line.saturating_sub(1),
            character,
        };
        let shown = format!(
            "hover: {:?}\ndefinition: {:?}\ncompletion: {:?}",
            session.hover(&uri, at),
            session.definition(&uri, at),
            session.completion(&uri, at).map(|l| l
                .items
                .into_iter()
                .map(|i| i.label)
                .collect::<Vec<_>>()),
        );

        return skip(report, "probe", shown);
    }

    let has = |c: char| args.checks.contains(c);

    if has('a') {
        checks::diagnostics(
            &session,
            &uri,
            &text,
            &mut report.findings,
            &mut report.dead,
        );
    }

    if has('b') {
        report.counts.probed_resolutions = checks::resolutions(
            &session,
            &uri,
            &text,
            &compiled,
            args.probes,
            &mut report.findings,
        );
    }

    if has('d') {
        report.counts.probed_completions = checks::completions(
            &session,
            &uri,
            &text,
            &compiled,
            args.probes / 3,
            &mut report.findings,
        );
    }

    if has('e') {
        checks::notes(&session, &uri, &text, &compiled, &mut report.findings);
    }

    if has('c') {
        let fresh = |t: &str| open(args, &path, &uri, t);
        let cx = metamorphic::Context {
            uri: &uri,
            text: &text,
            fresh: &fresh,
            probes: args.probes / 2,
        };
        let mut version = 1;
        let blank = metamorphic::with_blank_lines(&text);

        if metamorphic::compare(
            &cx,
            "c-blank",
            &blank,
            &mut session,
            &mut version,
            &mut report.findings,
            false,
        ) {
            report.counts.variants += 1;
        }

        if let Some(formatted) = args
            .jaifmt
            .as_deref()
            .and_then(|j| metamorphic::formatted(j, &text))
            && let Some(mut session) = open(args, &path, &uri, &text)
        {
            let mut version = 1;

            if metamorphic::compare(
                &cx,
                "c-format",
                &formatted,
                &mut session,
                &mut version,
                &mut report.findings,
                true,
            ) {
                report.counts.variants += 1;
            }
        }
    }

    report.millis = started.elapsed().as_millis();
    report
}

fn main() {
    let args = match parse_args() {
        Ok(a) => a,
        Err(e) => {
            eprintln!("{e}");
            std::process::exit(2);
        }
    };
    let mut failed = false;

    for path in &args.files {
        let report = check_file(&args, path);

        failed |= !report.findings.is_empty();
        println!("{}", serde_json::to_string(&report).expect("JSON report"));
    }

    std::process::exit(i32::from(failed));
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::{metamorphic::with_blank_lines, project_settings};

    /// An export line belongs to the declaration below it, with the docs above both: a blank line
    /// after it detaches them, which is not an edit that leaves hovers alone.
    #[test]
    fn no_blank_line_goes_between_an_export_line_and_its_declaration() {
        let text = "// Docs.\n#program_export \"f\"\nf :: () #c_call {}\n";

        assert_eq!(with_blank_lines(text), text);
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("lsp-compare-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir_all(dir.join("driven")).unwrap();
        dir
    }

    #[test]
    fn the_project_lint_settings_apply_to_the_checked_file() {
        let dir = scratch("settings");

        std::fs::write(
            dir.join("jacket.toml"),
            "[lint]\nexclude = [\"driven/**\"]\n",
        )
        .unwrap();
        let file = dir.join("driven/case.jai");
        let (location, text) = project_settings(&file).unwrap();

        assert_eq!(location, dir.join("jacket.toml"));
        assert!(text.contains("exclude = [\"driven/**\"]"), "{text}");
        assert!(text.contains("entry = [\"driven/case.jai\"]"), "{text}");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_file_without_a_project_file_is_its_own_entry() {
        let dir = scratch("alone");
        let (location, text) = project_settings(&dir.join("driven/case.jai")).unwrap();

        assert_eq!(location, dir.join("driven/jacket.toml"));
        assert_eq!(text, "\n[project]\nentry = [\"case.jai\"]\n");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_project_table_of_its_own_is_refused() {
        let dir = scratch("table");

        std::fs::write(
            dir.join("jacket.toml"),
            "[project]\nentry = [\"main.jai\"]\n",
        )
        .unwrap();
        assert!(project_settings(&dir.join("driven/case.jai")).is_none());
        std::fs::remove_dir_all(dir).unwrap();
    }
}
