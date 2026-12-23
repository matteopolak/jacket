//! What the small parses of a thread share: each body, value and header read on first use would
//! otherwise make a token list and list stacks of its own, which a file's parse makes once.
use std::cell::Cell;

use super::lists::Stacks;
use crate::lexer::Token;

/// The most bytes a thread keeps between parses. A parse that needed more frees what it made.
const KEPT: usize = 256 << 10;

/// The token list and the list stacks of a parse, empty between parses.
#[derive(Default)]
pub(super) struct Scratch {
    pub(super) toks: Vec<Token>,
    pub(super) lists: Stacks,
}

thread_local! {
    static SCRATCH: Cell<Option<Box<Scratch>>> = const { Cell::new(None) };
}

impl Scratch {
    /// Runs `parse` with this thread's scratch, or a new one when a parse around this one has it.
    /// It outlives the compile, so `parse` runs where such data is allocated.
    pub(super) fn with<R>(parse: impl FnOnce(&mut Self) -> R) -> R {
        crate::placement::long_lived(|| {
            let mut scratch = SCRATCH.take().unwrap_or_default();
            let parsed = parse(&mut scratch);

            scratch.toks.clear();
            scratch.lists.clear();

            if scratch.bytes() <= KEPT {
                SCRATCH.set(Some(scratch));
            }

            parsed
        })
    }

    /// The bytes it holds between parses.
    fn bytes(&self) -> usize {
        self.toks.capacity() * size_of::<Token>() + self.lists.bytes()
    }
}

#[cfg(test)]
mod tests {
    use super::{KEPT, SCRATCH, Scratch};

    #[test]
    fn a_parse_inside_another_has_a_scratch_of_its_own() {
        Scratch::with(|outer| {
            outer.toks.reserve(100);
            Scratch::with(|inner| assert_eq!(inner.toks.capacity(), 0));
            assert!(outer.toks.capacity() >= 100);
        });
    }

    #[test]
    fn room_is_kept_for_the_next_parse_unless_it_is_large() {
        Scratch::with(|scratch| scratch.toks.reserve(100));
        Scratch::with(|scratch| {
            assert!(scratch.toks.capacity() >= 100);
            scratch.toks.reserve(KEPT);
        });
        assert!(SCRATCH.take().is_none());
    }
}
