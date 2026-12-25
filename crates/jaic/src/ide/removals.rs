//! Places in the lists of facts that stay true when facts are taken out from among them.

/// A place in a list of facts that others are taken out of: where it was, and how many removals
/// there had been.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Mark {
    /// How long the list was.
    pub(super) len: usize,
    removals: usize,
}

/// The stretches taken out of a list of facts, in the order they went, so that a length taken
/// earlier still tells what was recorded before it from what was recorded after.
#[derive(Debug, Default)]
pub(crate) struct Removals(Vec<(usize, usize)>);

impl Removals {
    /// The place at the end of a list of `len` facts.
    pub(crate) fn mark(&self, len: usize) -> Mark {
        Mark {
            len,
            removals: self.0.len(),
        }
    }

    /// Note that the `length` facts from `start` on are gone.
    pub(crate) fn push(&mut self, start: usize, length: usize) {
        self.0.push((start, length));
    }

    /// Where the facts recorded after `mark` begin now.
    pub(crate) fn position(&self, mark: Mark) -> usize {
        self.0
            .get(mark.removals..)
            .unwrap_or(&[])
            .iter()
            .fold(mark.len, |end, &(start, length)| {
                // Of the stretch, what lay before the mark.
                end - end.min(start + length).saturating_sub(start)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ide::owned::{OwnedLog, Owner};
    use crate::sema::ProcId;

    fn body(n: u32) -> Owner {
        Owner::Body(ProcId(n))
    }

    #[test]
    fn a_mark_stays_between_what_was_recorded_before_it_and_after_it() {
        let mut log = OwnedLog::default();
        let mut removals = Removals::default();
        let record = |log: &mut OwnedLog<char>, owner, items: &str| {
            for item in items.chars() {
                log.push(body(owner), item);
            }
        };
        let take_back = |log: &mut OwnedLog<char>, removals: &mut Removals, owner| {
            for (start, length) in log.stretches_of(|by| by == body(owner)) {
                removals.push(start, length);
            }

            log.retract(body(owner));
        };

        record(&mut log, 1, "ab");
        record(&mut log, 2, "c");
        record(&mut log, 1, "d");
        record(&mut log, 3, "e");

        let mark = removals.mark(log.len());

        record(&mut log, 2, "fg");
        // Stretches on both sides of the mark, and more than the list grew by since.
        take_back(&mut log, &mut removals, 1);
        take_back(&mut log, &mut removals, 2);
        record(&mut log, 4, "h");

        assert_eq!(&log[removals.position(mark)..], ['h']);
    }
}
