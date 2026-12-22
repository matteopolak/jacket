//! Turning the rules on for a compile, and running them over its files afterwards.
use std::sync::Arc;

use super::rules::unused_import::{self, ModuleFacts};
use super::rules::{self, Needs, RULES, Rule};
use super::{LintSet, Site, State};
use crate::diagnostics::{Level, Levels};
use crate::ide::marks::Lexed;
use crate::ide::marks::Marks;
use crate::ide::{IdeFacts, IdeRoot};
use crate::lints::Lint;
use crate::sema::Compiler;
use crate::source::FileId;
use crate::suppress::{Silencer, Suppressions};

/// Records what the rules in `set` read, for the sources outside the standard library. Does
/// nothing, and allocates nothing, when `set` has no rule.
pub fn enable(compiler: &mut Compiler, set: &LintSet) -> bool {
    if !set.wants_any() {
        return false;
    }

    compiler.ed.mark(
        Marks::new(set.wants_use_marks(), set.wants_note_marks())
            .with_results(set.wants_call_marks()),
    );

    // What each use names is the record an editor keeps, so the compile records it for every
    // file but the standard library's.
    if set.wants_reach() && !compiler.ed.is_live() {
        let facts = match compiler.options.stdlib_root() {
            Some(stdlib) => IdeFacts::outside(stdlib),
            None => IdeFacts::new(vec![IdeRoot::under("/")]),
        };

        compiler.ed.record(facts);
    }

    true
}

/// The findings of the rules in `set` over the files the compile recorded, with levels and
/// suppressions applied. A rule that finds nothing in a file that did not check cleanly says
/// nothing about it.
pub fn check(
    compiler: &mut Compiler,
    set: &LintSet,
    levels: &Levels,
    state: &State,
    silencer: &mut Silencer,
    complete: bool,
) -> Vec<(FileId, Lint)> {
    let mut out = Vec::new();
    let judging = set.wants("unused_suppression") && complete;

    if !set.wants_any() {
        return out;
    }

    // A rule here reports a variable the compile saw declared and never named, so a file with
    // none is not read again.
    let candidates = compiler.marked_files_with_unused();
    let import_candidates = compiler.marked_files_with_unused_imports();
    let call_candidates = compiler.marked_files_with_discards();
    let mut modules = ModuleFacts::default();

    if set.wants("unreachable_declaration") {
        state
            .reach
            .get_or_init(|| rules::unreachable_declaration::analyze(compiler, complete, None));
    }

    let reach_files: Vec<FileId> = state
        .reach
        .get()
        .and_then(Option::as_ref)
        .map_or_default(|r| r.dead.iter().map(|d| d.file).collect());
    let files: Vec<FileId> = compiler.src.files.iter().map(|f| f.id).collect();

    for file in files {
        let source = compiler.src.sources.get(file);
        // A file that writes a suppression is judged: every rule runs over it, so a name no
        // finding used is stale.
        let judged = judging && compiler.marks_cover(file) && source.text.contains("jailint");
        let rules: Vec<&Rule> = RULES
            .iter()
            .filter(|r| set.wants(r.name))
            .filter(|r| {
                judged
                    || match r.needs {
                        Needs::UseMarks => candidates.contains(&file),
                        Needs::Imports => import_candidates.contains(&file),
                        Needs::Calls => call_candidates.contains(&file),
                        Needs::Reach => reach_files.contains(&file),
                        Needs::Suppressions => {
                            compiler.marks_cover(file) && source.text.contains("jailint")
                        }
                        Needs::Notes => compiler.marks_cover(file) && source.text.contains('@'),
                        Needs::Text(marker) => {
                            compiler.marks_cover(file) && source.text.contains(marker)
                        }
                    }
            })
            .collect();

        if rules.is_empty() {
            continue;
        }

        let Some(path) = source.path.as_file().map(std::path::Path::to_path_buf) else {
            continue;
        };
        let text = source.text.clone();
        let (ast, lexed) = match (compiler.marked_tree(file), compiler.marked_lexed(file)) {
            (Some(ast), Some(lexed)) => (ast, lexed),
            (kept, _) => {
                let (tokens, comments, errors) = crate::lexer::lex_with_trivia(file, &text);

                if !errors.is_empty() {
                    continue;
                }

                if let Some(ast) = kept {
                    (
                        ast,
                        Arc::new(Lexed {
                            tokens,
                            comments,
                        }),
                    )
                } else {
                    let (ast, tokens) = crate::parser::parse_tokens(file, &text, tokens);

                    let Ok(ast) = ast else {
                        continue;
                    };

                    (
                        Arc::new(ast),
                        Arc::new(Lexed {
                            tokens,
                            comments,
                        }),
                    )
                }
            }
        };
        let (tokens, comments) = (&lexed.tokens, &lexed.comments);
        let at = levels
            .has_overrides()
            .then(|| compiler.src.fs.canonical(&path));
        let imports = if rules.iter().any(|r| r.name == "unused_import") {
            unused_import::prepare(
                compiler,
                &mut modules,
                file,
                &ast,
                (tokens, comments),
                complete,
            )
        } else {
            Vec::new()
        };
        let make = || Some(Suppressions::new(&text, tokens, comments, &ast));
        let mut site = Site::new(compiler, &text, &ast, tokens, comments);

        site.complete = complete;
        site.imports = imports;

        let mut ran = Vec::new();

        for rule in rules {
            let Some(info) = crate::lints::lint(rule.name) else {
                continue;
            };
            let level = levels.level_of(info, at.as_deref());

            if level == Level::Allow {
                continue;
            }

            if !(rule.name == "unused_import" && unused_import::held_back(&site)) {
                ran.push(rule.name);
            }

            let mut found = Vec::new();

            (rule.check)(&site, state, &mut found);

            for f in found {
                if silencer
                    .table(file, make)
                    .is_some_and(|t| t.allows_rule(info, f.start))
                {
                    continue;
                }

                out.push((
                    file,
                    Lint {
                        rule: info.name,
                        level,
                        path: path.display().to_string(),
                        start: f.start,
                        end: f.end,
                        message: f.message,
                        label: f.label,
                        help: f.help,
                        notes: Vec::new(),
                        secondary: Vec::new(),
                        fix: f.fix,
                        alternatives: f.alternatives,
                    },
                ));
            }
        }

        if judged {
            // The table exists even when no rule found anything.
            let _ = silencer.table(file, make);

            state.judged.borrow_mut().push(super::state::Judged {
                file,
                path: path.display().to_string(),
                ran,
            });
        }
    }

    out.sort_by(|(_, a), (_, b)| (&a.path, a.start).cmp(&(&b.path, b.start)));
    out
}

/// The suppressions of the files `check` judged that nothing used: after every rule and every
/// warning the compiler made has had its say through `silencer`, a name that silenced nothing
/// is stale. A name is judged only when every rule it covers ran on the file.
pub fn judge_suppressions(
    compiler: &Compiler,
    levels: &Levels,
    state: &State,
    silencer: &Silencer,
) -> Vec<(FileId, Lint)> {
    let Some(info) = crate::lints::lint("unused_suppression") else {
        return Vec::new();
    };
    let mut out = Vec::new();

    for judged in state.judged.borrow().iter() {
        let Some(table) = silencer.existing(judged.file) else {
            continue;
        };
        let at = levels.has_overrides().then(|| {
            compiler
                .src
                .fs
                .canonical(std::path::Path::new(&judged.path))
        });
        let level = levels.level_of(info, at.as_deref());

        if level == Level::Allow {
            continue;
        }

        for stale in table.unused(&|name| crate::suppress::could_judge(name, &judged.ran)) {
            if table.allows_rule(info, stale.start) {
                continue;
            }

            out.push((
                judged.file,
                Lint {
                    rule: info.name,
                    level,
                    path: judged.path.clone(),
                    start: stale.start,
                    end: stale.end,
                    message: format!("`{}` allows nothing here", stale.name),
                    label: None,
                    help: Some("nothing it covers is reported any more; remove it".into()),
                    notes: Vec::new(),
                    secondary: Vec::new(),
                    fix: stale.fix(),
                    alternatives: Vec::new(),
                },
            ));
        }
    }

    out.sort_by(|(_, a), (_, b)| (&a.path, a.start).cmp(&(&b.path, b.start)));
    out
}

/// `lint`, found in `file`, as text in the current style.
pub fn render_lint(compiler: &Compiler, file: FileId, lint: &Lint) -> String {
    let source = compiler.src.sources.get(file);

    super::render::render(
        lint,
        &source.text,
        source.lines(),
        &source.path.to_string(),
        &crate::render::style(),
    )
}
