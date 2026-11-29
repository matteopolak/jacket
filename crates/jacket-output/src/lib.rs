//! The output folder of a jacket project (`target/` by default) and the SQLite index that knows
//! what is in it. See `docs/tools/output-folder.md`.
//!
//! The folder holds entries: directories that one command creates and later commands reuse or
//! replace. [`Index`] records each entry's size and last use, so the size cap and
//! `jacket clean --dry-run` never walk the tree, and it records which running jacket uses which
//! entry, so concurrent commands wait only for the entries they share and eviction never removes
//! one in use. There is no lock over the whole folder.
//!
//! ```
//! # let dir = std::env::temp_dir().join(format!("jacket-output-doc-{}", std::process::id()));
//! use jacket_output::{Index, Kind};
//!
//! let index = Index::open(&dir).unwrap();
//! {
//!     let claim = index.claim(Kind::Build, "cache/build/abc").unwrap();
//!     std::fs::write(claim.dir().join("app.o"), b"object").unwrap();
//! } // the size is recorded when the claim ends
//! assert_eq!(index.total().unwrap(), 6);
//! # drop(index);
//! # std::fs::remove_dir_all(&dir).unwrap();
//! ```
mod index;
pub mod size;

pub use index::{Claim, CleanOptions, Cleaned, Index, Kind, Removed, Usage, measure, reaper};

/// The layout this version writes. A folder with another layout is refused, never read as this
/// one: [`Index::open`] says which jacket made it.
pub const LAYOUT: u32 = 1;

/// The index file in the folder. SQLite keeps `jacket.sqlite-wal` and `jacket.sqlite-shm` beside
/// it while it is open.
pub const INDEX_FILE: &str = "jacket.sqlite";

/// The top-level names jacket owns in the folder. Anything else (Cargo's `debug/`, a user's
/// file) is left alone, so the folder can be shared with another tool.
pub const OWNED: [&str; 5] = ["out", "cache", "run", "keep", "trash"];
