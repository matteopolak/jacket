//! The quick pass: the rules `jaic` owns, alone. They read what the compile recorded and nothing
//! a full pass builds, so an editor can publish them as soon as the compile is in. The pass is
//! given neither the lifetime summaries nor the findings kept for the next full pass, so it
//! cannot disturb either.
use std::sync::Arc;

use jaic::meaning::rules::unused_import::{Kept, ModuleFacts};
use jaic::sema::Compiler;
use jaic::shared::Lock;
use jaic::source::FileId;

use crate::{Lint, Source, config};

/// What `unused_import` learned of a program's files, kept between the passes over one compile.
#[derive(Clone, Default)]
pub struct ImportFacts(Arc<Lock<Kept>>);

impl ImportFacts {
    pub(crate) fn take(&self) -> Kept {
        std::mem::take(&mut *self.0.borrow_mut())
    }

    pub(crate) fn keep(&self, kept: Kept) {
        *self.0.borrow_mut() = kept;
    }
}

/// The findings of the rules `jaic` owns in `files`, sorted, with levels and suppressions
/// applied; `complete` says the compile finished without errors. When `jaic::interrupt` stops
/// the pass it returns nothing.
pub fn lint_meaning(
    compiler: &mut Compiler,
    imports: &ImportFacts,
    complete: bool,
    files: &[FileId],
    configs: &config::Configs,
) -> Vec<Lint> {
    let mut out = Vec::new();

    if !compiler.ed.facts().is_some_and(|ide| ide.lint) {
        return out;
    }

    let mut module_facts = ModuleFacts::new(imports.take());
    let state = jaic::meaning::State::default();

    for &file in files {
        if jaic::interrupt::should_stop() {
            break;
        }

        lint_file(
            compiler,
            (&state, &mut module_facts),
            file,
            complete,
            configs,
            &mut out,
        );
    }

    imports.keep(module_facts.kept);

    if jaic::interrupt::fired() {
        return Vec::new();
    }

    crate::sort_lints(&mut out);
    out
}

fn lint_file(
    compiler: &mut Compiler,
    (state, module_facts): (&jaic::meaning::State, &mut ModuleFacts),
    file: FileId,
    complete: bool,
    configs: &config::Configs,
    out: &mut Vec<Lint>,
) {
    let Some(source) = Source::read(compiler, file) else {
        return;
    };
    let at = compiler
        .src
        .fs
        .canonical(std::path::Path::new(&source.path));
    let meaning = crate::meaning_levels(&configs.at(&at), &at);

    if meaning.is_empty() {
        return;
    }

    let imports = crate::prepare_meaning(
        compiler,
        &meaning,
        state,
        module_facts,
        (file, &source),
        complete,
    );
    let suppressions = jaic::suppress::Suppressions::new(
        &source.text,
        &source.lexed.tokens,
        &source.lexed.comments,
        &source.parse.file,
    );
    let mut site = jaic::meaning::Site::new(
        compiler,
        &source.text,
        &source.parse.file,
        &source.lexed.tokens,
        &source.lexed.comments,
    );

    site.complete = complete;
    site.imports = imports;
    crate::run_meaning_rules(&meaning, &site, state, &suppressions, &source.path, out);
    let held = jaic::meaning::rules::unused_import::held_back(&site).then_some("unused_import");

    crate::judge_suppressions(
        &meaning,
        &suppressions,
        std::iter::empty(),
        held,
        complete,
        &source.path,
        out,
    );
}
