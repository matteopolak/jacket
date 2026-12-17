//! The output folder of a jacket project (`target/` by default) and the lock files that say which
//! entries running jackets use. See `docs/tools/output-folder.md`.
//!
//! The folder holds entries: directories that one command creates and later commands reuse or
//! replace. Each entry has a lock file, which a running jacket holds with an OS lock
//! while it uses the entry and which records the entry's last use as its modification time. So
//! concurrent commands wait only for the entries they share, and the size cap removes the least
//! recently used entries and never one in use.
//!
//! ```
//! # let dir = std::env::temp_dir().join(format!("jacket-output-doc-{}", std::process::id()));
//! use jacket_output::{Folder, Kind};
//!
//! let folder = Folder::open(&dir).unwrap();
//! {
//!     let claim = folder.claim(Kind::Build, "cache/build/abc").unwrap();
//!     std::fs::write(claim.dir().join("app.o"), b"object").unwrap();
//! }
//! assert_eq!(folder.total().unwrap(), 6);
//! # drop(folder);
//! # std::fs::remove_dir_all(&dir).unwrap();
//! ```
mod folder;
pub mod size;

pub use folder::{Claim, CleanOptions, Cleaned, Folder, Kind, Removed, Usage, measure};

/// The folder of lock files. `folder` serialises removal against new claims; `entry-<path>`
/// locks one entry, and its modification time is the entry's last use.
pub const LOCK_DIR: &str = "lock";

/// The top-level names jacket owns in the folder. Anything else (Cargo's `debug/`, a user's
/// file) is left alone, so the folder can be shared with another tool.
pub const OWNED: [&str; 6] = ["out", "cache", "run", "keep", "trash", LOCK_DIR];
