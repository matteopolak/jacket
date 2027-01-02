//! The library declarations a module passes on (`using Bindings :: #import
//! "Extensions/Bindings/<Name>";`). They have no page of their own, so the module that hands them
//! to programs documents them, after its own names, which hide theirs.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use super::super::forward::Files;
use crate::ast::{Import, ImportSource, UsingFilter};
use crate::fxhash::{HashMap, HashSet};
use crate::parser::ide_facts::Visibility;

/// Where the declarations of libraries are imported from.
const DECLARATIONS: &str = "Extensions/Bindings/";

#[derive(Default)]
pub(super) struct Reexports {
    waiting: VecDeque<PathBuf>,
    /// The filter each file's names go through, those of the files it loads included.
    filters: HashMap<PathBuf, UsingFilter>,
    /// The names of the module itself, known once its own files are read.
    own: Option<HashSet<String>>,
}

impl Reexports {
    /// Keeps `import`, written in a file of `base`, when it passes a library's declarations on.
    pub(super) fn note(
        &mut self,
        files: &Files,
        base: &Path,
        import: &Import,
        visibility: Visibility,
    ) {
        let ImportSource::Module(name) = &import.source else {
            return;
        };

        if visibility == Visibility::Export
            && name.starts_with(DECLARATIONS)
            && let Some(filter) = &import.using
            && let Some(file) = files.imported(base, &import.source)
        {
            self.filters.insert(file.clone(), filter.clone());
            self.waiting.push_back(file);
        }
    }

    /// `loaded` is part of the declarations `file` is part of.
    pub(super) fn loads(&mut self, file: &Path, loaded: &[PathBuf]) {
        if let Some(filter) = self.filters.get(file).cloned() {
            for path in loaded {
                self.filters
                    .insert(crate::module_files::canonical(path), filter.clone());
            }
        }
    }

    /// The next file of declarations, once the module's own files, which declared `names`, are
    /// read.
    pub(super) fn next(&mut self, names: &[String]) -> Option<PathBuf> {
        let file = self.waiting.pop_front()?;

        self.own
            .get_or_insert_with(|| names.iter().cloned().collect());
        Some(file)
    }

    /// Whether a program that imports the module sees `name` of `file` under that name.
    pub(super) fn shows(&self, file: &Path, name: &str) -> bool {
        let Some(filter) = self.filters.get(file) else {
            return true;
        };
        let listed = |names: &[crate::ast::Ident]| names.iter().any(|n| n.name.as_str() == name);

        !self.own.as_ref().is_some_and(|own| own.contains(name))
            && match filter {
                UsingFilter::None | UsingFilter::NoParameters => true,
                UsingFilter::Only(names) => listed(names),
                UsingFilter::Except(names) => !listed(names),
                UsingFilter::Map(_)
                | UsingFilter::Computed {
                    ..
                } => false,
            }
    }
}
