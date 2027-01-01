//! `jailint`: lints for Jai programs. Rules run on the program `jaic` has type-checked (see
//! `jaic::ide`), so they know each expression's type and what each name refers to. Where
//! the compiler did not look (code an `#if` left out, bodies that failed to check) a rule reads
//! the source text instead, and stays conservative about what it reports.
//!
//! Callers compile with [`facts::enable`] set on the compiler, then call [`lint_files`]. The
//! `jailint` binary does this for the files on its command line ([`driver`]); the language
//! server does it for open documents.
#![forbid(unsafe_code)]

pub mod config;
pub mod driver;
pub mod facts;
pub mod fix;
pub mod migrate;
mod quick;
pub mod render;
mod reuse;
mod rules;
pub mod syntax;
mod walk;

pub use config::{Config, Level};
pub use quick::{ImportFacts, lint_meaning};

/// The page of `rule` on the documentation site. Findings and editor diagnostics link to it.
pub fn rule_url(rule: &str) -> String {
    jaic::lints::rule_url(rule)
}

use std::sync::Arc;

use jaic::ide::marks::Lexed;
use jaic::lints::Category;
pub use jaic::lints::{Edit, Fix, Lint, SecondaryLabel};
pub use jaic::meaning::rules::unused_note::{LINT_NOTES, TOOL_NOTES};
use jaic::parser::SharedParse;
use jaic::sema::Compiler;
use jaic::source::{FileId, Span};
pub use rules::RULES;
pub use rules::lifetime_summary::ProgramSummaries;

/// A rule as [`RULES`] lists it.
pub type RuleInfo = rules::Registered<rules::Check>;

/// How many times this thread has built a program's lifetime summaries, the costly shared part
/// of a lint pass. A caller that lints several files of one program in one pass builds them
/// once; a test compares two counts to check that it did.
///
/// ```
/// let before = jailint::summaries_built();
/// assert!(jailint::summaries_built() >= before);
/// ```
pub fn summaries_built() -> u64 {
    rules::lifetime_summary::built()
}

/// How many times this thread has worked out, over a whole program, what its indirect calls can
/// reach. An update of the lifetime summaries after an edit keeps that table where the edit
/// cannot have changed it; a test compares two counts to check that it did.
///
/// ```
/// let before = jailint::call_targets_built();
/// assert!(jailint::call_targets_built() >= before);
/// ```
pub fn call_targets_built() -> u64 {
    rules::lifetime_targets::built()
}

/// The allocations the lifetime rules have requested in this process, counted while
/// `jaic::memory_limit::count_allocations` is on. A test of the allocations a pass makes
/// reads it before and after, with no other pass running.
///
/// ```
/// assert_eq!(
///     jailint::lifetime_allocations(),
///     jailint::lifetime_allocations()
/// );
/// ```
pub fn lifetime_allocations() -> u64 {
    rules::lifetime_allocations()
}

/// How many top-level statements this thread's lint passes reused the findings of instead of
/// checking them again: those an edit inside other procedure bodies cannot have changed. A test
/// compares two counts to check that a pass reused some.
///
/// ```
/// let before = jailint::statements_reused();
/// assert!(jailint::statements_reused() >= before);
/// ```
pub fn statements_reused() -> u64 {
    reuse::REUSED.get()
}

/// What a lint pass knows of the program it lints: the lifetime summaries passes over one compile
/// share (so they are built once), whether the compile finished without errors, and the entry
/// file of a metaprogram's program.
///
/// ```
/// let summaries = jailint::ProgramSummaries::new();
/// let _pass = jailint::Pass::new(&summaries, true);
/// ```
pub struct Pass<'a> {
    summaries: &'a ProgramSummaries,
    complete: bool,
    entry: Option<FileId>,
    reach: Option<jaic::meaning::rules::unreachable_declaration::Reach>,
}

impl<'a> Pass<'a> {
    /// A pass over a compile that shares `summaries`; `complete` says the compile finished
    /// without errors. When it did not, rules that need to have seen every use
    /// (`unused_import` of an unnamed import) stay quiet.
    pub fn new(summaries: &'a ProgramSummaries, complete: bool) -> Self {
        Self {
            summaries,
            complete,
            entry: None,
            reach: None,
        }
    }

    /// The pass over a metaprogram's program, which starts at `entry`, with its unreachable
    /// declarations when the caller already worked them out.
    pub(crate) fn of_program(
        self,
        entry: Option<FileId>,
        reach: Option<jaic::meaning::rules::unreachable_declaration::Reach>,
    ) -> Self {
        Self {
            entry,
            reach,
            ..self
        }
    }
}

/// Lint `files` of the program `compiler` checked (with lint facts enabled). Lints at level
/// `allow`, and those an in-source `jailint: allow` covers, are left out.
/// When `jaic::interrupt` is armed, polls between files, rules and lifetime bodies can stop
/// this pass. The caller must discard the result when `disarm` reports an interruption.
pub fn lint_files(
    compiler: &mut Compiler,
    pass: Pass,
    files: &[FileId],
    configs: &config::Configs,
) -> Vec<Lint> {
    let mut out = Vec::new();
    let done = lint_each(
        compiler,
        pass,
        files,
        configs,
        &|_| true,
        &mut |_, found| out.extend(found),
    );

    if !done {
        return Vec::new();
    }

    sort_lints(&mut out);
    out
}

/// In the order lints are reported, each finding once.
fn sort_lints(out: &mut Vec<Lint>) {
    out.sort_by(|a, b| (&a.path, a.start, a.rule).cmp(&(&b.path, b.start, b.rule)));
    out.dedup_by(|a, b| a.path == b.path && a.start == b.start && a.rule == b.rule);
}

/// An `unportable_run` finding and the text of the file it is in.
pub struct RunLint {
    pub lint: Lint,
    /// The machines that cannot build the program for the target of this compile.
    pub machines: Vec<jaic::interp::portability::Machine>,
    pub text: std::sync::Arc<str>,
}

/// The `unportable_run` findings of every `#run` `compiler` executed, in whatever file, with
/// the levels of `configs` and `allow` comments applied. [`lint_files`] reports those of the
/// files it is given; this is for a caller that shows the calls on the way in other files.
///
/// ```
/// let fs = std::sync::Arc::new(jaic::sema::NativeFs);
/// let compiler = jaic::sema::Compiler::new(jaic::sema::Options::host(), fs);
/// let configs = jailint::config::Configs::new(&jailint::Config::default());
/// assert!(jailint::unportable_runs(&compiler, &configs).is_empty());
/// ```
pub fn unportable_runs(compiler: &Compiler, configs: &config::Configs) -> Vec<RunLint> {
    let Some(rule) = RULES.iter().find(|r| r.name == "unportable_run") else {
        return Vec::new();
    };

    rules::unportable_run::findings(compiler)
        .into_iter()
        .filter_map(|(file, finding, machines)| {
            let source = compiler.src.sources.get(file);
            let at = compiler.src.fs.canonical(&source.path.to_path());
            let level = configs.at(&at).level_at(rule, &at);

            if level == Level::Allow {
                return None;
            }

            let (tokens, comments, errors) = jaic::lexer::lex_with_trivia(file, &source.text);
            let (ast, tokens) = jaic::parser::parse_tokens(file, &source.text, tokens);
            let allowed = errors.is_empty()
                && ast.is_ok_and(|ast| {
                    jaic::suppress::Suppressions::new(&source.text, &tokens, &comments, &ast)
                        .allows_rule(rule.lint(), finding.start)
                });

            (!allowed).then(|| RunLint {
                lint: lint_of(compiler, finding, rule, level, &source.path.to_string()),
                text: source.text.clone(),
                machines,
            })
        })
        .collect()
}

/// A file as both passes read it.
struct Source {
    path: String,
    text: std::sync::Arc<str>,
    lexed: Arc<Lexed>,
    parse: Arc<SharedParse>,
}

impl Source {
    /// `file` of `compiler`'s program; `None` when its text does not lex or parse, which leaves
    /// nothing to lint. Takes what the compile kept of the file, else lexes and parses it: the
    /// parser hands the tokens back for the rules and suppressions.
    fn read(compiler: &Compiler, file: FileId) -> Option<Self> {
        let path = compiler.src.sources.get(file).path.to_string();
        let text = compiler.src.sources.get(file).text.clone();

        if let Some((parse, lexed)) = compiler.ide_lexed_source(file) {
            return Some(Self {
                path,
                text,
                lexed,
                parse,
            });
        }

        let (tokens, comments, lex_errors) = jaic::lexer::lex_with_trivia(file, &text);

        if !lex_errors.is_empty() {
            return None;
        }

        let (ast, tokens) = jaic::parser::parse_tokens(file, &text, tokens);

        Some(Self {
            path,
            lexed: Arc::new(Lexed {
                tokens,
                comments,
            }),
            parse: Arc::new(SharedParse {
                file: ast.ok()?,
                diagnostics: Vec::new(),
            }),
            text,
        })
    }
}

/// A fix that rewrites code must not lose a comment written in it: one that would is left to
/// the editor, and `--fix` does not apply it.
fn keep_comments(cx: &syntax::Cx, finding: &mut Finding) {
    let Some(fix) = &mut finding.fix else {
        return;
    };
    let lost = fix.edits.iter().any(|edit| {
        if !cx.has_comment_between(edit.start, edit.end) {
            return false;
        }

        // An edit of nothing but comments and space is about the comments themselves.
        let first = cx
            .tokens
            .partition_point(|t| (t.span.start as usize) < edit.start);
        let rewrites_code = cx
            .tokens
            .get(first)
            .is_some_and(|t| (t.span.end as usize) <= edit.end);
        let dropped = cx.comments.iter().any(|c| {
            let (start, end) = (c.span.start as usize, c.span.end as usize);

            edit.start < end
                && start < edit.end
                && !fix
                    .edits
                    .iter()
                    .any(|e| e.text.contains(cx.src(c.span).trim_end()))
        });

        rewrites_code && dropped
    });

    if lost {
        fix.machine_applicable = false;
    }
}

/// `f` of `rule` as the lint reported in the file at `path`.
pub(crate) fn lint_of(
    c: &Compiler,
    f: Finding,
    rule: &'static RuleInfo,
    level: Level,
    path: &str,
) -> Lint {
    Lint {
        rule: rule.name,
        level,
        path: path.to_string(),
        start: f.start,
        end: f.end,
        message: f.message,
        label: f.label,
        help: f.help,
        notes: Vec::new(),
        secondary: f
            .secondary
            .iter()
            .filter_map(|(span, message)| {
                // Generated inserts are explained at their writable source site.
                let mut span = *span;

                while let Some(site) = c.src.insert_sites.get(&span.file) {
                    span = *site;
                }

                let source = c.src.sources.try_get(span.file)?;

                Some(SecondaryLabel {
                    path: source.path.to_string(),
                    text: source.text.clone(),
                    start: span.start as usize,
                    end: span.end as usize,
                    message: message.clone(),
                })
            })
            .collect(),
        fix: f.fix,
        alternatives: Vec::new(),
    }
}

/// The rules `jaic` owns that are on for the file at `at`: the same checks `jaic` runs, over the
/// facts this pass recorded.
fn meaning_levels(
    config: &config::Config,
    at: &std::path::Path,
) -> Vec<(&'static jaic::lints::LintInfo, Level)> {
    jaic::meaning::rules::RULES
        .iter()
        .filter_map(|r| jaic::lints::lint(r.name))
        .map(|info| (info, config.levels.level(info, Some(at))))
        .filter(|(_, level)| *level != Level::Allow)
        .collect()
}

/// What the rules in `meaning` need worked out while the compiler may still change: the
/// program's unreachable declarations into `state`, and the unused imports of the file.
fn prepare_meaning(
    compiler: &mut Compiler,
    meaning: &[(&'static jaic::lints::LintInfo, Level)],
    state: &jaic::meaning::State,
    module_facts: &mut jaic::meaning::rules::unused_import::ModuleFacts,
    source: (FileId, &Source),
    complete: bool,
) -> Vec<jaic::meaning::rules::unused_import::Unused> {
    let on = |name| meaning.iter().any(|(info, _)| info.name == name);

    if on("unreachable_declaration") {
        state.reach.get_or_init(|| {
            jaic::meaning::rules::unreachable_declaration::analyze(compiler, complete, None)
        });
    }

    if !on("unused_import") {
        return Vec::new();
    }

    let (file, source) = source;

    jaic::meaning::rules::unused_import::prepare(
        compiler,
        module_facts,
        file,
        &source.parse.file,
        (&source.lexed.tokens, &source.lexed.comments),
        complete,
    )
}

/// [`lint_files`], one file at a time: `sink` receives each file's lints (sorted) as soon as
/// that file is finished, and only the files `pending` accepts are linted; the others still
/// count as part of the program the rules see. Returns `false` when `jaic::interrupt` stopped
/// the pass: every file handed to `sink` before then is complete, so a caller can keep those
/// and lint the rest later.
pub fn lint_each(
    compiler: &mut Compiler,
    pass: Pass,
    files: &[FileId],
    configs: &config::Configs,
    pending: &dyn Fn(FileId) -> bool,
    sink: &mut dyn FnMut(FileId, Vec<Lint>),
) -> bool {
    let Pass {
        summaries,
        complete,
        entry,
        reach,
    } = pass;

    let mut state = FileState {
        module_facts: jaic::meaning::rules::unused_import::ModuleFacts::new(
            summaries.imports().take(),
        ),
        branches: rules::broken_doc_link::Branches::new(compiler.options.stdlib_root()),
        run: rules::RunState::new(
            summaries.clone(),
            entry.and_then(|id| {
                compiler
                    .src
                    .files
                    .iter()
                    .find(|f| f.id == id)
                    .map(|f| f.module)
            }),
        ),
        summaries,
        complete,
        entry,
    };

    state.run.lifetime_files.extend(files.iter().copied());

    if let Some(reach) = reach {
        let _ = state.run.meaning.reach.set(Some(reach));
    }

    if !compiler.ed.facts().is_some_and(|ide| ide.lint) {
        for &file in files.iter().filter(|&&f| pending(f)) {
            sink(file, Vec::new());
        }

        summaries.imports().keep(state.module_facts.kept);

        return true;
    }

    let mut done = true;

    for &file in files.iter().filter(|&&f| pending(f)) {
        let out = (!jaic::interrupt::should_stop())
            .then(|| lint_file(compiler, &mut state, file, configs, true))
            .flatten();
        let Some(out) = out else {
            done = false;
            break;
        };

        sink(file, out);
    }

    summaries.imports().keep(state.module_facts.kept);
    done
}

/// What the passes over the files of one [`lint_each`] share.
struct FileState<'a> {
    module_facts: jaic::meaning::rules::unused_import::ModuleFacts,
    branches: rules::broken_doc_link::Branches,
    run: rules::RunState,
    summaries: &'a ProgramSummaries,
    complete: bool,
    entry: Option<FileId>,
}

/// The rules `jaic` owns, run over `site`: what they find, minus what a comment silences.
fn run_meaning_rules(
    meaning: &[(&'static jaic::lints::LintInfo, Level)],
    site: &jaic::meaning::Site,
    state: &jaic::meaning::State,
    suppressions: &jaic::suppress::Suppressions,
    path: &str,
    out: &mut Vec<Lint>,
) {
    for &(info, level) in meaning {
        let Some(rule) = jaic::meaning::rules::RULES
            .iter()
            .find(|r| r.name == info.name)
        else {
            continue;
        };
        let mut found = Vec::new();

        (rule.check)(site, state, &mut found);

        for f in found {
            if suppressions.allows_rule(info, f.start) {
                continue;
            }

            out.push(Lint {
                rule: info.name,
                level,
                path: path.to_string(),
                start: f.start,
                end: f.end,
                message: f.message,
                label: f.label,
                help: f.help,
                notes: Vec::new(),
                secondary: Vec::new(),
                fix: f.fix,
                alternatives: f.alternatives,
            });
        }
    }
}

/// The names in `suppressions` that nothing used, once every rule has had its say: those of
/// `meaning` and `others`, the other rules that ran, less `held`, one that kept quiet about what
/// it could not judge.
fn judge_suppressions(
    meaning: &[(&'static jaic::lints::LintInfo, Level)],
    suppressions: &jaic::suppress::Suppressions,
    others: impl Iterator<Item = &'static str>,
    held: Option<&str>,
    complete: bool,
    path: &str,
    out: &mut Vec<Lint>,
) {
    let Some(&(rule, level)) = meaning.iter().find(|(i, _)| i.name == "unused_suppression") else {
        return;
    };

    if !complete {
        return;
    }

    let ran: Vec<&str> = others
        .chain(meaning.iter().map(|(i, _)| i.name))
        .filter(|name| Some(*name) != held)
        .collect();

    for stale in suppressions.unused(&|name| jaic::suppress::could_judge(name, &ran)) {
        if suppressions.allows_rule(rule, stale.start) {
            continue;
        }

        out.push(Lint {
            rule: rule.name,
            level,
            path: path.to_string(),
            start: stale.start,
            end: stale.end,
            message: format!("`{}` allows nothing here", stale.name),
            label: None,
            help: Some("nothing it covers is reported any more; remove it".into()),
            notes: Vec::new(),
            secondary: Vec::new(),
            fix: stale.fix(),
            alternatives: Vec::new(),
        });
    }
}

/// The lints of `file`, sorted; `None` when `jaic::interrupt` stopped the pass. With `reuse`,
/// findings the last pass over the file kept are reused where they cannot have changed
/// (`reuse`); debug builds check the result against a pass that reuses nothing.
fn lint_file(
    compiler: &mut Compiler,
    state: &mut FileState,
    file: FileId,
    configs: &config::Configs,
    reuse: bool,
) -> Option<Vec<Lint>> {
    let complete = state.complete;
    let time_lifetimes = jacket_config::env::LIFETIME_STATS.is_set();
    let mut out = Vec::new();
    let Some(source) = Source::read(compiler, file) else {
        return Some(Vec::new());
    };

    // `source` holds what it needs: the record's share would keep it until the compile ends.
    compiler.ide_forget_lexed_sources(|kept| kept == file);
    let path = source.path.clone();
    // Override globs are matched against the canonical path, as `exclude` is. The
    // compiler's file system remembers the answer from when it read the file.
    let at = compiler.src.fs.canonical(std::path::Path::new(&path));
    let at = at.as_path();
    let config_arc = configs.at(at);
    let config = &*config_arc;
    let wanted: Vec<(&RuleInfo, Level)> = RULES
        .iter()
        .map(|r| (r, config.level_at(r, at)))
        .filter(|(_, level)| *level != Level::Allow)
        .collect();
    let meaning = meaning_levels(config, at);

    if wanted.is_empty() && meaning.is_empty() {
        return Some(Vec::new());
    }

    let imports = prepare_meaning(
        compiler,
        &meaning,
        &state.run.meaning,
        &mut state.module_facts,
        (file, &source),
        complete,
    );
    let Source {
        path,
        text,
        lexed,
        parse,
    } = source;
    let (tokens, comments, ast) = (&lexed.tokens, &lexed.comments, &parse.file);
    let doc_links = if complete && wanted.iter().any(|(r, _)| r.name == "broken_doc_link") {
        rules::broken_doc_link::prepare(compiler, &mut state.branches, file, at, &text)
    } else {
        Vec::new()
    };
    // Preparing is over: the rules only read the compile.
    let c: &Compiler = compiler;
    let suppressions = jaic::suppress::Suppressions::new(&text, tokens, comments, ast);
    let run = &state.run;
    let mut cx = syntax::Cx::new(c, &text, ast, tokens, comments, imports, run);

    cx.site.complete = complete;
    cx.rules = wanted.iter().map(|(r, _)| r.name).collect();
    cx.lifetime_mode = config
        .flag_lifetime_mode
        .or(config.lifetime_mode)
        .unwrap_or_default();
    cx.max_nesting = config.max_nesting();
    cx.magic_numbers = config.magic_numbers();
    cx.max_complexity = config
        .max_complexity
        .unwrap_or(config::DEFAULT_MAX_COMPLEXITY);
    cx.max_arguments = config
        .max_arguments
        .unwrap_or(config::DEFAULT_MAX_ARGUMENTS);
    cx.max_bools = config.max_bools.unwrap_or(config::DEFAULT_MAX_BOOLS);
    cx.max_stack_array_bytes = config
        .max_stack_array_bytes
        .unwrap_or(config::DEFAULT_MAX_STACK_ARRAY_BYTES);
    cx.max_frame_bytes = config
        .max_frame_bytes
        .unwrap_or(config::DEFAULT_MAX_FRAME_BYTES);
    cx.doc_links = doc_links;

    // What the last pass kept, where this one can reuse it.
    let key = reuse::Key {
        file,
        config: config_arc.clone(),
        levels: wanted.iter().map(|(r, level)| (r.name, *level)).collect(),
        complete,
        entry: state.entry,
        procs: c.pr.procs.len(),
    };
    let units = reuse::units(&cx);
    let reused = state
        .summaries
        .take_findings(file)
        .filter(|_| reuse)
        .and_then(|kept| {
            let (_, changed) = run.summary_changes(c);

            kept.reuse(&text, &key, &units, &changed)
        });

    cx.reused = reused
        .as_ref()
        .map_or_else(Vec::new, |r| r.clean().to_vec());
    let mut kept = Vec::new();
    // Nobody edits a generated file by hand, so what is only about how its code reads is not
    // checked there.
    let generated = cx.generated();
    let runs = |rule: &RuleInfo| {
        !(generated && matches!(rule.category(), Category::Style | Category::Pedantic))
    };
    // The rules that are given nodes share one walk over the file.
    let mut walked: Vec<walk::Active> = wanted
        .iter()
        .filter(|(rule, _)| runs(rule))
        .filter_map(|(rule, _)| match rule.check.0 {
            rules::How::Nodes(nodes) => Some(walk::Active::new(nodes, rule.scope)),
            rules::How::File(_) => None,
        })
        .collect();

    if !walk::run(&cx, &mut walked) {
        return None;
    }

    let mut walked = walked.into_iter();

    for &(rule, level) in &wanted {
        if jaic::interrupt::should_stop() {
            return None;
        }

        let mut found = Vec::new();
        let started = (time_lifetimes
            && matches!(
                rule.name,
                "pointer_lifetime"
                    | "pointer_into_resizable"
                    | "remove_in_for"
                    | "use_after_free"
                    | "double_free"
                    | "temp_storage_escape"
                    | "returned_local_address"
            ))
        .then(std::time::Instant::now);
        let procedure = rule.scope == rules::Scope::Procedure;

        match rule.check.0 {
            _ if !runs(rule) => {}
            rules::How::File(check) => {
                cx.skip_reused.set(procedure);
                check(&cx, &mut found);
                cx.skip_reused.set(false);
            }
            rules::How::Nodes(_) => {
                found = walked.next().map_or_else(Vec::new, |active| active.found);
            }
        }

        if let Some(started) = started {
            eprintln!(
                "lifetime-rule-time file={path} rule={} wall_ms={:.3}",
                rule.name,
                started.elapsed().as_secs_f64() * 1000.0
            );
        }

        if procedure {
            if let Some(reused) = &reused {
                found.retain(|f| !reused.in_clean(f.start));
                found.extend(reused.findings(rule.name));
            }

            kept.extend(found.iter().map(|f| (rule.name, f.clone())));
        }

        for mut f in found {
            if suppressions.allows_rule(rule.lint(), f.start) {
                continue;
            }

            keep_comments(&cx, &mut f);
            out.push(lint_of(c, f, rule, level, &path));
        }
    }

    run_meaning_rules(
        &meaning,
        &cx.site,
        &run.meaning,
        &suppressions,
        &path,
        &mut out,
    );

    let ran = wanted.iter().map(|(r, _)| r.name);
    let held = jaic::meaning::rules::unused_import::held_back(&cx.site).then_some("unused_import");

    judge_suppressions(
        &meaning,
        &suppressions,
        ran,
        held,
        complete,
        &path,
        &mut out,
    );

    // A rule that was stopped reported only part of its findings.
    if jaic::interrupt::fired() {
        return None;
    }

    drop_repeated(&mut out);

    sort_lints(&mut out);
    let (version, _) = run.summary_changes(c);
    let was_reused = reused.is_some();

    drop(cx);
    state.summaries.keep_findings(
        file,
        reuse::Kept::new(text.clone(), key, units, version, kept),
    );

    // A reused finding is one a pass that reuses nothing makes.
    #[cfg(debug_assertions)]
    if was_reused {
        state.run.forget_file(file);
        let fresh = lint_file(compiler, state, file, configs, false);

        if let Some(fresh) = fresh {
            assert_eq!(
                out, fresh,
                "reused lints of {path} differ from a fresh pass"
            );
        }
    }

    #[cfg(not(debug_assertions))]
    let _ = was_reused;

    Some(out)
}

/// A `defer` that frees a returned value is one bug: `defer_frees_returned` names it and has the
/// fix, so `use_after_free` of the same value is left out, unless its level is the higher one.
fn drop_repeated(out: &mut Vec<Lint>) {
    let named: Vec<_> = out
        .iter()
        .filter(|l| l.rule == "defer_frees_returned")
        .map(|l| (l.level, l.start, l.end))
        .collect();

    out.retain(|l| {
        l.rule != "use_after_free"
            || !named.iter().any(|&(level, start, end)| {
                (level == Level::Deny || l.level != Level::Deny) && l.start <= start && end <= l.end
            })
    });
}

/// What a rule reports, before the level and suppressions are applied.
#[derive(Clone, Debug, Default)]
pub(crate) struct Finding {
    pub start: usize,
    pub end: usize,
    pub message: String,
    pub label: Option<String>,
    pub help: Option<String>,
    pub secondary: Vec<(Span, String)>,
    pub fix: Option<Fix>,
    /// A strict-mode finding: the message already says the violation is on a possible path.
    pub strict: bool,
}
