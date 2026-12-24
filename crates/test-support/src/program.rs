//! Executables a test puts in place and then runs.
//!
//! A test must not write a program itself with `std::fs::copy` or `std::fs::write`. While the file
//! is open for writing, another test thread that starts a process hands the child a copy of the
//! open handle, and until that child has started its program, running the new file fails with
//! "Text file busy". Here a child process does the writing, so the test process never holds the
//! handle. Windows has no such error, and writes the file directly.

use std::path::Path;

/// Copies the program `from` to `to`, keeping its mode, ready to run.
///
/// # Panics
///
/// When the copy fails.
///
/// ```
/// let dir = test_support::TempDir::new("program-copy-doc");
/// let copy = dir.join(format!("copy{}", std::env::consts::EXE_SUFFIX));
/// test_support::program::copy(std::env::current_exe().unwrap(), &copy);
/// assert!(copy.exists());
/// ```
pub fn copy(from: impl AsRef<Path>, to: impl AsRef<Path>) {
    let (from, to) = (from.as_ref(), to.as_ref());

    #[cfg(unix)]
    crate::process::success_silent(std::process::Command::new("cp").arg("-p").arg(from).arg(to));
    #[cfg(not(unix))]
    std::fs::copy(from, to)
        .unwrap_or_else(|e| panic!("copy {} to {}: {e}", from.display(), to.display()));
}

/// Writes `contents` to `path` as a program anyone may run: the stand-in for a tool.
///
/// # Panics
///
/// When the file cannot be written.
///
/// ```
/// # if cfg!(unix) {
/// let dir = test_support::TempDir::new("program-write-doc");
/// let script = dir.join("tool");
/// test_support::program::write(&script, "#!/bin/sh\necho ready\n");
/// let out = std::process::Command::new(&script).output().unwrap();
/// assert_eq!(out.stdout, b"ready\n");
/// # }
/// ```
pub fn write(path: impl AsRef<Path>, contents: impl AsRef<[u8]>) {
    let path = path.as_ref();

    #[cfg(unix)]
    {
        use std::io::Write;

        let mut child = std::process::Command::new("sh")
            .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
            .arg(path)
            .stdin(std::process::Stdio::piped())
            .spawn()
            .expect("start sh");

        // Dropping the handle ends `cat`'s input.
        child
            .stdin
            .take()
            .expect("piped")
            .write_all(contents.as_ref())
            .expect("send the program to sh");
        let status = child.wait().expect("wait for sh");

        assert!(status.success(), "writing {}: {status}", path.display());
    }

    #[cfg(not(unix))]
    std::fs::write(path, contents).unwrap_or_else(|e| panic!("write {}: {e}", path.display()));
}

#[cfg(all(test, unix))]
mod tests {
    /// Threads that each put a program in place and run it while the others start processes.
    #[test]
    fn a_program_runs_at_once_while_other_threads_start_processes() {
        let dir = crate::TempDir::new("program-busy");
        let original = dir.join("original");

        super::write(&original, "#!/bin/sh\nexit 0\n");
        std::thread::scope(|scope| {
            for thread in 0..16 {
                let (dir, original) = (&dir, &original);

                scope.spawn(move || {
                    for round in 0..50 {
                        let written = dir.join(format!("written-{thread}-{round}"));
                        let copied = dir.join(format!("copied-{thread}-{round}"));

                        super::write(&written, "#!/bin/sh\nexit 0\n");
                        super::copy(original, &copied);

                        for program in [&written, &copied] {
                            let status = std::process::Command::new(program).status();

                            assert!(
                                status.as_ref().is_ok_and(std::process::ExitStatus::success),
                                "{status:?}"
                            );
                        }
                    }
                });
            }
        });
    }
}
