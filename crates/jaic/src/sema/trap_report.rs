//! Turning an interpreter `Trap` into a diagnostic: which check failed, the line of the
//! program's own code that led there, and the call stack, with standard-library frames kept
//! out of the way. See `crates/jaic-syntax/src/diagnostics.rs`.
use std::sync::Arc;

use super::Compiler;
use crate::diagnostics::Code;
use crate::diagnostics::Diagnostic;
use crate::ide::Recorder;
use crate::interp::{Trap, TrapFrame, TrapKind};
use crate::ir;
use crate::sema::SourceState;
use crate::source::{FileId, Span};

/// Call stack lines shown before the rest are summarized.
const MAX_STACK_LINES: usize = 12;

/// Frames a budget failure names: enough to see the loop and who called it.
const MAX_BUDGET_FRAMES: usize = 3;

/// Compile-time code that did not run because the check it belongs to ran out of time. Its
/// result is unknown, not wrong, so editors hide it; the check says once that it stopped.
pub(crate) fn stopped(site: Span) -> Diagnostic {
    Diagnostic::new(Code::Unknown, site, "checking stopped")
}

impl Compiler {
    /// An unknown result is like refused code: what it would have declared is unknown, not
    /// missing, so the editor records the span.
    pub(crate) fn note_unknown(&mut self, d: &Diagnostic, span: Span) {
        if matches!(d.code, Code::Unavailable | Code::Unknown) {
            self.ed.refuse_unavailable(span);
        }
    }

    /// The messages the compile-time run at `site` reported without stopping (`compiler_report`
    /// with `ERROR_CONTINUABLE`, `WARNING` or `INFO`), from the `from`th on (see
    /// `Workspaces::reported_count`), taken out of the registry. In an editor they become
    /// diagnostics: at the place the code named when that is in a file of the program, else on
    /// the directive that started the run.
    pub(crate) fn note_reported(&mut self, site: Span, from: usize) {
        let Some(workspaces) = self.ct.interp.workspaces() else {
            return;
        };
        let reported = crate::build::Workspaces::take_reported(&workspaces, from);

        if !self.ed.is_live() {
            return;
        }

        let head = self.src.directive_head(site);

        for report in reported {
            let named = report.place.as_ref().and_then(|(path, line, column)| {
                let file = self.src.file_by_path(path)?;

                Some(self.src.reported_span((file.0, *line, (*column).max(1))))
            });
            let (code, kind) = match report.severity {
                crate::build::ReportSeverity::Error => (Code::MetaprogramReport, "an error"),
                crate::build::ReportSeverity::Warning => (Code::MetaprogramWarning, "a warning"),
                crate::build::ReportSeverity::Info => (Code::MetaprogramNote, "a note"),
            };
            let diagnostic = match named {
                Some(span) => Diagnostic::new(code, span, report.message),
                None => Diagnostic::new(
                    code,
                    head,
                    format!("compile-time code reported {kind}: {}", report.message),
                ),
            };

            self.diag.warnings.push(diagnostic);
        }
    }

    /// The diagnostic for `trap`. `prefix` says what was running ("runtime error" or "error
    /// during compile-time execution"); `site` is the directive that started compile-time code.
    ///
    /// The primary location is the innermost frame in the program's own code: when a check
    /// fails inside the standard library, the user's call into it is what needs fixing.
    pub(crate) fn trap_diagnostic(
        &self,
        trap: &Trap,
        prefix: &str,
        site: Option<Span>,
    ) -> Diagnostic {
        let assertion = trap.assertion.is_some();
        // A failed `assert`: the frames inside the assertion machinery (`assert_helper`, the
        // context's handler, Runtime_Support's report) are left out, down to the frame running
        // the line the assertion names.
        let asserting = trap.assertion.as_deref().and_then(|(path, line, _)| {
            let file = self.src.file_by_path(path)?;

            trap.frames
                .iter()
                .position(|f| f.loc.is_some_and(|(id, l, _)| id == file.0 && l == *line))
        });
        let frames: Vec<&TrapFrame> = trap.frames.iter().skip(asserting.unwrap_or(0)).collect();
        let is_library = |loc: Option<(u32, u32, u32)>| {
            loc.is_some_and(|(file, ..)| self.is_library_file(FileId(file)))
        };
        // The asserted condition: the first argument of the `assert(...)` call.
        let condition = trap
            .assertion
            .as_deref()
            .and_then(|(path, line, col)| self.assert_condition(path, *line, *col));
        let bare_assertion = trap.kind == Some(TrapKind::BareAssertion);
        let message = if bare_assertion && let Some(condition) = &condition {
            format!("assertion failed: `{condition}` is false")
        } else if matches!(
            trap.kind,
            Some(TrapKind::Check {
                reason: Some(ir::CheckReason::MissingReturn),
                ..
            })
        ) && let Some(frame) = frames.first()
            && !is_internal_name(&frame.name)
        {
            format!(
                "{} reached the end of its body without returning a value",
                display_name(frame)
            )
        } else {
            trap.message.clone()
        };
        // Innermost user frame with a location; else the innermost located frame.
        let primary = frames
            .iter()
            .position(|f| f.loc.is_some() && !is_library(f.loc))
            .or_else(|| frames.iter().position(|f| f.loc.is_some()));
        let primary_loc = primary.and_then(|i| frames[i].loc).or(trap.loc);
        let site = site.map(|site| self.src.directive_head(site));
        let span = primary_loc
            .map(|loc| self.src.statement_span(loc))
            .or(site)
            .unwrap_or(Span::NONE);

        if trap.kind == Some(TrapKind::Stopped) {
            return stopped(site.unwrap_or(span));
        }

        if trap.kind == Some(TrapKind::BudgetExhausted) {
            return self.budget_diagnostic(trap, &frames, prefix, site.unwrap_or(span));
        }

        // Not a failure: the code called `exit`, which ends the build where a sandbox cannot end
        // the process. What the code would have gone on to do is not known, as for a result
        // that is not known yet. Reported at the call.
        if let Some(TrapKind::Exit(status)) = trap.kind {
            self.ed.exited.set(true);

            return Diagnostic::new(
                Code::Unknown,
                span,
                format!("compile-time code called `exit({status})`, which ends the build here"),
            );
        }

        // Not a failure: the code could not know its result here (a pending or unavailable
        // service). Reported where the compile-time code started.
        if trap.kind == Some(TrapKind::Unknown) {
            let mut d = Diagnostic::new(Code::Unknown, site.unwrap_or(span), message);

            if let Some(site) = site
                && site != span
            {
                d = d.with_note(span, "the result became unknown here");
            }

            return d;
        }

        // A metaprogram's own report: its message, at the place it named when it named one;
        // the line that reported it becomes a note.
        if let Some((path, line, col)) = trap.reported.as_deref() {
            let named = (!path.is_empty())
                .then(|| self.src.file_by_path(path))
                .flatten()
                .map(|file| self.src.reported_span((file.0, *line, (*col).max(1))));
            // The line of the program's own code that made the report (not the stdlib's).
            let reporter = frames
                .iter()
                .find(|f| f.loc.is_some() && !is_library(f.loc))
                .and_then(|f| f.loc)
                .map(|loc| self.src.statement_span(loc))
                .or(site)
                .unwrap_or(span);
            let same = |a: Span, b: Span| {
                self.src.same_file(a.file, b.file) && (a.start, a.end) == (b.start, b.end)
            };
            // A report at no place, or at the call that made it (what `compiler_report`
            // names when it is given none), is the compile-time run's: an error on the
            // directive that started the run, with the call as a note.
            let by_run = site.is_some()
                && match named {
                    None => path.is_empty(),
                    Some(named) => same(named, reporter),
                };
            let primary = match (named, site) {
                (_, Some(site)) if by_run => site,
                (Some(named), _) => named,
                (None, _) => reporter,
            };
            let message = if by_run {
                format!("compile-time code reported an error: {message}")
            } else {
                message
            };
            let mut d = Diagnostic::new(Code::MetaprogramReport, primary, message);

            if (named.is_some() || by_run)
                && !same(reporter, primary)
                && site.is_none_or(|site| by_run || !same(reporter, site))
            {
                d = d.with_note(reporter, "reported by the metaprogram here");
            } else if named.is_none() && !path.is_empty() {
                d = d.with_note(Span::NONE, format!("reported for {path}:{line}:{col}"));
            }

            // (Not when the report is already inside the directive's own line.)
            if let Some(site) = site
                && !by_run
                && !(self.src.same_file(site.file, primary.file)
                    && site.start <= primary.start
                    && primary.end <= site.end)
            {
                d = d.with_note(
                    self.src.directive_word(site),
                    "while running compile-time code started here",
                );
            }

            return d;
        }

        let code = if trap.kind == Some(TrapKind::Closed) {
            Code::CompileClosed
        } else {
            Code::RuntimeTrap
        };
        let mut d = Diagnostic::new(code, span, format!("{prefix}: {message}"));

        if let Some(condition) = condition.filter(|_| !bare_assertion) {
            d = d.with_label(format!("`{condition}` is false"));
        }

        // The failure was inside library code the user's line called: name the procedure the
        // user called and where inside it things went wrong.
        if let Some(i) = primary.filter(|&i| i > 0) {
            let innermost = frames[0];
            let called = frames[..i]
                .iter()
                .rev()
                .find(|f| !is_internal_name(&f.name))
                .copied()
                .unwrap_or(innermost);
            let within = if std::ptr::eq(called, innermost) || is_internal_name(&innermost.name) {
                String::new()
            } else {
                format!(" in {}", display_name(innermost))
            };

            d = d.with_note(
                Span::NONE,
                format!(
                    "{} inside {}{}{within}",
                    if assertion {
                        "an assertion failed"
                    } else {
                        "this call failed"
                    },
                    display_name(called),
                    self.src.loc_suffix(innermost.loc),
                ),
            );
        }

        if let Some(site) = site
            && site != span
        {
            d = d.with_note(
                self.src.directive_word(site),
                "while running compile-time code started here",
            );
        }

        // The runtime's own entry procedures and other compiler-made code are left out.
        let visible: Vec<&TrapFrame> = frames
            .iter()
            .copied()
            .filter(|f| !is_internal_name(&f.name))
            .collect();

        if visible.len() > 1 {
            d = d.with_note(Span::NONE, self.call_stack(&visible, trap.omitted_frames));
        }

        if let Some(hint) = trap.kind.and_then(cast_shift_hint) {
            d = d.with_help(hint);
        }

        if let Some(help) = trap.kind.and_then(help_for) {
            d = d.with_help(help);
        }

        if trap.kind == Some(TrapKind::Unavailable) {
            d = d.with_code(Code::Unavailable);
        }

        d
    }

    /// A run that used up its block budget: reported at the directive that started it, with
    /// where the code was when it stopped, since a loop that never ends is the usual cause.
    fn budget_diagnostic(
        &self,
        trap: &Trap,
        frames: &[&TrapFrame],
        prefix: &str,
        site: Span,
    ) -> Diagnostic {
        let mut d = Diagnostic::new(
            Code::ExecutionBudgetExhausted,
            site,
            format!("{prefix}: {}", trap.message),
        );
        let running: Vec<&TrapFrame> = frames
            .iter()
            .copied()
            .filter(|f| !is_internal_name(&f.name))
            .collect();

        for (i, frame) in running.iter().take(MAX_BUDGET_FRAMES).enumerate() {
            let place = self.src.loc_suffix(frame.loc);

            d = d.with_note(
                Span::NONE,
                if i == 0 {
                    format!("still running {}{place}", display_name(frame))
                } else {
                    format!("called from {}{place}", display_name(frame))
                },
            );
        }

        if running.is_empty()
            && let Some(loc) = trap.loc
        {
            d = d.with_note(
                Span::NONE,
                format!("still running{}", self.src.loc_suffix(Some(loc))),
            );
        }

        if self.ct.interp.eval_steps.is_some() {
            d = d.with_help(match self.options.eval_step_flag() {
                Some(flag) => format!(
                    "a loop that never ends is the usual cause; if the work is expected, raise \
                     the compile-time evaluation budget with `{flag} <steps>` (`0` for no limit)"
                ),
                None => {
                    "a loop that never ends is the usual cause; if the work is expected, raise \
                         the compile-time evaluation budget"
                        .to_string()
                }
            });
        }

        d
    }

    /// `call stack (innermost first):` with one line per frame; runs of one procedure calling
    /// itself from the same line are folded.
    fn call_stack(&self, frames: &[&TrapFrame], mut omitted: usize) -> String {
        let mut text = String::from("call stack (innermost first):");
        let mut i = 0;
        let mut shown = 0;

        while i < frames.len() {
            if shown == MAX_STACK_LINES {
                omitted += frames.len() - i;
                break;
            }

            let frame = frames[i];
            let repeats = frames[i + 1..]
                .iter()
                .take_while(|f| f.name == frame.name && f.loc == frame.loc)
                .count();

            text += &format!(
                "\n    {}{}",
                display_name(frame),
                self.src.loc_suffix(frame.loc)
            );

            if repeats > 0 {
                text += &format!(
                    "\n    ... the same call {repeats} more time{}",
                    if repeats == 1 {
                        ""
                    } else {
                        "s"
                    }
                );
            }

            shown += 1;
            i += repeats + 1;
        }

        if omitted > 0 {
            text += &format!("\n    ... {omitted} more frames");
        }

        text
    }

    /// The condition of the `assert(...)` call at `path:line:col` (its `#caller_location`), as
    /// written, when it fits on one line.
    fn assert_condition(&self, path: &str, line: u32, col: u32) -> Option<String> {
        let file = self.src.file_by_path(path)?;
        let span = *self.pr.first_arguments.get(&(file.0, line, col))?;
        let text = self.src.sources.snippet(span).trim();

        (!text.is_empty() && !text.contains('\n')).then(|| text.to_string())
    }

    /// Whether `file` belongs to the module of the default allocator.
    pub(crate) fn is_default_allocator_file(&self, file: FileId) -> bool {
        self.is_library_file(file)
            && self.src.sources.try_get(file).is_some_and(|source| {
                source
                    .path
                    .to_path()
                    .components()
                    .any(|c| c.as_os_str() == crate::lang_items::modules::DEFAULT_ALLOCATOR)
            })
    }

    /// Whether `file` belongs to the standard library, including bootstrap support,
    /// canonical through the compiler's file system (the browser's is virtual).
    pub(crate) fn is_library_file(&self, file: FileId) -> bool {
        if self.src.sources.try_get(file).is_none() {
            return true;
        }

        if let Some(&known) = self.src.library_files.borrow().get(&file.0) {
            return known;
        }

        let known = self.options.stdlib_root().is_some_and(|stdlib| {
            let path = self.src.canon(&self.src.sources.get(file).path.to_path());
            path.starts_with(self.src.canon(stdlib))
        });

        self.src.library_files.borrow_mut().insert(file.0, known);
        known
    }
}

/// Compiler-made procedures (`__jaic_*`, `__init_*`...) have no name the user wrote.
fn is_internal_name(name: &str) -> bool {
    name.is_empty() || name.starts_with("__")
}

fn display_name(frame: &TrapFrame) -> String {
    match frame.origin {
        ir::FuncOrigin::Run => return "the `#run` code".to_string(),
        ir::FuncOrigin::ConstInit => return "a constant's compile-time initializer".to_string(),
        ir::FuncOrigin::Procedure | ir::FuncOrigin::Modify => {}
    }

    // A polymorphic instance is `name#N`; the user knows it as `name`.
    let name = match frame.name.rsplit_once('#') {
        Some((base, n)) if !base.is_empty() && n.bytes().all(|b| b.is_ascii_digit()) => base,
        _ => &frame.name,
    };

    if name.is_empty() {
        "an anonymous procedure".to_string()
    } else if let Some(ty) = name.strip_prefix("__init_") {
        format!("the initializer of `{ty}`")
    } else if name.starts_with("__") {
        "compiler-generated code".to_string()
    } else {
        format!("`{name}`")
    }
}

/// The reason a cast check on a shift can fail: the cast covers the whole shift, so the operand
/// was shifted in its own type before it was converted.
fn cast_shift_hint(kind: TrapKind) -> Option<String> {
    let TrapKind::Check {
        reason: Some(ir::CheckReason::CastOverflow),
        b,
        ..
    } = kind
    else {
        return None;
    };

    if b & ir::CAST_OF_SHIFT == 0 {
        return None;
    }

    let target = ir::cast_check_target(b);

    Some(format!(
        "a cast covers the whole shift: `cast({target}) a << n` shifts first and then converts; write `(cast({target}) a) << n` to widen the operand before shifting"
    ))
}

/// A `help:` line for failures whose fix is clear.
fn help_for(kind: TrapKind) -> Option<String> {
    let fixed = match kind {
        TrapKind::Check {
            reason,
            b,
            ..
        } => match reason? {
            ir::CheckReason::Bounds => {
                "valid indices are 0 up to the array's count minus one; check the index or the array's length first"
            }
            ir::CheckReason::MissingReturn => {
                "every path through a procedure with results must end in `return`"
            }
            ir::CheckReason::CastOverflow => return cast_help(b),
            ir::CheckReason::SwitchUnmatched => {
                "the value is not one of the enum's members (was it cast from an integer, or left uninitialized?); add a `case;` to handle other values"
            }
            ir::CheckReason::DivideByZero => "check the divisor against zero first",
            ir::CheckReason::NullPointer | ir::CheckReason::AtomicAlignment => return None,
        },
        TrapKind::NullPointer => {
            "check the pointer against null before using it, or make sure it is set"
        }
        TrapKind::MemoryFault => {
            "the pointer was made up or outlived its memory; check where it comes from (a `cast` from an integer, a freed allocation, an out-of-range index)"
        }
        TrapKind::StackOverflow => "check that the recursion has a base case it reaches",
        TrapKind::DeadStack => {
            "a local's address outlived its procedure; return the value itself, or keep it in memory that lasts (a global, or one from `New` or `alloc`)"
        }
        TrapKind::UseAfterFree => {
            "the block was freed before this access; free it after its last use, and not twice"
        }
        TrapKind::HeapOverflow => {
            "the access ran past the end of a block; check the index or length against the size that was allocated"
        }
        TrapKind::BareAssertion
        | TrapKind::Unavailable
        | TrapKind::Unknown
        | TrapKind::Closed
        | TrapKind::BudgetExhausted
        | TrapKind::Stopped
        | TrapKind::Suspended
        | TrapKind::CompileDependency(_)
        | TrapKind::Specialize
        | TrapKind::TypeTable
        | TrapKind::CodeExport
        | TrapKind::Exit(_)
        | TrapKind::Unwound
        | TrapKind::ThreadExit(_) => return None,
    };
    Some(fixed.to_string())
}

/// Help for "cast of V to `T` overflows" (`code` as in `ir::cast_check_target`): the range `T`
/// holds and the casts that do not check.
fn cast_help(code: u64) -> Option<String> {
    let target = ir::cast_check_target(code);
    let bits = (code & 0xff) * 8;
    let range = match (code & 0x100 != 0, bits) {
        (false, 1..=64) => format!("0 to {}", u64::MAX >> (64 - bits)),
        (true, 1..=64) => format!("{} to {}", i64::MIN >> (64 - bits), i64::MAX >> (64 - bits)),
        _ => return None,
    };

    Some(format!(
        "`{target}` holds {range}; write `cast,trunc({target})` (or `xx,trunc`) to keep the low bits, or `cast,no_check({target})` to skip the check"
    ))
}

impl SourceState {
    /// ` at path:line` for a frame location, or nothing.
    fn loc_suffix(&self, loc: Option<(u32, u32, u32)>) -> String {
        match loc {
            Some((file, line, _)) => match self.sources.try_get(FileId(file)) {
                Some(source) => {
                    format!(" at {}:{line}", crate::display_path(&source.path.to_path()))
                }
                None => String::new(),
            },
            None => String::new(),
        }
    }

    /// Loads the file a metaprogram's report names when this compile never loaded it, so the
    /// report can point there: a build file reports on the files of a workspace it created, and
    /// that workspace's own compiler loaded them.
    pub(crate) fn load_reported_file(&mut self, trap: &Trap) {
        let Some((path, ..)) = trap.reported.as_deref() else {
            return;
        };

        if path.is_empty() || self.file_by_path(path).is_some() {
            return;
        }

        let Some(text) = self
            .fs
            .read(std::path::Path::new(path))
            .and_then(|bytes| String::from_utf8(bytes).ok())
        else {
            return;
        };
        let file = self
            .sources
            .add(std::path::PathBuf::from(path), text.into());

        self.reported_files.borrow_mut().insert(path.clone(), file);
    }

    /// Whether `a` and `b` are one file. The host twin shares the source table with the target
    /// compiler and loads its own copy of each file, so two ids can name the same text: its
    /// code's locations name its copy, a report's path and the directive the target's.
    fn same_file(&self, a: FileId, b: FileId) -> bool {
        a == b
            || self
                .sources
                .try_get(a)
                .zip(self.sources.try_get(b))
                .is_some_and(|(a, b)| a.path == b.path)
    }

    /// The loaded file at `path`, compared as given and as an absolute path.
    fn file_by_path(&self, path: &str) -> Option<FileId> {
        if let Some(&known) = self.reported_files.borrow().get(path) {
            return Some(known);
        }

        let wanted = std::path::absolute(path).ok();
        let found = (0..self.sources.len() as u32).map(FileId).find(|&id| {
            let have = &self.sources.get(id).path;
            have.to_string() == path || wanted.as_deref().is_some_and(|w| have.to_path() == w)
        })?;

        self.reported_files
            .borrow_mut()
            .insert(path.to_string(), found);
        Some(found)
    }

    /// Where a metaprogram's report at `loc` points. Inside a string literal (a byte of SQL, say)
    /// that is the word there; anywhere else the statement, as `statement_span` has it.
    fn reported_span(&self, loc: (u32, u32, u32)) -> Span {
        let statement = self.statement_span(loc);
        let Some(source) = self.sources.try_get(FileId(loc.0)) else {
            return statement;
        };
        let at = statement.start as usize;
        let cached = self
            .string_ranges
            .borrow()
            .get(&loc.0)
            .filter(|c| std::sync::Arc::ptr_eq(&c.text, &source.text))
            .map(|c| c.ranges.clone());
        let ranges = cached.unwrap_or_else(|| {
            let (tokens, _) = crate::lexer::lex_ide(FileId(loc.0), &source.text);
            let ranges: Arc<[(usize, usize)]> = tokens
                .iter()
                .filter(|t| matches!(t.tok, crate::lexer::Tok::Str(_)))
                .map(|t| (t.span.start as usize, t.span.end as usize))
                .collect();

            self.string_ranges.borrow_mut().insert(
                loc.0,
                super::source_state::StringRanges {
                    text: source.text.clone(),
                    ranges: ranges.clone(),
                },
            );
            ranges
        });
        let inside = ranges.iter().any(|&(start, end)| start < at && at < end);

        if !inside {
            return statement;
        }

        let word = source.text.as_bytes()[at..]
            .iter()
            .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_' || **b >= 0x80)
            .count()
            .max(1);
        Span::new(FileId(loc.0), at, at + word)
    }

    /// The first line of the directive at `site`, without trailing whitespace: what a note
    /// "started here" points at, so a `#run { ... }` block is marked by its opening line and
    /// not underlined from end to end.
    fn directive_head(&self, site: Span) -> Span {
        if (site.file.0 as usize) >= self.sources.len() {
            return site;
        }

        let text = self.sources.snippet(site);
        let head = text.lines().next().unwrap_or("").trim_end();

        Span {
            end: site.start + head.len() as u32,
            ..site
        }
    }

    /// The `#run` (or other directive word) that `site` starts with; all of `site` otherwise.
    fn directive_word(&self, site: Span) -> Span {
        if (site.file.0 as usize) >= self.sources.len() {
            return site;
        }

        let word = self.sources.snippet(site).strip_prefix('#').map(|rest| {
            1 + rest
                .find(|c: char| !c.is_alphanumeric() && c != '_')
                .unwrap_or(rest.len())
        });

        word.map_or(site, |len| Span {
            end: site.start + len as u32,
            ..site
        })
    }

    /// The statement at `loc`: from its column to the end of that line (without a trailing
    /// `;` or whitespace), so the carets cover what ran.
    fn statement_span(&self, (file, line, col): (u32, u32, u32)) -> Span {
        let Some(source) = self.sources.try_get(FileId(file)) else {
            return Span::NONE;
        };
        let start = source.offset_of(line, col) as usize;
        let text = source.line_text(line);
        let rest = text.get(col.saturating_sub(1) as usize..).unwrap_or("");
        // The tokens on the rest of the line, less a closing `;`, so a trailing comment is not
        // underlined. A line the lexer can't read alone (one inside a string, say) falls back to
        // the trimmed text.
        let len = match crate::lexer::lex(FileId(file), rest) {
            Ok(tokens) => tokens
                .iter()
                .rev()
                .find(|t| {
                    !matches!(
                        t.tok,
                        crate::lexer::Tok::Eof | crate::lexer::Tok::Punct(crate::lexer::P::Semi)
                    )
                })
                .map_or(0, |t| t.span.end as usize),
            Err(_) => rest.trim_end().trim_end_matches(';').trim_end().len(),
        }
        .max(1);

        Span::new(FileId(file), start, start + len)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;
    use crate::interp::Trap;
    use crate::sema::{Compiler, Options, ProgramSource, VirtualFs};

    fn compiler() -> Compiler {
        let mut options = Options::host();

        options.runtime_support = false;
        let mut compiler = Compiler::new(options, Arc::new(VirtualFs::default()));

        compiler
            .compile_sources(&[ProgramSource::String("main :: () {}\n".into())])
            .expect("a program that checks");
        compiler
    }

    #[test]
    fn a_call_after_the_compile_closed_is_a_closed_compile() {
        let mut compiler = compiler();

        compiler.ct.interp.release_code();

        let program = &compiler.out.program;
        let trap = compiler
            .ct
            .interp
            .call(program, crate::ir::FuncId(0), &[])
            .expect_err("a closed interpreter runs nothing");
        let d = compiler.trap_diagnostic(&trap, "error during compile-time execution", None);

        assert_eq!(trap.kind, Some(TrapKind::Closed));
        assert_eq!(d.code, Code::CompileClosed);
    }

    #[test]
    fn any_other_trap_is_a_runtime_trap() {
        let compiler = compiler();
        let d = compiler.trap_diagnostic(&Trap::new("boom"), "runtime error", None);

        assert_eq!(d.code, Code::RuntimeTrap);
    }
}
