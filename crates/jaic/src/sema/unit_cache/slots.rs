//! The slot a body has in the store while it is lowered: what is held for it, the log started
//! for it and what is done when it ends.
use std::sync::Arc;

use super::StoredBody;
use crate::ir;
use crate::sema::{Compiler, ProcId};

/// What the cache holds for the body of a procedure.
pub(in crate::sema) enum BodySlot {
    /// Not a body the cache can hold, or no cache.
    None,
    /// The body cannot be kept: it is checked without a log.
    Refused,
    /// A body is kept.
    Kept(Arc<StoredBody>),
    /// Nothing is held: check it with a log and keep what it made under the key.
    Missing(String, u64),
}

impl Compiler {
    /// Counts one use of the cache in this compiler and in the process's total.
    pub(in crate::sema) fn count_use(&mut self, count: impl Fn(&mut super::UnitUses)) {
        self.unit_uses.note(count);
    }

    /// The state of the library the unit cache is read and written for: what the options name, or
    /// else the file system's. `None` where nothing is taken from the cache.
    pub(in crate::sema) fn library_epoch(&self) -> Option<u64> {
        // A debugger stops in code that runs, and a stored answer does not run it: with one
        // attached every unit, body, run and `#modify` is made as a compile with no cache makes it.
        if crate::debugger::attached().is_some() {
            return None;
        }

        if self.its_work_is_listed() {
            return None;
        }

        self.options
            .library_state
            .or_else(|| self.src.fs.stdlib_epoch())
    }

    /// Whether code of the build may list what this compile checked, resolved, ran or described.
    /// What the cache answered would be missing there, so nothing is taken from it.
    pub(in crate::sema) fn its_work_is_listed(&self) -> bool {
        self.epochs.checking_is_reported || self.src.sources.may_list_types()
    }

    /// What the cache holds for `id`.
    pub(in crate::sema) fn body_slot(&mut self, id: ProcId) -> BodySlot {
        // An editor compile records what each body looked up, imported and borrowed, which a
        // body taken from the cache would not tell it.
        if self.ed.is_live() {
            return BodySlot::None;
        }

        let Some(cache) = self.options.unit_cache.clone() else {
            return BodySlot::None;
        };
        let Some(epoch) = self.library_epoch() else {
            return BodySlot::None;
        };
        let Some(key) = self.body_key(id) else {
            return BodySlot::None;
        };

        // A body that metaprogramming of its file shapes is checked each time.
        if self.body_is_shaped_by_metaprogram(id) {
            return BodySlot::None;
        }

        match cache.body(&key, epoch) {
            // What a body kept with no marks, or fewer than the lint rules of this compile read,
            // would not tell them: it is lowered again and kept with them.
            Some(Some(body)) if !self.marks_enough(body.marks.as_ref()) => {
                BodySlot::Missing(key, epoch)
            }
            // What its runs gave holds only where no global had changed.
            Some(Some(body)) if body.answers && self.compile_time_state_changed() => BodySlot::None,
            Some(Some(body)) => BodySlot::Kept(body),
            Some(None) => BodySlot::Refused,
            None => {
                self.count_use(|u| u.body_miss += 1);

                BodySlot::Missing(key, epoch)
            }
        }
    }

    /// Ends the log of body `id` and keeps what it made for the compiles that follow, or notes
    /// that nothing can be kept.
    pub(in crate::sema) fn keep_body(
        &mut self,
        id: ProcId,
        lowered: bool,
        key: String,
        epoch: u64,
    ) {
        let tainted = self.pr.effects.last().is_some_and(|log| log.tainted);
        let stored = crate::placement::long_lived(|| self.effects_end(id, lowered && !tainted));

        // A body that failed is checked again, as it may succeed later.
        if !lowered {
            return;
        }

        // A file loaded after the program key was made is not in it: what was made with it is
        // not kept under that key.
        if self
            .pr
            .program_key
            .as_ref()
            .is_some_and(|(made_from, _)| *made_from != self.src.files.len())
        {
            return;
        }

        if let Some(cache) = self.options.unit_cache.clone() {
            self.count_use(|u| u.body_built += u32::from(stored.is_some()));
            cache.put_body(key, epoch, stored);
        }
    }

    /// The function of a kept body of `id`, with its effects made, when it fits.
    pub(in crate::sema) fn take_kept_body(
        &mut self,
        id: ProcId,
        body: &StoredBody,
    ) -> Option<ir::Func> {
        let func = self.replay_body(id, body)?;

        if let Some(marks) = &body.marks {
            self.replay_marks(id, marks)?;
        }

        // What replaying asked for is not recorded again as this body's own.
        self.effects_taint();

        self.count_use(|u| u.body_hit += 1);
        Some(func)
    }
}

impl Compiler {
    /// [`ir::Func::listing`] with each global written as what it holds, for comparing two
    /// functions that were numbered apart.
    pub(in crate::sema) fn listing_by_content(&self, func: &ir::Func) -> String {
        const MARK: &str = "GlobalId(";
        let text = func.listing();
        let mut out = String::with_capacity(text.len());
        let mut rest = text.as_str();

        while let Some(at) = rest.find(MARK) {
            let (before, after) = rest.split_at(at + MARK.len());
            let digits = after.bytes().take_while(u8::is_ascii_digit).count();

            out.push_str(before);

            match after[..digits]
                .parse::<usize>()
                .ok()
                .and_then(|n| self.out.program.globals.get(n))
            {
                Some(g) => {
                    use std::fmt::Write;

                    let _ = write!(out, "{}:{}:{:?}:{:?}", g.name, g.size, g.init, g.relocs);
                }
                None => out.push_str(&after[..digits]),
            }

            rest = &after[digits..];
        }

        out.push_str(rest);
        out
    }
}
