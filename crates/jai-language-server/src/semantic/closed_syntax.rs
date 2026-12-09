//! The syntax diagnostics of the files a compile for the workspace's diagnostics read and no
//! buffer stands for, made beside the compile, on the worker that ran it: the editor's thread
//! would otherwise parse every closed file of a program again to report them.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jaic::source::FileId;

use crate::Limits;
use crate::analysis::Span;
use crate::document::DocumentUri;
use crate::model::Diagnostic;

/// Which files a compile makes the syntax diagnostics of: those under `scope` (the workspace's
/// folders), built under `limits`.
#[derive(Clone)]
pub(crate) struct SyntaxOf {
    pub(crate) scope: Vec<PathBuf>,
    pub(crate) limits: Limits,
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
        let built = crate::analysis::Analysis::build(text, &syntax, &uri, limits);

        ClosedSyntax {
            uri,
            stamp: super::text_hash(text.as_bytes()),
            diagnostics: built.diagnostics,
            loads: built.loads,
        }
    }

    /// Whether it was built from `text` read as `uri`.
    pub(crate) fn is_of(&self, uri: &DocumentUri, text: &str) -> bool {
        self.uri == *uri && self.stamp == super::text_hash(text.as_bytes())
    }
}

/// The closed files `compilers` read under `of.scope`, each built once, on the compiler's
/// thread pool; `open` are the buffers the compile was given.
pub(super) fn closed_syntax<'a>(
    compilers: impl Iterator<Item = &'a jaic::sema::Compiler>,
    open: &BTreeMap<PathBuf, Arc<[u8]>>,
    of: &SyntaxOf,
) -> BTreeMap<PathBuf, Arc<ClosedSyntax>> {
    let mut files: BTreeMap<&Path, &str> = BTreeMap::new();

    for compiler in compilers {
        for id in 0..compiler.src.sources.len() as u32 {
            let source = compiler.src.sources.get(FileId(id));

            if let Some(path) = source.path.as_file()
                && !open.contains_key(path)
                && of.scope.iter().any(|dir| path.starts_with(dir))
            {
                files.insert(path, &*source.text);
            }
        }
    }

    let files: Vec<(&Path, &str)> = files.into_iter().collect();
    let build = |n: usize| {
        let (path, text) = files[n];
        let uri = DocumentUri::from_path(path).ok()?;

        Some(Arc::new(ClosedSyntax::build(uri, text, of.limits)))
    };
    let built = if jaic::pool::threads() > 1 && files.len() > 1 {
        jaic::pool::units(files.len(), build, || {})
    } else {
        (0..files.len()).map(build).collect()
    };

    files
        .iter()
        .zip(built)
        .filter_map(|((path, _), built)| Some((path.to_path_buf(), built?)))
        .collect()
}
