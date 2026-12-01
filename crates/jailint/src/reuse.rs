//! Findings kept from the last lint pass over a file of one compile, reused for the top-level
//! statements that an edit inside other procedure bodies cannot have changed.
//!
//! A rule whose scope is [`Scope::Procedure`](crate::rules::Scope) reports, inside a top-level
//! statement, only what that statement's own code, the declarations it names and the lifetime
//! summaries of its procedures say. Between two passes over one compile, when the compile
//! changed only by replacing procedure bodies (`Compiler::ide_replace_body`), such a finding
//! stays the same, at an offset moved by the edits before it, when the statement's text is the
//! same, it holds the same procedures, and none of their summaries changed
//! (`Summaries::changed_since`). The other statements, and every rule of file scope, are
//! checked again.
use std::sync::Arc;

use jaic::sema::ProcId;
use jaic::source::{FileId, Span};

use crate::Finding;

thread_local! {
    /// See [`crate::statements_reused`].
    pub(crate) static REUSED: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// What one pass over a file kept.
pub(crate) struct Kept {
    /// The file's text.
    text: Arc<str>,
    /// What the findings were computed under, besides the code.
    key: Key,
    units: Vec<Unit>,
    /// The `Summaries::version` the findings read.
    version: u64,
    /// The findings of procedure-scope rules, by rule, as reported (before suppressions).
    findings: Vec<(&'static str, Finding)>,
}

/// The file and settings a pass ran under: findings computed under others are not reused.
#[derive(PartialEq)]
pub(crate) struct Key {
    pub file: FileId,
    pub config: Arc<crate::config::Config>,
    pub levels: Vec<(&'static str, crate::Level)>,
    pub complete: bool,
    pub entry: Option<FileId>,
    /// How many procedures the compile has. An edited body that instantiated a polymorphic
    /// procedure adds one: facts about a polymorphic body cover all its instances, and a call
    /// to one may be judged by every instance's summary (`effects::calls`), so a finding in
    /// any statement may change.
    pub procs: usize,
}

/// A top-level statement and the procedures declared in it.
#[derive(Clone, PartialEq)]
pub(crate) struct Unit {
    pub start: usize,
    pub end: usize,
    /// Sorted.
    pub procs: Vec<ProcId>,
    /// Checked again whenever another statement is: it declares a macro, whose facts are
    /// recorded at each expansion, or the program's entry point, whose findings depend on
    /// whether some body calls it (`returned_local_address`).
    pub volatile: bool,
}

/// The top-level statements of `cx`'s file, with the procedures declared in each.
pub(crate) fn units(cx: &crate::syntax::Cx) -> Vec<Unit> {
    let mut units: Vec<Unit> = cx
        .stmts
        .iter()
        .map(|s| Unit {
            start: s.span.start as usize,
            end: s.span.end as usize,
            procs: Vec::new(),
            volatile: false,
        })
        .collect();

    for site in &cx.procs {
        let at = site.header.span.start as usize;
        let i = units.partition_point(|u| u.end <= at);

        if let Some(unit) = units.get_mut(i).filter(|u| u.start <= at) {
            let procs = cx.compiler.ide_procs_with_header(site.header.span);
            let entry = procs.iter().any(|&p| {
                crate::rules::lifetime_summary::is_entry_point(
                    cx.compiler,
                    cx.compiler.proc(p),
                    cx.run.lifetime_entry_module,
                )
            });

            unit.volatile |= site.is_macro || entry;
            unit.procs.extend(procs.iter());
        }
    }

    for unit in &mut units {
        unit.procs.sort_unstable_by_key(|p| p.0);
        unit.procs.dedup();
    }

    units
}

/// A pass that reuses what the last one kept.
pub(crate) struct Reuse {
    /// Where each old unit starts and ends, and where it starts now; `None` when it is checked
    /// again.
    old: Vec<(usize, usize, Option<usize>)>,
    /// The gaps between units: old start, old end, new start.
    gaps: Vec<(usize, usize, usize)>,
    /// The units reused, in the new text, sorted.
    clean: Vec<(usize, usize)>,
    kept: Kept,
}

impl Kept {
    /// What a pass over `text` with `units` found, to keep.
    pub(crate) fn new(
        text: Arc<str>,
        key: Key,
        units: Vec<Unit>,
        version: u64,
        findings: Vec<(&'static str, Finding)>,
    ) -> Self {
        Self {
            text,
            key,
            units,
            version,
            findings,
        }
    }

    /// Reuse these findings for a pass over `text` with `units` and `key`, where
    /// `changed(proc, version)` says whether the summary of `proc` (with `None`, any summary)
    /// changed since the summaries of `version` (`Summaries::changed_since`); `None` when nothing can be: the settings differ, or the edits changed more
    /// than statements' insides (a statement added or removed, text between them changed).
    pub(crate) fn reuse(
        self,
        text: &str,
        key: &Key,
        units: &[Unit],
        changed: &dyn Fn(Option<ProcId>, u64) -> bool,
    ) -> Option<Reuse> {
        if self.key != *key || self.units.len() != units.len() {
            return None;
        }

        let gap = |units: &[Unit], i: usize, len: usize| {
            let start = if i == 0 {
                0
            } else {
                units[i - 1].end
            };
            let end = units.get(i).map_or(len, |u| u.start);

            (start, end)
        };
        let mut gaps = Vec::with_capacity(units.len() + 1);

        for i in 0..=units.len() {
            let (old_start, old_end) = gap(&self.units, i, self.text.len());
            let (new_start, new_end) = gap(units, i, text.len());

            if self.text.get(old_start..old_end)? != text.get(new_start..new_end)? {
                return None;
            }

            gaps.push((old_start, old_end, new_start));
        }

        let edited = self
            .units
            .iter()
            .zip(units)
            .any(|(was, now)| self.text[was.start..was.end] != text[now.start..now.end])
            || changed(None, self.version);
        let old = self
            .units
            .iter()
            .zip(units)
            .map(|(was, now)| {
                let same = !(now.volatile && edited)
                    && was.procs == now.procs
                    && self.text[was.start..was.end] == text[now.start..now.end]
                    && !now.procs.iter().any(|&p| changed(Some(p), self.version));

                (was.start, was.end, same.then_some(now.start))
            })
            .collect();
        let mut reuse = Reuse {
            old,
            gaps,
            clean: Vec::new(),
            kept: self,
        };

        // A finding that points into a unit checked again cannot be moved: its own unit is
        // checked again too, which may leave another finding without a place.
        loop {
            let unplaced: Vec<usize> = reuse
                .kept
                .findings
                .iter()
                .filter_map(|(_, f)| {
                    let unit = reuse.unit_of(f.start)?;

                    reuse.old[unit].2?;
                    reuse.moved(f).is_none().then_some(unit)
                })
                .collect();

            if unplaced.is_empty() {
                break;
            }

            for unit in unplaced {
                reuse.old[unit].2 = None;
            }
        }

        reuse.clean = reuse
            .old
            .iter()
            .filter_map(|&(start, end, now)| Some((now?, now? + end - start)))
            .collect();
        REUSED.set(REUSED.get() + reuse.clean.len() as u64);
        Some(reuse)
    }
}

impl Reuse {
    /// The units whose findings are reused, in the new text, sorted.
    pub(crate) fn clean(&self) -> &[(usize, usize)] {
        &self.clean
    }

    /// Whether `at`, in the new text, lies in a unit whose findings are reused.
    pub(crate) fn in_clean(&self, at: usize) -> bool {
        in_ranges(&self.clean, at)
    }

    /// The old unit that holds old offset `at`.
    fn unit_of(&self, at: usize) -> Option<usize> {
        let i = self.old.partition_point(|u| u.1 <= at);

        self.old.get(i).filter(|u| u.0 <= at).map(|_| i)
    }

    /// Old offset `at` in the new text, when it lies in a reused unit or between units. The
    /// end of a range (`end`) at a unit's end is that unit's.
    fn place(&self, at: usize, end: bool) -> Option<usize> {
        let unit = if end && at > 0 {
            self.unit_of(at - 1).filter(|&u| at <= self.old[u].1)
        } else {
            self.unit_of(at)
        };

        if let Some(u) = unit {
            let (start, _, now) = self.old[u];

            return Some(now? + at - start);
        }

        let i = self.gaps.partition_point(|g| g.1 < at);

        self.gaps
            .get(i)
            .filter(|g| g.0 <= at)
            .map(|&(start, _, now)| now + at - start)
    }

    /// `f`, kept from the old text, with every offset into the file moved to the new text.
    fn moved(&self, f: &Finding) -> Option<Finding> {
        let mut f = f.clone();

        f.start = self.place(f.start, false)?;
        f.end = self.place(f.end, true)?;

        for (span, _) in &mut f.secondary {
            if span.file == self.file() {
                *span = Span {
                    file: span.file,
                    start: self.place(span.start as usize, false)? as u32,
                    end: self.place(span.end as usize, true)? as u32,
                };
            }
        }

        if let Some(fix) = &mut f.fix {
            for edit in &mut fix.edits {
                edit.start = self.place(edit.start, false)?;
                edit.end = self.place(edit.end, true)?;
            }
        }

        Some(f)
    }

    fn file(&self) -> FileId {
        self.kept.key.file
    }

    /// The kept findings of `rule` in reused units, moved to the new text.
    pub(crate) fn findings<'r>(&'r self, rule: &'r str) -> impl Iterator<Item = Finding> + 'r {
        self.kept
            .findings
            .iter()
            .filter(move |(name, f)| {
                *name == rule
                    && self
                        .unit_of(f.start)
                        .is_some_and(|u| self.old[u].2.is_some())
            })
            .filter_map(|(_, f)| self.moved(f))
    }
}

/// Whether `at` lies in one of the sorted, disjoint `ranges`.
pub(crate) fn in_ranges(ranges: &[(usize, usize)], at: usize) -> bool {
    let i = ranges.partition_point(|r| r.1 <= at);

    ranges.get(i).is_some_and(|r| r.0 <= at)
}
