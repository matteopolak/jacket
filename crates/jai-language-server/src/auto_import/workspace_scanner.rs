//! Scanning the workspace's files on a thread of their own once its folders are known. Before
//! any build metaprogram has run, the first request that asks which program a file is in reads
//! every project file for the file's loaders: 140 ms of the editor's thread for 80k lines.
//! While the thread scans, what would read the project waits for it (`Session::scanning`); its
//! scans are then used for each file whose stamp is still the one it was scanned at.
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use jaic::fxhash::HashMap;

use super::stdlib_reader::Wake;
use super::{Index, Sources};
use crate::exports::FileScan;
use crate::semantic::Environment;

/// Scans by key, each with the stamp of the file before it was read.
pub(super) type Scans = HashMap<PathBuf, (Option<u64>, Arc<FileScan>)>;

#[derive(Default)]
pub(crate) struct WorkspaceScanner {
    /// Called on the thread once its scans are done; none, files are scanned where they are
    /// asked for.
    wake: Option<Wake>,
    /// What the thread for the current folders made, once it is done.
    scans: Option<Arc<OnceLock<Scans>>>,
    /// The warm-up ran since the thread was done.
    warmed: bool,
}

impl WorkspaceScanner {
    /// Scans on a thread of its own from now on, calling `wake` once a scan is done.
    pub(crate) fn use_thread(&mut self, wake: Wake) {
        self.wake = Some(wake);
    }

    /// Scans the project files under `folders` on a thread, in place of what was scanned for
    /// the folders before.
    pub(crate) fn scan(&mut self, env: &Environment, folders: &[PathBuf]) {
        self.scans = None;
        self.warmed = false;

        let Some(wake) = self.wake.clone().filter(|_| !folders.is_empty()) else {
            return;
        };
        let env = env.clone();
        let folders = folders.to_vec();
        let scans = Arc::new(OnceLock::new());
        let made = scans.clone();
        // Scanning recurses on the syntax tree: the compiler's stack, as a compile worker has.
        let thread = std::thread::Builder::new()
            .name("jailsp-scan".into())
            .stack_size(1 << 30)
            .spawn(move || {
                jaic::priority::lower();
                let _named = jaic::progress::work("scanning the workspace");
                // What waits for the scans waits for this set, so a scan that panics still sets
                // it: with nothing, each file is scanned where it is asked for. The environment
                // is only read.
                let scans = scan_or_nothing(|| scan(&env, &folders));

                let _ = made.set(scans);

                wake();
            });

        if thread.is_ok() {
            self.scans = Some(scans);
        }
    }

    /// The thread is still scanning.
    pub(crate) fn scanning(&self) -> bool {
        self.scans
            .as_ref()
            .is_some_and(|scans| scans.get().is_none())
    }

    /// The thread is done and the warm-up has not run since.
    pub(crate) fn landed(&self) -> bool {
        !self.warmed
            && self
                .scans
                .as_ref()
                .is_some_and(|scans| scans.get().is_some())
    }

    /// The warm-up ran: once the thread is done, it has nothing more to wait for.
    pub(super) fn warmed(&mut self) {
        self.warmed = !self.scanning();
    }

    /// The scans of the current folders, there once the thread is done.
    pub(super) fn scans(&self) -> Option<Arc<OnceLock<Scans>>> {
        self.scans.clone()
    }
}

fn scan(env: &Environment, folders: &[PathBuf]) -> Scans {
    let keys = jaic::paths::CanonCache::default();
    let sources = Sources::bare(env, &keys, None);
    let mut index = Index::default();

    for folder in folders {
        let files = sources.project_files(&mut index, folder);

        sources.scan_all(&mut index, &files);
    }

    index.files
}

/// What `scan_files` finds, or nothing when it panics; the panic's message goes to standard
/// error, where the editor's log for the server shows it.
fn scan_or_nothing<T: Default>(scan_files: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(scan_files)).unwrap_or_else(|payload| {
        let what = payload
            .downcast_ref::<&str>()
            .map(std::string::ToString::to_string)
            .or_else(|| payload.downcast_ref::<String>().cloned())
            .unwrap_or_else(|| "unknown panic".into());

        eprintln!(
            "jailsp: the workspace scan panicked: {what}; files are scanned when they are asked for"
        );
        T::default()
    })
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use jaic::sema::NativeFs;

    use super::*;
    use crate::{Environment, Limits, Session};

    #[test]
    fn a_scan_that_panics_gives_nothing() {
        let scans: Vec<u8> = scan_or_nothing(|| panic!("scanner broke"));

        assert!(scans.is_empty());
        assert_eq!(scan_or_nothing(|| vec![1u8]), vec![1]);
    }

    fn names(scan: &FileScan) -> Vec<&str> {
        scan.exports().map(|d| d.name.as_str()).collect()
    }

    #[test]
    fn the_thread_scans_are_used_while_their_files_are_unchanged() {
        let root = std::env::temp_dir().join(format!("jailsp-scanner-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&root);

        std::fs::create_dir_all(&root).unwrap();
        std::fs::write(root.join("kept.jai"), "kept :: 1;\n").unwrap();
        std::fs::write(root.join("edited.jai"), "before :: 1;\n").unwrap();
        let mut session = Session::new(
            Limits::default(),
            Environment {
                services: None,
                fs: Arc::new(NativeFs),
                options: Arc::new(|_| jaic::sema::Options::host()),
            },
        );
        let (sender, woken) = channel();

        session.compile_on_workers(Arc::new(move || {
            let _ = sender.send(());
        }));
        session.set_workspace_folders(vec![root.clone()]);

        while session.scanning() {
            woken
                .recv_timeout(Duration::from_secs(30))
                .expect("the scan wakes the loop");
        }

        // Longer, so the stamp moves whatever the clock's resolution.
        std::fs::write(root.join("edited.jai"), "after_the_edit :: 2;\n").unwrap();
        let scans = session.workspace_scanner.borrow().scans().unwrap();
        let made = scans.get().unwrap();
        let env = session.environment.clone();
        let sources = session.sources(&env);
        let mut index = Index::default();
        let kept = sources.scan(&mut index, &root.join("kept.jai"));
        let edited = sources.scan(&mut index, &root.join("edited.jai"));
        let key = |name: &str| sources.key(Path::new(&root.join(name)));

        assert!(Arc::ptr_eq(&kept, &made[&key("kept.jai")].1));
        assert_eq!(names(&made[&key("edited.jai")].1), ["before"]);
        assert_eq!(names(&edited), ["after_the_edit"]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
