//! Which file each item of the compiler's growing tables holds the syntax of, so that a rebase
//! reads the items of the edited file rather than the whole of each table.
use super::filter_span;
use crate::sema::Compiler;
use crate::sema::scope::{Scope, ScopeKind, UsingEntry};
use crate::source::FileId;

/// The items of a table that only grows, by file, as runs of consecutive ids noted as the table
/// grows. An item's file is the one its spans were in when it was noted: only a rebase moves
/// spans to another file, and `relabel` follows it.
#[derive(Debug, Default)]
pub(crate) struct FileRuns {
    /// The first id of each run, and its file: `None` for items of no one file, which every
    /// rebase reads.
    runs: Vec<(u32, Option<FileId>)>,
    /// Items that hold spans of other files than their own, and each such file.
    also: Vec<(u32, FileId)>,
    /// How many items are noted.
    len: u32,
}

impl FileRuns {
    /// Notes the items from the last one noted up to `len`: `files` gives an item's file and
    /// adds the other files it holds spans of.
    fn grow(
        &mut self,
        len: usize,
        mut files: impl FnMut(usize, &mut Vec<FileId>) -> Option<FileId>,
    ) {
        // A table that shrank was made anew.
        if len < self.len as usize {
            *self = Self::default();
        }

        let mut also = Vec::new();

        for id in self.len as usize..len {
            let file = files(id, &mut also);

            if self.runs.last().is_none_or(|&(_, f)| f != file) {
                self.runs.push((id as u32, file));
            }

            also.sort_unstable();
            also.dedup();

            for other in also.drain(..).filter(|&a| Some(a) != file) {
                self.also.push((id as u32, other));
            }
        }

        self.len = len as u32;
    }

    /// Notes that item `id` holds spans of `file` as well.
    fn note_also(&mut self, id: u32, file: FileId) {
        if !self.also.contains(&(id, file)) {
            self.also.push((id, file));
        }
    }

    /// The ids of the items of the files `take` takes, and of no one file, in order.
    fn ids(&self, take: &dyn Fn(FileId) -> bool) -> Vec<usize> {
        let mut ids = Vec::new();

        for (i, &(start, file)) in self.runs.iter().enumerate() {
            if file.is_none_or(take) {
                let end = self.runs.get(i + 1).map_or(self.len, |next| next.0);

                ids.extend(start as usize..end as usize);
            }
        }

        let before = ids.len();

        ids.extend(
            self.also
                .iter()
                .filter(|(_, file)| take(*file))
                .map(|&(id, _)| id as usize),
        );

        if ids.len() > before {
            ids.sort_unstable();
            ids.dedup();
        }

        ids
    }

    /// The spans of the files `of` takes moved to `file`.
    fn relabel(&mut self, of: &dyn Fn(FileId) -> bool, file: FileId) {
        let runs = std::mem::take(&mut self.runs);

        for (start, mut f) in runs {
            if f.is_some_and(of) {
                f = Some(file);
            }

            if self.runs.last().is_none_or(|&(_, last)| last != f) {
                self.runs.push((start, f));
            }
        }

        for (_, f) in &mut self.also {
            if of(*f) {
                *f = file;
            }
        }
    }
}

/// The runs of the tables a rebase reads by file.
#[derive(Debug, Default)]
pub(crate) struct RebaseRuns {
    entities: FileRuns,
    scopes: FileRuns,
    procs: FileRuns,
    structs: FileRuns,
    enums: FileRuns,
}

/// The items of each table a rebase reads.
#[derive(Debug, Default)]
pub(super) struct RebaseIds {
    pub entities: Vec<usize>,
    pub scopes: Vec<usize>,
    pub procs: Vec<usize>,
    pub structs: Vec<usize>,
    pub enums: Vec<usize>,
}

impl RebaseRuns {
    /// Notes that struct `s` has a field written in `file`, which is not the file of the
    /// struct (a member `#add_context` adds to the `Context`).
    pub(crate) fn note_struct_file(&mut self, s: u32, file: FileId) {
        self.structs.note_also(s, file);
    }
}

impl Compiler {
    /// The items of the files `take` takes, after noting what the tables grew by.
    pub(super) fn rebase_ids(&mut self, take: &dyn Fn(FileId) -> bool) -> RebaseIds {
        let Some(facts) = self.ed.facts_mut() else {
            return RebaseIds::default();
        };
        let runs = &mut facts.rebase_runs;
        let (ns, pr) = (&self.ns, &self.pr);
        let types = &self.ty.types;

        runs.entities
            .grow(ns.entities.len(), |i, _| Some(ns.entities[i].span.file));
        runs.scopes
            .grow(ns.scopes.len(), |i, also| scope_files(&ns.scopes, i, also));
        runs.procs.grow(pr.procs.len(), |i, also| {
            let p = &pr.procs[i];

            also.push(p.span.file);
            Some(p.lit.header.span.file)
        });
        runs.structs
            .grow(types.structs.len(), |i, _| Some(types.structs[i].span.file));
        runs.enums
            .grow(types.enums.len(), |i, _| Some(types.enums[i].span.file));

        RebaseIds {
            entities: runs.entities.ids(take),
            scopes: runs.scopes.ids(take),
            procs: runs.procs.ids(take),
            structs: runs.structs.ids(take),
            enums: runs.enums.ids(take),
        }
    }

    /// After a rebase moved the spans of the files `of` takes to `file`.
    pub(super) fn relabel_rebase_runs(&mut self, of: &dyn Fn(FileId) -> bool, file: FileId) {
        if let Some(facts) = self.ed.facts_mut() {
            let runs = &mut facts.rebase_runs;

            for table in [
                &mut runs.entities,
                &mut runs.scopes,
                &mut runs.procs,
                &mut runs.structs,
                &mut runs.enums,
            ] {
                table.relabel(of, file);
            }
        }
    }
}

/// A scope's file: that of the source it is written in, `None` for the root, modules and files,
/// which take syntax from any file of their module (a module's anonymous imports, a file's
/// inserted items). Adds the files of the spans it holds already, such as a polymorphic
/// struct's parameters' instantiation site.
fn scope_files(
    scopes: &crate::sema::chunked::Chunked<Scope>,
    id: usize,
    also: &mut Vec<FileId>,
) -> Option<FileId> {
    let scope = &scopes[id];

    if matches!(
        scope.kind,
        ScopeKind::Root | ScopeKind::Module | ScopeKind::File
    ) {
        return None;
    }

    also.extend(scope.using_sites.iter().map(|(_, s)| s.file));
    also.extend(scope.imports.iter().map(|e| e.import.span.file));
    also.extend(scope.pending.iter().map(|p| p.stmt.span.file));

    for entry in &scope.usings {
        using_files(entry, also);
    }

    let mut at = scope;

    loop {
        if let Some(file) = at.file {
            return Some(file);
        }

        at = &scopes[at.parent?.0 as usize];
    }
}

/// Adds the files of the filters a `using` entry holds.
fn using_files(entry: &UsingEntry, also: &mut Vec<FileId>) {
    match entry {
        UsingEntry::Place {
            ..
        }
        | UsingEntry::Type(_) => {}
        UsingEntry::Module(_, filter) => {
            also.extend(filter.as_deref().and_then(filter_span).map(|s| s.file));
        }
        UsingEntry::Filtered(inner, filter) => {
            using_files(inner, also);
            also.extend(filter_span(filter).map(|s| s.file));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn runs_find_a_files_items_and_follow_a_rebase() {
        let files = [Some(0), Some(0), Some(1), None, Some(2), Some(0)];
        let mut runs = FileRuns::default();

        runs.grow(files.len(), |i, also| {
            also.extend((i == 2).then_some(FileId(0)));
            files[i].map(FileId)
        });

        // Items of no one file come with every file's.
        assert_eq!(runs.ids(&|f| f == FileId(0)), [0, 1, 2, 3, 5]);
        assert_eq!(runs.ids(&|f| f == FileId(2)), [3, 4]);

        // A rebase moved file 2's spans to file 1.
        runs.relabel(&|f| f == FileId(2), FileId(1));
        assert_eq!(runs.ids(&|f| f == FileId(1)), [2, 3, 4]);
        assert_eq!(runs.ids(&|f| f == FileId(2)), [3]);
    }
}
