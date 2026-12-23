//! What the lint rules read of a body, kept with the stored body and made again when a compile
//! takes it (`ide::marks`): the names it resolved to declarations of the program's own files,
//! the imports it went through, the calls whose results it discarded, and the variables it
//! declared. A body taken from the cache then tells the rules what lowering it would have.
use super::bodies::FileRef;
use crate::ide::marks::{Discard, MarkLog};
use crate::intern::Sym;
use crate::sema::scope::{Entity, EntityId, EntityKind, EntityState, ScopeKind};
use crate::sema::{Compiler, FileId, ProcId, Span};

/// A place in a file the body names, by the file's place in [`StoredMarks::files`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub struct MarkSpan {
    pub file: u32,
    pub start: u32,
    pub end: u32,
}

/// A declaration of a file of the program: the file, its name, and which of the declarations of
/// that name in the file's module or file scope it is (they are made in the order they are
/// written).
#[derive(Clone, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub enum MarkEntity {
    Declared {
        file: u32,
        name: String,
        ordinal: u32,
    },
    /// A variable the body declared: its place in [`StoredMarks::locals`].
    Local(u32),
}

/// A variable the body declared.
#[derive(Clone, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub struct MarkLocal {
    pub name: String,
    pub at: MarkSpan,
    pub used: bool,
}

/// An import the body went through: the one written at `at`, in the scope of its file or in the
/// scope of its file's module.
#[derive(Clone, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub struct MarkImport {
    pub at: MarkSpan,
    pub in_module: bool,
}

/// What the marks held of one body.
#[derive(Clone, Debug, PartialEq, Eq, jaic_codec::Codec)]
pub struct StoredMarks {
    /// What the compile kept: names and imports, calls to `@UseResult` procedures.
    pub uses: bool,
    pub results: bool,
    pub notes: bool,
    pub files: Vec<FileRef>,
    pub locals: Vec<MarkLocal>,
    pub names: Vec<(MarkSpan, Vec<MarkEntity>)>,
    pub imports: Vec<MarkImport>,
    pub discards: Vec<(MarkSpan, Discard)>,
}

/// The declarations of the program's files that a body can name, by file and name, in the order
/// they were made.
#[derive(Default)]
pub(in crate::sema) struct MarkIndex {
    upto: usize,
    by: crate::fxhash::HashMap<(FileId, Sym), Vec<EntityId>>,
}

impl Compiler {
    /// Runs `f` on the log of what the lint rules read of the body being lowered, when there is
    /// one.
    pub(crate) fn with_mark_log(&self, f: impl FnOnce(&mut MarkLog)) {
        if let Some(log) = self.pr.effects.last()
            && let Some(held) = log.marks.borrow_mut().as_mut()
        {
            f(held);
        }
    }

    /// Whether the file that declares `id` writes code that makes or rewrites declarations.
    pub(in crate::sema) fn body_is_shaped_by_metaprogram(&mut self, id: ProcId) -> bool {
        let owner = self.proc(id).generic.unwrap_or(id);
        let file = self.proc(owner).span.file;

        self.pr
            .program_files
            .get(&file)
            .and_then(|keys| keys.as_ref())
            .is_some_and(|keys| keys.meta)
    }

    /// Whether what a stored body holds of the marks is enough for this compile's.
    pub(in crate::sema) fn marks_enough(&self, stored: Option<&StoredMarks>) -> bool {
        match (self.marks_kept(), stored) {
            (None, _) => true,
            (Some(_), None) => false,
            (Some((uses, results, notes)), Some(m)) => {
                (m.uses || !uses) && (m.results || !results) && (m.notes || !notes)
            }
        }
    }

    /// Takes the declarations made since the index was last read into it.
    fn mark_index(&mut self) -> &crate::fxhash::HashMap<(FileId, Sym), Vec<EntityId>> {
        let from = self.pr.mark_index.upto;
        let to = self.ns.entities.len();

        for i in from..to {
            let e = &self.ns.entities[i];

            if matches!(e.kind, EntityKind::Local { .. })
                || !matches!(
                    self.scope(e.scope).kind,
                    ScopeKind::Module | ScopeKind::File
                )
                || !self.marks_cover(e.span.file)
            {
                continue;
            }

            let key = (e.span.file, e.name);

            self.pr
                .mark_index
                .by
                .entry(key)
                .or_default()
                .push(EntityId(i as u32));
        }

        self.pr.mark_index.upto = to;
        &self.pr.mark_index.by
    }

    /// The place of `file` in `files`, which it joins when it is new.
    fn mark_file(&mut self, files: &mut Vec<FileId>, file: FileId) -> u32 {
        if let Some(at) = files.iter().position(|f| *f == file) {
            return at as u32;
        }

        files.push(file);
        files.len() as u32 - 1
    }

    fn mark_span(&mut self, files: &mut Vec<FileId>, span: Span) -> MarkSpan {
        MarkSpan {
            file: self.mark_file(files, span.file),
            start: span.start,
            end: span.end,
        }
    }

    /// `log` as what a stored body keeps. `None` when something the body did cannot be kept: the
    /// body is then not stored.
    pub(in crate::sema) fn capture_marks(&mut self, log: MarkLog) -> Option<StoredMarks> {
        let (uses, results, notes) = self.marks_kept()?;

        // A note read by compile-time code while the body was lowered would not be read by a
        // replay of the body.
        if notes && self.marks_note_count() != log.notes_before {
            return None;
        }

        let mut files: Vec<FileId> = Vec::new();
        let mut locals = Vec::new();
        let mut local_ids: Vec<EntityId> = Vec::new();

        for i in log.entities_start..self.ns.entities.len() {
            let e = &self.ns.entities[i];

            if matches!(e.kind, EntityKind::Local { .. }) && self.marks_cover(e.span.file) {
                let (name, span, used) = (
                    e.name.to_string(),
                    e.span,
                    e.used.load(std::sync::atomic::Ordering::Relaxed),
                );

                locals.push(MarkLocal {
                    name,
                    at: self.mark_span(&mut files, span),
                    used,
                });
                local_ids.push(EntityId(i as u32));
            }
        }

        let mut names = Vec::new();

        for (span, ids) in &log.names {
            let mut entities = Vec::new();

            for &id in &**ids {
                if let Some(at) = local_ids.iter().position(|l| *l == id) {
                    entities.push(MarkEntity::Local(at as u32));
                    continue;
                }

                let e = self.entity(id);
                let (name, span) = (e.name, e.span);

                if matches!(e.kind, EntityKind::Local { .. }) {
                    return None;
                }

                let ordinal = self
                    .mark_index()
                    .get(&(span.file, name))?
                    .iter()
                    .position(|x| *x == id)? as u32;

                entities.push(MarkEntity::Declared {
                    file: self.mark_file(&mut files, span.file),
                    name: name.to_string(),
                    ordinal,
                });
            }

            names.push((self.mark_span(&mut files, *span), entities));
        }

        let mut imports = Vec::new();

        for &(scope, index) in &log.imports {
            let s = self.scope(scope);
            let span = s.imports[index].import.span;
            let in_module = match s.kind {
                ScopeKind::File => false,
                ScopeKind::Module => true,
                _ => return None,
            };

            if self.marks_cover(span.file) {
                imports.push(MarkImport {
                    at: self.mark_span(&mut files, span),
                    in_module,
                });
            }
        }

        let mut discards = Vec::new();

        for (span, discard) in &log.discards {
            discards.push((self.mark_span(&mut files, *span), *discard));
        }

        let mut refs = Vec::new();

        for file in &files {
            refs.push(self.file_ref(*file)?);
        }

        Some(StoredMarks {
            uses,
            results,
            notes,
            files: refs,
            locals,
            names,
            imports,
            discards,
        })
    }

    /// Makes what the stored `marks` of the body `id` held, as lowering it would have. `None`
    /// when something they name is not in this compile.
    pub(in crate::sema) fn replay_marks(&mut self, id: ProcId, marks: &StoredMarks) -> Option<()> {
        if !self.marks_enough(Some(marks)) {
            return None;
        }

        let mut files = Vec::new();

        for r in &marks.files {
            files.push(self.find_file(r)?);
        }

        let span_of = |s: &MarkSpan| -> Option<Span> {
            Some(Span {
                file: *files.get(s.file as usize)?,
                start: s.start,
                end: s.end,
            })
        };
        let scope = self.proc(id).scope;
        let mut locals = Vec::new();

        for local in &marks.locals {
            let entity = Entity {
                name: Sym::intern(&local.name),
                span: span_of(&local.at)?,
                scope,
                home: scope,
                exported: false,
                kind: EntityKind::Local {
                    ty: crate::sema::TypeId::VOID,
                    addr: crate::ir::Val(0),
                    depth: 0,
                },
                state: EntityState::Unresolved,
                file_private: false,
                untyped_const: false,
                own_type: false,
                complement: false,
                written: None,
                baked_argument: false,
                order: 0,
                used: std::sync::atomic::AtomicBool::new(local.used),
            };

            locals.push(EntityId(self.ns.entities.len() as u32));
            self.ns.entities.push(entity);
        }

        let mut named = Vec::new();

        for (span, entities) in &marks.names {
            let mut ids = Vec::new();

            for entity in entities {
                ids.push(match entity {
                    MarkEntity::Local(at) => *locals.get(*at as usize)?,
                    MarkEntity::Declared {
                        file,
                        name,
                        ordinal,
                    } => {
                        let file = *files.get(*file as usize)?;
                        let key = (file, Sym::intern(name));

                        *self.mark_index().get(&key)?.get(*ordinal as usize)?
                    }
                });
            }

            named.push((span_of(span)?, ids));
        }

        let mut imports = Vec::new();

        for import in &marks.imports {
            let at = span_of(&import.at)?;
            let file_scope = *self.ns.file_scopes.get(&at.file)?;
            let scope = if import.in_module {
                self.ns.modules[self.scope(file_scope).module.0 as usize].scope
            } else {
                file_scope
            };
            let index = self
                .scope(scope)
                .imports
                .iter()
                .position(|e| e.import.span == at)?;

            imports.push((scope, index));
        }

        let mut discards = Vec::new();

        for (span, discard) in &marks.discards {
            discards.push((span_of(span)?, *discard));
        }

        // The declarations a body named are resolved by naming them: the rules read what each
        // one is.
        for (_, ids) in &named {
            for &entity in ids {
                if !matches!(self.entity(entity).kind, EntityKind::Local { .. }) {
                    self.resolve_entity(entity).ok()?;
                }
            }
        }

        for (span, ids) in named {
            self.marks_named(span, &ids);
        }

        for (scope, index) in imports {
            self.marks_import_used(scope, index);
        }

        for (span, discard) in discards {
            self.marks_set_discard(span, discard);
        }

        Some(())
    }
}
