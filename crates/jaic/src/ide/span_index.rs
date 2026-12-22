//! Lookups by source span over what the analysis recorded, built per document on first use.
//!
//! Each query below answers from a map that is filled the first time any query of its kind is
//! asked about a document, and kept until the record changes. Features ask by the span of the
//! syntax they hold:
//!
//! - [`Compiler::ide_entities_at`]: what a name (a use) resolved to;
//! - [`Compiler::ide_locals_declared_at`]: the variables a span declares;
//! - [`Compiler::ide_procs_with_header`]: the procedures made from a header;
//! - [`Compiler::ide_uses_of_proc`] and [`Compiler::ide_procs_named_at`]: where procedures are
//!   named, and the reverse;
//! - [`Compiler::ide_body_is_clean`]: whether a procedure body checked to the end in every
//!   instance.
//!
//! A document is a file with the segments of its replaced bodies (`Compiler::ide_replace_body`).
//! A body checked again (`ide_recheck_body`) or a file whose spans moved (`ide_rebase_file`)
//! drops the maps of the documents the change touched and keeps the others; any other change
//! (a different count of references, entities or procedures, or a sketch beginning) drops them
//! all.
//!
//! All of them leave out what sketches recorded (`IdeFacts::sketch_runs`): those
//! references, entities and procedures have stand-in types, which say nothing about the
//! program. This is the one place that rule is applied to these lookups.
use std::ops::{Deref, Range};
use std::sync::{Arc, OnceLock};

use super::{IdeRef, IdeWhat, Owner, SketchMark};
use crate::fxhash::{HashMap, HashSet};
use crate::sema::procs::{BodyState, ProcInfo};
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved};
use crate::sema::{Compiler, ProcId, Value};
use crate::source::{FileId, Span};

/// The state of the record the maps were brought up to.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    refs: usize,
    entities: usize,
    procs: usize,
    sketched: bool,
}

/// The maps of one document, each built on first use.
struct Sections {
    /// The document's file and the segments of its replaced bodies.
    files: Vec<FileId>,
    entities: Vec<EntityId>,
    procs: Vec<ProcId>,
    idents: OnceLock<Map<Span, EntityId>>,
    locals: OnceLock<Map<Span, EntityId>>,
    headers: OnceLock<Map<Span, ProcId>>,
    named: OnceLock<Map<Span, ProcId>>,
    bodies: OnceLock<Map<Span, ProcId>>,
}

/// Values by key, in two arrays sorted by key: the values of one key sit together, in the
/// order they were given. Two allocations whatever the size, so the index of a large program
/// is built, kept and dropped as a few blocks rather than one per key.
#[derive(PartialEq)]
struct Map<K, V> {
    keys: Box<[K]>,
    values: Arc<[V]>,
}

impl<K: Ord + Copy, V> Map<K, V> {
    fn grouped(pairs: impl IntoIterator<Item = (K, V)>) -> Self {
        let mut pairs: Vec<(K, V)> = pairs.into_iter().collect();

        pairs.sort_by_key(|&(k, _)| k);

        let (keys, values): (Vec<K>, Vec<V>) = pairs.into_iter().unzip();

        Map {
            keys: keys.into(),
            values: values.into(),
        }
    }

    fn get(&self, key: &K) -> Found<V> {
        let start = self.keys.partition_point(|k| k < key);
        let end = self.keys.partition_point(|k| k <= key);

        Found((start < end).then(|| (self.values.clone(), start..end)))
    }
}

/// The entities and procedures of each document, listed once and extended as more are made.
#[derive(Default)]
struct Members {
    of: HashMap<FileId, (Vec<EntityId>, Vec<ProcId>)>,
    /// How many entities and procedures are listed: the first ones made.
    entities: usize,
    procs: usize,
}

impl Members {
    fn extend(&mut self, c: &Compiler) {
        for (i, e) in c.ns.entities.iter().enumerate().skip(self.entities) {
            let doc = c.ide_doc(e.span.file);

            self.of.entry(doc).or_default().0.push(EntityId(i as u32));
        }

        for (i, p) in c.pr.procs.iter().enumerate().skip(self.procs) {
            for doc in proc_docs(c, p) {
                self.of.entry(doc).or_default().1.push(ProcId(i as u32));
            }
        }

        (self.entities, self.procs) = (c.ns.entities.len(), c.pr.procs.len());
    }
}

/// The documents of a procedure's header and body.
fn proc_docs(c: &Compiler, p: &ProcInfo) -> impl Iterator<Item = FileId> {
    let header = c.ide_doc(p.lit.header.span.file);
    let body = p.lit.body_span().map(|span| c.ide_doc(span.file));

    std::iter::once(header).chain(body.filter(|&body| body != header))
}

/// Where procedures are named, for the whole program: the names as they stood when `base` was
/// built, but those of the documents changed since, which `fresh` has as they are now.
#[derive(Default)]
struct Uses {
    base: OnceLock<Arc<Map<ProcId, Span>>>,
    stale: HashSet<FileId>,
    fresh: OnceLock<Map<ProcId, Span>>,
}

impl Uses {
    /// What is kept once `docs` changed.
    fn forget(&self, docs: &HashSet<FileId>) -> Self {
        let Some(base) = self.base.get() else {
            return Self::default();
        };

        // The changed documents name as many procedures as half the program: building it all
        // again costs about as much as keeping them apart.
        if self
            .fresh
            .get()
            .is_some_and(|fresh| 2 * fresh.keys.len() > base.keys.len())
        {
            return Self::default();
        }

        Uses {
            base: base.clone().into(),
            stale: self.stale.union(docs).copied().collect(),
            fresh: OnceLock::new(),
        }
    }
}

#[derive(Default)]
pub(super) struct SpanIndex {
    key: Option<Key>,
    docs: HashMap<FileId, Arc<Sections>>,
    members: Option<Members>,
    uses: Arc<Uses>,
}

impl SpanIndex {
    /// The record changed only in `docs`, and is now at `key`.
    fn forget(&mut self, c: &Compiler, docs: &HashSet<FileId>, key: Key) {
        self.key = Some(key);
        self.docs.retain(|doc, _| !docs.contains(doc));

        if let Some(members) = &mut self.members {
            members.extend(c);
        }

        self.uses = self.uses.forget(docs).into();
    }
}

/// Where the index stood before a change it can follow (see `Compiler::ide_index_mark`).
pub(crate) struct IndexMark {
    key: Key,
    /// The references left once the owner's are taken back.
    stays: usize,
    /// The documents of the owner's references.
    docs: HashSet<FileId>,
}

/// What a lookup found: a view of the index that stays valid whatever is asked next.
pub struct Found<V>(Option<(Arc<[V]>, Range<usize>)>);

impl<V> Default for Found<V> {
    fn default() -> Self {
        Found(None)
    }
}

impl<V> Deref for Found<V> {
    type Target = [V];

    fn deref(&self) -> &[V] {
        self.0
            .as_ref()
            .map_or(&[], |(values, range)| &values[range.clone()])
    }
}

/// Whether the analysis records each file, asked once per file.
#[derive(Default)]
struct Wanted(HashMap<FileId, bool>);

impl Wanted {
    fn has(&mut self, c: &Compiler, file: FileId) -> bool {
        *self.0.entry(file).or_insert_with(|| {
            // The checker has already asked about most files.
            let known = c.ed.facts().and_then(|ide| ide.wanted.get(&file).copied());
            known.unwrap_or_else(|| c.ide_wants_now(file))
        })
    }
}

/// What sketches recorded: the references, entities and procedures of each run.
#[derive(Clone)]
struct Sketched(Vec<(SketchMark, SketchMark)>);

impl Sketched {
    /// The references of `refs` no sketch recorded.
    fn refs<'a, T>(&self, refs: &'a [T]) -> impl Iterator<Item = &'a T> + use<'a, T> {
        let mut from = 0;
        let mut kept: Vec<&'a [T]> = Vec::new();

        for (start, end) in &self.0 {
            let (start, end) = (start.refs.min(refs.len()), end.refs.min(refs.len()));

            kept.push(&refs[from.min(start)..start]);
            from = from.max(end);
        }

        kept.push(&refs[from.min(refs.len())..]);
        kept.into_iter().flatten()
    }

    fn holds_ref(&self, at: usize) -> bool {
        self.0
            .iter()
            .any(|(from, to)| (from.refs..to.refs).contains(&at))
    }

    fn holds_entity(&self, id: EntityId) -> bool {
        self.0
            .iter()
            .any(|(from, to)| (from.entities..to.entities).contains(&(id.0 as usize)))
    }

    fn holds_proc(&self, id: ProcId) -> bool {
        self.0
            .iter()
            .any(|(from, to)| (from.procs..to.procs).contains(&(id.0 as usize)))
    }
}

impl Compiler {
    /// The document `file` is part of: the file a segment is of, or `file` itself.
    fn ide_doc(&self, file: FileId) -> FileId {
        self.src
            .sources
            .try_get(file)
            .and_then(crate::source::SourceFile::segment_of)
            .map_or(file, |segment| segment.of)
    }

    /// The state of the record, with what sketches recorded (an empty range at the end of the
    /// record when none has run). `None` when nothing is being recorded.
    fn ide_index_key(&self) -> Option<(Key, Sketched)> {
        let ide = self.ed.facts()?;
        let key = Key {
            refs: ide.refs.len(),
            entities: self.ns.entities.len(),
            procs: self.pr.procs.len(),
            sketched: !ide.sketch_runs.is_empty(),
        };
        let end = SketchMark {
            refs: key.refs,
            entities: key.entities,
            procs: key.procs,
        };
        let mark = Sketched(
            ide.sketch_runs
                .iter()
                .map(|run| (run.from, run.to.unwrap_or(end)))
                .collect(),
        );

        Some((key, mark))
    }

    /// The index brought up to the record as it stands: emptied when the record changed in a
    /// way it did not follow.
    fn ide_index(&self) -> Option<(std::cell::RefMut<'_, SpanIndex>, Sketched)> {
        let (key, mark) = self.ide_index_key()?;
        let mut index = self.ed.index.borrow_mut();

        if index.key != Some(key) {
            *index = SpanIndex {
                key: Some(key),
                ..SpanIndex::default()
            };
        }

        Some((index, mark))
    }

    /// The maps of the document of `file`.
    fn ide_sections(&self, file: FileId) -> Option<(Arc<Sections>, Sketched)> {
        let (mut index, mark) = self.ide_index()?;
        let doc = self.ide_doc(file);
        let SpanIndex {
            docs,
            members,
            ..
        } = &mut *index;
        let sections = docs.entry(doc).or_insert_with(|| {
            let members = members.get_or_insert_with(|| {
                let mut members = Members::default();

                members.extend(self);
                members
            });

            self.ide_doc_sections(doc, members).into()
        });

        Some((sections.clone(), mark))
    }

    /// Empty maps for `doc`, of the members `members` lists for it.
    fn ide_doc_sections(&self, doc: FileId, members: &Members) -> Sections {
        let (entities, procs) = members.of.get(&doc).cloned().unwrap_or_default();
        let segments = (0..self.src.sources.len() as u32)
            .map(FileId)
            .filter(|&id| id != doc && self.ide_doc(id) == doc);

        Sections {
            files: std::iter::once(doc).chain(segments).collect(),
            entities,
            procs,
            idents: OnceLock::new(),
            locals: OnceLock::new(),
            headers: OnceLock::new(),
            named: OnceLock::new(),
            bodies: OnceLock::new(),
        }
    }

    /// Taken before `owner`'s facts are taken back (any owner's, with `None`) and more are
    /// recorded, for `ide_index_follow`. `None` when the index is not up to the record.
    pub(crate) fn ide_index_mark(&self, owner: Option<Owner>) -> Option<IndexMark> {
        let (key, _) = self.ide_index_key()?;

        if self.ed.index.borrow().key != Some(key) {
            return None;
        }

        let mut mark = IndexMark {
            key,
            stays: key.refs,
            docs: HashSet::default(),
        };

        if let (Some(owner), Some(ide)) = (owner, self.ed.facts()) {
            for r in ide.refs.of(owner) {
                mark.stays -= 1;
                mark.docs.insert(self.ide_doc(r.span.file));
            }
        }

        Some(mark)
    }

    /// The record changed since `mark`: the owner's facts were taken back, what is recorded
    /// after them was added, and `docs` changed besides. Only the maps of the documents that
    /// touches are dropped.
    pub(crate) fn ide_index_follow(
        &mut self,
        mark: Option<IndexMark>,
        docs: impl IntoIterator<Item = FileId>,
    ) {
        let followed = mark.zip(self.ide_index_key()).filter(|(mark, (key, _))| {
            key.sketched == mark.key.sketched
                && key.refs >= mark.stays
                && key.entities >= mark.key.entities
                && key.procs >= mark.key.procs
        });
        let (Some((mark, (key, _))), Some(ide)) = (followed, self.ed.facts()) else {
            *self.ed.index.get_mut() = SpanIndex::default();
            return;
        };
        let mut touched = mark.docs;
        let doc = |span: Span| self.ide_doc(span.file);

        touched.extend(docs.into_iter().map(|file| self.ide_doc(file)));
        touched.extend(ide.refs[mark.stays..].iter().map(|r| doc(r.span)));
        touched.extend(
            self.ns
                .entities
                .iter_from(mark.key.entities)
                .map(|e| doc(e.span)),
        );

        for p in &self.pr.procs[mark.key.procs..] {
            touched.extend(proc_docs(self, p));
        }

        let mut index = std::mem::take(self.ed.index.get_mut());

        index.forget(self, &touched, key);
        #[cfg(debug_assertions)]
        self.ide_index_verify(&index);
        *self.ed.index.get_mut() = index;
    }

    /// The entities the name at `span` (a use, not a declaration) resolved to: several when a
    /// polymorphic body was checked once per instance.
    pub fn ide_entities_at(&self, span: Span) -> Found<EntityId> {
        let Some((sections, mark)) = self.ide_sections(span.file) else {
            return Found(None);
        };

        sections
            .idents
            .get_or_init(|| self.ide_idents(&sections, &mark))
            .get(&span)
    }

    fn ide_idents(&self, sections: &Sections, mark: &Sketched) -> Map<Span, EntityId> {
        let mut seen: HashSet<(Span, EntityId)> = HashSet::default();
        let mut pairs: Vec<(Span, EntityId)> = Vec::new();

        for (_, r) in self.ide_doc_refs(sections, mark) {
            if let (false, IdeWhat::Entity(e)) = (r.decl, &r.what)
                && seen.insert((r.span, *e))
            {
                pairs.push((r.span, *e));
            }
        }

        Map::grouped(pairs)
    }

    /// The references of the document of `sections` no sketch recorded.
    fn ide_doc_refs<'a>(
        &'a self,
        sections: &'a Sections,
        mark: &Sketched,
    ) -> impl Iterator<Item = (usize, &'a IdeRef)> {
        self.ed.facts().into_iter().flat_map(move |ide| {
            ide.refs
                .in_files(|file| sections.files.contains(&file))
                .filter(move |&(at, _)| !mark.holds_ref(at))
        })
    }

    /// The runtime variables (locals, parameters, loop variables) declared at `span`: a local's
    /// name, a parameter's whole declaration, a loop's whole statement. Only files the analysis
    /// records are indexed.
    pub fn ide_locals_declared_at(&self, span: Span) -> Found<EntityId> {
        let Some((sections, mark)) = self.ide_sections(span.file) else {
            return Found(None);
        };

        sections
            .locals
            .get_or_init(|| self.ide_locals(&sections, &mark))
            .get(&span)
    }

    fn ide_locals(&self, sections: &Sections, mark: &Sketched) -> Map<Span, EntityId> {
        let mut wanted = Wanted::default();

        Map::grouped(
            sections
                .entities
                .iter()
                .filter(|&&id| !mark.holds_entity(id))
                .map(|&id| (id, self.entity(id)))
                .filter(|(_, e)| {
                    matches!(e.kind, EntityKind::Local { .. })
                        && sections.files.contains(&e.span.file)
                        && wanted.has(self, e.span.file)
                })
                .map(|(id, e)| (e.span, id)),
        )
    }

    /// The procedures made from the header at `span` (instances of a polymorphic one share it).
    /// Only files the analysis records are indexed.
    pub fn ide_procs_with_header(&self, span: Span) -> Found<ProcId> {
        let Some((sections, mark)) = self.ide_sections(span.file) else {
            return Found(None);
        };

        sections
            .headers
            .get_or_init(|| self.ide_doc_procs(&sections, &mark, |p| Some(p.lit.header.span)))
            .get(&span)
    }

    /// The procedures of the document of `sections` no sketch made, by the span `at` gives
    /// each, when it is in a file the analysis records.
    fn ide_doc_procs(
        &self,
        sections: &Sections,
        mark: &Sketched,
        at: impl Fn(&ProcInfo) -> Option<Span>,
    ) -> Map<Span, ProcId> {
        let mut wanted = Wanted::default();

        Map::grouped(sections.procs.iter().filter_map(|&id| {
            let span = at(self.proc(id))?;

            (!mark.holds_proc(id)
                && sections.files.contains(&span.file)
                && wanted.has(self, span.file))
            .then_some((span, id))
        }))
    }

    /// Every (span, procedure) pair where one of `refs` names a procedure, in their order.
    fn ide_proc_names<'a>(
        &self,
        refs: impl IntoIterator<Item = &'a IdeRef>,
    ) -> Vec<(Span, ProcId)> {
        let mut pairs: Vec<(Span, ProcId)> = Vec::new();

        for r in refs.into_iter().filter(|r| !r.decl) {
            let named: Vec<ProcId> = match &r.what {
                IdeWhat::Procs(ps) => ps.clone(),
                IdeWhat::Entity(e) => match &self.entity(*e).state {
                    EntityState::Done(
                        Resolved::Proc(p)
                        | Resolved::Const {
                            value: Value::Proc(p),
                            ..
                        },
                    ) => vec![*p],
                    EntityState::Done(Resolved::ProcSet(ps)) => ps.clone(),
                    _ => Vec::new(),
                },
                _ => Vec::new(),
            };

            pairs.extend(named.into_iter().map(|p| (r.span, p)));
        }

        pairs
    }

    /// Where `proc` is named in the recorded files: by document, in the order recorded in each.
    pub fn ide_uses_of_proc(&self, proc: ProcId) -> Vec<Span> {
        let Some((index, mark)) = self.ide_index() else {
            return Vec::new();
        };
        let uses = index.uses.clone();

        drop(index);
        self.ide_uses_in(&uses, &mark, proc)
    }

    fn ide_uses_in(&self, uses: &Uses, mark: &Sketched, proc: ProcId) -> Vec<Span> {
        let Some(ide) = self.ed.facts() else {
            return Vec::new();
        };
        let base = uses.base.get_or_init(|| {
            let names = self.ide_proc_names(mark.refs(&ide.refs));

            Map::grouped(names.into_iter().map(|(s, p)| (p, s))).into()
        });
        let fresh = uses.fresh.get_or_init(|| {
            let refs = ide
                .refs
                .in_files(|file| uses.stale.contains(&self.ide_doc(file)))
                .filter(|&(at, _)| !mark.holds_ref(at))
                .map(|(_, r)| r);

            Map::grouped(self.ide_proc_names(refs).into_iter().map(|(s, p)| (p, s)))
        });
        let kept = base.get(&proc);
        let kept = kept
            .iter()
            .filter(|span| !uses.stale.contains(&self.ide_doc(span.file)));

        kept.chain(&*fresh.get(&proc)).copied().collect()
    }

    /// The procedures the name at `span` refers to (the reverse of [`Self::ide_uses_of_proc`]).
    pub fn ide_procs_named_at(&self, span: Span) -> Found<ProcId> {
        let Some((sections, mark)) = self.ide_sections(span.file) else {
            return Found(None);
        };

        sections
            .named
            .get_or_init(|| self.ide_named(&sections, &mark))
            .get(&span)
    }

    fn ide_named(&self, sections: &Sections, mark: &Sketched) -> Map<Span, ProcId> {
        let mut pairs = self.ide_proc_names(self.ide_doc_refs(sections, mark).map(|(_, r)| r));
        let mut seen = HashSet::default();

        pairs.retain(|pair| seen.insert(*pair));
        Map::grouped(pairs)
    }

    /// The procedure body (the block's span) was checked to the end in every instance of its
    /// procedure, so what was recorded inside it is the whole story. A body no instance needed,
    /// or one that failed or stopped in any instance, is not clean.
    pub fn ide_body_is_clean(&self, body: Span) -> bool {
        let Some((sections, mark)) = self.ide_sections(body.file) else {
            return false;
        };
        let procs = sections
            .bodies
            .get_or_init(|| self.ide_doc_procs(&sections, &mark, |p| Some(p.lit.body()?.span)))
            .get(&body);
        let mut done = false;

        // An instance an edit took away is no check of the body.
        for &id in procs.iter().filter(|&&id| !self.ide_gone(id)) {
            match self.proc(id).body_state {
                BodyState::Done => done = true,
                BodyState::Queued | BodyState::Lowering => return false,
                BodyState::NotNeeded | BodyState::Deferred => {}
            }
        }

        done
    }

    /// Where the check of the only procedure of `procs` (the checks of the body at `body`) failed,
    /// when it stopped partway inside the body.
    pub(super) fn failure_inside(&self, procs: &[ProcId], body: Span) -> Option<u32> {
        let [id] = *procs else {
            return None;
        };
        let p = self.proc(id);

        if p.is_poly || p.is_macro || p.bindings.is_some() || p.body_state != BodyState::Queued {
            return None;
        }

        let (_, error) = self.pr.lenient_failures.get(&id)?;
        let at = error.span;

        (at.file == body.file && body.start <= at.start && at.end <= body.end).then_some(at.start)
    }

    /// Where the check of the body at `body` stopped, when it failed partway: what ends before
    /// that was checked to the end, as far as the facts go. `None` when the body is a
    /// procedure with more than one check (a polymorph, a macro), did not fail where the
    /// compiler could say, or failed outside its own text.
    pub fn ide_body_checked_until(&self, body: Span) -> Option<u32> {
        let (sections, mark) = self.ide_sections(body.file)?;
        let procs = sections
            .bodies
            .get_or_init(|| self.ide_doc_procs(&sections, &mark, |p| Some(p.lit.body()?.span)))
            .get(&body);

        self.failure_inside(&procs, body)
    }

    /// What a followed change kept is what building it all again gives: the members of each
    /// document, every map built, and where each procedure is named.
    #[cfg(debug_assertions)]
    fn ide_index_verify(&self, index: &SpanIndex) {
        let Some((_, mark)) = self.ide_index_key() else {
            return;
        };
        let mut members = Members::default();

        members.extend(self);

        if let Some(kept) = &index.members {
            // What the moved spans of a file left behind is placed nowhere (`Span::NONE`).
            let placed = members
                .of
                .iter()
                .filter(|(doc, _)| self.src.sources.try_get(**doc).is_some());

            for (doc, (entities, procs)) in placed {
                let listed = kept.of.get(doc);

                assert!(
                    entities
                        .iter()
                        .all(|e| listed.is_some_and(|(kept, _)| kept.contains(e)))
                        && procs
                            .iter()
                            .all(|p| listed.is_some_and(|(_, kept)| kept.contains(p))),
                    "the span index lost members of {doc:?}"
                );
            }
        }

        fn same<V: PartialEq>(
            kept: &OnceLock<Map<Span, V>>,
            build: impl FnOnce() -> Map<Span, V>,
        ) -> bool {
            kept.get().is_none_or(|kept| *kept == build())
        }

        for (&doc, kept) in &index.docs {
            let fresh = self.ide_doc_sections(doc, &members);

            assert!(
                kept.files == fresh.files
                    && same(&kept.idents, || self.ide_idents(&fresh, &mark))
                    && same(&kept.locals, || self.ide_locals(&fresh, &mark)),
                "the span index kept names or locals of {doc:?} that changed"
            );
            assert!(
                same(&kept.named, || self.ide_named(&fresh, &mark))
                    && same(&kept.headers, || {
                        self.ide_doc_procs(&fresh, &mark, |p| Some(p.lit.header.span))
                    })
                    && same(&kept.bodies, || {
                        self.ide_doc_procs(&fresh, &mark, |p| Some(p.lit.body()?.span))
                    }),
                "the span index kept procedures of {doc:?} that changed"
            );
        }

        if index.uses.base.get().is_some() {
            let all = Uses::default();

            for id in self.pr.ids() {
                let mut kept = self.ide_uses_in(&index.uses, &mark, id);
                let mut built = self.ide_uses_in(&all, &mark, id);

                kept.sort_unstable();
                built.sort_unstable();
                assert!(
                    kept == built,
                    "the span index kept uses of {id:?} that changed"
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_map_gives_each_keys_values_in_the_order_given() {
        let map = Map::grouped([(3, 'a'), (1, 'b'), (3, 'c'), (2, 'd'), (3, 'e')]);

        assert_eq!(&*map.get(&3), ['a', 'c', 'e']);
        assert_eq!(&*map.get(&1), ['b']);
        assert!(map.get(&0).is_empty() && map.get(&4).is_empty());
    }
}
