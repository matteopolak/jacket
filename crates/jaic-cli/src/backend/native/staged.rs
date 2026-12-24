//! The link writes into a folder of its own, and what it wrote is renamed into place once the
//! program is known to be there: a linker that exits successfully without writing is an error,
//! and an earlier build's files are not taken for this one's. An output that is a link is
//! written through, and one that is a device or a pipe is left to the linker.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static LINKS: AtomicUsize = AtomicUsize::new(0);

/// Where one link writes.
pub(super) struct Staged {
    /// The private folder, removed on drop; `None` when the linker writes the output itself.
    dir: Option<PathBuf>,
    /// What the linker is told to write.
    output: PathBuf,
    /// The file that replaces: the output, or what it links to.
    target: PathBuf,
}

impl Staged {
    pub(super) fn new(final_output: &Path) -> Result<Self, String> {
        let name = final_output
            .file_name()
            .ok_or_else(|| format!("`{}` names no file", final_output.display()))?;
        let Some(target) = replaceable(final_output) else {
            return Ok(Self {
                dir: None,
                output: final_output.to_path_buf(),
                target: final_output.to_path_buf(),
            });
        };
        let link = LINKS.fetch_add(1, Ordering::Relaxed);
        let dir = folder(&target).join(format!(".jaic-link-{}-{link}", std::process::id()));

        // Left by a process of the same id that was stopped while it linked.
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir(&dir)
            .map_err(|e| format!("cannot create `{}`: {}", dir.display(), jaic::io_reason(&e)))?;

        Ok(Self {
            output: dir.join(name),
            dir: Some(dir),
            target,
        })
    }

    /// Where the link writes.
    pub(super) fn output(&self) -> &Path {
        &self.output
    }

    /// Moves the program and what was written beside it (a PDB, an import library) into place.
    pub(super) fn publish(self) -> Result<(), String> {
        let Some(dir) = &self.dir else {
            return Ok(());
        };

        if !self.output.exists() {
            return Err(format!(
                "the linker wrote no output: `{}` was not produced",
                crate::parse::shown(&self.target)
            ));
        }

        let into = folder(&self.target);
        let entries = std::fs::read_dir(dir)
            .map_err(|e| format!("cannot read `{}`: {}", dir.display(), jaic::io_reason(&e)))?;

        for entry in entries.flatten() {
            let to = if entry.path() == self.output {
                self.target.clone()
            } else {
                into.join(entry.file_name())
            };

            std::fs::rename(entry.path(), &to).map_err(|e| {
                format!(
                    "could not replace `{}`: {}",
                    to.display(),
                    jaic::io_reason(&e)
                )
            })?;
        }

        Ok(())
    }
}

impl Drop for Staged {
    fn drop(&mut self) {
        if let Some(dir) = &self.dir {
            let _ = std::fs::remove_dir_all(dir);
        }
    }
}

/// The file a new program takes the place of when `output` is asked for: `output`, or where its
/// links lead, whether a file is there yet or not. `None` when something other than a file is
/// there.
fn replaceable(output: &Path) -> Option<PathBuf> {
    // Following links: `/dev/stdout` leads to a pipe that has no path of its own.
    if std::fs::metadata(output).is_ok_and(|found| !found.is_file()) {
        return None;
    }

    let mut at = output.to_path_buf();

    // As many links as the system follows before it calls them a loop.
    for _ in 0..40 {
        let Ok(next) = std::fs::read_link(&at) else {
            return Some(at);
        };

        at = folder(&at).join(next);
    }

    None
}

fn folder(file: &Path) -> &Path {
    match file.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}
