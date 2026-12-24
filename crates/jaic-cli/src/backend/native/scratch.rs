//! A private folder for the objects of one link, so that builds running at once into one folder
//! never write, read or delete each other's objects, nor a file the user keeps as `<name>.o`.

use std::ffi::OsStr;
use std::fs::File;
use std::io;
use std::path::{Path, PathBuf};

const LOCK: &str = "lock";

/// The folder, removed on drop, and its `lock` file, locked while this process uses it.
pub(super) struct Scratch {
    dir: PathBuf,
    _lock: File,
}

impl Scratch {
    /// The first of `parent/<name>.o.tmp`, `<name>.o.1.tmp`, ... that no running build holds.
    /// The name is the same from build to build, so linker messages are too, and a build takes
    /// over what a killed one left.
    pub(super) fn new(parent: &Path, name: &OsStr) -> io::Result<Self> {
        let mut number = 0;

        loop {
            let mut folder = name.to_os_string();

            folder.push(if number == 0 {
                ".o.tmp".to_string()
            } else {
                format!(".o.{number}.tmp")
            });
            let dir = parent.join(folder);
            let lock_path = dir.join(LOCK);

            std::fs::create_dir_all(&dir)?;

            let lock = match File::options()
                .create(true)
                .write(true)
                .truncate(false)
                .open(&lock_path)
            {
                Ok(lock) => lock,
                // Its holder removed the folder just now.
                Err(e) if e.kind() == io::ErrorKind::NotFound => continue,
                Err(e) => return Err(e),
            };

            match lock.try_lock() {
                Ok(()) => {}
                Err(std::fs::TryLockError::WouldBlock) => {
                    number += 1;
                    continue;
                }
                Err(std::fs::TryLockError::Error(e)) => return Err(e),
            }

            // The holder may have removed the file between the open and the lock.
            if platform::is_at(&lock, &lock_path) {
                return Ok(Self {
                    dir,
                    _lock: lock,
                });
            }
        }
    }

    pub(super) fn path(&self, file: impl AsRef<Path>) -> PathBuf {
        self.dir.join(file)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        // The lock goes last: without it, another build takes the folder over and writes to it.
        for entry in std::fs::read_dir(&self.dir).into_iter().flatten().flatten() {
            if entry.file_name() != LOCK {
                let _ = std::fs::remove_file(entry.path());
            }
        }

        let _ = std::fs::remove_file(self.dir.join(LOCK));
        // Refused when another build has just taken the folder over.
        let _ = std::fs::remove_dir(&self.dir);
    }
}

/// Whether the open `file` is still the one at `path`.
#[cfg(unix)]
mod platform {
    use std::fs::File;
    use std::os::unix::fs::MetadataExt;
    use std::path::Path;

    pub(super) fn is_at(file: &File, path: &Path) -> bool {
        match (file.metadata(), std::fs::metadata(path)) {
            (Ok(a), Ok(b)) => (a.dev(), a.ino()) == (b.dev(), b.ino()),
            _ => false,
        }
    }
}

/// Elsewhere a removed file that is still open cannot be replaced, so its presence is enough.
#[cfg(not(unix))]
mod platform {
    use std::fs::File;
    use std::path::Path;

    pub(super) fn is_at(_: &File, path: &Path) -> bool {
        path.exists()
    }
}
