//! `jaic -doc_model` with the top-level `#insert`s of the library run: the model of a module
//! reads source and cannot know what an `#insert` declares, so a module that has a public one is
//! compiled once with its default module parameters and each insert's text goes back into the
//! model as source it declares.
use std::path::{Path, PathBuf};
use std::sync::Arc;

use crate::fxhash::HashMap;
use crate::ide::lint_compile::{CheckLimits, LintCompile, LintSetup};
use crate::ide::{IdeFacts, IdeRoot};
use crate::interp::SandboxHost;
use crate::project::{ProgramInputs, module_import};
use crate::sema::{Compiler, NativeFs, Options, ProgramSource, SharedFs};
use crate::shared::Shared;
use crate::source::FileId;
use crate::target::Target;

/// What compiling the module expanded.
struct Expanded {
    /// The text of each `#insert` that ran, by file and line.
    texts: HashMap<(PathBuf, usize), String>,
    /// Why the compile stopped, when it did.
    error: Option<String>,
}

fn canonical(path: &Path) -> PathBuf {
    crate::paths::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The line `at` is on in `text`, counting from 1.
fn line_of(text: &str, at: usize) -> usize {
    text[..at.min(text.len())].matches('\n').count() + 1
}

/// The path the model gives the text of `file`: the real file itself, or for text an `#insert`
/// made, the path of the `#insert` that made it (see `generated_path`).
fn place_of(compiler: &Compiler, file: FileId) -> Option<PathBuf> {
    let source = compiler.src.sources.try_get(file)?;

    if let Some(real) = source.path.as_file() {
        return Some(canonical(real));
    }

    let site = *compiler.src.insert_sites.get(&file)?;
    let at = compiler
        .ed
        .facts()
        .and_then(|f| f.insert_source(site))
        .map_or(site, |(span, _)| *span);
    let parent = place_of(compiler, at.file)?;
    let text = &compiler.src.sources.try_get(at.file)?.text;

    Some(crate::doc_comments::generated_path(
        &parent,
        line_of(text, at.start as usize),
    ))
}

/// The text of every `#insert` the module in `dir` runs when a program imports it without
/// module parameters, finding modules as a program of `inputs` does.
fn compile(dir: &Path, inputs: &ProgramInputs) -> Expanded {
    let fs: SharedFs = Arc::new(NativeFs);
    let entry = canonical(&crate::paths::module_entry(dir));
    let options = Options::for_program(&*fs, &entry, inputs);
    let Some((import, _)) = module_import(&entry, options.import_paths(), true, &|p| canonical(p))
    else {
        return Expanded {
            texts: HashMap::default(),
            error: Some(format!("{} is not a module", entry.display())),
        };
    };
    let mut sandbox = SandboxHost::with_files(fs.clone(), &dir.to_string_lossy());

    sandbox.foreign_refusal = Some("`jacket doc` does not run foreign code, so");
    let host = Shared::new(sandbox);
    let mut started = LintCompile::start(LintSetup {
        fs,
        options,
        host,
        observer: None,
        report: Box::new(|_, _| {}),
        // A documentation build must not depend on how fast the machine is.
        limits: CheckLimits::new(CheckLimits::DEFAULT_EVAL_STEPS, 0.0),
    });
    let compiler = &mut started.compiler;
    let mut facts = IdeFacts::new(vec![IdeRoot::under(canonical(dir)), IdeRoot::Virtual]);

    // The model parses what an insert made in full; it is not the bounded text of a hover.
    facts.keep_insert_text = true;
    compiler.ed.record(facts);
    let program = format!("{import}\nmain :: () {{}}\n");
    // An `#insert` that names something a metaprogram may still add waits for the end of the
    // program: only `finish_program` reports it, with its reason.
    let result = compiler
        .begin_sources(&[ProgramSource::String(program)])
        .and_then(|()| compiler.finish_program());
    let mut texts = HashMap::default();
    let inserted: Vec<_> = compiler.ed.facts().map_or_else(Vec::new, |f| {
        f.insert_source_list().map(|(_, v)| v.clone()).collect()
    });

    for (span, text) in inserted {
        if let Some(file) = place_of(compiler, span.file) {
            let line = compiler
                .src
                .sources
                .try_get(span.file)
                .map_or(1, |s| line_of(&s.text, span.start as usize));

            texts.insert((file, line), text);
        }
    }

    let error = result.err().map(|e| {
        let at = compiler
            .src
            .sources
            .try_get(e.span.file)
            .map_or_default(|s| {
                format!(" ({}:{})", s.path, line_of(&s.text, e.span.start as usize))
            });
        format!("{}{at}", e.message)
    });

    Expanded {
        texts,
        error,
    }
}

/// Where the documentation commands look for what a re-export or a doc link names: the import
/// folders, then the libraries' builds for this machine.
pub fn library_dirs(inputs: &ProgramInputs) -> Vec<PathBuf> {
    let host = Target::host();
    let platform = host.bindings_platform();

    inputs
        .extra
        .iter()
        .cloned()
        .chain(
            inputs
                .bindings
                .built
                .iter()
                .filter(|(at, _)| Some(at) == platform.as_ref())
                .map(|(_, built)| built.clone()),
        )
        .chain(crate::project::shipped_bindings_dir(&inputs.stdlib, host))
        .chain(crate::project::default_bindings_dir(&inputs.stdlib))
        .collect()
}

/// What `jaic -doc_model` prints for the library in `dir`, with the text of its public top-level
/// `#insert`s read as source. Compile-time code of the library runs in the compiler's sandbox,
/// once, and only for a library that has such an `#insert`.
pub fn model_json(dir: &Path, inputs: &ProgramInputs) -> String {
    let dir = canonical(dir);
    let inputs = ProgramInputs {
        stdlib: canonical(&inputs.stdlib),
        ..inputs.clone()
    };
    let stdlib = inputs.stdlib.clone();
    let import_dirs = library_dirs(&inputs);
    let mut expanded: Option<Expanded> = None;

    crate::doc_comments::model_json_expanding(&dir, &stdlib, &import_dirs, &mut |file, line| {
        let expanded = expanded.get_or_insert_with(|| {
            // Compiling needs a large stack, as `jaic` itself runs on.
            std::thread::scope(|scope| {
                std::thread::Builder::new()
                    .stack_size(1 << 30)
                    .spawn_scoped(scope, || compile(&dir, &inputs))
                    .ok()
                    .and_then(|worker| worker.join().ok())
                    .unwrap_or(Expanded {
                        texts: HashMap::default(),
                        error: Some("the compiler stopped unexpectedly".to_owned()),
                    })
            })
        });

        match expanded.texts.get(&(canonical(file), line)) {
            Some(text) => Ok(text.clone()),
            // Not reached: under an `#if` that is off for this system, or in a file the module
            // does not load.
            None => expanded.error.clone().map_or(Ok(String::new()), Err),
        }
    })
}
