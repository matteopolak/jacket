//! Reading the stdlib's module index on a thread of its own. The first read of a stdlib folder
//! takes about a second, which the idle warm-up would otherwise spend on the editor's thread a
//! slice at a time, starting over after every message. The thread hands the list it read to
//! the warm-up once it wakes the editor's loop, and keeps it for the process
//! (`module_index::KEPT_STDLIBS`).
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use super::Sources;
use super::module_index::SharedStdlib;

pub(crate) type Wake = Arc<dyn Fn() + Send + Sync>;

/// What a read on the thread answers: the list it read, and a problem keeping it in the store.
type Read = (Option<Arc<SharedStdlib>>, Option<String>);

#[derive(Default)]
pub(crate) struct StdlibReader {
    /// Called on the thread once its read is done; none, the stdlib is read where it is asked
    /// for.
    wake: Option<Wake>,
    /// The folder being read, and what the thread answers before it wakes the loop.
    reading: Option<(PathBuf, Arc<OnceLock<Read>>)>,
    /// The folder being read, as the files are keyed.
    keyed: PathBuf,
    /// The files in the folder being read that changed since it began: stale in the list the
    /// thread answers.
    changed: BTreeSet<PathBuf>,
    /// A file in the folder being read was created or deleted: the list the thread answers may
    /// miss a module or name one that is gone.
    listing_changed: bool,
    /// The last folder read here, after which the warm-up reads it itself if it is still not
    /// at hand (a list that could not be kept would otherwise be read over and over).
    read: Option<PathBuf>,
}

impl StdlibReader {
    /// Reads on a thread of its own from now on, calling `wake` once a read is done.
    pub(crate) fn use_thread(&mut self, wake: Wake) {
        self.wake = Some(wake);
    }

    /// A read on the thread is done and the warm-up has not taken it yet.
    pub(crate) fn landed(&self) -> bool {
        self.reading
            .as_ref()
            .is_some_and(|(_, done)| done.get().is_some())
    }

    /// Takes back a read the thread finished: the folder, the list it read (none when a file in
    /// it was created or deleted since the read began), a problem it had keeping the list in the
    /// store, and the files that changed since the read began.
    pub(super) fn finished(&mut self) -> Option<(PathBuf, Read, BTreeSet<PathBuf>)> {
        if !self.landed() {
            return None;
        }

        let (dir, done) = self.reading.take()?;
        let (list, problem) = done.get().cloned()?;
        let list = list.filter(|_| !std::mem::take(&mut self.listing_changed));

        self.read = Some(dir.clone());
        Some((dir, (list, problem), std::mem::take(&mut self.changed)))
    }

    /// `path` changed on disk. A change the read may have missed is told by this event alone:
    /// an edit soon after it that keeps the file's size can leave its stamp as it was.
    pub(crate) fn changed(&mut self, path: &Path, created_or_deleted: bool) {
        // Events name files by their canonical key, which the folder may be spelled apart from
        // (a symlinked stdlib).
        if self.reading.is_some()
            && (path.starts_with(&self.keyed)
                || self
                    .reading
                    .as_ref()
                    .is_some_and(|(dir, _)| path.starts_with(dir)))
        {
            if created_or_deleted {
                self.listing_changed = true;
            } else {
                self.changed.insert(path.to_path_buf());
            }
        }
    }

    /// Whether the stdlib folder `dir`, which `sources` has no list of at hand, is being read on
    /// the thread: started there unless it was read there last.
    pub(super) fn reading(&mut self, sources: &Sources, dir: &Path) -> bool {
        if self.reading.is_some() {
            return true;
        }

        let Some(wake) = self
            .wake
            .clone()
            .filter(|_| self.read.as_deref() != Some(dir))
        else {
            return false;
        };
        let env = sources.env.clone();
        let store = sources.store.map(Path::to_path_buf);
        let folder = dir.to_path_buf();
        let done = Arc::new(OnceLock::new());
        let answer = done.clone();
        // Scanning recurses on the syntax tree: the compiler's stack, as a compile worker has.
        let thread = std::thread::Builder::new()
            .name("jailsp-stdlib".into())
            .stack_size(1 << 30)
            .spawn(move || {
                jaic::priority::lower();
                let keys = jaic::paths::CanonCache::default();
                let sources = Sources::bare(&env, &keys, store.as_deref());

                let _ = answer.set(sources.keep_stdlib(&folder));

                wake();
            });

        if thread.is_err() {
            return false;
        }

        self.keyed = sources.key(dir);
        self.reading = Some((dir.to_path_buf(), done));
        self.changed.clear();
        self.listing_changed = false;
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, channel};
    use std::time::Duration;

    use jaic::sema::NativeFs;

    use super::*;
    use crate::{DocumentUri, Environment, Limits, Session};

    /// A session reading the stdlib `<tmp>/<name>/stdlib` (one module, `Alpha`, declaring
    /// `alpha_one`) on a thread, with a document of its project open; and what the read wakes.
    fn reading(name: &str) -> (PathBuf, Session, Receiver<()>) {
        let root = std::env::temp_dir().join(format!("jailsp-{name}-{}", std::process::id()));
        let stdlib = root.join("stdlib");
        let _ = std::fs::remove_dir_all(&root);

        std::fs::create_dir_all(stdlib.join("Alpha")).unwrap();
        std::fs::create_dir_all(root.join("project")).unwrap();
        std::fs::write(stdlib.join("Alpha/module.jai"), "alpha_one :: 1;\n").unwrap();
        let folder = stdlib.clone();
        let mut session = Session::with_environment(
            Limits::default(),
            Environment {
                services: None,
                fs: Arc::new(NativeFs),
                options: Arc::new(move |_| {
                    let mut options = jaic::sema::Options::host();

                    options.import_paths = vec![folder.clone()];
                    options.set_stdlib(&NativeFs, &folder);
                    options
                }),
            },
        );
        let (sender, woken) = channel();

        session.compile_on_workers(Arc::new(move || {
            let _ = sender.send(());
        }));
        let uri =
            DocumentUri::parse(&format!("file://{}/project/main.jai", root.display())).unwrap();

        session.open(uri, 1, "main :: () {}".to_string()).unwrap();
        assert!(session.land_parses(true));
        assert!(session.warm_auto_import_unless_interrupted());
        assert!(
            !session.index.borrow().warm,
            "the stdlib is still being read"
        );

        while !session.stdlib_read_landed() {
            woken
                .recv_timeout(Duration::from_secs(30))
                .expect("the read wakes the loop");
        }

        (root, session, woken)
    }

    /// The names the session's stdlib list declares.
    fn stdlib_names(session: &Session) -> Vec<String> {
        let index = session.index.borrow();
        let (_, cache) = index.stdlib.as_ref().expect("a stdlib list");

        cache
            .modules
            .iter()
            .flat_map(|m| m.decls.iter().map(|d| d.name.clone()))
            .collect()
    }

    #[test]
    fn the_warm_up_leaves_the_first_stdlib_read_to_a_thread_of_its_own() {
        let (root, session, _woken) = reading("reader");

        assert!(session.warm_auto_import_unless_interrupted());
        assert!(session.index.borrow().warm);
        assert!(!session.stdlib_read_landed());
        assert_eq!(stdlib_names(&session), ["alpha_one"]);
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn a_stdlib_file_changed_during_the_read_is_read_again_by_the_warm_up() {
        let (root, mut session, _woken) = reading("reader-changed");
        let module = root.join("stdlib/Alpha/module.jai");

        std::fs::write(&module, "alpha_two :: 2;\n").unwrap();
        session.file_changed(&module, false);

        assert!(session.warm_auto_import_unless_interrupted());
        assert!(session.index.borrow().warm);
        assert_eq!(stdlib_names(&session), ["alpha_two"]);
        let _ = std::fs::remove_dir_all(&root);
    }
}
