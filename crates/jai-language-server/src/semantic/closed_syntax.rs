//! The syntax diagnostics of the workspace files a compile read and no buffer stands for, made
//! beside every compile, on the worker that ran it: the editor's thread would otherwise parse
//! every closed file of a program again to report them. A file's are made again only when its
//! text changed.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use jaic::fxhash::HashMap;
use jaic::source::FileId;

use crate::Limits;
use crate::analysis::Span;
use crate::document::DocumentUri;
use crate::model::Diagnostic;

/// Which files a compile makes the syntax diagnostics of: those under the workspace's folders
/// (with none, under its entry's folder), built under `limits`.
#[derive(Clone)]
pub(crate) struct SyntaxOf {
    pub(crate) folders: Vec<PathBuf>,
    pub(crate) limits: Limits,
    /// What the compiles made, by file, taken again while the file's text is the same.
    pub(super) made: Arc<Mutex<HashMap<PathBuf, Arc<ClosedSyntax>>>>,
}

impl SyntaxOf {
    pub(crate) fn new(limits: Limits) -> Self {
        SyntaxOf {
            folders: Vec::new(),
            limits,
            made: Arc::default(),
        }
    }

    /// The folders whose files a compile of `root` makes them of.
    pub(crate) fn scope<'a>(&'a self, root: &'a Path) -> Vec<&'a Path> {
        if self.folders.is_empty() {
            root.parent().into_iter().collect()
        } else {
            self.folders.iter().map(PathBuf::as_path).collect()
        }
    }
}

/// What `Analysis::build` finds in a closed file's text without the session: its syntax
/// diagnostics and its `#load`s, for the text whose `text_hash` is `stamp`, read as `uri`.
pub(crate) struct ClosedSyntax {
    uri: DocumentUri,
    stamp: u64,
    pub(crate) diagnostics: Vec<Diagnostic>,
    pub(crate) loads: Vec<(DocumentUri, Span)>,
}

impl ClosedSyntax {
    /// `text`, read as `uri`, built under `limits`.
    pub(crate) fn build(uri: DocumentUri, text: &str, limits: Limits) -> Self {
        let syntax = jaic::parser::Syntax::new(FileId(0), text);
        let key = super::text_key(text);
        let built = crate::analysis::Analysis::build(text, key, &syntax, &uri, limits);

        ClosedSyntax {
            uri,
            stamp: key.0,
            diagnostics: built.diagnostics,
            loads: built.loads,
        }
    }

    /// Whether it was built from `text` read as `uri`.
    pub(crate) fn is_of(&self, uri: &DocumentUri, text: &str) -> bool {
        self.uri == *uri && self.stamp == super::text_hash(text.as_bytes())
    }
}

/// The closed files `compilers` read in `of`'s scope for the entry `root`: those whose text an
/// earlier compile had are taken from it, the rest built on the compiler's thread pool. `open`
/// are the buffers the compile was given.
pub(super) fn closed_syntax<'a>(
    compilers: impl Iterator<Item = &'a jaic::sema::Compiler>,
    open: &BTreeMap<PathBuf, Arc<[u8]>>,
    root: &Path,
    of: &SyntaxOf,
) -> BTreeMap<PathBuf, Arc<ClosedSyntax>> {
    let scope = of.scope(root);
    let mut files: BTreeMap<&Path, &str> = BTreeMap::new();

    for compiler in compilers {
        for id in 0..compiler.src.sources.len() as u32 {
            let source = compiler.src.sources.get(FileId(id));

            if let Some(path) = source.path.as_file()
                && !open.contains_key(path)
                && scope.iter().any(|dir| path.starts_with(dir))
            {
                files.insert(path, &*source.text);
            }
        }
    }

    let mut found = BTreeMap::new();
    let mut missing = Vec::new();
    let made = of.made.lock().unwrap_or_else(PoisonError::into_inner);

    for (path, text) in files {
        let Ok(uri) = DocumentUri::from_path(path) else {
            continue;
        };

        match made.get(path).filter(|made| made.is_of(&uri, text)) {
            Some(made) => {
                found.insert(path.to_path_buf(), Arc::clone(made));
            }
            None => missing.push((path, uri, text)),
        }
    }

    drop(made);
    let build = |n: usize| {
        let (_, uri, text) = &missing[n];

        Some(Arc::new(ClosedSyntax::build(uri.clone(), text, of.limits)))
    };
    let built: Vec<Option<Arc<ClosedSyntax>>> = if jaic::pool::threads() > 1 && missing.len() > 1 {
        jaic::pool::units(missing.len(), build, || {})
    } else {
        (0..missing.len()).map(build).collect()
    };
    let mut made = of.made.lock().unwrap_or_else(PoisonError::into_inner);

    for ((path, ..), built) in missing.iter().zip(built) {
        if let Some(built) = built {
            made.insert(path.to_path_buf(), Arc::clone(&built));
            found.insert(path.to_path_buf(), built);
        }
    }

    found
}
