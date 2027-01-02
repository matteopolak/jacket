//! The notes of a `// test:` comment at the top of a source file, and the target filters
//! (`only(.WINDOWS)`, `skip_on(.WASM)`) among them. Where a test file runs is decided here:
//! `jacket test` asks to pick what to run, `jailint` to pick what to compile a file as.

use std::fmt;
use std::path::{Path, PathBuf};

/// A note's name as names are compared: without case and `_`, so `@SkipOn`, `@Skip_On` and
/// `@skipOn` are one note.
///
/// ```
/// use jaic::test_notes::note_key;
/// assert_eq!(note_key("SkipOn"), note_key("skip_on"));
/// ```
pub fn note_key(name: &str) -> String {
    name.chars()
        .filter(|&c| c != '_')
        .map(|c| c.to_ascii_lowercase())
        .collect()
}

/// Whether `note`, a note's text, is a `@Test` or a `@Bench` (`Some(false)` and `Some(true)`),
/// with or without arguments.
///
/// ```
/// use jaic::test_notes::test_or_bench;
/// assert_eq!(test_or_bench("Test"), Some(false));
/// assert_eq!(test_or_bench("bench(1)"), Some(true));
/// assert_eq!(test_or_bench("Tested"), None);
/// ```
pub fn test_or_bench(note: &str) -> Option<bool> {
    let name = note.split('(').next().unwrap_or_default().trim();

    match note_key(name).as_str() {
        "test" => Some(false),
        "bench" => Some(true),
        _ => None,
    }
}

/// Whether `text`, a source file, holds `@Test` or `@Bench` anywhere: what to ask before parsing
/// it to look for tests.
pub fn mentions_test_notes(text: &str) -> bool {
    text.match_indices('@').any(|(at, _)| {
        let rest = &text[at + 1..];
        let end = rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(rest.len());

        test_or_bench(&rest[..end]).is_some()
    })
}

/// The folder below `tests/` whose `.jai` files must fail to compile, notes or not.
pub const COMPILE_FAIL_DIR: &str = "compile_fail";

/// Whether `path` is a `tests/compile_fail/*.jai` fixture, which `jacket test` expects to fail to
/// compile without a `compile_fail` note.
///
/// ```
/// use std::path::Path;
///
/// use jaic::test_notes::in_compile_fail_folder;
/// assert!(in_compile_fail_folder(Path::new(
///     "Csv/tests/compile_fail/bad.jai"
/// )));
/// assert!(!in_compile_fail_folder(Path::new("Csv/tests/bad.jai")));
/// ```
pub fn in_compile_fail_folder(path: &Path) -> bool {
    let folder = path.parent();

    folder.and_then(Path::file_name) == Some(COMPILE_FAIL_DIR.as_ref())
        && folder.and_then(Path::parent).and_then(Path::file_name) == Some("tests".as_ref())
}

/// The test root `file` is a test program of, when `jacket test` builds it as a program of its
/// own: a `.jai` file directly in `<root>/tests/` (a unit-test file, or a golden-output one), in
/// `<root>/tests/compile_fail/`, or anywhere below `tests/` that holds an expected-output block
/// (`has_expectations` says whether a file does). The other files below `tests/` are what those programs `#load`.
///
/// ```
/// use std::path::Path;
///
/// use jaic::test_notes::test_program_root;
/// let root = |p: &str| test_program_root(Path::new(p), |_| false);
/// assert_eq!(root("/p/tests/a.jai").as_deref(), Some(Path::new("/p")));
/// assert_eq!(
///     root("/p/tests/compile_fail/a.jai").as_deref(),
///     Some(Path::new("/p"))
/// );
/// assert_eq!(root("/p/tests/helpers/a.jai"), None);
/// assert_eq!(root("/p/src/a.jai"), None);
/// ```
pub fn test_program_root(file: &Path, has_expectations: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    if file.extension()? != "jai" {
        return None;
    }

    let folder = file.parent()?;
    let named = |dir: &Path, name: &str| dir.file_name() == Some(name.as_ref());

    if named(folder, "tests") {
        return Some(folder.parent()?.to_path_buf());
    }

    if in_compile_fail_folder(file) {
        return Some(folder.parent()?.parent()?.to_path_buf());
    }

    let tests = folder.ancestors().find(|dir| named(dir, "tests"))?;

    has_expectations(file).then(|| tests.parent().map(Path::to_path_buf))?
}

/// Whether the file holding `source` is a golden test, a program of its own, and so not part of
/// its folder's unit-test program: it ends with expected output (a block that does not read
/// counts, so the run reports it), or says in its header what the diagnostics contain
/// (`compile_fail("text")`), which needs none.
///
/// ```
/// use jaic::test_notes::is_golden;
/// assert!(is_golden("main :: () {}\n//= exit 0\n"));
/// assert!(is_golden("// test: compile_fail(\"x\")\n"));
/// assert!(!is_golden("t :: () {} @Test\n"));
/// ```
pub fn is_golden(source: &str) -> bool {
    crate::test_expectations::Expectations::is_present(source)
        || header_notes(source).iter().any(|n| {
            n.split_once('(')
                .is_some_and(|(name, _)| note_key(name) == "compilefail")
        })
}

/// Why the file holding `source` does not run on `target`, if it does not, going by the notes of
/// its `// test:` header. The files of a folder's unit tests that run on a target are one program
/// there.
///
/// ```
/// use jaic::test_notes::{RunMode, Target, file_skip_reason};
/// let windows = Target {
///     os: "windows".into(),
///     cpu: "x64".into(),
///     mode: RunMode::Native,
/// };
/// let source = "// test: only(.LINUX)\nt :: () {} @Test\n";
/// assert_eq!(
///     file_skip_reason(source, &windows).as_deref(),
///     Some("only on linux")
/// );
/// ```
pub fn file_skip_reason(source: &str, target: &Target) -> Option<String> {
    header_target_notes(source).0.skip_reason(target)
}

/// [`file_skip_reason`] for callers that have no run mode (linting): whether the file runs on
/// `os` and `cpu` in any of them.
pub fn file_runs_on(source: &str, os: &str, cpu: &str) -> bool {
    header_target_notes(source).0.runs_on(os, cpu)
}

/// How a test run treats the program: builds and runs it, interprets it, or only type-checks it
/// (`jacket test --check-only`). A checking run writes no output for the workspaces a
/// metaprogram creates, so a test whose `#run` code needs them says `skip_on(.CHECK)`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RunMode {
    #[default]
    Native,
    Interp,
    Check,
}

impl RunMode {
    /// Every mode, for callers that have none (linting).
    pub const ALL: [RunMode; 3] = [RunMode::Native, RunMode::Interp, RunMode::Check];

    /// The mode of a run: checking wins over `--interp`, so `skip_on(.CHECK)` applies to every
    /// `--check-only` run.
    pub fn of(check_only: bool, interp: bool) -> RunMode {
        match (check_only, interp) {
            (true, _) => RunMode::Check,
            (false, true) => RunMode::Interp,
            (false, false) => RunMode::Native,
        }
    }

    /// The name a note spells the mode with, in lower case (`.CHECK` is `"check"`).
    pub fn name(self) -> &'static str {
        match self {
            RunMode::Native => "native",
            RunMode::Interp => "interp",
            RunMode::Check => "check",
        }
    }
}

/// Where tests run: the target and how.
#[derive(Clone, Debug, PartialEq)]
pub struct Target {
    pub os: String,
    pub cpu: String,
    pub mode: RunMode,
}

/// Target OS names a test note may name.
pub const OS_NAMES: [&str; 6] = ["linux", "macos", "windows", "wasm", "android", "ios"];
/// Target CPU names a test note may name.
pub const CPU_NAMES: [&str; 2] = ["x64", "arm64"];
/// Run modes a test note may name.
pub const MODE_NAMES: [&str; 3] = ["interp", "native", "check"];

/// The arguments of one `only(...)` or `skip_on(...)` call: target names (an OS, a CPU or a
/// mode, as in `.WASM`, `.ARM64`, `.INTERP`), and `mode = .NATIVE`, `cpu = .ARM64` or
/// `host = .X64` (the CPU the compiler runs on, which runs `#run` code), which narrow the whole
/// call, and `reason = "text"`, which only explains it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TargetFilter {
    pub names: Vec<String>,
    pub mode: Option<String>,
    pub cpu: Option<String>,
    /// The CPU the compiler must run on: compile-time code that executes the host's own
    /// instructions (`#asm { cpuid ... }` in `#run`) needs it whatever the target is.
    pub host: Option<String>,
    /// Why the call is there (`reason = "needs threads"`), shown with the skip.
    pub reason: Option<String>,
}

impl TargetFilter {
    /// `.WASM, .WINDOWS, cpu = .ARM64` as a filter. `call` is `only` or `skip_on`.
    pub fn parse(call: &str, args: &str) -> Result<TargetFilter, String> {
        let mut filter = TargetFilter::default();

        for item in split_outside_quotes(args)
            .iter()
            .map(|i| i.trim())
            .filter(|i| !i.is_empty())
        {
            if let Some((key, value)) = item.split_once('=') {
                let key = key.trim();

                if key == "reason" {
                    let reason = text(Some(value));

                    if reason.is_empty() || filter.reason.replace(reason).is_some() {
                        return Err(format!("`@{call}` takes one non-empty `reason = \"text\"`"));
                    }

                    continue;
                }

                let value = value.trim().trim_start_matches('.').to_ascii_lowercase();
                let (slot, allowed) = match key {
                    "mode" => (&mut filter.mode, &MODE_NAMES[..]),
                    "cpu" => (&mut filter.cpu, &CPU_NAMES[..]),
                    "host" => (&mut filter.host, &CPU_NAMES[..]),
                    _ => {
                        return Err(format!(
                            "`@{call}` does not know the argument `{key}`; use `mode =`, `cpu =`, `host =` or `reason =`"
                        ));
                    }
                };

                if !allowed.contains(&value.as_str()) {
                    return Err(format!(
                        "`@{call}` does not know the {key} `{value}`; use {}",
                        dotted(allowed)
                    ));
                }

                if slot.replace(value).is_some() {
                    return Err(format!("`@{call}` gives `{key} =` twice"));
                }

                continue;
            }

            let name = item.trim_start_matches('.').to_ascii_lowercase();

            if ![&OS_NAMES[..], &CPU_NAMES[..], &MODE_NAMES[..]]
                .iter()
                .any(|names| names.contains(&name.as_str()))
            {
                return Err(format!(
                    "`@{call}` does not know the target `{name}`; use .LINUX, .MACOS, .WINDOWS, .WASM, .ANDROID, .IOS, .X64, .ARM64, .INTERP or .NATIVE, and `mode =` or `cpu =` to narrow them"
                ));
            }

            filter.names.push(name);
        }

        if filter.names.is_empty()
            && filter.mode.is_none()
            && filter.cpu.is_none()
            && filter.host.is_none()
        {
            return Err(format!("`@{call}` needs targets, as in `@{call}(.LINUX)`"));
        }

        Ok(filter)
    }

    /// `: ` and the reason when one was given, else an empty string.
    pub fn reason_suffix(&self) -> String {
        self.reason
            .as_ref()
            .map_or_else(String::new, |r| format!(": {r}"))
    }

    /// Whether `name` is the OS or CPU of `target`, or is `mode`.
    pub fn named(target: &Target, mode: &str, name: &str) -> bool {
        name == target.os || name == target.cpu || name == mode
    }

    /// `mode =`, `cpu =` and `host =`, which every target of the call must satisfy.
    fn narrowed(&self, target: &Target, mode: &str) -> bool {
        self.mode.as_deref().is_none_or(|m| m == mode)
            && self.cpu.as_deref().is_none_or(|c| c == target.cpu)
            && self.host.as_deref().is_none_or(|h| h == host_cpu())
    }

    /// Whether `target` is one the call names: any of the names (any OS if there are none), and
    /// the mode and CPU.
    pub fn matches(&self, target: &Target, mode: &str) -> bool {
        (self.names.is_empty() || self.names.iter().any(|n| Self::named(target, mode, n)))
            && self.narrowed(target, mode)
    }

    /// Whether `target` passes an `only` call: each kind of name given (OS, CPU, mode) must
    /// match one of that kind, so `only(.LINUX, .X64)` is Linux on x64.
    pub fn allows(&self, target: &Target, mode: &str) -> bool {
        [&OS_NAMES[..], &CPU_NAMES[..], &MODE_NAMES[..]]
            .iter()
            .all(|kind| {
                let mut named = self
                    .names
                    .iter()
                    .filter(|n| kind.contains(&n.as_str()))
                    .peekable();
                named.peek().is_none() || named.any(|n| Self::named(target, mode, n))
            })
            && self.narrowed(target, mode)
    }
}

/// What a file's notes say about where it runs: `only(...)`, `skip_on(...)`, `interp_only` and
/// `native_only`. `jacket test` decides per test with it, `jailint` per file.
///
/// A checking run (`--check-only`) counts as native for `interp_only` and `native_only`, as it
/// always did: it checks the program the way a build would see it, so an `interp_only` test is
/// skipped and a `native_only` one is type-checked. `skip_on(.CHECK)` skips a test in a checking
/// run alone.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TargetNotes {
    /// One filter per `only(...)` call; a target must pass every one.
    pub only: Vec<TargetFilter>,
    /// One filter per `skip_on(...)` call; a target matching any is skipped.
    pub skip_on: Vec<TargetFilter>,
    pub interp_only: bool,
    pub native_only: bool,
}

impl TargetNotes {
    /// Takes in one note (`only(.LINUX)`, `native_only`). `Ok(false)` if it is not a note about
    /// targets; `Err` if it is one and does not parse (the note is then ignored).
    ///
    /// ```
    /// # use jaic::test_notes::TargetNotes;
    /// let mut notes = TargetNotes::default();
    /// assert_eq!(notes.apply("skip_on(.WASM)"), Ok(true));
    /// assert_eq!(notes.apply("timeout(5)"), Ok(false));
    /// assert!(notes.apply("only(.NOWHERE)").is_err());
    /// ```
    pub fn apply(&mut self, note: &str) -> Result<bool, String> {
        let (call, args) = match note.split_once('(') {
            Some((call, rest)) => match rest.strip_suffix(')') {
                Some(args) => (call, args),
                None if matches!(note_key(call).as_str(), "only" | "skipon") => {
                    return Err(format!("`@{note}` has no closing `)`"));
                }
                None => (call, rest),
            },
            None => (note, ""),
        };

        match note_key(call).as_str() {
            "only" => self.only.push(TargetFilter::parse(call, args)?),
            "skipon" => self.skip_on.push(TargetFilter::parse(call, args)?),
            "interponly" => self.interp_only = true,
            "nativeonly" => self.native_only = true,
            _ => return Ok(false),
        }

        Ok(true)
    }

    /// Whether any note restricts where the file runs.
    pub fn restricts(&self) -> bool {
        !self.only.is_empty() || !self.skip_on.is_empty() || self.interp_only || self.native_only
    }

    /// Why a file with these notes does not run on `target`, if it does not.
    pub fn skip_reason(&self, target: &Target) -> Option<String> {
        if self.interp_only && target.mode != RunMode::Interp {
            return Some("interp only".into());
        }

        if self.native_only && target.mode == RunMode::Interp {
            return Some("native only".into());
        }

        let mode = target.mode.name();

        if let Some(filter) = self.only.iter().find(|f| !f.allows(target, mode)) {
            return Some(format!("only on {filter}{}", filter.reason_suffix()));
        }

        if let Some(filter) = self.skip_on.iter().find(|f| f.matches(target, mode)) {
            // Name the targets that matched, not every one the call lists.
            let matched = TargetFilter {
                names: filter
                    .names
                    .iter()
                    .filter(|n| TargetFilter::named(target, mode, n))
                    .cloned()
                    .collect(),
                ..filter.clone()
            };
            return Some(format!("skipped on {matched}{}", filter.reason_suffix()));
        }

        None
    }

    /// Whether a file with these notes runs on `os` and `cpu` in either run mode, for callers
    /// that have no run mode (linting).
    pub fn runs_on(&self, os: &str, cpu: &str) -> bool {
        RunMode::ALL.into_iter().any(|mode| {
            let target = Target {
                os: os.into(),
                cpu: cpu.into(),
                mode,
            };
            self.skip_reason(&target).is_none()
        })
    }
}

/// The target notes in the header of `source`, and a problem for each that does not parse.
pub fn header_target_notes(source: &str) -> (TargetNotes, Vec<String>) {
    let mut notes = TargetNotes::default();
    let problems = header_notes(source)
        .iter()
        .filter_map(|note| notes.apply(note).err())
        .collect();

    (notes, problems)
}

impl fmt::Display for TargetFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut parts = self.names.clone();

        parts.extend(self.mode.iter().map(|m| format!("mode = {m}")));
        parts.extend(self.cpu.iter().map(|c| format!("cpu = {c}")));
        parts.extend(self.host.iter().map(|h| format!("host = {h}")));
        f.write_str(&parts.join(", "))
    }
}

/// `a, "b, c", d` as `["a", " \"b, c\"", " d"]`: commas inside quotes do not split.
fn split_outside_quotes(args: &str) -> Vec<String> {
    let mut items = vec![String::new()];
    let mut quoted = false;
    let mut chars = args.chars();

    while let Some(c) = chars.next() {
        match c {
            '\\' if quoted => {
                items.last_mut().unwrap().push(c);
                items.last_mut().unwrap().extend(chars.next());

                continue;
            }
            '"' => quoted = !quoted,
            ',' if !quoted => {
                items.push(String::new());
                continue;
            }
            _ => {}
        }

        items.last_mut().unwrap().push(c);
    }

    items
}

/// The CPU this process runs on, as notes spell it (`x64`, `arm64`).
fn host_cpu() -> &'static str {
    crate::target::cpu_name(crate::sema::Options::host().cpu)
}

fn dotted(names: &[&str]) -> String {
    let named: Vec<String> = names.iter().map(|n| n.to_ascii_uppercase()).collect();
    format!(".{}", named.join(" or ."))
}

/// A note's argument as written (case kept), without the quotes around it. Inside quotes, `\"` is a
/// quote and `\\` a backslash; an unquoted argument is taken as it is.
///
/// ```
/// use jaic::test_notes::text;
/// assert_eq!(
///     text(Some(r#""swizzle \"xz\" is past""#)),
///     r#"swizzle "xz" is past"#
/// );
/// assert_eq!(text(Some(r#"holds("Q")"#)), r#"holds("Q")"#);
/// ```
pub fn text(args: Option<&str>) -> String {
    let args = args.unwrap_or("").trim();

    let Some(inner) = args
        .strip_prefix('"')
        .and_then(|a| a.strip_suffix('"'))
        .filter(|inner| !ends_in_escaped_quote(inner))
    else {
        return args.to_string();
    };

    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars().peekable();

    while let Some(c) = chars.next() {
        if c == '\\' && matches!(chars.peek(), Some('"' | '\\')) {
            out.extend(chars.next());
        } else {
            out.push(c);
        }
    }

    out
}

/// Whether `inner` ends in an odd run of backslashes, so the quote after it was escaped and did
/// not close the text.
fn ends_in_escaped_quote(inner: &str) -> bool {
    inner.chars().rev().take_while(|&c| c == '\\').count() % 2 == 1
}

/// The notes of the `// test:` comments at the top of `source`, before its first line of code.
pub fn header_notes(source: &str) -> Vec<String> {
    let mut notes = Vec::new();

    for line in source.lines() {
        let line = line.trim();

        if line.is_empty() {
            continue;
        }

        let Some(comment) = line.strip_prefix("//") else {
            break;
        };

        if let Some(items) = comment.trim().strip_prefix("test:") {
            notes.extend(split_notes(items));
        }
    }

    notes
}

/// `timeout(10) only(.LINUX, .MACOS)` as `["timeout(10)", "only(.LINUX,.MACOS)"]`: spaces
/// inside parentheses do not split.
fn split_notes(items: &str) -> Vec<String> {
    let mut notes = Vec::new();
    let mut current = String::new();
    let mut depth = 0usize;
    let mut quoted = false;
    let mut escaped = false;

    for c in items.chars() {
        if std::mem::take(&mut escaped) {
            current.push(c);
            continue;
        }

        match c {
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '(' if !quoted => depth += 1,
            ')' if !quoted => depth = depth.saturating_sub(1),
            _ => {}
        }

        if c.is_whitespace() && depth == 0 && !quoted {
            if !current.is_empty() {
                notes.push(std::mem::take(&mut current));
            }

            continue;
        }

        current.push(c);
    }

    if !current.is_empty() {
        notes.push(current);
    }

    notes
        .into_iter()
        .map(|n| n.trim_start_matches('@').to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn on(mode: RunMode) -> Target {
        Target {
            os: "linux".into(),
            cpu: "x64".into(),
            mode,
        }
    }

    fn notes(list: &[&str]) -> TargetNotes {
        let mut notes = TargetNotes::default();

        for note in list {
            assert_eq!(notes.apply(note), Ok(true), "{note}");
        }

        notes
    }

    #[test]
    fn skip_on_check_skips_only_a_checking_run() {
        for note in [
            "skip_on(.CHECK)",
            "skip_on(mode = .CHECK, reason = \"its #run runs the program it builds\")",
        ] {
            let notes = notes(&[note]);

            assert!(notes.skip_reason(&on(RunMode::Check)).is_some(), "{note}");
            assert_eq!(notes.skip_reason(&on(RunMode::Native)), None, "{note}");
            assert_eq!(notes.skip_reason(&on(RunMode::Interp)), None, "{note}");
        }
    }

    #[test]
    fn only_native_leaves_a_checking_run_out() {
        let notes = notes(&["only(.NATIVE)"]);

        assert_eq!(notes.skip_reason(&on(RunMode::Native)), None);
        assert!(notes.skip_reason(&on(RunMode::Check)).is_some());
    }

    #[test]
    fn a_checking_run_counts_as_native_for_interp_only_and_native_only() {
        assert!(
            notes(&["interp_only"])
                .skip_reason(&on(RunMode::Check))
                .is_some()
        );
        assert_eq!(
            notes(&["native_only"]).skip_reason(&on(RunMode::Check)),
            None
        );
    }

    #[test]
    fn linting_runs_a_file_unless_every_mode_is_skipped() {
        assert!(notes(&["skip_on(.CHECK)"]).runs_on("linux", "x64"));
        assert!(!notes(&["skip_on(.CHECK, .NATIVE, .INTERP)"]).runs_on("linux", "x64"));
    }

    #[test]
    fn host_narrows_to_the_cpu_the_compiler_runs_on() {
        let here = host_cpu();
        let other = CPU_NAMES.into_iter().find(|&cpu| cpu != here).unwrap();
        let on_other = notes(&[&format!("only(.X64, host = .{other})")]);

        // A compiler on a CPU the notes cannot name (x86) matches none of the names.
        if CPU_NAMES.contains(&here) {
            let on_here = notes(&[&format!("only(.X64, host = .{here})")]);

            for mode in RunMode::ALL {
                assert_eq!(on_here.skip_reason(&on(mode)), None);
            }
        } else {
            assert!(
                TargetNotes::default()
                    .apply(&format!("only(host = .{here})"))
                    .is_err()
            );
        }

        for mode in RunMode::ALL {
            assert_eq!(
                on_other.skip_reason(&on(mode)).as_deref(),
                Some(format!("only on x64, host = {other}").as_str())
            );
        }

        assert!(TargetNotes::default().apply("only(host = .WASM)").is_err());
    }
}
