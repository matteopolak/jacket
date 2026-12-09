//! Reading the stdlib's module index on a thread of its own. The first read of a stdlib folder
//! takes about a second, which the idle warm-up would otherwise spend on the editor's thread a
//! slice at a time, starting over after every message. The list such a read makes is kept for
//! the process (`module_index::KEPT_STDLIBS`), where the warm-up finds it once the thread wakes
//! the editor's loop.
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use super::Sources;

pub(crate) type Wake = Arc<dyn Fn() + Send + Sync>;

#[derive(Default)]
pub(crate) struct StdlibReader {
    /// Called on the thread once its read is done; none, the stdlib is read where it is asked
    /// for.
    wake: Option<Wake>,
    /// The folder being read, and what the thread answers before it wakes the loop: a problem
    /// keeping the list in the store.
    reading: Option<(PathBuf, Arc<OnceLock<Option<String>>>)>,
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

    /// Takes back a read the thread finished, answering a problem it had keeping the list in
    /// the store.
    pub(super) fn finished(&mut self) -> Option<String> {
        if !self.landed() {
            return None;
        }

        let (dir, done) = self.reading.take()?;

        self.read = Some(dir);
        done.get().cloned().flatten()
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

        self.reading = Some((dir.to_path_buf(), done));
        true
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use jaic::sema::NativeFs;

    use super::*;
    use crate::{DocumentUri, Environment, Limits, Session};

    #[test]
    fn the_warm_up_leaves_the_first_stdlib_read_to_a_thread_of_its_own() {
        let root = std::env::temp_dir().join(format!("jailsp-reader-{}", std::process::id()));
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

        assert!(session.warm_auto_import_unless_interrupted());
        assert!(session.index.borrow().warm);
        assert!(!session.stdlib_read_landed());
        let _ = std::fs::remove_dir_all(&root);
    }
}
