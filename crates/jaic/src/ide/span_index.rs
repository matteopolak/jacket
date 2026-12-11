//! Lookups by source span over what the analysis recorded, built once per compile on first use.
//!
//! Each query below answers from a map that is filled the first time any query of its kind is
//! asked and kept until the record changes (a different count of references, entities or
//! procedures, or a sketch beginning). Features ask by the span of the syntax they hold:
//!
//! - [`Compiler::ide_entities_at`]: what a name (a use) resolved to;
//! - [`Compiler::ide_locals_declared_at`]: the variables a span declares;
//! - [`Compiler::ide_procs_with_header`]: the procedures made from a header;
//! - [`Compiler::ide_uses_of_proc`] and [`Compiler::ide_procs_named_at`]: where procedures are
//!   named, and the reverse;
//! - [`Compiler::ide_body_is_clean`]: whether a procedure body checked to the end in every
//!   instance.
//!
//! All of them leave out what sketches recorded (`IdeFacts::sketch_from` to `sketch_to`): those
//! references, entities and procedures have stand-in types, which say nothing about the
//! program. This is the one place that rule is applied to these lookups.
use std::ops::{Deref, Range};
use std::sync::{Arc, OnceLock};

use super::IdeWhat;
use super::SketchMark;
use crate::fxhash::{HashMap, HashSet};
use crate::sema::procs::BodyState;
use crate::sema::scope::{EntityId, EntityKind, EntityState, Resolved};
use crate::sema::{Compiler, ProcId, Value};
use crate::source::{FileId, Span};

/// What the maps were built from: they are dropped when it changes.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Key {
    refs: usize,
    entities: usize,
    procs: usize,
    sketched: bool,
}

/// The maps of one state of the record, each built on first use.
#[derive(Default)]
struct Sections {
    idents: OnceLock<Map<Span, EntityId>>,
    locals: OnceLock<Map<Span, EntityId>>,
    headers: OnceLock<Map<Span, ProcId>>,
    uses: OnceLock<Map<ProcId, Span>>,
    named: OnceLock<Map<Span, ProcId>>,
    clean: OnceLock<Box<[Span]>>,
}

/// Values by key, in two arrays sorted by key: the values of one key sit together, in the
/// order they were given. Two allocations whatever the size, so the index of a large program
/// is built, kept and dropped as a few blocks rather than one per key.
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

#[derive(Default)]
pub(super) struct SpanIndex {
    key: Option<Key>,
    sections: Arc<Sections>,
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

/// What sketches recorded: the references, entities and procedures from `from` up to `to`.
#[derive(Clone, Copy)]
struct Sketched {
    from: SketchMark,
    to: SketchMark,
}

impl Sketched {
    /// The references of `refs` no sketch recorded.
    fn refs<'a, T>(&self, refs: &'a [T]) -> impl Iterator<Item = &'a T> + use<'a, T> {
        let (from, to) = (self.from.refs.min(refs.len()), self.to.refs.min(refs.len()));

        refs[..from].iter().chain(&refs[to.max(from)..])
    }
}

impl Compiler {
    /// The maps for the record as it stands, with what sketches recorded (an empty range at
    /// the end of the record when none has run). `None` when nothing is being recorded.
    fn ide_sections(&self) -> Option<(Arc<Sections>, Sketched)> {
        let ide = self.ed.facts()?;
        let key = Key {
            refs: ide.refs.len(),
            entities: self.ns.entities.len(),
            procs: self.pr.procs.len(),
            sketched: ide.sketch_from.is_some(),
        };
        let end = SketchMark {
            refs: key.refs,
            entities: key.entities,
            procs: key.procs,
        };
        let mark = Sketched {
            from: ide.sketch_from.unwrap_or(end),
            to: ide
                .sketch_to
                .filter(|_| ide.sketch_from.is_some())
                .unwrap_or(end),
        };
        let mut index = self.ed.index.borrow_mut();

        if index.key != Some(key) {
            *index = SpanIndex {
                key: Some(key),
                sections: Arc::default(),
            };
        }

        Some((index.sections.clone(), mark))
    }

    /// The entities the name at `span` (a use, not a declaration) resolved to: several when a
    /// polymorphic body was checked once per instance.
    pub fn ide_entities_at(&self, span: Span) -> Found<EntityId> {
        let Some((sections, mark)) = self.ide_sections() else {
            return Found(None);
        };
        let idents = sections.idents.get_or_init(|| {
            let refs = self.ed.facts().map_or(&[][..], |ide| &ide.refs[..]);
            let mut seen: HashSet<(Span, EntityId)> = HashSet::default();
            let mut pairs: Vec<(Span, EntityId)> = Vec::new();

            for r in mark.refs(refs) {
                if let (false, IdeWhat::Entity(e)) = (r.decl, &r.what)
                    && seen.insert((r.span, *e))
                {
                    pairs.push((r.span, *e));
                }
            }

            Map::grouped(pairs)
        });

        idents.get(&span)
    }

    /// The runtime variables (locals, parameters, loop variables) declared at `span`: a local's
    /// name, a parameter's whole declaration, a loop's whole statement. Only files the analysis
    /// records are indexed.
    pub fn ide_locals_declared_at(&self, span: Span) -> Found<EntityId> {
        let Some((sections, mark)) = self.ide_sections() else {
            return Found(None);
        };
        let locals = sections.locals.get_or_init(|| {
            let mut wanted = Wanted::default();

            Map::grouped(
                self.ns
                    .entities
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| !(mark.from.entities..mark.to.entities).contains(i))
                    .filter(|(_, e)| {
                        matches!(e.kind, EntityKind::Local { .. }) && wanted.has(self, e.span.file)
                    })
                    .map(|(i, e)| (e.span, EntityId(i as u32))),
            )
        });

        locals.get(&span)
    }

    /// The procedures made from the header at `span` (instances of a polymorphic one share it).
    /// Only files the analysis records are indexed.
    pub fn ide_procs_with_header(&self, span: Span) -> Found<ProcId> {
        let Some((sections, mark)) = self.ide_sections() else {
            return Found(None);
        };
        let headers = sections.headers.get_or_init(|| {
            let mut wanted = Wanted::default();

            Map::grouped(
                self.pr
                    .iter()
                    .filter(|(id, _)| !(mark.from.procs..mark.to.procs).contains(&(id.0 as usize)))
                    .filter(|(_, p)| wanted.has(self, p.lit.header.span.file))
                    .map(|(id, p)| (p.lit.header.span, id)),
            )
        });

        headers.get(&span)
    }

    /// Every (span, procedure) pair where a procedure is named, in the order recorded.
    fn ide_proc_names(&self, mark: Sketched) -> Vec<(Span, ProcId)> {
        let Some(ide) = self.ed.facts() else {
            return Vec::new();
        };
        let mut pairs: Vec<(Span, ProcId)> = Vec::new();

        for r in mark.refs(&ide.refs).filter(|r| !r.decl) {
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

    /// Where `proc` is named in the recorded files, in the order recorded.
    pub fn ide_uses_of_proc(&self, proc: ProcId) -> Found<Span> {
        let Some((sections, mark)) = self.ide_sections() else {
            return Found(None);
        };
        let uses = sections.uses.get_or_init(|| {
            Map::grouped(self.ide_proc_names(mark).into_iter().map(|(s, p)| (p, s)))
        });

        uses.get(&proc)
    }

    /// The procedures the name at `span` refers to (the reverse of [`Self::ide_uses_of_proc`]).
    pub fn ide_procs_named_at(&self, span: Span) -> Found<ProcId> {
        let Some((sections, mark)) = self.ide_sections() else {
            return Found(None);
        };
        let named = sections.named.get_or_init(|| {
            let mut pairs = self.ide_proc_names(mark);
            let mut seen = HashSet::default();

            pairs.retain(|pair| seen.insert(*pair));
            Map::grouped(pairs)
        });

        named.get(&span)
    }

    /// The procedure body (the block's span) was checked to the end in every instance of its
    /// procedure, so what was recorded inside it is the whole story. A body no instance needed,
    /// or one that failed or stopped in any instance, is not clean.
    pub fn ide_body_is_clean(&self, body: Span) -> bool {
        let Some((sections, mark)) = self.ide_sections() else {
            return false;
        };
        let clean = sections.clean.get_or_init(|| {
            let mut wanted = Wanted::default();
            let mut done: HashSet<Span> = HashSet::default();
            let mut failed: HashSet<Span> = HashSet::default();

            let procs = self.pr.iter();

            for (_, p) in
                procs.filter(|(id, _)| !(mark.from.procs..mark.to.procs).contains(&(id.0 as usize)))
            {
                let Some(block) = p.lit.body() else {
                    continue;
                };

                if !wanted.has(self, block.span.file) {
                    continue;
                }

                match p.body_state {
                    BodyState::Done => {
                        done.insert(block.span);
                    }
                    BodyState::Queued | BodyState::Lowering => {
                        failed.insert(block.span);
                    }
                    BodyState::NotNeeded | BodyState::Deferred => {}
                }
            }

            let mut clean: Vec<Span> = done.difference(&failed).copied().collect();

            clean.sort_unstable();
            clean.into()
        });

        clean.binary_search(&body).is_ok()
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
