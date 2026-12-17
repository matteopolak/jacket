//! The values on the walk a trace is making.
use jaic::fxhash::HashSet;
use jaic::ir::Val;

const INLINE: usize = 8;

/// The values a recursive walk is passing through. A walk rarely passes through more than a
/// few, so these live inline and spill into a set only past that; none allocates.
#[derive(Clone, Default)]
pub(crate) struct Seen {
    inline: [Option<Val>; INLINE],
    used: usize,
    more: HashSet<Val>,
}

impl Seen {
    /// Adds `value`; whether it was not there already.
    pub(crate) fn insert(&mut self, value: Val) -> bool {
        if self.inline[..self.used].contains(&Some(value)) || self.more.contains(&value) {
            return false;
        }

        if self.used < INLINE {
            self.inline[self.used] = Some(value);
            self.used += 1;
        } else {
            self.more.insert(value);
        }

        true
    }

    /// Takes `value` out; whether it was there.
    pub(crate) fn remove(&mut self, value: Val) -> bool {
        if let Some(at) = self.inline[..self.used]
            .iter()
            .position(|v| *v == Some(value))
        {
            self.used -= 1;
            self.inline[at] = self.inline[self.used].take();

            return true;
        }

        self.more.remove(&value)
    }

    pub(crate) fn len(&self) -> usize {
        self.used + self.more.len()
    }
}
