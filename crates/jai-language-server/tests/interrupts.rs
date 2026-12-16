//! The tests that set the compiler's interrupt state. It is process-wide, so they run in this
//! binary, away from the rest, and take `LOCK` among themselves.
use std::sync::Mutex;

static LOCK: Mutex<()> = Mutex::new(());

#[path = "interrupted_check.rs"]
mod interrupted_check;
#[path = "lints_kept_through_syntax_errors.rs"]
mod lints_kept_through_syntax_errors;
#[path = "pull_cancelled.rs"]
mod pull_cancelled;
#[path = "staged_diagnostics.rs"]
mod staged_diagnostics;
#[path = "undo_clears_error.rs"]
mod undo_clears_error;
