//! The sandbox host: program output captured in memory and a small libc for runs that have no
//! dynamic linker (the browser playground, `jaic -interp -os wasm`).
//!
//! Everything here is virtual and deterministic: a clock that advances by a microsecond per query
//! (and by the requested time on `nanosleep`), a file system that overlays in-memory writes on a
//! read-only [`FileSystem`](crate::sema::FileSystem) (the playground's workspace and bundled stdlib), a working directory,
//! `FILE*`/descriptor/`DIR*` handles, and the number parsing and `localtime` helpers the standard
//! library calls. Thread primitives are not here: they need the interpreter (`threads_inline.rs`).

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use super::{HashMap, Host, ZeroedBlock, ir};
use crate::fxhash::HashSet;
use crate::interp::word_or_zero;

#[cfg(unix)]
mod children;
mod dirs;
mod files;
pub(super) mod guest;
mod memory;
mod numeric;
mod objc;
mod process;
pub(super) use process::host_entropy;
mod sockets;
mod stdin;
mod streams;
pub(super) mod symbols;
#[cfg(test)]
mod tests;
mod time;
mod virtual_memory;
#[cfg(windows)]
mod win_children;
mod windows;

use std::sync::Arc;

use guest::{
    copy, fill, read_bytes, read_i64, read_u8, read_u64, write_bytes, write_i32, write_u8,
    write_u32, write_u64,
};
use symbols::{LibcFn, SandboxFn};

use super::errno::{EAGAIN, EBADF, EEXIST, EINVAL, EISDIR, ENOENT, ENOTDIR, ENOTEMPTY, EPERM};

/// Too many levels of symbolic links (Linux number; `set_errno` renumbers it).
const ELOOP: u64 = 40;
/// The bits a new file or folder never gets, whatever mode its creator asks for.
const UMASK: u32 = 0o022;
const S_IFLNK: u32 = 0o120_000;

use super::posix::{Open, PosixAbi, StatSyscall, records};
use crate::sema::SharedFs;
use crate::shared::Shared;

const S_IFCHR: u32 = 0o020_000;
const S_IFDIR: u32 = 0o040_000;
const S_IFREG: u32 = 0o100_000;

/// The first descriptor handed out by `open` (0 to 2 are the standard streams).
const FIRST_FD: i64 = 3;

/// Files the program wrote, laid over a read-only base.
#[derive(Default)]
pub(super) struct SandboxFs {
    base: Option<SharedFs>,
    /// Contents of every file that was created, written, or opened (base files are copied on open).
    files: BTreeMap<String, Vec<u8>>,
    dirs: BTreeSet<String>,
    removed: HashSet<String>,
    /// Inode numbers given out by `link`, which the linked names share; other files' numbers
    /// come from their paths.
    inodes: HashMap<String, u64>,
    /// Modification times: every change of a file advances a virtual clock by one second.
    mtimes: HashMap<String, u64>,
    /// Permission bits set by `chmod`; a path without an entry has the default for its kind.
    modes: HashMap<String, u32>,
    /// The fraction of a second of a time set by `utimensat`; every other time is whole seconds.
    mtime_nanos: HashMap<String, u32>,
    /// Symbolic links: the path of each, and the text it holds.
    symlinks: HashMap<String, String>,
    clock: u64,
}

/// The modification time of a file the program has not changed.
const BASE_MTIME: u64 = 1_700_000_000;

impl SandboxFs {
    fn inode(&self, path: &str) -> u64 {
        if let Some(&inode) = self.inodes.get(path) {
            return inode;
        }

        // FNV-1a, kept clear of the numbers `link` hands out.
        let hash = path.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
        });
        hash | 1 << 63
    }

    /// `path` was created, written or truncated: stamp it, and give its other names (hard
    /// links) the same contents.
    fn changed(&mut self, path: &str) {
        self.clock += 1;
        let stamp = BASE_MTIME + self.clock;
        let inode = self.inode(path);
        let peers: Vec<String> = self
            .inodes
            .iter()
            .filter(|(p, i)| **i == inode && p.as_str() != path)
            .map(|(p, _)| p.clone())
            .collect();

        if let Some(data) = self.files.get(path).cloned() {
            for peer in peers {
                self.mtimes.insert(peer.clone(), stamp);
                self.files.insert(peer, data.clone());
            }
        }

        self.mtimes.insert(path.to_string(), stamp);
        self.mtime_nanos.remove(path);
    }

    /// `path` no longer names a file (its other names keep the contents).
    fn forget(&mut self, path: &str) {
        self.inodes.remove(path);
        self.mtimes.remove(path);
        self.mtime_nanos.remove(path);
        self.modes.remove(path);
    }

    fn exists_file(&self, path: &str) -> bool {
        if self.files.contains_key(path) {
            return true;
        }

        !self.removed.contains(path)
            && self
                .base
                .as_ref()
                .is_some_and(|b| b.is_file(&host_path(path)))
    }

    fn is_dir(&self, path: &str) -> bool {
        if path == "/" || self.dirs.contains(path) {
            return true;
        }

        let prefix = format!("{}/", path.trim_end_matches('/'));

        let inside = self.files.range(prefix.clone()..).next();

        if inside.is_some_and(|(file, _)| file.starts_with(&prefix)) {
            return true;
        }

        !self.removed.contains(path)
            && self
                .base
                .as_ref()
                .is_some_and(|b| b.is_dir(&host_path(path)))
    }

    /// Bring a base file into the overlay so it can be read and written in place.
    fn load(&mut self, path: &str) -> bool {
        if self.files.contains_key(path) {
            return true;
        }

        if self.removed.contains(path) {
            return false;
        }

        match self.base.as_ref().and_then(|b| b.read(&host_path(path))) {
            Some(bytes) => {
                self.files.insert(path.to_string(), bytes);
                true
            }
            None => false,
        }
    }

    /// The length of an existing file, written or not.
    fn file_size(&self, path: &str) -> usize {
        match self.files.get(path) {
            Some(data) => data.len(),
            None => self
                .base
                .as_ref()
                .and_then(|b| b.read(&host_path(path)))
                .map_or(0, |d| d.len()),
        }
    }

    fn list(&self, path: &str) -> Vec<(String, bool)> {
        let mut out: BTreeMap<String, bool> = BTreeMap::new();

        if let Some(base) = &self.base {
            for (name, dir) in base.list_dir(&host_path(path)) {
                if !self.removed.contains(&join(path, &name)) {
                    out.insert(name, dir);
                }
            }
        }

        let prefix = format!("{}/", path.trim_end_matches('/'));

        for key in &self.files {
            if let Some(rest) = key.0.strip_prefix(&prefix) {
                match rest.split_once('/') {
                    Some((dir, _)) => {
                        out.insert(dir.to_string(), true);
                    }
                    None => {
                        out.insert(rest.to_string(), false);
                    }
                }
            }
        }

        for dir in &self.dirs {
            if let Some(rest) = dir.strip_prefix(&prefix) {
                let first = rest.split('/').next().unwrap_or(rest);

                if !first.is_empty() {
                    out.insert(first.to_string(), true);
                }
            }
        }

        for link in self.symlinks.keys() {
            if let Some(name) = link.strip_prefix(&prefix).filter(|n| !n.contains('/')) {
                out.insert(name.to_string(), false);
            }
        }

        out.into_iter().collect()
    }

    /// The file or folder `path` names when a program in `cwd` asks for it, as Linux and macOS
    /// look it up: part by part, so that every part but the last must be a folder (`ENOTDIR` under
    /// a file, `ENOENT` under nothing), also before a `..`. Links on the way are followed, and one
    /// at the end when `follow` (`ELOOP` after 40). The last part need not exist.
    fn lookup(&self, cwd: &str, path: &str, follow: bool) -> Result<String, u64> {
        if path.is_empty() {
            return Err(ENOENT);
        }

        // A Windows host names its drives' files `/C:/...` here, and `C:/...` names them too.
        let drive = from_windows(path).filter(|_| cfg!(windows));
        let path = drive.as_deref().unwrap_or(path);
        let from = if path.starts_with('/') {
            ""
        } else {
            cwd
        };
        let mut found: Vec<String> = from
            .split('/')
            .filter(|part| !part.is_empty())
            .map(String::from)
            .collect();
        let mut ahead: VecDeque<String> = path
            .split('/')
            .filter(|part| !part.is_empty())
            .map(String::from)
            .collect();
        // A trailing slash says the name is a folder's.
        let folder = path.ends_with('/');
        let mut hops = 0;

        while let Some(part) = ahead.pop_front() {
            let here = format!("/{}", found.join("/"));

            if !self.is_dir(&here) {
                return Err(if self.exists_file(&here) {
                    ENOTDIR
                } else {
                    ENOENT
                });
            }

            match part.as_str() {
                "." => {}
                ".." => {
                    let parts: Vec<&str> = found.iter().map(String::as_str).collect();

                    if found.len() > windows_root(&parts) {
                        found.pop();
                    }
                }
                _ => {
                    let next = join(&here, &part);
                    let last = ahead.is_empty() && !folder;

                    match self.symlinks.get(&next).filter(|_| follow || !last) {
                        Some(text) => {
                            hops += 1;

                            if hops > 40 {
                                return Err(ELOOP);
                            }

                            if text.starts_with('/') {
                                found.clear();
                            }

                            for part in text.split('/').rev().filter(|part| !part.is_empty()) {
                                ahead.push_front(part.to_string());
                            }
                        }
                        None => found.push(part),
                    }
                }
            }
        }

        let found = format!("/{}", found.join("/"));

        if folder && self.exists_file(&found) {
            return Err(ENOTDIR);
        }

        Ok(found)
    }
}

pub(super) fn join(dir: &str, name: &str) -> String {
    format!("{}/{}", dir.trim_end_matches('/'), name)
}

/// Whether `path` starts with a drive (`C:`, then a separator or nothing).
fn drive_path(path: &str) -> bool {
    match path.as_bytes() {
        [letter, b':', rest @ ..] => {
            letter.is_ascii_alphabetic() && matches!(rest.first(), None | Some(b'/' | b'\\'))
        }
        _ => false,
    }
}

/// The sandbox's name for a Windows host path, with `\` or `/` separators: `C:\x` is `/C:/x`,
/// the share path `\\server\share\x` is `/UNC/server/share/x`, and their `\\?\` forms name the
/// same files. A device path (`\\.\pipe\x`, `\\?\Volume{...}\x`) is `/DEVICE/...`, which
/// names no file. `None` when `path` is none of these.
pub(super) fn from_windows(path: &str) -> Option<String> {
    let path = path.replace('\\', "/");
    let Some(rest) = path.strip_prefix("//") else {
        return drive_path(&path).then(|| format!("/{path}"));
    };

    if let Some(rest) = rest.strip_prefix("?/") {
        if drive_path(rest) {
            return Some(format!("/{rest}"));
        }

        if let Some(share) = rest.strip_prefix("UNC/") {
            return Some(format!("/UNC/{share}"));
        }

        return Some(format!("/DEVICE/{rest}"));
    }

    if let Some(device) = rest.strip_prefix("./") {
        return Some(format!("/DEVICE/{device}"));
    }

    Some(format!("/UNC/{rest}"))
}

/// The Windows name of the sandbox path `path` when it names a drive's or a share's files: the
/// reverse of `from_windows`.
fn to_windows(path: &str) -> Option<String> {
    let rest = path.strip_prefix('/')?;

    if drive_path(rest) {
        return Some(rest.to_string());
    }

    let share = rest.strip_prefix("UNC/")?;
    Some(format!(r"\\{}", share.replace('/', "\\")))
}

/// How many leading components of the sandbox path `parts` are the root of a Windows host's
/// file system, which `..` cannot climb out of: a drive (`C:`), a share (`UNC/server/share`)
/// or a device. None on other hosts.
fn windows_root(parts: &[&str]) -> usize {
    if !cfg!(windows) {
        return 0;
    }

    let root = match parts.first() {
        Some(&"UNC") => 3,
        Some(&"DEVICE") => 2,
        Some(first) if drive_path(first) => 1,
        _ => 0,
    };
    root.min(parts.len())
}

/// The host's name for the sandbox path `path`. The sandbox's paths start at `/`, so on a
/// Windows host it names a drive's files `/C:/...` and a share's `/UNC/server/share/...`;
/// elsewhere the two names are the same.
pub(super) fn host_path(path: &str) -> Cow<'_, Path> {
    match to_windows(path).filter(|_| cfg!(windows)) {
        Some(name) => Cow::Owned(name.into()),
        None => Cow::Borrowed(Path::new(path)),
    }
}

/// Resolve `path` against `cwd` and drop `.`/`..` components. On a Windows host a path that
/// starts with a drive, a share or a device is absolute too (see `from_windows`), and `..`
/// stops at its root.
pub(super) fn absolute(cwd: &str, path: &str) -> String {
    let full = if let Some(name) = from_windows(path).filter(|_| cfg!(windows)) {
        name
    } else if path.starts_with('/') {
        path.to_string()
    } else {
        format!("{cwd}/{path}")
    };
    let all: Vec<&str> = full
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    let mut parts: Vec<&str> = Vec::new();
    let mut floor = 0;

    for part in all {
        if part == ".." {
            if parts.len() > floor {
                parts.pop();
            }

            continue;
        }

        parts.push(part);
        floor = floor.max(windows_root(&parts));
    }

    format!("/{}", parts.join("/"))
}

struct OpenFile {
    path: String,
    pos: usize,
    readable: bool,
    writable: bool,
    append: bool,
    eof: bool,
    /// The `flock` lock this descriptor holds: `Some(true)` exclusive, `Some(false)` shared.
    lock: Option<bool>,
}

struct DirStream {
    abi: PosixAbi,
    /// Each entry's name, `d_type` and inode.
    entries: Vec<(String, u8, u64)>,
    next: usize,
    /// Host address of the `dirent` returned by `readdir`.
    entry: u64,
}

/// What a `SandboxHost` offers that reaches outside it: services, the real environment and
/// real programs.
type Outside = (Option<Arc<dyn crate::service::ServiceProvider>>, bool, bool);

/// Collects output in memory and implements a small libc for sandboxed runs.
#[derive(Default)]
pub struct SandboxHost {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
    /// Write order across the two streams: `(to_stderr, bytes)` runs, adjacent runs merged.
    pub order: Vec<(bool, usize)>,
    allocations: HashMap<u64, (ZeroedBlock, usize)>,
    /// Bytes handed out, copied or filled since `take_work`.
    work: u64,
    /// The program's window, when its pointers are narrower than the host's: where everything
    /// the stand-ins hand the program comes from.
    window: Option<std::sync::Arc<super::Window>>,
    mappings: BTreeMap<u64, virtual_memory::Mapping>,
    /// Bytes held by `mappings`, capped at `map_limit` or `virtual_memory::MAX_MAPPED_BYTES`.
    mapped_bytes: u64,
    /// A lower cap than `MAX_MAPPED_BYTES` on the bytes `mappings` may hold.
    map_limit: Option<u64>,
    /// Virtual clock ticks (nanoseconds) handed out by `clock_gettime`; the sandbox has no real
    /// time source on wasm32, so every query advances this by one microsecond.
    clock_ns: u64,
    fs: SandboxFs,
    cwd: String,
    fds: HashMap<i64, OpenFile>,
    /// Pre-opened listeners and the connections they accepted, by descriptor (`-os wasm` runs).
    sockets: HashMap<i64, sockets::Socket>,
    /// Variables the program sees whatever `real_environment` says (`LISTEN_FDS`).
    extra_environment: HashMap<String, String>,
    next_fd: i64,
    /// Which of the standard streams the program has closed.
    closed_std: [bool; 3],
    /// `FILE*` handle address -> descriptor.
    streams: HashMap<u64, i64>,
    /// The streams a read or write has failed on.
    failed_streams: HashSet<u64>,
    dirs: HashMap<u64, DirStream>,
    /// Darwin POSIX layouts and configuration query numbers for host-target metaprograms.
    darwin_files: bool,
    /// The CPU whose C library records the program uses; `None` is Linux x86-64's, which the
    /// stdlib's wasm records share.
    cpu: Option<crate::target::TargetCpu>,
    errno_cell: u64,
    /// Windows' `GetLastError`.
    windows: super::windows::WindowsCalls,
    /// The "C" `setlocale` returns, in program memory; 0 until first asked for.
    locale_name: u64,
    /// `strerror` results by error number; they stay valid for the whole run, like libc's.
    error_texts: HashMap<u64, u64>,
    stdin: stdin::Stdin,
    objc: objc::Objc,
    /// Compile-time services, when the embedder offers them (the language server in a trusted
    /// workspace). `None` answers every call as unavailable.
    pub services: Option<Arc<dyn crate::service::ServiceProvider>>,
    /// Said when the code calls a foreign procedure nothing here stands in for.
    pub foreign_refusal: Option<&'static str>,
    /// `getenv` reads the process's real environment (the language server in a trusted
    /// workspace); otherwise every variable is unset.
    pub real_environment: bool,
    /// `clock_gettime`, `gettimeofday` and `time` read the operating system's clocks instead of
    /// the fixed virtual clock (the language server). Sleeping still only moves the virtual
    /// clock, which is added to what is read.
    pub real_clock: bool,
    /// The embedder's wall clock, in nanoseconds since 1970, for a host without an operating
    /// system to read (the playground). It answers the readings that are not steady, with the
    /// time slept added. The steady ones stay virtual, so the two drift apart.
    pub wall_clock: Option<fn() -> u64>,
    /// Programs the code starts run for real (the language server in a trusted workspace);
    /// otherwise starting one is refused and counted. Only on Unix.
    pub run_processes: bool,
    #[cfg(unix)]
    children: children::Children,
    #[cfg(windows)]
    win: win_children::WinChildren,
    /// What compile-time code asked that this host fakes or refuses (see `Effects`).
    effects: super::host::Effects,
    /// `services`, `real_environment` and `run_processes` as they were, while confined.
    confined: Option<Outside>,
    /// `getenv` results by (name, value); they stay valid for the whole run, like libc's.
    environment_texts: HashMap<(String, String), u64>,
    /// When the wall-clock limit started and how long it is (`stop_after`).
    time_limit: Option<(crate::platform::Stopwatch, std::time::Duration)>,
    /// The limit passed: every interpreter on this host stops (`Host::stop_requested`).
    stopped: Cell<bool>,
    /// Times the host was asked whether to stop (`has_stopped`).
    polls: Cell<u64>,
    /// Stop once asked this many times (`stop_after_polls`).
    poll_limit: Option<u64>,
}

impl SandboxHost {
    /// Select the POSIX ABI of code running on this host, including file records and
    /// `sysconf` query numbers. Wasm uses the library's Linux-compatible ABI.
    /// Call before running a different target's code.
    pub fn set_file_target(&mut self, os: crate::target::TargetOs) {
        self.darwin_files = matches!(
            os,
            crate::target::TargetOs::MacOS | crate::target::TargetOs::IOS
        );
    }

    /// Select the CPU whose C library records (`struct stat`) the guest uses.
    pub fn set_cpu(&mut self, cpu: crate::target::TargetCpu) {
        self.cpu = Some(cpu);
    }

    /// Stop all code running on this host `limit` from now: the check it belongs to has a
    /// wall-clock limit. Does nothing on a host without a clock (the browser's).
    pub fn stop_after(&mut self, limit: std::time::Duration) {
        if crate::platform::HAS_CLOCK {
            self.time_limit = Some((crate::platform::Stopwatch::start(), limit));
        }
    }

    /// Ends the limit of `stop_after` or `stop_after_polls` without stopping anything: the check
    /// it bounded is over, and what runs on this host later (a hover finishing an entity the
    /// check left unevaluated) must not fail for the time that has passed since. A host that
    /// already stopped stays stopped.
    pub fn end_time_limit(&mut self) {
        self.time_limit = None;
        self.poll_limit = None;
    }

    /// Stop all code running on this host once it was asked `polls` times whether to stop.
    /// Replaces the clock with a count, so a test of where the compiler asks can say exactly
    /// when the answer turns to yes.
    pub fn stop_after_polls(&mut self, polls: u64) {
        self.poll_limit = Some(polls);
    }

    /// How many times the host was asked whether to stop.
    pub fn polls(&self) -> u64 {
        self.polls.get()
    }

    /// Whether the limit set by `stop_after` or `stop_after_polls` has passed.
    pub fn has_stopped(&self) -> bool {
        let polls = self.polls.get() + 1;

        self.polls.set(polls);

        if self.poll_limit.is_some_and(|limit| polls > limit) {
            self.stopped.set(true);
        }

        if !self.stopped.get()
            && let Some((since, limit)) = self.time_limit
        {
            self.stopped.set(since.elapsed() >= limit);
        }

        self.stopped.get()
    }

    /// Free the blocks compile-time code allocated and never freed. Only once no code runs on
    /// this host again (`Interp::release_code` on every interpreter using it): pointers to
    /// them are left dangling in program memory.
    pub fn release_memory(&mut self) {
        #[cfg(unix)]
        self.children.kill_all();
        #[cfg(windows)]
        self.win.kill_all();
        self.allocations = HashMap::default();
        self.windows = super::windows::WindowsCalls::default();
    }

    /// Back the sandbox's file system with `base` (read-only) and start in `cwd`.
    pub fn with_files(base: SharedFs, cwd: &str) -> Self {
        let mut host = SandboxHost::default();

        host.fs.base = Some(base);

        // A Windows host's directory (`D:\a\b`) is named as its other paths are: `/D:/a/b`.
        if !cwd.is_empty() {
            host.cwd = absolute("/", cwd);
        }

        // Programs expect a scratch directory.
        host.fs.dirs.insert("/tmp".to_string());
        host
    }

    /// A zeroed 16-byte aligned block, or null when the request cannot be met (like `malloc`;
    /// an infallible allocation would abort the whole compiler on `alloc(1 << 60)`).
    fn alloc(&mut self, size: usize) -> u64 {
        let Some(block) = ZeroedBlock::in_heap(self.window.as_ref(), size, 16) else {
            return 0;
        };

        self.work = self.work.saturating_add(size as u64);

        let addr = block.addr();

        self.allocations.insert(addr, (block, size));
        addr
    }

    /// The C library ABI the program is answered in.
    fn abi(&self) -> PosixAbi {
        PosixAbi::new(self.darwin_files, self.cpu)
    }

    /// Set `errno` to the error Linux numbers `code`, in the program's numbering; returns -1.
    fn set_errno(&mut self, code: u64) -> u64 {
        if self.errno_cell == 0 {
            self.errno_cell = self.alloc(8);
        }

        write_u32(self.errno_cell, self.abi().errno(code) as u32);
        u64::MAX
    }

    /// The file or folder the string at `ptr` names, following links (`SandboxFs::lookup`).
    /// The error is an errno.
    fn path(&self, ptr: u64) -> Result<String, u64> {
        self.fs.lookup(&self.cwd, &cstr(ptr), true)
    }

    /// Like `path`, but not following a link at the end: for the calls that work on the link
    /// itself (`lstat`, `unlink`, `rename`, `symlink`).
    fn path_nofollow(&self, ptr: u64) -> Result<String, u64> {
        self.fs.lookup(&self.cwd, &cstr(ptr), false)
    }

    /// Open `path`, giving it the permission bits of `mode` if this creates it.
    fn open_file(&mut self, path: String, open: Open, mode: u32) -> Result<i64, u64> {
        let (readable, writable) = (open.read, open.write);

        if self.fs.symlinks.contains_key(&path) {
            // A link the lookup did not follow: `O_EXCL` finds its name taken, `O_NOFOLLOW`
            // refuses it.
            return Err(if open.create && open.exclusive {
                EEXIST
            } else {
                ELOOP
            });
        }

        if self.fs.is_dir(&path) {
            if open.create && open.exclusive {
                return Err(EEXIST);
            }

            if writable || open.create {
                return Err(EISDIR);
            }
        } else if open.directory {
            return Err(if self.fs.exists_file(&path) {
                ENOTDIR
            } else {
                ENOENT
            });
        } else if self.fs.exists_file(&path) {
            if open.create && open.exclusive {
                return Err(EEXIST);
            }

            self.fs.load(&path);

            if open.truncate {
                self.fs.files.insert(path.clone(), Vec::new());
                self.fs.changed(&path);
            }
        } else if open.create {
            if !self.parent_exists(&path) {
                return Err(ENOENT);
            }

            self.fs.removed.remove(&path);
            self.fs.files.insert(path.clone(), Vec::new());
            self.fs.modes.insert(path.clone(), mode & !UMASK);
            self.fs.changed(&path);
        } else {
            return Err(ENOENT);
        }

        if self.next_fd < FIRST_FD {
            self.next_fd = FIRST_FD;
        }

        let fd = self.next_fd;

        self.next_fd += 1;
        self.fds.insert(
            fd,
            OpenFile {
                path,
                pos: 0,
                readable,
                writable,
                append: open.append,
                eof: false,
                lock: None,
            },
        );
        Ok(fd)
    }

    fn parent_exists(&self, path: &str) -> bool {
        let parent = path.rsplit_once('/').map_or("/", |(p, _)| p);
        parent.is_empty() || self.fs.is_dir(parent)
    }

    /// Whether `fd` is a standard stream the program has not closed.
    fn is_standard(&self, fd: i64) -> bool {
        usize::try_from(fd)
            .ok()
            .and_then(|fd| self.closed_std.get(fd))
            .is_some_and(|closed| !closed)
    }

    fn close(&mut self, fd: i64) -> Result<(), u64> {
        if self.is_standard(fd) {
            self.closed_std[fd as usize] = true;
            return Ok(());
        }

        self.fds.remove(&fd).map(drop).ok_or(EBADF)
    }

    /// Read up to `count` bytes at the descriptor's position. The error is an errno.
    fn read_fd(&mut self, fd: i64, out: u64, count: usize) -> Result<usize, u64> {
        if fd == 0 && self.is_standard(fd) {
            return Ok(0);
        }

        let file = self.fds.get_mut(&fd).ok_or(EBADF)?;

        if !file.readable {
            return Err(EBADF);
        }

        if self.fs.is_dir(&file.path) {
            return Err(EISDIR);
        }

        let data = self.fs.files.get(&file.path).ok_or(EBADF)?;

        let available = data.len().saturating_sub(file.pos);
        let n = available.min(count);

        if n > 0 {
            write_bytes(out, &data[file.pos..file.pos + n]);
        }

        file.pos += n;

        if n < count {
            file.eof = true;
        }

        Ok(n)
    }

    fn write_fd(&mut self, fd: i64, bytes: &[u8]) -> Option<usize> {
        let file = self.fds.get_mut(&fd)?;

        if !file.writable {
            return None;
        }

        let data = self.fs.files.get_mut(&file.path)?;

        if file.append {
            file.pos = data.len();
        }

        if data.len() < file.pos {
            data.resize(file.pos, 0);
        }

        let end = file.pos + bytes.len();

        if data.len() < end {
            data.resize(end, 0);
        }

        data[file.pos..end].copy_from_slice(bytes);
        file.pos = end;
        let path = file.path.clone();

        self.fs.changed(&path);
        Some(bytes.len())
    }

    /// Set the length of the file behind `fd`, dropping the tail or padding with zeros. The
    /// position stays where it was. The error is an errno.
    fn truncate_fd(&mut self, fd: i64, length: i64) -> Result<(), u64> {
        let file = self.fds.get(&fd).ok_or(EBADF)?;

        // Like Linux: a descriptor that cannot be written, and a negative length, are invalid.
        if !file.writable || length < 0 {
            return Err(EINVAL);
        }

        let path = file.path.clone();

        self.fs
            .files
            .get_mut(&path)
            .ok_or(EBADF)?
            .resize(length as usize, 0);
        self.fs.changed(&path);
        Ok(())
    }

    fn file_len(&self, fd: i64) -> Option<usize> {
        let file = self.fds.get(&fd)?;
        Some(self.fs.files.get(&file.path)?.len())
    }

    /// The new position of `fd`. The error is an errno.
    fn seek(&mut self, fd: i64, offset: i64, whence: u64) -> Result<i64, u64> {
        if !self.fds.contains_key(&fd) {
            return Err(EBADF);
        }

        let len = self.file_len(fd).unwrap_or(0) as i64;
        let file = self.fds.get_mut(&fd).ok_or(EBADF)?;
        let base = match whence {
            0 => 0,
            1 => file.pos as i64,
            2 => len,
            _ => return Err(EINVAL),
        };
        let target = base + offset;

        if target < 0 {
            return Err(EINVAL);
        }

        file.pos = target as usize;
        file.eof = false;
        Ok(target)
    }

    /// `flock(fd, operation)` with `LOCK_SH` 1, `LOCK_EX` 2, `LOCK_NB` 4 and `LOCK_UN` 8, which Linux and macOS number
    /// alike. The program runs alone, so a lock that another descriptor holds is never released during a wait: a call
    /// that would wait fails with `EAGAIN` whether or not it asked for `LOCK_NB`. A descriptor's lock ends with its
    /// `close`.
    fn flock(&mut self, fd: i64, operation: u32) -> Result<(), u64> {
        const SHARED: u32 = 1;
        const EXCLUSIVE: u32 = 2;
        const UNLOCK: u32 = 8;

        let path = self.fds.get(&fd).ok_or(EBADF)?.path.clone();

        if operation & UNLOCK != 0 {
            self.fds.get_mut(&fd).ok_or(EBADF)?.lock = None;
            return Ok(());
        }

        let exclusive = match operation & (SHARED | EXCLUSIVE) {
            SHARED => false,
            EXCLUSIVE => true,
            _ => return Err(EINVAL),
        };
        let held_elsewhere = self
            .fds
            .iter()
            .filter(|(other, file)| **other != fd && file.path == path)
            .filter_map(|(_, file)| file.lock)
            .any(|other| exclusive || other);

        if held_elsewhere {
            return Err(EAGAIN);
        }

        self.fds.get_mut(&fd).ok_or(EBADF)?.lock = Some(exclusive);
        Ok(())
    }

    /// The `struct statvfs` at `out` for the volume holding `path`: the sandbox's one virtual volume of a gigabyte,
    /// less what its files use.
    fn fill_volume(&self, path: &str, out: u64) -> Result<(), u64> {
        if !self.fs.is_dir(path) && !self.fs.exists_file(path) {
            return Err(ENOENT);
        }

        const BLOCK: u64 = 4096;
        const BLOCKS: u64 = 262_144;

        let used = self
            .fs
            .files
            .keys()
            .map(|path| self.fs.file_size(path) as u64)
            .sum::<u64>()
            .div_ceil(BLOCK);
        let free = BLOCKS.saturating_sub(used);
        let volume = records::VolumeStat {
            block_size: BLOCK,
            blocks: BLOCKS,
            free,
            available: free,
            files: 1 << 20,
            files_free: 1 << 19,
            name_max: 255,
        };

        records::fill_volume(self.abi(), out, &volume);
        Ok(())
    }

    /// The record of a standard stream: a terminal's character device.
    fn fill_stream_stat(&self, out: u64) {
        let stream = records::FileStat {
            dev: 1,
            inode: 1,
            mode: S_IFCHR | 0o620,
            links: 1,
            uid: 0,
            gid: 0,
            rdev: 0,
            size: 0,
            blksize: 4096,
            blocks: 0,
            times: [(BASE_MTIME as i64, 0); 4],
        };

        records::fill_stat(self.abi(), out, &stream);
    }

    fn fill_stat(&self, path: &str, out: u64) -> Result<(), u64> {
        let inode = self.fs.inode(path);
        let link_size = self.fs.symlinks.get(path).map(|text| text.len() as u64);
        let links = 1 + self
            .fs
            .inodes
            .iter()
            .filter(|(p, i)| **i == inode && p.as_str() != path)
            .count() as u64;
        let (kind, default, size) = if let Some(size) = link_size {
            (S_IFLNK, 0o777, size)
        } else if self.fs.is_dir(path) {
            (S_IFDIR, 0o755, 4096)
        } else if self.fs.exists_file(path) {
            (S_IFREG, 0o644, self.fs.file_size(path) as u64)
        } else {
            return Err(ENOENT);
        };
        let mode = kind | self.fs.modes.get(path).copied().unwrap_or(default);
        let mtime = self.fs.mtimes.get(path).copied().unwrap_or(BASE_MTIME) as i64;
        let nanos = self.fs.mtime_nanos.get(path).copied().unwrap_or(0);
        let file = records::FileStat {
            dev: 1,
            inode,
            mode,
            links,
            uid: 0,
            gid: 0,
            rdev: 0,
            size,
            blksize: 4096,
            blocks: size.div_ceil(512),
            times: [(mtime, 0), (mtime, nanos), (mtime, 0), (mtime, 0)],
        };

        records::fill_stat(self.abi(), out, &file);
        Ok(())
    }

    fn libc_result(&mut self, result: Result<u64, u64>) -> u64 {
        match result {
            Ok(v) => v,
            Err(code) => self.set_errno(code),
        }
    }
}

/// The stat call a Linux program's `syscall(number, ...)` makes, if it is one, with the
/// arguments of that call. `fstatat` is answered for the working directory only.
fn stat_syscall<'a>(abi: PosixAbi, symbol: &str, args: &'a [u64]) -> Option<(LibcFn, &'a [u64])> {
    if symbol != "syscall" {
        return None;
    }

    let rest = args.get(1..).unwrap_or_default();

    Some(match abi.stat_syscall(word_or_zero(args, 0))? {
        StatSyscall::Stat => (LibcFn::Stat, rest),
        StatSyscall::Lstat => (LibcFn::Lstat, rest),
        StatSyscall::Fstat => (LibcFn::Fstat, rest),
        StatSyscall::Fstatat => {
            if word_or_zero(rest, 0) as i32 as i64 != abi.at_working_directory() {
                return None;
            }

            let no_follow = word_or_zero(rest, 3) & abi.at_no_follow() != 0;
            let call = if no_follow {
                LibcFn::Lstat
            } else {
                LibcFn::Stat
            };

            (call, rest.get(1..).unwrap_or_default())
        }
    })
}

fn cstr(ptr: u64) -> String {
    if ptr == 0 {
        return String::new();
    }

    let mut bytes = Vec::new();
    let mut p = ptr;

    loop {
        let b = read_u8(p);

        if b == 0 {
            break;
        }

        bytes.push(b);
        p += 1;
    }

    String::from_utf8_lossy(&bytes).into_owned()
}

impl Host for SandboxHost {
    fn heap_view(&self) -> super::heap_arena::HeapView {
        match self.window {
            None => super::heap_arena::Arena::shared()
                .map_or(super::heap_arena::HeapView::default(), |a| a.view()),
            Some(_) => super::heap_arena::HeapView::default(),
        }
    }

    fn attach_window(&mut self, window: &std::sync::Arc<super::Window>) {
        self.window = Some(window.clone());
    }

    fn stop_requested(&self) -> bool {
        self.has_stopped()
    }

    fn take_work(&mut self) -> u64 {
        std::mem::take(&mut self.work)
    }

    fn write(&mut self, bytes: &[u8], to_stderr: bool) {
        if bytes.is_empty() {
            return;
        }

        if to_stderr {
            self.stderr.extend_from_slice(bytes);
        } else {
            self.stdout.extend_from_slice(bytes);
        }

        match self.order.last_mut() {
            Some((stream, len)) if *stream == to_stderr => *len += bytes.len(),
            _ => self.order.push((to_stderr, bytes.len())),
        }
    }

    fn foreign(
        &mut self,
        symbol: &str,
        args: &[u64],
        sig: &ir::Sig,
    ) -> Option<Result<Vec<u64>, String>> {
        // Linux arm64 reaches the stat family through syscall(2) (stdlib/internal/bindings/posix/files/stat.jai).
        let (fun, args) = match stat_syscall(self.abi(), symbol, args) {
            Some(call) => call,
            None => match SandboxFn::lookup(symbol)? {
                SandboxFn::Windows(fun) => {
                    return self.windows_foreign(fun, args, sig).map(|r| Ok(vec![r]));
                }
                SandboxFn::Objc(fun) => {
                    return Some(Ok(vec![self.objc_foreign(fun, args)]));
                }
                // Each area answers the procedures it implements and passes on the rest.
                SandboxFn::Libc(fun) => (fun, args),
            },
        };
        let arg = |i: usize| word_or_zero(args, i);
        let served = self
            .stdin_foreign(fun, args)
            .or_else(|| self.memory_call(fun, arg))
            .or_else(|| self.virtual_memory_call(fun, arg))
            .or_else(|| self.time_call(fun, arg))
            .or_else(|| self.numeric_call(fun, arg))
            .or_else(|| self.socket_call(fun, arg))
            .or_else(|| self.child_call(fun, arg))
            .or_else(|| self.file_call(fun, arg))
            .or_else(|| self.dir_call(fun, arg))
            .or_else(|| self.stream_call(fun, arg))
            .map(Ok)
            .or_else(|| self.process_call(fun, arg))?;

        Some(served.map(|value| vec![value]))
    }

    fn foreign_data(&mut self, symbol: &str) -> Option<u64> {
        self.stdin_variable(symbol)
            .or_else(|| self.environment_variable(symbol))
    }

    fn foreign_refusal(&self) -> Option<&'static str> {
        self.foreign_refusal
    }

    fn native_linking(&self) -> bool {
        false
    }

    fn cooperative_threads(&self) -> bool {
        true
    }

    fn advance_clock(&mut self, nanoseconds: u64) {
        self.clock_ns = self.clock_ns.saturating_add(nanoseconds);
    }

    fn virtual_now_ns(&mut self) -> Option<u64> {
        Some(self.clock_ns + 1_700_000_000u64 * 1_000_000_000)
    }

    fn working_directory(&self) -> Option<String> {
        (!self.cwd.is_empty()).then(|| host_path(&self.cwd).to_string_lossy().into_owned())
    }

    fn host_path(&self, path: &str) -> std::path::PathBuf {
        host_path(path).into_owned()
    }

    fn effects(&self) -> super::host::Effects {
        self.effects
    }

    fn spawns_processes(&self) -> bool {
        self.run_processes
    }

    fn sandbox_syscall(&mut self, args: &[u64; 7]) -> u64 {
        // A sketch's own code reaches nothing: the run counts as one that wanted to.
        if self.confined.is_some() {
            self.effects.process += 1;
            return u64::MAX;
        }

        self.memory_syscall(args)
    }

    fn confine(&mut self, on: bool) {
        if on {
            let outside = (
                self.services.take(),
                std::mem::take(&mut self.real_environment),
                std::mem::take(&mut self.run_processes),
            );

            self.confined.get_or_insert(outside);
        } else if let Some((services, environment, processes)) = self.confined.take() {
            self.services = services;
            self.real_environment = environment;
            self.run_processes = processes;
        }
    }

    fn last_command(&self) -> Option<String> {
        #[cfg(unix)]
        return self.last_command().map(str::to_owned);
        #[cfg(windows)]
        return self.win_last_command();
        #[cfg(not(any(unix, windows)))]
        None
    }

    fn service(&mut self, service: &str, request: &[u8]) -> crate::service::ServiceReply {
        let Some(services) = &self.services else {
            return crate::service::ServiceReply::unavailable(
                "compile-time services are not available here",
            );
        };
        let base = (!self.cwd.is_empty()).then(|| host_path(&self.cwd));

        services.ask(&crate::service::resolve(service, base.as_deref()), request)
    }
}

/// Shares a [`SandboxHost`] with the embedder so output can be read after the run (and so
/// metaprogram workspaces write to the same buffers).
pub struct SharedHost(pub Shared<SandboxHost>);

impl Host for SharedHost {
    fn heap_view(&self) -> super::heap_arena::HeapView {
        self.0.borrow().heap_view()
    }

    fn attach_window(&mut self, window: &std::sync::Arc<super::Window>) {
        self.0.borrow_mut().attach_window(window);
    }

    fn write(&mut self, bytes: &[u8], to_stderr: bool) {
        self.0.borrow_mut().write(bytes, to_stderr);
    }

    fn foreign(
        &mut self,
        symbol: &str,
        args: &[u64],
        sig: &ir::Sig,
    ) -> Option<Result<Vec<u64>, String>> {
        self.0.borrow_mut().foreign(symbol, args, sig)
    }

    fn foreign_data(&mut self, symbol: &str) -> Option<u64> {
        self.0.borrow_mut().foreign_data(symbol)
    }

    fn foreign_refusal(&self) -> Option<&'static str> {
        self.0.borrow().foreign_refusal
    }

    fn native_linking(&self) -> bool {
        false
    }

    fn cooperative_threads(&self) -> bool {
        true
    }

    fn advance_clock(&mut self, nanoseconds: u64) {
        self.0.borrow_mut().advance_clock(nanoseconds);
    }

    fn virtual_now_ns(&mut self) -> Option<u64> {
        self.0.borrow_mut().virtual_now_ns()
    }

    fn working_directory(&self) -> Option<String> {
        self.0.borrow().working_directory()
    }

    fn host_path(&self, path: &str) -> std::path::PathBuf {
        Host::host_path(&*self.0.borrow(), path)
    }

    fn effects(&self) -> super::host::Effects {
        self.0.borrow().effects
    }

    fn spawns_processes(&self) -> bool {
        self.0.borrow().run_processes
    }

    fn confine(&mut self, on: bool) {
        Host::confine(&mut *self.0.borrow_mut(), on);
    }

    fn sandbox_syscall(&mut self, args: &[u64; 7]) -> u64 {
        Host::sandbox_syscall(&mut *self.0.borrow_mut(), args)
    }

    fn last_command(&self) -> Option<String> {
        Host::last_command(&*self.0.borrow())
    }

    fn stop_requested(&self) -> bool {
        self.0.borrow().has_stopped()
    }

    fn take_work(&mut self) -> u64 {
        self.0.borrow_mut().take_work()
    }

    fn service(&mut self, service: &str, request: &[u8]) -> crate::service::ServiceReply {
        // The provider may run for a while (a short wait in the editor): don't hold the borrow.
        let (services, base) = {
            let host = self.0.borrow();
            (host.services.clone(), host.working_directory())
        };
        let Some(services) = services else {
            return crate::service::ServiceReply::unavailable(
                "compile-time services are not available here",
            );
        };

        services.ask(
            &crate::service::resolve(service, base.as_deref().map(std::path::Path::new)),
            request,
        )
    }
}
