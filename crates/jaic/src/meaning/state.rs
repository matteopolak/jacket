//! What the rules remember across the files of one run. A run makes its own, so nothing a rule
//! learned about the file system outlives it (a file edited between runs is read anew).
use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use super::rules::unused_parameter::Variants;

#[derive(Default)]
pub struct State {
    /// The definitions of the files the program's module names without loading them, read when a
    /// rule first asks.
    pub(super) variants: std::cell::OnceCell<Rc<Variants>>,
    /// Resolved paths.
    pub(super) canon: crate::paths::CanonCache,
    /// The resolved paths of the files the program loads, made when a rule first asks.
    pub(super) loaded: std::cell::OnceCell<crate::fxhash::HashSet<PathBuf>>,
    /// The program's unreachable declarations, worked out once for the compile; `None` inside
    /// when it did not finish cleanly.
    /// The files `check` judged for stale suppressions, and the rules that ran on each.
    pub(super) judged: RefCell<Vec<Judged>>,
    pub reach: std::cell::OnceCell<Option<super::rules::unreachable_declaration::Reach>>,
}

/// A file whose suppressions are judged after the warnings have been through them.
pub(super) struct Judged {
    pub file: crate::source::FileId,
    pub path: String,
    pub ran: Vec<&'static str>,
}
