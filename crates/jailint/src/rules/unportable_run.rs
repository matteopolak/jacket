//! `unportable_run`: a plain `#run` makes a call that some machine compiling the program
//! cannot make.
//!
//! ```jai
//! #import "Process";
//! BUILT :: #run run_command("git", "describe"); // Windows cannot start it for a Linux target
//! ```
//!
//! In a cross build a plain `#run` describes the target, and the compiler answers only some of
//! the target's calls on another system: a program that builds on one machine then fails to
//! build on another. `#run,host` describes and uses the build machine, so the code works
//! everywhere; it changes the result only when the code reads `OS`, `CPU` and the like, which
//! the finding then says.
//!
//! The finding is on the `#run`, with a note for each call on the way to the one that cannot be
//! made. Calls under an `#if` or a branch the target does not take are never made, so never
//! reported. With the rule on, `jailint` compiles each file for every system of
//! `[lint.portability]`, so the findings are the same on every machine. A `#run` that fails does
//! not hide the ones after it, and the workspaces a failed build made are checked too. Off by
//! default.
//!
//! A failed `#run` that gives a constant (`X :: #run f();`) ends its compile, so the constants
//! after it are not checked.
use std::sync::Arc;

use jaic::interp::portability::{CallSite, Machine, UnportableCall};
use jaic::sema::Compiler;
use jaic::source::{FileId, Span};
use jaic::target::{TargetCpu, TargetOs, os_name};

use super::finding;
use crate::Finding;
use crate::syntax::Cx;

/// The rule's name, group and one-line summary, and its check.
pub(crate) const INFO: super::RuleInfo = super::RuleInfo {
    name: "unportable_run",
    check,
    scope: super::Scope::File,
};

pub(crate) fn check(cx: &Cx, out: &mut Vec<Finding>) {
    out.extend(
        findings(cx.compiler)
            .into_iter()
            .filter(|&(file, ..)| file == cx.file)
            .map(|(_, finding, _)| finding),
    );
}

/// The findings of one compile, each with the file of its `#run` and the machines it names.
pub(crate) fn findings(compiler: &Compiler) -> Vec<(FileId, Finding, Vec<Machine>)> {
    compiler
        .unportable_calls()
        .iter()
        .map(|call| {
            let run = written(compiler, call.run);

            (run.file, report(compiler, run, call), call.machines.clone())
        })
        .collect()
}

/// Where the code of `span` is written: the `#insert` that made it, for generated code.
fn written(compiler: &Compiler, mut span: Span) -> Span {
    while let Some(site) = compiler.src.insert_sites.get(&span.file) {
        span = *site;
    }

    span
}

/// The finding on the `#run` at `run`.
fn report(compiler: &Compiler, run: Span, call: &UnportableCall) -> Finding {
    let text = compiler.src.sources.get(run.file).text.clone();
    let start = run.start as usize;
    // The directive alone: a block can run over many lines.
    let end = if text[start..].starts_with("#run") {
        start + "#run".len()
    } else {
        run.end as usize
    };
    let symbol = &call.symbol;
    let target = os_name(compiler.options.os);
    let secondary: Vec<(Span, String)> = call
        .path
        .iter()
        .enumerate()
        .filter_map(|(i, site)| {
            let span = locate(compiler, site)?;
            let message = if i + 1 == call.path.len() {
                format!("calls `{symbol}`")
            } else {
                format!("calls `{}`", shown(&site.callee))
            };

            Some((written(compiler, span), message))
        })
        .collect();
    let mut help = "write `#run,host`, which runs on and describes the build machine".to_string();

    if std::iter::once(run)
        .chain(secondary.iter().map(|&(span, _)| span))
        .any(|span| reads_platform(compiler, span, run.file))
    {
        help.push_str(
            "; the code reads `OS` or `CPU`, so its result would then be the build machine's",
        );
    }

    let mut found = finding(
        Span::new(run.file, start, end),
        format!(
            "this `#run` calls `{symbol}`, which a build for {target} cannot make on {}",
            machine_list(&call.machines)
        ),
        Some(help),
    );

    found.label = Some("describes the target".into());
    found.secondary = secondary;
    found
}

/// A procedure's name without the number of its polymorphic instance.
fn shown(name: &str) -> &str {
    name.split_once('#').map_or(name, |(base, _)| {
        if base.is_empty() {
            name
        } else {
            base
        }
    })
}

/// The bytes of the call at `site`: its callee's name on the line the statement starts on, or
/// else the statement's text on that line.
fn locate(compiler: &Compiler, site: &CallSite) -> Option<Span> {
    let (file, line, column) = site.at?;
    let file = FileId(file);
    let text = &compiler.src.sources.try_get(file)?.text;
    let line_start: usize = text
        .split_inclusive('\n')
        .take(line.checked_sub(1)? as usize)
        .map(str::len)
        .sum();
    let rest = text.get(line_start..)?;
    let code = rest.lines().next()?;
    let from = (column.saturating_sub(1) as usize).min(code.len());
    let name = shown(&site.callee);
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let called = code.match_indices(name).map(|(at, _)| at).filter(|&at| {
        !code[..at].ends_with(word) && code[at + name.len()..].trim_start().starts_with('(')
    });
    let called: Vec<usize> = called.collect();
    let first = called
        .iter()
        .find(|&&at| at >= from)
        .or_else(|| called.first());
    let (start, end) = if let Some(&at) = first {
        (at, at + name.len())
    } else {
        let at = code.len() - code.trim_start().len();

        (at, at + code.trim().len())
    };

    Some(Span::new(file, line_start + start, line_start + end))
}

/// Whether the top-level statement holding `span` reads `OS` or `CPU`. Only statements of the
/// `#run`'s own file count: the library procedures on the way choose a system's call by `OS`
/// and answer the same.
fn reads_platform(compiler: &Compiler, span: Span, run_file: FileId) -> bool {
    if span.file != run_file {
        return false;
    }

    let text: Arc<str> = compiler.src.sources.get(span.file).text.clone();
    let (tokens, ..) = jaic::lexer::lex_with_trivia(span.file, &text);
    let (ast, tokens) = jaic::parser::parse_tokens(span.file, &text, tokens);
    let Ok(ast) = ast else {
        return false;
    };
    let Some(statement) = ast
        .stmts
        .iter()
        .find(|s| s.span.start <= span.start && span.start < s.span.end)
    else {
        return false;
    };

    tokens.iter().any(|token| {
        let at = token.span;

        at.start >= statement.span.start
            && at.end <= statement.span.end
            && matches!(&text[at.start as usize..at.end as usize], "OS" | "CPU")
    })
}

/// "Windows", "macOS and Linux", "Windows (arm64)": the systems of `machines`, with the CPU
/// where only one of a system's is meant.
fn machine_list(machines: &[Machine]) -> String {
    let mut names: Vec<String> = Vec::new();

    for os in [TargetOs::MacOS, TargetOs::Linux, TargetOs::Windows] {
        let cpus: Vec<TargetCpu> = machines
            .iter()
            .filter(|m| m.os == os)
            .map(|m| m.cpu)
            .collect();

        match cpus[..] {
            [] => {}
            [cpu] => names.push(format!(
                "{} ({})",
                os_name(os),
                if cpu == TargetCpu::X64 {
                    "x64"
                } else {
                    "arm64"
                }
            )),
            _ => names.push(os_name(os).to_string()),
        }
    }

    match &names[..] {
        [] => "some machines".into(),
        [one] => one.clone(),
        [rest @ .., last] => format!("{} and {last}", rest.join(", ")),
    }
}
