use std::collections::{BTreeMap, BTreeSet};
use std::fs::{File, TryLockError};
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::{LOCK_DIR, OWNED};

/// What an entry is, which decides how it is treated.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// `cache/build/<key>`: one build configuration's intermediates. Evictable.
    Build,
    /// `out/...`: what a command hands the user (executables, the doc site, coverage reports).
    /// Evictable, since a build makes it again.
    Out,
    /// `run/<id>`: one process's scratch. Removed when the process ends, unless it kept files
    /// there (a failed test's folder); then evictable.
    Run,
    /// `keep/...`: state a command reads back (bench baselines). Never evicted.
    Keep,
}

impl Kind {
    /// Every kind, in the order reports list them.
    pub const ALL: [Kind; 4] = [Kind::Out, Kind::Build, Kind::Run, Kind::Keep];

    /// The name `jacket clean --kind` takes.
    pub fn name(self) -> &'static str {
        match self {
            Kind::Build => "build",
            Kind::Out => "out",
            Kind::Run => "run",
            Kind::Keep => "keep",
        }
    }

    /// The folder its entries are in.
    pub fn dir(self) -> &'static str {
        match self {
            Kind::Build => "cache/build",
            Kind::Out => "out",
            Kind::Run => "run",
            Kind::Keep => "keep",
        }
    }

    /// The kind called `name`.
    pub fn from_name(name: &str) -> Option<Kind> {
        Kind::ALL.into_iter().find(|kind| kind.name() == name)
    }

    /// The kind of the entry at `path`, which [`check_path`] has accepted.
    fn of_path(path: &str) -> Kind {
        match path.split('/').next() {
            Some("out") => Kind::Out,
            Some("cache") => Kind::Build,
            Some("run") => Kind::Run,
            _ => Kind::Keep,
        }
    }
}

/// The entries of one kind and their total size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    pub kind: Kind,
    pub entries: u64,
    pub bytes: u64,
}

/// What [`Folder::enforce`] removed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Removed {
    pub entries: u64,
    pub bytes: u64,
    /// The folder's total size afterwards.
    pub total: u64,
}

/// What [`Folder::clean`] takes away.
#[derive(Clone, Debug, Default)]
pub struct CleanOptions {
    /// Only these kinds; `None`: every kind but [`Kind::Keep`] unless `keep` is set.
    pub kinds: Option<Vec<Kind>>,
    /// Include [`Kind::Keep`] entries.
    pub keep: bool,
    /// Report without removing anything.
    pub dry_run: bool,
}

/// What [`Folder::clean`] removed, or would remove on a dry run.
#[derive(Clone, Debug, Default)]
pub struct Cleaned {
    /// Each entry: its path in the folder, its kind and its size.
    pub removed: Vec<(String, Kind, u64)>,
    /// Entries another running jacket holds, which stay.
    pub in_use: Vec<String>,
    /// Whether the folder itself is gone: nothing of anyone else's was left in it.
    pub folder_removed: bool,
}

/// One entry found through its lock file.
struct Found {
    path: String,
    kind: Kind,
    bytes: u64,
    /// When a command last claimed or released it: its lock file's modification time.
    used: SystemTime,
}

/// The output folder, open for one process. Threads share it (`&Folder`).
pub struct Folder {
    root: PathBuf,
    holder: String,
    /// The entries this process holds, each with its locked lock file. Closing a file releases
    /// the lock, and a file left open across `exec` keeps it.
    held: Mutex<BTreeMap<String, File>>,
    /// The entries this process claimed: [`Folder::enforce`] never removes them.
    touched: Mutex<BTreeSet<String>>,
    /// Names the directories this process moves into `trash/`.
    trashed: AtomicU64,
}

/// An entry this process holds: others wait for it and eviction skips it.
pub struct Claim<'a> {
    folder: &'a Folder,
    path: String,
    dir: PathBuf,
    done: bool,
}

impl Claim<'_> {
    /// The entry's directory, which exists.
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// The entry's path in the folder (`cache/build/<key>`).
    pub fn path(&self) -> &str {
        &self.path
    }

    /// The entry's size now, keeping the claim.
    pub fn record(&self) -> u64 {
        measure(&self.dir)
    }

    /// Ends the claim; the entry's size in bytes.
    pub fn finish(mut self) -> u64 {
        self.done = true;
        self.folder.release(&self.path)
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        if !self.done {
            self.folder.release(&self.path);
        }
    }
}

fn io_error(path: &Path, error: &std::io::Error) -> String {
    format!("cannot use `{}`: {error}", path.display())
}

/// A name no other holder has: the process id, the time and a per-process counter, hashed with
/// the process's random hash keys.
fn holder_id() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();

    hasher.write_u32(std::process::id());
    hasher.write_u128(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos()),
    );
    hasher.write_u64(COUNT.fetch_add(1, Ordering::Relaxed));
    format!("{:016x}{:08x}", hasher.finish(), std::process::id())
}

/// The bytes of the files at `path` (a file or a directory), without following links.
pub fn measure(path: &Path) -> u64 {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return 0;
    };

    if !meta.is_dir() {
        return meta.len();
    }

    let mut total = 0;
    let mut stack = vec![path.to_path_buf()];

    while let Some(dir) = stack.pop() {
        let Ok(entries) = std::fs::read_dir(&dir) else {
            continue;
        };

        for entry in entries.flatten() {
            let Ok(meta) = entry.metadata() else {
                continue;
            };

            if meta.is_dir() {
                stack.push(entry.path());
            } else {
                total += meta.len();
            }
        }
    }

    total
}

/// The path of a folder-relative entry name, which is always written with `/`.
fn on_disk(root: &Path, path: &str) -> PathBuf {
    path.split('/')
        .fold(root.to_path_buf(), |dir, part| dir.join(part))
}

/// Checks an entry name: relative, `/`-separated, below one of the names jacket owns.
fn check_path(path: &str) -> Result<(), String> {
    let mut parts = path.split('/');
    let top = parts.next().unwrap_or("");
    let rest: Vec<&str> = parts.collect();

    if !["out", "cache", "run", "keep"].contains(&top)
        || rest.is_empty()
        || rest
            .iter()
            .any(|p| p.is_empty() || *p == "." || *p == ".." || p.contains('\\'))
    {
        return Err(format!(
            "`{path}` is not an entry of the output folder\nnote: entries are below `out/`, `cache/`, `run/` or `keep/`"
        ));
    }

    Ok(())
}

/// The lock file's name for an entry: `/` and `%` are escaped, so the name decodes.
fn lock_name(path: &str) -> String {
    format!("entry-{}", path.replace('%', "%25").replace('/', "%2F"))
}

fn entry_of_lock_name(name: &str) -> Option<String> {
    let path = name
        .strip_prefix("entry-")?
        .replace("%2F", "/")
        .replace("%25", "%");

    check_path(&path).is_ok().then_some(path)
}

/// The note `CACHEDIR.TAG` carries (<https://bford.info/cachedir/>): backup tools skip the folder.
const CACHEDIR_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by jacket.\n# For information about cache directory tags see https://bford.info/cachedir/\n";

/// How often a claim looks again for an entry another jacket holds.
const POLL: Duration = Duration::from_millis(25);

fn touch(file: &File) {
    let _ = file.set_modified(SystemTime::now());
}

impl Folder {
    /// Opens the folder at `root`, creating it, its `CACHEDIR.TAG` and its `.gitignore` (`*`)
    /// when they are missing.
    pub fn open(root: &Path) -> Result<Folder, String> {
        let root = std::path::absolute(root).map_err(|e| io_error(root, &e))?;
        let lock_dir = root.join(LOCK_DIR);

        std::fs::create_dir_all(&lock_dir).map_err(|e| io_error(&lock_dir, &e))?;

        for (name, text) in [(".gitignore", "*\n"), ("CACHEDIR.TAG", CACHEDIR_TAG)] {
            let path = root.join(name);

            if !path.exists() {
                std::fs::write(&path, text).map_err(|e| io_error(&path, &e))?;
            }
        }

        // The SQLite index of an earlier jacket: the folder is described by its lock files now.
        for name in ["jacket.sqlite", "jacket.sqlite-wal", "jacket.sqlite-shm"] {
            let _ = std::fs::remove_file(root.join(name));
        }

        Ok(Folder {
            root,
            holder: holder_id(),
            held: Mutex::new(BTreeMap::new()),
            touched: Mutex::new(BTreeSet::new()),
            trashed: AtomicU64::new(0),
        })
    }

    /// The folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    fn lock_dir(&self) -> PathBuf {
        self.root.join(LOCK_DIR)
    }

    fn open_lock(&self, name: &str) -> Result<File, String> {
        let path = self.lock_dir().join(name);

        File::options()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(&path)
            .map_err(|e| io_error(&path, &e))
    }

    /// The lock that keeps claims out while an entry's lock file is removed. Claims take it
    /// shared for the moment they open and lock their entry's file; removal takes it exclusive.
    fn folder_lock(&self, exclusive: bool) -> Result<File, String> {
        let file = self.open_lock("folder")?;
        let locked = if exclusive {
            file.lock()
        } else {
            file.lock_shared()
        };

        locked.map_err(|e| io_error(&self.lock_dir().join("folder"), &e))?;
        Ok(file)
    }

    /// Claims the entry `path`, creating its directory, and waits while another jacket holds it.
    /// Claims of different entries never wait for each other.
    pub fn claim(&self, kind: Kind, path: &str) -> Result<Claim<'_>, String> {
        self.claim_with(kind, path, || {})
    }

    /// [`Folder::claim`], calling `on_wait` once if the entry is held and the claim must wait.
    pub fn claim_with(
        &self,
        kind: Kind,
        path: &str,
        on_wait: impl FnOnce(),
    ) -> Result<Claim<'_>, String> {
        check_path(path)?;

        if !path.starts_with(kind.dir()) {
            return Err(format!(
                "`{path}` is not an entry of kind `{}`\nnote: those are below `{}/`",
                kind.name(),
                kind.dir()
            ));
        }

        let mut on_wait = Some(on_wait);
        let name = lock_name(path);
        let file = loop {
            let guard = self.folder_lock(false)?;
            let file = self.open_lock(&name)?;

            match file.try_lock() {
                Ok(()) => break file,
                Err(TryLockError::WouldBlock) => {}
                Err(TryLockError::Error(e)) => {
                    return Err(io_error(&self.lock_dir().join(&name), &e));
                }
            }

            drop(guard);

            if let Some(on_wait) = on_wait.take() {
                on_wait();
            }

            std::thread::sleep(POLL);
        };
        let dir = on_disk(&self.root, path);

        std::fs::create_dir_all(&dir).map_err(|e| io_error(&dir, &e))?;
        touch(&file);
        self.touched.lock().unwrap().insert(path.to_string());
        self.held.lock().unwrap().insert(path.to_string(), file);

        Ok(Claim {
            folder: self,
            path: path.to_string(),
            dir,
            done: false,
        })
    }

    /// Ends this process's claim on `path`; the entry's size.
    fn release(&self, path: &str) -> u64 {
        if let Some(file) = self.held.lock().unwrap().remove(path) {
            touch(&file);
        }

        measure(&on_disk(&self.root, path))
    }

    /// Claims the entry `path` until the folder closes: for an entry a command uses throughout
    /// (a coverage report it writes at the end, the bench baselines it reads and writes). Its
    /// directory, which exists.
    pub fn hold(&self, kind: Kind, path: &str) -> Result<PathBuf, String> {
        let mut claim = self.claim(kind, path)?;

        // Released by `Drop for Folder`.
        claim.done = true;
        Ok(claim.dir.clone())
    }

    /// This process's scratch folder, `run/<id>`, created on first use. It stays claimed until
    /// the folder closes; then it is removed if empty and otherwise kept as an evictable entry.
    pub fn scratch(&self) -> Result<PathBuf, String> {
        self.hold(Kind::Run, &format!("run/{}", self.holder))
    }

    /// Hands this process's claims to a program it is about to `exec`: the lock files stay open
    /// across the exec, so the program holds every claim still held until it ends. Unix only: on
    /// Windows jacket starts the program and waits, holding the claims itself.
    #[cfg(unix)]
    pub fn keep_across_exec(&self) -> Result<(), String> {
        for file in self.held.lock().unwrap().values() {
            rustix::io::fcntl_setfd(file, rustix::io::FdFlags::empty()).map_err(|e| {
                format!(
                    "cannot pass the output folder's locks to the program: {e}\nnote: {}",
                    self.root.display()
                )
            })?;
        }

        Ok(())
    }

    /// Every entry with a lock file and a directory, by path. A lock file without a directory
    /// belongs to an entry removed by hand; `forget` removes it when nobody holds it.
    fn entries(&self, forget: bool) -> Result<Vec<Found>, String> {
        let lock_dir = self.lock_dir();
        let mut found = Vec::new();

        for item in std::fs::read_dir(&lock_dir).map_err(|e| io_error(&lock_dir, &e))? {
            let Ok(item) = item else {
                continue;
            };
            let name = item.file_name();
            let Some(path) = name.to_str().and_then(entry_of_lock_name) else {
                continue;
            };
            let dir = on_disk(&self.root, &path);

            if !dir.is_dir() {
                if forget && self.try_lock_entry(&path).is_ok_and(|file| file.is_some()) {
                    let _ = std::fs::remove_file(item.path());
                }

                continue;
            }

            found.push(Found {
                kind: Kind::of_path(&path),
                bytes: measure(&dir),
                used: item
                    .metadata()
                    .and_then(|m| m.modified())
                    .unwrap_or(UNIX_EPOCH),
                path,
            });
        }

        found.sort_by(|a, b| a.path.cmp(&b.path));
        Ok(found)
    }

    /// Locks the entry's lock file for removal, when nobody holds the entry. The caller holds
    /// the folder lock exclusively.
    fn try_lock_entry(&self, path: &str) -> Result<Option<File>, String> {
        let name = lock_name(path);
        let file = self.open_lock(&name)?;

        match file.try_lock() {
            Ok(()) => Ok(Some(file)),
            Err(TryLockError::WouldBlock) => Ok(None),
            Err(TryLockError::Error(e)) => Err(io_error(&self.lock_dir().join(name), &e)),
        }
    }

    /// Moves a locked entry's directory into `trash/` and removes its lock file: instant, so
    /// the folder lock is held briefly; the files are deleted after it is let go. `None` when
    /// the directory cannot be moved now (a file open on Windows).
    fn retire(&self, path: &str) -> Result<Option<PathBuf>, String> {
        let trash = self.root.join("trash");

        std::fs::create_dir_all(&trash).map_err(|e| io_error(&trash, &e))?;

        let target = trash.join(format!(
            "{}-{}",
            self.holder,
            self.trashed.fetch_add(1, Ordering::Relaxed)
        ));

        if let Err(error) = std::fs::rename(on_disk(&self.root, path), &target) {
            if cfg!(windows) {
                return Ok(None);
            }

            return Err(format!(
                "cannot move `{path}` out of the output folder: {error}\nnote: a file system mounted inside {} cannot be cleaned; remove it from there",
                self.root.display()
            ));
        }

        let _ = std::fs::remove_file(self.lock_dir().join(lock_name(path)));
        Ok(Some(target))
    }

    /// Deletes everything in `trash/`: this process's moves and any a crashed jacket left.
    fn empty_trash(&self) {
        let trash = self.root.join("trash");

        if trash.is_dir() {
            let _ = std::fs::remove_dir_all(&trash);
        }
    }

    /// The entries of each kind and their size. Kinds without entries are left out.
    pub fn usage(&self) -> Result<Vec<Usage>, String> {
        let entries = self.entries(false)?;

        Ok(Kind::ALL
            .into_iter()
            .filter_map(|kind| {
                let of: Vec<&Found> = entries.iter().filter(|e| e.kind == kind).collect();

                (!of.is_empty()).then(|| Usage {
                    kind,
                    entries: of.len() as u64,
                    bytes: of.iter().map(|e| e.bytes).sum(),
                })
            })
            .collect())
    }

    /// The size of every entry together.
    pub fn total(&self) -> Result<u64, String> {
        Ok(self.entries(false)?.iter().map(|e| e.bytes).sum())
    }

    /// Keeps the folder under `cap` bytes. When it is over, the entries least recently used go
    /// first (oldest modification time of the lock file, which every claim and release stamps)
    /// until the total is at most 80% of `cap`, so the next command does not evict again at
    /// once. `keep/` entries, entries another jacket holds and entries this process claimed stay,
    /// even when that leaves the folder over `cap`.
    pub fn enforce(&self, cap: u64) -> Result<Removed, String> {
        let removed = {
            let _folder = self.folder_lock(true)?;
            let mut entries = self.entries(true)?;
            let mut total: u64 = entries.iter().map(|e| e.bytes).sum();
            let mut removed = Removed::default();

            if total > cap {
                let goal = cap / 5 * 4;
                let touched = self.touched.lock().unwrap().clone();

                entries.retain(|e| e.kind != Kind::Keep && !touched.contains(&e.path));
                entries.sort_by(|a, b| a.used.cmp(&b.used).then_with(|| a.path.cmp(&b.path)));

                for entry in entries {
                    if total <= goal {
                        break;
                    }

                    let Some(_lock) = self.try_lock_entry(&entry.path)? else {
                        continue;
                    };

                    if self.retire(&entry.path)?.is_some() {
                        total -= entry.bytes;
                        removed.entries += 1;
                        removed.bytes += entry.bytes;
                    }
                }
            }

            removed.total = total;
            removed
        };

        self.empty_trash();
        Ok(removed)
    }

    /// Removes entries (`options` says which), skipping those another running jacket holds. A
    /// full clean with nothing in use also removes what jacket owns but did not record, then
    /// its own files, then the folder when nothing else is in it.
    pub fn clean(self, options: &CleanOptions) -> Result<Cleaned, String> {
        let wanted = |kind: Kind| match &options.kinds {
            Some(kinds) => kinds.contains(&kind),
            None => kind != Kind::Keep || options.keep,
        };
        let mut cleaned = Cleaned::default();

        {
            let _folder = self.folder_lock(true)?;

            for entry in self.entries(true)? {
                if !wanted(entry.kind) {
                    continue;
                }

                if options.dry_run {
                    if self.try_lock_entry(&entry.path)?.is_some() {
                        cleaned.removed.push((entry.path, entry.kind, entry.bytes));
                    } else {
                        cleaned.in_use.push(entry.path);
                    }

                    continue;
                }

                let Some(_lock) = self.try_lock_entry(&entry.path)? else {
                    cleaned.in_use.push(entry.path);
                    continue;
                };

                if self.retire(&entry.path)?.is_some() {
                    cleaned.removed.push((entry.path, entry.kind, entry.bytes));
                } else {
                    cleaned.in_use.push(entry.path);
                }
            }
        }

        if options.dry_run {
            return Ok(cleaned);
        }

        self.empty_trash();

        if options.kinds.is_none() && cleaned.in_use.is_empty() {
            cleaned.folder_removed = self.remove_folder(options.keep);
        }

        Ok(cleaned)
    }

    /// The end of a full clean: what jacket owns goes (`keep/` only with `keep`), then the lock
    /// files and the folder's own files when nothing of anyone else's is left.
    fn remove_folder(&self, keep: bool) -> bool {
        for name in OWNED {
            if name == "keep" && !keep {
                continue;
            }

            let _ = std::fs::remove_dir_all(self.root.join(name));
        }

        if self.root.join("keep").exists() {
            return false;
        }

        let foreign = std::fs::read_dir(&self.root).map_or(true, |entries| {
            entries.flatten().any(|e| {
                let name = e.file_name();

                name != ".gitignore" && name != "CACHEDIR.TAG"
            })
        });

        if foreign {
            return false;
        }

        let _ = std::fs::remove_file(self.root.join(".gitignore"));
        let _ = std::fs::remove_file(self.root.join("CACHEDIR.TAG"));

        std::fs::remove_dir(&self.root).is_ok()
    }
}

impl Drop for Folder {
    /// Ends this process's claims: the scratch folder is removed when empty, and the rest are
    /// stamped as just used.
    fn drop(&mut self) {
        let held = std::mem::take(&mut *self.held.lock().unwrap());

        if held.is_empty() {
            return;
        }

        let scratch = format!("run/{}", self.holder);
        let _folder = self.folder_lock(true);

        for (path, file) in held {
            touch(&file);

            if path == scratch && std::fs::remove_dir(on_disk(&self.root, &path)).is_ok() {
                let _ = std::fs::remove_file(self.lock_dir().join(lock_name(&path)));
            }
        }
    }
}

#[cfg(test)]
mod tests;
