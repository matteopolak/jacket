//! What a command that changes the repository holds while it does: the repository's lock, so two
//! do not undo each other's changes, and the interrupt, so none is left half made.
use std::fs::{File, TryLockError};
use std::path::Path;

use jaic_toolchain::stop_with_parent::{self, FinishFirst};

use super::{Action, Ctx, DepError, Result};

/// Claims the repository at `dir` for a command that changes it, waiting while another has it:
/// two at once would undo each other's changes.
pub(super) fn lock(ctx: &mut Ctx, dir: &Path) -> Result<File> {
    let path = crate::git::Repo::at(dir).git_path("jacket-dep.lock")?;
    let failed = |error: std::io::Error| {
        DepError::new(format!("could not lock {}: {error}", path.display()))
    };
    let file = File::options()
        .write(true)
        .create(true)
        .truncate(false)
        .open(&path)
        .map_err(failed)?;

    match file.try_lock() {
        Ok(()) => return Ok(file),
        Err(TryLockError::WouldBlock) => {}
        Err(TryLockError::Error(error)) => return Err(failed(error)),
    }

    // Nothing is lost if this cannot be written.
    let _ = writeln!(
        ctx.err,
        "waiting for another `jacket dep` in this repository"
    );

    file.lock().map_err(failed)?;
    Ok(file)
}

/// Holds off an interrupt for a command whose half-made change has to be undone or finished.
pub(super) fn finish_first(action: &Action) -> Option<FinishFirst> {
    matches!(
        action,
        Action::Add { .. } | Action::Remove { .. } | Action::Update { .. } | Action::Init { .. }
    )
    .then(stop_with_parent::finish_first)
}
