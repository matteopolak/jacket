//! [`Index`]: the SQLite file that records the folder's entries, the jackets using it and which
//! entries each one holds.
//!
//! Every running jacket that opens the folder is a holder: it creates `run/<id>.lock` and keeps
//! an exclusive OS lock on it until it closes the index. The OS drops that lock when the process
//! ends, however it ends, so "can another process lock this file?" tells a live holder from a
//! dead one without pids or timeouts. A lease ties an entry to its holder; an entry with a live
//! lease is never evicted or cleaned, and a second claim on it waits.
//!
//! Every change is one short SQLite transaction (WAL mode, `BEGIN IMMEDIATE`), so concurrent
//! jackets serialise only for those microseconds. Removing an entry is two steps: a transaction
//! moves its row into the `trash` table, which takes it out of every size and touches no file;
//! deleting the files comes later, from [`Index::empty_trash`] or a detached [`reaper`]. A
//! deleter takes a trash row and renames its directory into `trash/` in one transaction, so it
//! never deletes files a new claim of the same path has written; a claim of a path still in the
//! trash clears it itself first.
use std::collections::BTreeSet;
use std::fs::File;
use std::hash::{BuildHasher, Hasher};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use crate::{INDEX_FILE, LAYOUT, OWNED};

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

    /// The name the index stores and `jacket clean --kind` takes.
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
}

/// The entries of one kind and their total size.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Usage {
    pub kind: Kind,
    pub entries: u64,
    pub bytes: u64,
}

/// What [`Index::enforce`] removed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Removed {
    pub entries: u64,
    pub bytes: u64,
    /// The folder's total size afterwards.
    pub total: u64,
}

/// What [`Index::clean`] takes away.
#[derive(Clone, Debug, Default)]
pub struct CleanOptions {
    /// Only these kinds; `None`: every kind but [`Kind::Keep`] unless `keep` is set.
    pub kinds: Option<Vec<Kind>>,
    /// Include [`Kind::Keep`] entries.
    pub keep: bool,
    /// Report without removing anything.
    pub dry_run: bool,
}

/// What [`Index::clean`] removed, or would remove on a dry run.
#[derive(Clone, Debug, Default)]
pub struct Cleaned {
    /// Each entry: its path in the folder, its kind and its recorded size.
    pub removed: Vec<(String, Kind, u64)>,
    /// Entries another running jacket holds, which stay.
    pub in_use: Vec<String>,
    /// Whether the folder itself is gone: nothing of anyone else's was left in it.
    pub folder_removed: bool,
}

/// The index of an output folder, open for one process. Threads share it (`&Index`).
pub struct Index {
    root: PathBuf,
    conn: Mutex<Connection>,
    holder: String,
    /// The exclusive lock on `run/<holder>.lock`, held while the index is open.
    lock: Option<File>,
    /// The entries this process claimed: [`Index::enforce`] never removes them.
    touched: Mutex<BTreeSet<String>>,
    /// Names the directories this process moves into `trash/`.
    trashed: AtomicU64,
}

/// An entry this process holds: others wait for it and eviction skips it. When the claim ends
/// (dropped or [`Claim::finish`]ed) the entry's size is measured, once, from its own files.
pub struct Claim<'a> {
    index: &'a Index,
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

    /// Records the entry's size now, keeping the claim.
    pub fn record(&self) -> Result<u64, String> {
        self.index.record(&self.path)
    }

    /// Ends the claim; the entry's size in bytes.
    pub fn finish(mut self) -> Result<u64, String> {
        self.done = true;
        self.index.release(&self.path)
    }
}

impl Drop for Claim<'_> {
    fn drop(&mut self) {
        if !self.done {
            let _ = self.index.release(&self.path);
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as i64)
}

fn sql_error(root: &Path, error: &rusqlite::Error) -> String {
    format!(
        "the index of the output folder `{}`: {error}",
        root.join(INDEX_FILE).display()
    )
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

    if !OWNED.contains(&top)
        || top == "trash"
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

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS meta(key TEXT PRIMARY KEY, value TEXT NOT NULL) STRICT;
CREATE TABLE IF NOT EXISTS entry(
    path TEXT PRIMARY KEY,
    kind TEXT NOT NULL,
    bytes INTEGER NOT NULL DEFAULT 0,
    created INTEGER NOT NULL,
    last_used INTEGER NOT NULL
) STRICT;
CREATE INDEX IF NOT EXISTS entry_last_used ON entry(last_used);
CREATE TABLE IF NOT EXISTS holder(id TEXT PRIMARY KEY, pid INTEGER NOT NULL, started INTEGER NOT NULL) STRICT;
CREATE TABLE IF NOT EXISTS lease(path TEXT NOT NULL, holder TEXT NOT NULL, PRIMARY KEY(path, holder)) STRICT;
CREATE TABLE IF NOT EXISTS trash(path TEXT PRIMARY KEY) STRICT;
";

/// The note `CACHEDIR.TAG` carries (<https://bford.info/cachedir/>): backup tools skip the folder.
const CACHEDIR_TAG: &str = "Signature: 8a477f597d28d172789f06886806bc55\n# This file is a cache directory tag created by jacket.\n# For information about cache directory tags see https://bford.info/cachedir/\n";

impl Index {
    /// Opens the folder at `root`, creating it, its `CACHEDIR.TAG`, its `.gitignore` (`*`) and
    /// the index when they are missing, and registers this process as a holder. Fails on a
    /// folder another layout made.
    pub fn open(root: &Path) -> Result<Index, String> {
        let root = std::path::absolute(root).map_err(|e| io_error(root, &e))?;

        std::fs::create_dir_all(root.join("run")).map_err(|e| io_error(&root, &e))?;

        for (name, text) in [(".gitignore", "*\n"), ("CACHEDIR.TAG", CACHEDIR_TAG)] {
            let path = root.join(name);

            if !path.exists() {
                std::fs::write(&path, text).map_err(|e| io_error(&path, &e))?;
            }
        }

        // The lock file is locked under another name and then renamed into place, so no other
        // jacket ever sees `<id>.lock` unlocked and takes this holder for a dead one.
        let holder = holder_id();
        let lock_path = root.join("run").join(format!("{holder}.lock"));
        let new_path = root.join("run").join(format!("{holder}.new"));
        let lock = File::create(&new_path).map_err(|e| io_error(&new_path, &e))?;

        lock.try_lock().map_err(|e| {
            format!(
                "cannot lock `{}`: {e}\nnote: the output folder must be on a file system with file locks",
                new_path.display()
            )
        })?;
        std::fs::rename(&new_path, &lock_path).map_err(|e| io_error(&lock_path, &e))?;

        // Switching a new database to WAL can fail at once with "database is locked", without
        // waiting, while another connection opens it; one jacket at a time opens and sets up,
        // taking turns on the folder's `CACHEDIR.TAG`.
        let tag_path = root.join("CACHEDIR.TAG");
        let opening = File::open(&tag_path).map_err(|e| io_error(&tag_path, &e))?;

        opening.lock().map_err(|e| io_error(&tag_path, &e))?;

        let conn = Connection::open(root.join(INDEX_FILE)).map_err(|e| sql_error(&root, &e))?;

        conn.busy_timeout(Duration::from_secs(60))
            .map_err(|e| sql_error(&root, &e))?;
        conn.pragma_update(None, "journal_mode", "WAL")
            .map_err(|e| sql_error(&root, &e))?;
        conn.pragma_update(None, "synchronous", "NORMAL")
            .map_err(|e| sql_error(&root, &e))?;

        let index = Index {
            root,
            conn: Mutex::new(conn),
            holder,
            lock: Some(lock),
            touched: Mutex::new(BTreeSet::new()),
            trashed: AtomicU64::new(0),
        };

        index.setup()?;
        Ok(index)
    }

    /// Creates the tables, checks the layout and registers this holder, then reaps dead ones.
    fn setup(&self) -> Result<(), String> {
        let mut conn = self.conn();
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| self.sql(&e))?;

        tx.execute_batch(SCHEMA).map_err(|e| self.sql(&e))?;

        let layout: Option<String> = tx
            .query_row("SELECT value FROM meta WHERE key = 'layout'", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| self.sql(&e))?;

        match layout {
            None => {
                tx.execute(
                    "INSERT INTO meta(key, value) VALUES ('layout', ?1)",
                    [LAYOUT.to_string()],
                )
                .map_err(|e| self.sql(&e))?;
            }
            Some(found) if found == LAYOUT.to_string() => {}
            Some(found) => {
                return Err(format!(
                    "the output folder `{}` has layout {found}, and this jacket reads layout {LAYOUT}\nhelp: use the jacket that made it, or remove the folder (`jacket clean`)",
                    self.root.display()
                ));
            }
        }

        tx.execute(
            "INSERT INTO holder(id, pid, started) VALUES (?1, ?2, ?3)",
            params![self.holder, std::process::id(), now_ms()],
        )
        .map_err(|e| self.sql(&e))?;
        self.reap(&tx)?;
        tx.commit().map_err(|e| self.sql(&e))?;
        drop(conn);
        self.sweep_trash_dirs();
        Ok(())
    }

    fn conn(&self) -> std::sync::MutexGuard<'_, Connection> {
        self.conn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn sql(&self, error: &rusqlite::Error) -> String {
        sql_error(&self.root, error)
    }

    /// The folder.
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Whether `holder`'s process is running: its lock file is locked by someone.
    fn alive(&self, holder: &str) -> bool {
        if holder == self.holder {
            return true;
        }

        let Ok(file) = File::open(self.root.join("run").join(format!("{holder}.lock"))) else {
            return false;
        };

        match file.try_lock_shared() {
            Ok(()) => false,
            Err(std::fs::TryLockError::WouldBlock) => true,
            // A lock that cannot be asked about is treated as held: the entry stays.
            Err(std::fs::TryLockError::Error(_)) => true,
        }
    }

    /// Forgets the holders whose process has ended: their leases go, and a scratch folder one
    /// left behind becomes an ordinary entry, measured once.
    fn reap(&self, tx: &rusqlite::Transaction) -> Result<(), String> {
        let holders: Vec<String> = {
            let mut statement = tx
                .prepare("SELECT id FROM holder WHERE id != ?1")
                .map_err(|e| self.sql(&e))?;

            statement
                .query_map([&self.holder], |r| r.get(0))
                .map_err(|e| self.sql(&e))?
                .collect::<Result<_, _>>()
                .map_err(|e| self.sql(&e))?
        };

        for dead in holders.iter().filter(|h| !self.alive(h)) {
            // What it held may have changed after its last measurement (a program `jacket run`
            // started, a process that was killed).
            let held: Vec<String> = {
                let mut statement = tx
                    .prepare("SELECT path FROM lease WHERE holder = ?1")
                    .map_err(|e| self.sql(&e))?;

                statement
                    .query_map([dead], |r| r.get(0))
                    .map_err(|e| self.sql(&e))?
                    .collect::<Result<_, _>>()
                    .map_err(|e| self.sql(&e))?
            };

            for path in &held {
                tx.execute(
                    "UPDATE entry SET bytes = ?2 WHERE path = ?1",
                    params![path, measure(&on_disk(&self.root, path)) as i64],
                )
                .map_err(|e| self.sql(&e))?;
            }

            tx.execute("DELETE FROM lease WHERE holder = ?1", [dead])
                .map_err(|e| self.sql(&e))?;
            tx.execute("DELETE FROM holder WHERE id = ?1", [dead])
                .map_err(|e| self.sql(&e))?;
            let _ = std::fs::remove_file(self.root.join("run").join(format!("{dead}.lock")));

            self.settle_scratch(tx, &format!("run/{dead}"))?;
        }

        // Lock files with no holder row: a holder that died before it registered.
        if let Ok(files) = std::fs::read_dir(self.root.join("run")) {
            let known: BTreeSet<String> = holders.into_iter().collect();

            for file in files.flatten() {
                let name = file.file_name().to_string_lossy().into_owned();

                if let Some(id) = name.strip_suffix(".lock")
                    && id != self.holder
                    && !known.contains(id)
                    && !self.alive(id)
                {
                    let _ = std::fs::remove_file(file.path());
                } else if name.ends_with(".new")
                    && File::open(file.path()).is_ok_and(|f| f.try_lock_shared().is_ok())
                {
                    // A holder that died between locking its file and renaming it.
                    let _ = std::fs::remove_file(file.path());
                }
            }
        }

        Ok(())
    }

    /// A finished process's scratch folder: removed when empty, else kept as a measured entry.
    fn settle_scratch(&self, tx: &rusqlite::Transaction, path: &str) -> Result<(), String> {
        let dir = on_disk(&self.root, path);
        let empty = std::fs::read_dir(&dir).map_or(true, |mut d| d.next().is_none());

        if empty {
            let _ = std::fs::remove_dir(&dir);

            tx.execute("DELETE FROM entry WHERE path = ?1", [path])
                .map_err(|e| self.sql(&e))?;
        } else {
            tx.execute(
                "UPDATE entry SET bytes = ?2 WHERE path = ?1",
                params![path, measure(&dir) as i64],
            )
            .map_err(|e| self.sql(&e))?;
        }

        Ok(())
    }

    /// [`Index::claim_with`], waiting silently.
    pub fn claim(&self, kind: Kind, path: &str) -> Result<Claim<'_>, String> {
        self.claim_with(kind, path, || {})
    }

    /// Claims the entry `path` (`cache/build/<key>`), creating its directory, and returns once no
    /// other running jacket holds it. `waiting` is called once, when the claim has to wait. The
    /// entry's last use becomes now.
    pub fn claim_with(
        &self,
        kind: Kind,
        path: &str,
        mut waiting: impl FnMut(),
    ) -> Result<Claim<'_>, String> {
        check_path(path)?;

        let mut pause = Duration::from_millis(5);
        let mut told = false;
        let doomed = loop {
            if let Some(doomed) = self.try_claim(kind, path)? {
                break doomed;
            }

            if !told {
                waiting();
                told = true;
            }

            std::thread::sleep(pause);
            pause = (pause * 2).min(Duration::from_millis(200));
        };
        let dir = on_disk(&self.root, path);

        // Removed but not yet deleted: this claim owns the path now, so it deletes the old files.
        if doomed
            && let Err(error) = std::fs::remove_dir_all(&dir)
            && error.kind() != std::io::ErrorKind::NotFound
        {
            let _ = self.release(path);
            return Err(io_error(&dir, &error));
        }

        if let Err(error) = std::fs::create_dir_all(&dir) {
            let _ = self.release(path);
            return Err(io_error(&dir, &error));
        }

        self.touched
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .insert(path.to_string());
        Ok(Claim {
            index: self,
            path: path.to_string(),
            dir,
            done: false,
        })
    }

    /// One attempt at a claim: `None` while a live holder other than this one has the entry,
    /// else whether the entry's directory is left from a removal and must be cleared first.
    fn try_claim(&self, kind: Kind, path: &str) -> Result<Option<bool>, String> {
        let mut conn = self.conn();
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| self.sql(&e))?;
        let holders: Vec<String> = {
            let mut statement = tx
                .prepare("SELECT holder FROM lease WHERE path = ?1 AND holder != ?2")
                .map_err(|e| self.sql(&e))?;

            statement
                .query_map([path, &self.holder], |r| r.get(0))
                .map_err(|e| self.sql(&e))?
                .collect::<Result<_, _>>()
                .map_err(|e| self.sql(&e))?
        };

        if holders.iter().any(|h| self.alive(h)) {
            return Ok(None);
        }

        if !holders.is_empty() {
            self.reap(&tx)?;
        }

        let now = now_ms();

        tx.execute(
            "INSERT INTO entry(path, kind, created, last_used) VALUES (?1, ?2, ?3, ?3)
             ON CONFLICT(path) DO UPDATE SET last_used = ?3, kind = ?2",
            params![path, kind.name(), now],
        )
        .map_err(|e| self.sql(&e))?;
        tx.execute(
            "INSERT OR IGNORE INTO lease(path, holder) VALUES (?1, ?2)",
            [path, &self.holder],
        )
        .map_err(|e| self.sql(&e))?;
        let doomed = tx
            .execute("DELETE FROM trash WHERE path = ?1", [path])
            .map_err(|e| self.sql(&e))?
            > 0;

        tx.commit().map_err(|e| self.sql(&e))?;
        Ok(Some(doomed))
    }

    /// Records the size of `path`, which this holder claims.
    fn record(&self, path: &str) -> Result<u64, String> {
        let bytes = measure(&on_disk(&self.root, path));

        self.conn()
            .execute(
                "UPDATE entry SET bytes = ?2, last_used = ?3 WHERE path = ?1",
                params![path, bytes as i64, now_ms()],
            )
            .map_err(|e| self.sql(&e))?;
        Ok(bytes)
    }

    /// Hands this holder's claims to a program this process is about to `exec`: the lock file
    /// stays open across the exec, so the program holds the lock, and every claim still held,
    /// until it ends. The next jacket then finds the holder dead and reaps it. Unix only: on
    /// Windows jacket starts the program and waits, holding the claims itself.
    #[cfg(unix)]
    pub fn keep_across_exec(&self) -> Result<(), String> {
        let Some(lock) = &self.lock else {
            return Ok(());
        };

        rustix::io::fcntl_setfd(lock, rustix::io::FdFlags::empty()).map_err(|e| {
            format!(
                "cannot pass the output folder's lock to the program: {e}\nnote: {}",
                self.root.display()
            )
        })
    }

    /// Ends this holder's lease on `path` and records the entry's size.
    fn release(&self, path: &str) -> Result<u64, String> {
        let bytes = measure(&on_disk(&self.root, path));
        let mut conn = self.conn();
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| self.sql(&e))?;

        tx.execute(
            "UPDATE entry SET bytes = ?2, last_used = ?3 WHERE path = ?1",
            params![path, bytes as i64, now_ms()],
        )
        .map_err(|e| self.sql(&e))?;
        tx.execute(
            "DELETE FROM lease WHERE path = ?1 AND holder = ?2",
            [path, &self.holder],
        )
        .map_err(|e| self.sql(&e))?;
        tx.commit().map_err(|e| self.sql(&e))?;
        Ok(bytes)
    }

    /// Claims the entry `path` until the index closes, which records its size then: for an entry
    /// a command uses throughout (a coverage report it writes at the end, the bench baselines it
    /// reads and writes). Its directory, which exists.
    pub fn hold(&self, kind: Kind, path: &str) -> Result<PathBuf, String> {
        let claim = self.claim(kind, path)?;
        let dir = claim.dir().to_path_buf();

        // Released, and measured, by `close`.
        std::mem::forget(claim);
        Ok(dir)
    }

    /// This process's scratch folder, `run/<id>`, created on first use. It stays claimed until
    /// the index closes; then it is removed if empty and otherwise kept as an evictable entry.
    pub fn scratch(&self) -> Result<PathBuf, String> {
        let path = format!("run/{}", self.holder);
        let claim = self.claim(Kind::Run, &path)?;
        let dir = claim.dir().to_path_buf();

        // Held until `Drop for Index`, which settles it.
        std::mem::forget(claim);
        Ok(dir)
    }

    /// The entries of each kind and their size, from the index alone. Kinds without entries are
    /// left out.
    pub fn usage(&self) -> Result<Vec<Usage>, String> {
        let conn = self.conn();
        let mut statement = conn
            .prepare("SELECT kind, COUNT(*), COALESCE(SUM(bytes), 0) FROM entry GROUP BY kind")
            .map_err(|e| self.sql(&e))?;
        let mut out: Vec<Usage> = statement
            .query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, i64>(1)?,
                    r.get::<_, i64>(2)?,
                ))
            })
            .map_err(|e| self.sql(&e))?
            .filter_map(Result::ok)
            .filter_map(|(kind, entries, bytes)| {
                Some(Usage {
                    kind: Kind::from_name(&kind)?,
                    entries: entries as u64,
                    bytes: bytes as u64,
                })
            })
            .collect();

        out.sort_by_key(|u| Kind::ALL.iter().position(|k| *k == u.kind));
        Ok(out)
    }

    /// The recorded size of everything in the folder.
    pub fn total(&self) -> Result<u64, String> {
        let conn = self.conn();

        conn.query_row("SELECT COALESCE(SUM(bytes), 0) FROM entry", [], |r| {
            r.get::<_, i64>(0)
        })
        .map(|n| n as u64)
        .map_err(|e| self.sql(&e))
    }

    /// Keeps the folder under `cap` bytes: when the recorded total is over it, removes the least
    /// recently used entries until the total is at most 80% of `cap`, so the next command does
    /// not evict again at once. Entries in use, [`Kind::Keep`] entries and the entries this
    /// process claimed stay, even when that leaves the folder over the cap.
    pub fn enforce(&self, cap: u64) -> Result<Removed, String> {
        let total = self.total()?;

        if total <= cap {
            return Ok(Removed {
                total,
                ..Removed::default()
            });
        }

        let goal = cap / 10 * 8;
        let protected = self
            .touched
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let mut removed = Removed::default();
        let mut remaining = total;

        {
            let mut conn = self.conn();
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|e| self.sql(&e))?;

            self.reap(&tx)?;

            let candidates: Vec<(String, i64)> = {
                let mut statement = tx
                    .prepare(
                        "SELECT path, bytes FROM entry
                         WHERE kind != 'keep' AND path NOT IN (SELECT path FROM lease)
                         ORDER BY last_used, path",
                    )
                    .map_err(|e| self.sql(&e))?;

                statement
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))
                    .map_err(|e| self.sql(&e))?
                    .collect::<Result<_, _>>()
                    .map_err(|e| self.sql(&e))?
            };

            for (path, bytes) in candidates {
                if remaining <= goal {
                    break;
                }

                if protected.contains(&path) {
                    continue;
                }

                self.retire(&tx, &path)?;
                remaining = remaining.saturating_sub(bytes as u64);
                removed.entries += 1;
                removed.bytes += bytes as u64;
            }

            tx.commit().map_err(|e| self.sql(&e))?;
        }

        removed.total = remaining;
        Ok(removed)
    }

    /// Takes `path` out of the folder inside `tx`: its row moves to the trash, so no size counts
    /// it and no claim waits for it. Its files stay until a deleter gets to them.
    fn retire(&self, tx: &rusqlite::Transaction, path: &str) -> Result<(), String> {
        tx.execute("DELETE FROM entry WHERE path = ?1", [path])
            .map_err(|e| self.sql(&e))?;
        tx.execute("INSERT OR IGNORE INTO trash(path) VALUES (?1)", [path])
            .map_err(|e| self.sql(&e))?;
        Ok(())
    }

    /// Whether removed entries still have files on disk.
    pub fn has_trash(&self) -> Result<bool, String> {
        self.conn()
            .query_row("SELECT EXISTS(SELECT 1 FROM trash)", [], |r| r.get(0))
            .map_err(|e| self.sql(&e))
    }

    /// Deletes the files of every removed entry, now; the number of entries deleted. Each batch
    /// of trash rows is taken and its directories renamed into `trash/` in one transaction,
    /// then deleted outside it.
    pub fn empty_trash(&self) -> Result<u64, String> {
        let mut deleted = 0;

        loop {
            let mut moved = Vec::new();

            {
                let mut conn = self.conn();
                let tx = conn
                    .transaction_with_behavior(TransactionBehavior::Immediate)
                    .map_err(|e| self.sql(&e))?;
                let paths: Vec<String> = {
                    let mut statement = tx
                        .prepare("SELECT path FROM trash LIMIT 64")
                        .map_err(|e| self.sql(&e))?;

                    statement
                        .query_map([], |r| r.get(0))
                        .map_err(|e| self.sql(&e))?
                        .collect::<Result<_, _>>()
                        .map_err(|e| self.sql(&e))?
                };

                if paths.is_empty() {
                    break;
                }

                let _ = std::fs::create_dir_all(self.root.join("trash"));
                let before = deleted;

                for path in &paths {
                    let to = self.root.join("trash").join(format!(
                        "{}-{}",
                        self.holder,
                        self.trashed.fetch_add(1, Ordering::Relaxed)
                    ));

                    let from = on_disk(&self.root, path);

                    match std::fs::rename(&from, &to) {
                        Ok(()) => moved.push(to),
                        Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
                        // Another file system is mounted inside the folder: a rename cannot
                        // reach `trash/`, and the files are never copied instead.
                        Err(error) if error.kind() == std::io::ErrorKind::CrossesDevices => {
                            return Err(format!(
                                "cannot remove `{}`: it is on another file system than `{}`\nnote: the output folder must be one file system; mount the other disk at the folder itself, or set JACKET_TARGET_DIR to a folder on it",
                                from.display(),
                                self.root.display()
                            ));
                        }
                        // A file in it is open (Windows): it stays in the trash for later.
                        Err(_) => continue,
                    }

                    tx.execute("DELETE FROM trash WHERE path = ?1", [path])
                        .map_err(|e| self.sql(&e))?;
                    deleted += 1;
                }

                tx.commit().map_err(|e| self.sql(&e))?;

                if deleted == before {
                    // Nothing in this batch could move; leave it for a later pass.
                    break;
                }
            }

            for dir in moved {
                let _ = std::fs::remove_dir_all(&dir);
            }
        }

        self.sweep_trash_dirs();
        Ok(deleted)
    }

    /// Whether removed files wait to be deleted and no live deleter is on it: the caller should
    /// start one ([`reaper`]).
    pub fn needs_reaper(&self) -> Result<bool, String> {
        if !self.has_trash()? {
            return Ok(false);
        }

        let reaper: Option<String> = self
            .conn()
            .query_row("SELECT value FROM meta WHERE key = 'reaper'", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| self.sql(&e))?;

        Ok(!reaper.is_some_and(|holder| self.alive(&holder)))
    }

    /// Takes or gives up the deleter's role: taking fails while another live holder has it;
    /// giving it up fails while trash is left, which this deleter then deletes too.
    fn reaper_role(&self, take: bool) -> Result<bool, String> {
        let mut conn = self.conn();
        let tx = conn
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(|e| self.sql(&e))?;
        let current: Option<String> = tx
            .query_row("SELECT value FROM meta WHERE key = 'reaper'", [], |r| {
                r.get(0)
            })
            .optional()
            .map_err(|e| self.sql(&e))?;
        let changed = if take {
            if current.is_some_and(|h| h != self.holder && self.alive(&h)) {
                false
            } else {
                tx.execute(
                    "INSERT INTO meta(key, value) VALUES ('reaper', ?1)
                     ON CONFLICT(key) DO UPDATE SET value = ?1",
                    [&self.holder],
                )
                .map_err(|e| self.sql(&e))?;
                true
            }
        } else {
            let left: bool = tx
                .query_row("SELECT EXISTS(SELECT 1 FROM trash)", [], |r| r.get(0))
                .map_err(|e| self.sql(&e))?;

            if left {
                false
            } else {
                tx.execute(
                    "DELETE FROM meta WHERE key = 'reaper' AND value = ?1",
                    [&self.holder],
                )
                .map_err(|e| self.sql(&e))?;
                true
            }
        };

        tx.commit().map_err(|e| self.sql(&e))?;
        Ok(changed)
    }

    /// Deletes what earlier deleters left in `trash/`: this process's and that of holders that
    /// have ended.
    fn sweep_trash_dirs(&self) {
        let Ok(entries) = std::fs::read_dir(self.root.join("trash")) else {
            return;
        };

        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            let owner = name.split('-').next().unwrap_or("");

            if owner == self.holder || !self.alive(owner) {
                let _ = std::fs::remove_dir_all(entry.path());
            }
        }

        let _ = std::fs::remove_dir(self.root.join("trash"));
    }

    /// Removes entries (`options` says which), skipping those another running jacket holds. A
    /// full clean with no other jacket running also removes what jacket owns but did not index,
    /// then the index, then the folder when nothing else is in it.
    pub fn clean(self, options: &CleanOptions) -> Result<Cleaned, String> {
        let wanted = |kind: Kind| match &options.kinds {
            Some(kinds) => kinds.contains(&kind),
            None => kind != Kind::Keep || options.keep,
        };
        let mut cleaned = Cleaned::default();
        let others_running;

        {
            let mut conn = self.conn();
            let tx = conn
                .transaction_with_behavior(TransactionBehavior::Immediate)
                .map_err(|e| self.sql(&e))?;

            self.reap(&tx)?;

            let leased: BTreeSet<String> = {
                let mut statement = tx
                    .prepare("SELECT path FROM lease WHERE holder != ?1")
                    .map_err(|e| self.sql(&e))?;

                statement
                    .query_map([&self.holder], |r| r.get(0))
                    .map_err(|e| self.sql(&e))?
                    .collect::<Result<_, _>>()
                    .map_err(|e| self.sql(&e))?
            };
            let entries: Vec<(String, String, i64)> = {
                let mut statement = tx
                    .prepare("SELECT path, kind, bytes FROM entry ORDER BY path")
                    .map_err(|e| self.sql(&e))?;

                statement
                    .query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                    .map_err(|e| self.sql(&e))?
                    .collect::<Result<_, _>>()
                    .map_err(|e| self.sql(&e))?
            };

            others_running = tx
                .query_row(
                    "SELECT COUNT(*) FROM holder WHERE id != ?1",
                    [&self.holder],
                    |r| r.get::<_, i64>(0),
                )
                .map_err(|e| self.sql(&e))?
                > 0;

            for (path, kind, bytes) in entries {
                let Some(kind) = Kind::from_name(&kind).filter(|k| wanted(*k)) else {
                    continue;
                };

                if leased.contains(&path) {
                    cleaned.in_use.push(path);
                    continue;
                }

                if !options.dry_run {
                    self.retire(&tx, &path)?;
                }

                cleaned.removed.push((path, kind, bytes as u64));
            }

            if options.dry_run {
                return Ok(cleaned);
            }

            tx.commit().map_err(|e| self.sql(&e))?;
        }

        self.empty_trash()?;

        if options.kinds.is_none() && !others_running && cleaned.in_use.is_empty() {
            cleaned.folder_removed = self.remove_folder(options.keep);
        }

        Ok(cleaned)
    }

    /// The end of a full clean: what jacket owns goes (`keep/` only with `keep`), then the index
    /// and the folder's own files when nothing of anyone else's is left.
    fn remove_folder(mut self, keep: bool) -> bool {
        for name in OWNED {
            if name == "run" || (name == "keep" && !keep) {
                continue;
            }

            let _ = std::fs::remove_dir_all(self.root.join(name));
        }

        let root = self.root.clone();
        let keeps = root.join("keep").exists();

        self.close();

        // The index file cannot be deleted on Windows while it is open.
        if let Ok(memory) = Connection::open_in_memory() {
            *self.conn() = memory;
        }

        if keeps {
            return false;
        }

        let _ = std::fs::remove_dir(root.join("run"));

        for name in [
            INDEX_FILE.to_string(),
            format!("{INDEX_FILE}-wal"),
            format!("{INDEX_FILE}-shm"),
        ] {
            let _ = std::fs::remove_file(root.join(name));
        }

        let foreign = std::fs::read_dir(&root).map_or(true, |entries| {
            entries.flatten().any(|e| {
                let name = e.file_name();

                name != ".gitignore" && name != "CACHEDIR.TAG"
            })
        });

        if foreign {
            return false;
        }

        let _ = std::fs::remove_file(root.join(".gitignore"));
        let _ = std::fs::remove_file(root.join("CACHEDIR.TAG"));

        std::fs::remove_dir(&root).is_ok()
    }

    /// Ends this holder: its leases go, its scratch folder settles, its lock file goes.
    fn close(&mut self) {
        let Some(lock) = self.lock.take() else {
            return;
        };

        {
            let mut conn = self.conn();

            if let Ok(tx) = conn.transaction_with_behavior(TransactionBehavior::Immediate) {
                // What is still held ([`Index::hold`], claims never ended) is measured as it
                // is let go.
                let held: Vec<String> = tx
                    .prepare("SELECT path FROM lease WHERE holder = ?1")
                    .and_then(|mut statement| {
                        statement
                            .query_map([&self.holder], |r| r.get(0))?
                            .collect::<Result<_, _>>()
                    })
                    .unwrap_or_default();

                for path in &held {
                    let _ = tx.execute(
                        "UPDATE entry SET bytes = ?2 WHERE path = ?1",
                        params![path, measure(&on_disk(&self.root, path)) as i64],
                    );
                }

                let _ = tx.execute("DELETE FROM lease WHERE holder = ?1", [&self.holder]);
                let _ = self.settle_scratch(&tx, &format!("run/{}", self.holder));
                let _ = tx.execute("DELETE FROM holder WHERE id = ?1", [&self.holder]);
                let _ = tx.commit();
            }
        }
        self.sweep_trash_dirs();
        drop(lock);
        let _ = std::fs::remove_file(self.root.join("run").join(format!("{}.lock", self.holder)));
    }
}

impl Drop for Index {
    fn drop(&mut self) {
        self.close();
    }
}

#[cfg(test)]
mod tests;

/// The detached deleter: opens the folder at `root`, takes the deleter's role (or returns at
/// once when a live one has it) and deletes removed entries until none are left. `jacket` runs
/// it as a separate process after evicting, so the command that evicted need not wait.
pub fn reaper(root: &Path) -> Result<u64, String> {
    let index = Index::open(root)?;

    if !index.reaper_role(true)? {
        return Ok(0);
    }

    let mut deleted = 0;

    loop {
        deleted += index.empty_trash()?;

        if index.reaper_role(false)? {
            return Ok(deleted);
        }

        // Rows that cannot move yet (a file open on Windows): try again shortly.
        std::thread::sleep(Duration::from_millis(500));
    }
}
