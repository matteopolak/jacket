//! Checking that an analysis reached incrementally equals one made from scratch.
use jaic::ide::verify::{Digest, Naming};

use super::Session;
use crate::{DocumentUri, Error};

impl Session {
    /// The digest of the compile that answers for the open document `uri` as it is now (compiling
    /// it if no kept compile does): what the compiler recorded and what an editor can ask of it.
    /// Two sessions over the same text must agree; see `tests/replay.rs`. `None` when the
    /// document has no type-checked analysis.
    pub fn fact_digest(&self, uri: &DocumentUri, naming: &Naming) -> Result<Option<Digest>, Error> {
        let text = self.document(uri)?.text.clone();
        let _background = self.background();

        Ok(self.with_semantic(uri, &text, |a, path| Some(a.digest(path, naming))))
    }
}
