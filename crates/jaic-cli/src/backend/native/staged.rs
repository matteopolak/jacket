//! The link writes into a folder of its own, and what it wrote is put in place once the program
//! is known to be there: a linker that exits successfully without writing is an error, and an
//! earlier build's files are not taken for this one's. An output that is a link is written
//! through, and the program is copied into one that is a device or a pipe.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

static LINKS: AtomicUsize = AtomicUsize::new(0);

/// Where one link writes.
pub(super) struct Staged {
    /// The private folder, removed on drop.
    dir: PathBuf,
    /// What the linker is told to write.
    output: PathBuf,
    target: Target,
}

/// Where a linked program goes.
enum Target {
    /// The file it takes the place of: the output, or what that links to.
    File(PathBuf),
    /// A device or a pipe, which stays and is written to.
    Stream(PathBuf),
}

impl Staged {
    pub(super) fn new(final_output: &Path) -> Result<Self, String> {
        let name = final_output
            .file_name()
            .ok_or_else(|| format!("`{}` names no file", final_output.display()))?;
        let target = Target::of(final_output);
        let link = LINKS.fetch_add(1, Ordering::Relaxed);
        let parent = match &target {
            Target::File(file) => folder(file).to_path_buf(),
            Target::Stream(_) => std::env::temp_dir(),
        };
        let dir = parent.join(format!(".jaic-link-{}-{link}", std::process::id()));

        // Left by a process of the same id that was stopped while it linked.
        let _ = std::fs::remove_dir_all(&dir);

        std::fs::create_dir(&dir)
            .map_err(|e| format!("cannot create `{}`: {}", dir.display(), jaic::io_reason(&e)))?;

        Ok(Self {
            output: dir.join(name),
            dir,
            target,
        })
    }

    /// Where the link writes.
    pub(super) fn output(&self) -> &Path {
        &self.output
    }

    /// `message` of the linker with the files it wrote named where they would have gone.
    pub(super) fn in_place(&self, message: &str) -> String {
        let Some(folder) = self.dir.file_name() else {
            return message.to_owned();
        };
        let folder = folder.to_string_lossy();

        ["/", "\\"]
            .iter()
            .fold(message.to_owned(), |text, separator| {
                text.replace(&format!("{folder}{separator}"), "")
            })
    }

    /// Moves the program and what was written beside it (a PDB, an import library) into place,
    /// or writes the program alone to a device or a pipe.
    pub(super) fn publish(self) -> Result<(), String> {
        let (Target::File(place) | Target::Stream(place)) = &self.target;

        if !self.output.exists() {
            return Err(format!(
                "the linker wrote no output: `{}` was not produced",
                crate::parse::shown(place)
            ));
        }

        let target = match &self.target {
            Target::File(file) => file,
            Target::Stream(stream) => {
                return copy_into(&self.output, stream).map_err(|e| {
                    format!(
                        "could not write `{}`: {}",
                        stream.display(),
                        jaic::io_reason(&e)
                    )
                });
            }
        };
        let into = folder(target);
        let entries = std::fs::read_dir(&self.dir).map_err(|e| {
            format!(
                "cannot read `{}`: {}",
                self.dir.display(),
                jaic::io_reason(&e)
            )
        })?;

        for entry in entries.flatten() {
            let to = if entry.path() == self.output {
                target.clone()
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
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Target {
    /// `output`, or where its links lead, whether a file is there yet or not.
    fn of(output: &Path) -> Self {
        let stream = || Self::Stream(output.to_path_buf());

        // Following links: `/dev/stdout` leads to a pipe that has no path of its own.
        if std::fs::metadata(output).is_ok_and(|found| !found.is_file()) {
            return stream();
        }

        let mut at = output.to_path_buf();

        // As many links as the system follows before it calls them a loop.
        for _ in 0..40 {
            let Ok(next) = std::fs::read_link(&at) else {
                return Self::File(at);
            };

            at = folder(&at).join(next);
        }

        stream()
    }
}

/// Writes `file` to `stream`, which is opened as it is: not created, not truncated.
fn copy_into(file: &Path, stream: &Path) -> std::io::Result<()> {
    let mut from = std::fs::File::open(file)?;
    let mut to = std::fs::OpenOptions::new().write(true).open(stream)?;

    std::io::copy(&mut from, &mut to).map(drop)
}

fn folder(file: &Path) -> &Path {
    match file.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_linker_message_names_the_output_and_not_the_private_folder() {
        let dir = test_support::TempDir::new("staged-message");
        let output = dir.join("program.exe");
        let staged = Staged::new(&output).unwrap();
        let written = staged.output().display();

        assert_ne!(staged.output(), output);
        assert_eq!(
            staged.in_place(&format!("{written} : fatal error LNK1120")),
            format!("{} : fatal error LNK1120", output.display())
        );
        assert_eq!(staged.in_place("a.o: undefined"), "a.o: undefined");
    }
}
