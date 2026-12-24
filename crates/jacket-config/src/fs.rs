//! File writes shared by jacket and jaic.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Why Windows cannot have a file or folder called `name`, or `None` when it can. A project is
/// shared between systems, so these names are refused on every one of them.
///
/// ```
/// use jacket_config::fs::windows_refuses;
///
/// assert!(windows_refuses("con").is_some());
/// assert!(windows_refuses("Nul.txt").is_some());
/// assert!(windows_refuses("console").is_none());
/// ```
pub fn windows_refuses(name: &str) -> Option<&'static str> {
    const DEVICES: [&str; 6] = ["CON", "PRN", "AUX", "NUL", "CONIN$", "CONOUT$"];

    // A device name keeps its meaning with any extension, and with spaces before it.
    let stem = name.split('.').next().unwrap_or(name).trim_end_matches(' ');
    let numbered = |prefix: &str| {
        stem.get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
            && matches!(
                &stem[prefix.len()..],
                "0" | "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
    };

    if DEVICES.iter().any(|d| stem.eq_ignore_ascii_case(d)) || numbered("COM") || numbered("LPT") {
        return Some("Windows reserves it for a device");
    }

    if name.ends_with(['.', ' ']) {
        return Some("Windows drops a dot or space at the end of a name");
    }

    if name.contains(|c: char| c.is_control() || "<>:\"|?*".contains(c)) {
        return Some("Windows does not allow one of its characters in a file name");
    }

    None
}

/// Writes `bytes` to `path` whole or not at all: to a temporary file in the same folder, then
/// renamed over `path`, so a reader or a crash never leaves half a file. Missing folders above
/// `path` are created, and an existing file keeps its permissions. A symbolic link at `path`
/// stays: the file it leads to is replaced, or created when nothing is there.
///
/// The temporary file's name holds the process id and a counter, so concurrent writers, in one
/// process or several, never share one. A failed write removes it.
pub fn write_atomic(path: &Path, bytes: impl AsRef<[u8]>) -> std::io::Result<()> {
    static COUNT: AtomicU64 = AtomicU64::new(0);

    // Renaming over a link would put a file in its place.
    let path = &resolve_links(path)?;
    let name = path.file_name().ok_or_else(|| {
        std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            format!("`{}` names no file", path.display()),
        )
    })?;

    if let Some(dir) = path.parent().filter(|dir| !dir.as_os_str().is_empty()) {
        std::fs::create_dir_all(dir)?;
    }

    let mut temporary = std::ffi::OsString::from(".");

    temporary.push(name);
    temporary.push(format!(
        ".{}.{}.tmp",
        std::process::id(),
        COUNT.fetch_add(1, Ordering::Relaxed)
    ));

    let temporary: PathBuf = path.with_file_name(temporary);
    let written = std::fs::write(&temporary, bytes)
        .and_then(|()| match std::fs::metadata(path) {
            Ok(meta) => std::fs::set_permissions(&temporary, meta.permissions()),
            Err(_) => Ok(()),
        })
        .and_then(|()| std::fs::rename(&temporary, path));

    if written.is_err() {
        let _ = std::fs::remove_file(&temporary);
    }

    written
}

/// `path`, or what the symbolic links there lead to, which may not exist.
fn resolve_links(path: &Path) -> std::io::Result<PathBuf> {
    let mut current = path.to_path_buf();

    // As many links as Linux follows in one path.
    for _ in 0..=40 {
        let Ok(target) = std::fs::read_link(&current) else {
            return Ok(current);
        };

        // A relative target is read from the folder the link is really in.
        let folder = current
            .parent()
            .filter(|dir| !dir.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let folder = std::fs::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());

        current = folder.join(target);
    }

    Err(std::io::Error::other(format!(
        "`{}` leads through too many symbolic links",
        path.display()
    )))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder of its own below the system temp folder, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            static COUNT: AtomicU64 = AtomicU64::new(0);
            let dir = std::env::temp_dir().join(format!(
                "jacket-config-{name}-{}-{}",
                std::process::id(),
                COUNT.fetch_add(1, Ordering::Relaxed)
            ));

            std::fs::create_dir_all(&dir).unwrap();
            TempDir(dir)
        }

        fn join(&self, path: &str) -> PathBuf {
            self.0.join(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn names(dir: &Path) -> Vec<String> {
        let mut names: Vec<String> = std::fs::read_dir(dir)
            .unwrap()
            .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
            .collect();

        names.sort();
        names
    }

    #[test]
    fn a_write_creates_folders_and_replaces_the_file() {
        let root = TempDir::new("write-atomic");
        let path = root.join("a/b/state.json");

        write_atomic(&path, "one").unwrap();
        write_atomic(&path, b"two").unwrap();
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "two");
        assert_eq!(names(&root.join("a/b")), ["state.json"]);
    }

    #[test]
    fn a_failed_write_leaves_the_target_and_no_temporary_file() {
        let root = TempDir::new("write-atomic-fail");
        let target = root.join("dir");

        // A folder cannot be replaced by a file: the rename fails.
        std::fs::create_dir(&target).unwrap();
        std::fs::write(target.join("keep"), "x").unwrap();
        assert!(write_atomic(&target, "text").is_err());
        assert_eq!(names(&root.0), ["dir"]);
        assert_eq!(names(&target), ["keep"]);
    }

    #[test]
    fn a_path_without_a_file_name_is_an_error() {
        assert!(write_atomic(Path::new("/"), "x").is_err());
    }

    #[cfg(unix)]
    #[test]
    fn an_existing_file_keeps_its_permissions() {
        use std::os::unix::fs::PermissionsExt;

        let root = TempDir::new("write-atomic-mode");
        let path = root.join("run.sh");

        std::fs::write(&path, "old").unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o750)).unwrap();
        write_atomic(&path, "new").unwrap();
        assert_eq!(
            std::fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o750
        );
    }

    /// Makes a symbolic link at `at` to the file `target`. False when this user may not (Windows
    /// without developer mode).
    fn link(target: impl AsRef<Path>, at: PathBuf) -> bool {
        #[cfg(unix)]
        let made = std::os::unix::fs::symlink(target, at);
        #[cfg(windows)]
        let made = std::os::windows::fs::symlink_file(target, at);
        #[cfg(not(any(unix, windows)))]
        let made: std::io::Result<()> = Err(std::io::ErrorKind::Unsupported.into());

        made.is_ok()
    }

    #[test]
    fn a_write_through_links_replaces_the_target_and_keeps_them() {
        let root = TempDir::new("write-atomic-link");

        std::fs::create_dir_all(root.join("near")).unwrap();
        std::fs::create_dir_all(root.join("far")).unwrap();
        std::fs::write(root.join("far/real"), "old").unwrap();

        let up: PathBuf = ["..", "far", "real"].iter().collect();
        let down: PathBuf = ["near", "middle"].iter().collect();

        if !link(up, root.join("near").join("middle")) {
            return;
        }

        assert!(link(down, root.join("first")));

        write_atomic(&root.join("first"), "new").unwrap();
        assert_eq!(
            std::fs::read_to_string(root.join("far/real")).unwrap(),
            "new"
        );
        assert!(root.join("first").is_symlink());
        assert!(root.join("near/middle").is_symlink());
        assert_eq!(names(&root.join("far")), ["real"]);

        assert!(link("later", root.join("dangling")));
        write_atomic(&root.join("dangling"), "made").unwrap();
        assert!(root.join("dangling").is_symlink());
        assert_eq!(std::fs::read_to_string(root.join("later")).unwrap(), "made");

        assert!(link("b", root.join("a")));
        assert!(link("a", root.join("b")));
        assert!(write_atomic(&root.join("a"), "x").is_err());
        assert!(root.join("a").is_symlink() && root.join("b").is_symlink());
    }

    #[test]
    fn concurrent_writers_leave_one_whole_file() {
        let root = TempDir::new("write-atomic-threads");
        let path = root.join("shared");

        std::thread::scope(|scope| {
            for i in 0..8 {
                let path = &path;

                scope.spawn(move || {
                    for _ in 0..20 {
                        write_atomic(path, format!("{i}").repeat(4096)).unwrap();
                    }
                });
            }
        });

        let text = std::fs::read_to_string(&path).unwrap();

        assert_eq!(text.len(), 4096);
        assert!(text.chars().all(|c| c == text.chars().next().unwrap()));
        assert_eq!(names(&root.0), ["shared"]);
    }
}
