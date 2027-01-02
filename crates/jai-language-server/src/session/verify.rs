//! Checking that an analysis reached incrementally equals one made from scratch.
use jaic::ide::verify::{Digest, Naming};

use super::Session;
use crate::{DocumentUri, Error};

impl Session {
    /// The digest of the compile that answers for the open document `uri` as it is now (compiling
    /// it if no kept compile does): what the compiler recorded and what an editor can ask of it.
    /// Two sessions over the same text must agree; see `tests/internals/replay.rs`. `None` when the
    /// document has no type-checked analysis.
    pub fn fact_digest(&self, uri: &DocumentUri, naming: &Naming) -> Result<Option<Digest>, Error> {
        let text = self.document(uri)?.text.clone();
        let _background = self.background();

        // The digest names the compile's own spans: bodies replaced since the check move into
        // the file first (a compile that cannot be moved is dropped and made again).
        if let Some(key) = self.with_semantic(uri, &text, |a, _| Some(a.key())) {
            self.semantic.borrow_mut().settle(key);
        }

        Ok(self.with_semantic(uri, &text, |a, path| Some(a.digest(path, naming))))
    }
}
