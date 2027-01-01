//! The sandbox's files: an in-memory file system over a read-only base, and its descriptors.
//!
//! Nothing here reaches the machine: the module has no access to `std::fs`, and the only files
//! it reads are those of the [`SharedFs`] it was given.
use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::path::Path;

use super::super::posix::{Open, records};
use super::{Entry, Errno, Failure, Fd, Files, Lock, Stamp, Standard, Whence};
use crate::fxhash::{HashMap, HashSet};
use crate::sema::SharedFs;

/// The bits a new file or folder never gets, whatever mode its creator asks for.
const UMASK: u32 = 0o022;

/// Files the program wrote, laid over a read-only base.
#[derive(Default)]
pub(in crate::interp) struct SandboxFs {
    pub(in crate::interp) base: Option<SharedFs>,
    /// Contents of every file that was created, written, or opened (base files are copied on open).
    pub(in crate::interp) files: BTreeMap<String, Vec<u8>>,
    pub(in crate::interp) dirs: BTreeSet<String>,
    pub(in crate::interp) removed: HashSet<String>,
    /// Inode numbers given out by `link`, which the linked names share; other files' numbers
    /// come from their paths.
    pub(in crate::interp) inodes: HashMap<String, u64>,
    /// Modification times: every change of a file advances a virtual clock by one second.
    pub(in crate::interp) mtimes: HashMap<String, u64>,
    /// Permission bits set by `chmod`; a path without an entry has the default for its kind.
    pub(in crate::interp) modes: HashMap<String, u32>,
    /// The fraction of a second of a time set by `utimensat`; every other time is whole seconds.
    pub(in crate::interp) mtime_nanos: HashMap<String, u32>,
    /// Symbolic links: the path of each, and the text it holds.
    pub(in crate::interp) symlinks: HashMap<String, String>,
    pub(in crate::interp) clock: u64,
}

/// The modification time of a file the program has not changed.
pub(in crate::interp) const BASE_MTIME: u64 = 1_700_000_000;

impl SandboxFs {
    pub(in crate::interp) fn inode(&self, path: &str) -> u64 {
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

    pub(in crate::interp) fn exists_file(&self, path: &str) -> bool {
        if self.files.contains_key(path) {
            return true;
        }

        !self.removed.contains(path)
            && self
                .base
                .as_ref()
                .is_some_and(|b| b.is_file(&host_path(path)))
    }

    pub(in crate::interp) fn is_dir(&self, path: &str) -> bool {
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
    pub(in crate::interp) fn load(&mut self, path: &str) -> bool {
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
    pub(in crate::interp) fn file_size(&self, path: &str) -> usize {
        match self.files.get(path) {
            Some(data) => data.len(),
            None => self
                .base
                .as_ref()
                .and_then(|b| b.read(&host_path(path)))
                .map_or(0, |d| d.len()),
        }
    }

    pub(in crate::interp) fn list(&self, path: &str) -> Vec<(String, bool)> {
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
    /// look it up: part by part, so that every part but the last must be a folder (`Errno::NOTDIR` under
    /// a file, `Errno::NOENT` under nothing), also before a `..`. Links on the way are followed, and one
    /// at the end when `follow` (`ELOOP` after 40). The last part need not exist.
    fn lookup(&self, cwd: &str, path: &str, follow: bool) -> Result<String, Errno> {
        if path.is_empty() {
            return Err(Errno::NOENT);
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
                    Errno::NOTDIR
                } else {
                    Errno::NOENT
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
                                return Err(Errno::LOOP);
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
            return Err(Errno::NOTDIR);
        }

        Ok(found)
    }
}

pub(in crate::interp) fn join(dir: &str, name: &str) -> String {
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
pub(in crate::interp) fn from_windows(path: &str) -> Option<String> {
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
pub(in crate::interp) fn to_windows(path: &str) -> Option<String> {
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
pub(in crate::interp) fn host_path(path: &str) -> Cow<'_, Path> {
    match to_windows(path).filter(|_| cfg!(windows)) {
        Some(name) => Cow::Owned(name.into()),
        None => Cow::Borrowed(Path::new(path)),
    }
}

/// Resolve `path` against `cwd` and drop `.`/`..` components. On a Windows host a path that
/// starts with a drive, a share or a device is absolute too (see `from_windows`), and `..`
/// stops at its root.
pub(in crate::interp) fn absolute(cwd: &str, path: &str) -> String {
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
    position: usize,
    readable: bool,
    writable: bool,
    append: bool,
    /// The lock this descriptor holds: exclusive or shared.
    lock: Option<bool>,
}

/// The files of one sandbox, as its program has them open.
#[derive(Default)]
pub(in crate::interp) struct VirtualFiles {
    pub(in crate::interp) fs: SandboxFs,
    pub(in crate::interp) cwd: String,
    open: HashMap<i32, OpenFile>,
    /// Which of the standard streams the program has closed.
    closed_standard: [bool; 3],
    /// The last descriptor given out.
    last: i32,
}

/// The descriptor numbers of `files` that are free for a pipe or a socket, which the sandbox
/// keeps beside them.
impl VirtualFiles {
    pub(in crate::interp) fn with_base(base: SharedFs, cwd: &str) -> VirtualFiles {
        let mut fs = SandboxFs {
            base: Some(base),
            ..SandboxFs::default()
        };

        // Programs expect a scratch directory.
        fs.dirs.insert("/tmp".to_string());
        VirtualFiles {
            fs,
            // A Windows host's directory (`D:\a\b`) is named as its other paths are: `/D:/a/b`.
            cwd: if cwd.is_empty() {
                String::new()
            } else {
                absolute("/", cwd)
            },
            ..VirtualFiles::default()
        }
    }

    /// A descriptor no file, pipe or socket has had: 0 to 2 are the standard streams.
    pub(in crate::interp) fn reserve(&mut self) -> Fd {
        self.last = self.last.max(2) + 1;
        Fd(self.last)
    }

    /// The directory relative paths start at.
    pub(in crate::interp) fn cwd(&self) -> &str {
        if self.cwd.is_empty() {
            "/"
        } else {
            &self.cwd
        }
    }

    /// The working directory as it was set: empty until one is.
    pub(in crate::interp) fn cwd_if_set(&self) -> Option<&str> {
        (!self.cwd.is_empty()).then_some(self.cwd.as_str())
    }

    /// The file or folder `path` names, following links (`SandboxFs::lookup`).
    pub(in crate::interp) fn lookup(&self, path: &[u8]) -> super::Result<String> {
        let path = String::from_utf8_lossy(path);

        self.fs.lookup(&self.cwd, &path, true).map_err(Into::into)
    }

    /// Like `lookup`, but not following a link at the end: for the calls that work on the link
    /// itself.
    fn lookup_name(&self, path: &[u8]) -> super::Result<String> {
        let path = String::from_utf8_lossy(path);

        self.fs.lookup(&self.cwd, &path, false).map_err(Into::into)
    }

    /// `path`, which must name a file or folder.
    fn existing(&self, path: &[u8]) -> super::Result<String> {
        let path = self.lookup(path)?;

        if self.fs.is_dir(&path) || self.fs.exists_file(&path) {
            Ok(path)
        } else {
            Err(Errno::NOENT.into())
        }
    }

    fn taken(&self, path: &str) -> bool {
        self.fs.is_dir(path) || self.fs.exists_file(path) || self.fs.symlinks.contains_key(path)
    }

    fn parent_exists(&self, path: &str) -> bool {
        let parent = path.rsplit_once('/').map_or("/", |(p, _)| p);

        parent.is_empty() || self.fs.is_dir(parent)
    }

    /// Where a new name `path` may be made.
    fn vacant(&self, path: &[u8]) -> super::Result<String> {
        let path = self.lookup_name(path)?;

        if self.taken(&path) {
            Err(Errno::EXIST.into())
        } else if !self.parent_exists(&path) {
            Err(Errno::NOENT.into())
        } else {
            Ok(path)
        }
    }

    fn file(&mut self, fd: Fd) -> super::Result<&mut OpenFile> {
        Ok(self.open.get_mut(&fd.0).ok_or(Errno::BADF)?)
    }

    fn path_of(&self, fd: Fd) -> super::Result<String> {
        Ok(self.open.get(&fd.0).ok_or(Errno::BADF)?.path.clone())
    }

    /// The record of `path`, which is not looked up again.
    fn record(&self, path: &str) -> super::Result<records::FileStat> {
        let inode = self.fs.inode(path);
        let link_size = self.fs.symlinks.get(path).map(|text| text.len() as u64);
        let links = 1 + self
            .fs
            .inodes
            .iter()
            .filter(|(p, i)| **i == inode && p.as_str() != path)
            .count() as u64;
        let (kind, default, size) = if let Some(size) = link_size {
            (records::S_IFLNK, 0o777, size)
        } else if self.fs.is_dir(path) {
            (records::S_IFDIR, 0o755, 4096)
        } else if self.fs.exists_file(path) {
            (records::S_IFREG, 0o644, self.fs.file_size(path) as u64)
        } else {
            return Err(Errno::NOENT.into());
        };
        let mode = kind | self.fs.modes.get(path).copied().unwrap_or(default);
        let mtime = self.fs.mtimes.get(path).copied().unwrap_or(BASE_MTIME) as i64;
        let nanos = self.fs.mtime_nanos.get(path).copied().unwrap_or(0);

        Ok(records::FileStat {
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
        })
    }

    /// Moves the file `from` to `to`, replacing what is there.
    fn rename_file(&mut self, from: &str, to: &str) -> super::Result<()> {
        if let Some(text) = self.fs.symlinks.remove(from) {
            self.fs.symlinks.insert(to.to_string(), text);
            return Ok(());
        }

        if self.fs.is_dir(from) {
            return self.rename_directory(from, to);
        }

        if !self.fs.exists_file(from) {
            return Err(Errno::NOENT.into());
        }

        // A file does not replace a directory.
        if self.fs.is_dir(to) {
            return Err(Errno::ISDIR.into());
        }

        self.fs.load(from);
        let data = self.fs.files.remove(from).unwrap_or_default();
        // The file keeps its identity and time under the new name.
        let inode = self.fs.inode(from);
        let stamp = self.fs.mtimes.get(from).copied();
        let mode = self.fs.modes.get(from).copied();
        let nanos = self.fs.mtime_nanos.get(from).copied();

        self.fs.forget(from);
        self.fs.forget(to);
        self.fs.inodes.insert(to.to_string(), inode);

        if let Some(mode) = mode {
            self.fs.modes.insert(to.to_string(), mode);
        }

        if let Some(nanos) = nanos {
            self.fs.mtime_nanos.insert(to.to_string(), nanos);
        }

        if let Some(stamp) = stamp {
            self.fs.mtimes.insert(to.to_string(), stamp);
        }

        self.fs.removed.insert(from.to_string());
        self.fs.removed.remove(to);
        self.fs.files.insert(to.to_string(), data);
        Ok(())
    }

    /// Moves the directory `from`, and what is in it, to `to`, which must not exist or be empty.
    fn rename_directory(&mut self, from: &str, to: &str) -> super::Result<()> {
        if from == to {
            return Ok(());
        }

        if to.starts_with(&format!("{}/", from.trim_end_matches('/'))) {
            return Err(Errno::INVAL.into());
        }

        if self.fs.exists_file(to) {
            return Err(Errno::NOTDIR.into());
        }

        if self.fs.is_dir(to) && !self.fs.list(to).is_empty() {
            return Err(Errno::NOTEMPTY.into());
        }

        if !self.parent_exists(to) {
            return Err(Errno::NOENT.into());
        }

        self.fs.removed.remove(to);
        self.fs.dirs.insert(to.to_string());

        for (name, is_dir) in self.fs.list(from) {
            let (source, target) = (join(from, &name), join(to, &name));

            if is_dir {
                self.rename_directory(&source, &target)?;
            } else {
                self.rename_file(&source, &target)?;
            }
        }

        if let Some(mode) = self.fs.modes.remove(from) {
            self.fs.modes.insert(to.to_string(), mode);
        }

        self.fs.dirs.remove(from);
        self.fs.removed.insert(from.to_string());
        Ok(())
    }

    fn change_mode(&mut self, path: String, mode: u32) {
        self.fs.modes.insert(path, mode & 0o7777);
    }
}

impl Files for VirtualFiles {
    fn open(&mut self, path: &[u8], how: Open, mode: u32) -> super::Result<Fd> {
        // Neither `O_NOFOLLOW` nor `O_EXCL` opens what a link names.
        let found = if how.no_follow || (how.create && how.exclusive) {
            self.lookup_name(path)?
        } else {
            self.lookup(path)?
        };

        // Only a folder's name ends in a slash, and `open` makes none.
        if how.create && path.ends_with(b"/") {
            return Err(Errno::ISDIR.into());
        }

        if self.fs.symlinks.contains_key(&found) {
            // A link the lookup did not follow: `O_EXCL` finds its name taken, `O_NOFOLLOW`
            // refuses it.
            return Err(if how.create && how.exclusive {
                Errno::EXIST.into()
            } else {
                Errno::LOOP.into()
            });
        }

        // Truncation needs write access here; Windows truncates by creation disposition.
        let truncate = how.truncate && how.write;

        if self.fs.is_dir(&found) {
            if how.create && how.exclusive {
                return Err(Errno::EXIST.into());
            }

            if how.write || how.create {
                return Err(Errno::ISDIR.into());
            }
        } else if how.directory {
            return Err(if self.fs.exists_file(&found) {
                Errno::NOTDIR.into()
            } else {
                Errno::NOENT.into()
            });
        } else if self.fs.exists_file(&found) {
            if how.create && how.exclusive {
                return Err(Errno::EXIST.into());
            }

            self.fs.load(&found);

            if truncate {
                self.fs.files.insert(found.clone(), Vec::new());
                self.fs.changed(&found);
            }
        } else if how.create {
            if !self.parent_exists(&found) {
                return Err(Errno::NOENT.into());
            }

            self.fs.removed.remove(&found);
            self.fs.files.insert(found.clone(), Vec::new());
            self.fs.modes.insert(found.clone(), mode & !UMASK);
            self.fs.changed(&found);
        } else {
            return Err(Errno::NOENT.into());
        }

        let fd = self.reserve();

        self.open.insert(
            fd.0,
            OpenFile {
                path: found,
                position: 0,
                readable: how.read,
                writable: how.write,
                append: how.append,
                lock: None,
            },
        );
        Ok(fd)
    }

    /// Nothing is opened relative to a folder here: the call is refused by name.
    fn open_under(&mut self, _dir: Fd, _path: &[u8], _how: Open, _mode: u32) -> super::Result<Fd> {
        Err(Failure::Refused)
    }

    fn stat_under(
        &mut self,
        _dir: Fd,
        _path: &[u8],
        _follow: bool,
    ) -> super::Result<records::FileStat> {
        Err(Failure::Refused)
    }

    fn close(&mut self, fd: Fd) -> super::Result<()> {
        if self.standard(fd).is_some() {
            self.closed_standard[fd.0 as usize] = true;
            return Ok(());
        }

        self.open.remove(&fd.0).ok_or(Errno::BADF)?;
        Ok(())
    }

    fn standard(&self, fd: Fd) -> Option<Standard> {
        let closed = self.closed_standard.get(usize::try_from(fd.0).ok()?)?;

        (!closed).then_some(match fd.0 {
            0 => Standard::Input,
            1 => Standard::Output,
            _ => Standard::Error,
        })
    }

    fn is_open(&self, fd: Fd) -> bool {
        self.standard(fd).is_some() || self.open.contains_key(&fd.0)
    }

    fn read(&mut self, fd: Fd, into: &mut [u8]) -> super::Result<usize> {
        // The world answers reads of its input before they reach the files.
        if self.standard(fd) == Some(Standard::Input) {
            return Ok(0);
        }

        let file = self.open.get_mut(&fd.0).ok_or(Errno::BADF)?;

        if !file.readable {
            return Err(Errno::BADF.into());
        }

        if self.fs.is_dir(&file.path) {
            return Err(Errno::ISDIR.into());
        }

        let data = self.fs.files.get(&file.path).ok_or(Errno::BADF)?;
        let count = data.len().saturating_sub(file.position).min(into.len());

        if count > 0 {
            into[..count].copy_from_slice(&data[file.position..file.position + count]);
        }

        file.position += count;
        Ok(count)
    }

    fn write(&mut self, fd: Fd, bytes: &[u8]) -> super::Result<usize> {
        let file = self.open.get_mut(&fd.0).ok_or(Errno::BADF)?;

        if !file.writable {
            return Err(Errno::BADF.into());
        }

        let data = self.fs.files.get_mut(&file.path).ok_or(Errno::BADF)?;

        if file.append {
            file.position = data.len();
        }

        let end = file.position + bytes.len();

        if data.len() < end {
            data.resize(end, 0);
        }

        data[file.position..end].copy_from_slice(bytes);
        file.position = end;
        let path = file.path.clone();

        self.fs.changed(&path);
        Ok(bytes.len())
    }

    fn seek(&mut self, fd: Fd, offset: i64, whence: Whence) -> super::Result<u64> {
        let path = self.path_of(fd)?;
        let length = self.fs.files.get(&path).map_or(0, Vec::len) as i64;
        let file = self.file(fd)?;
        let base = match whence {
            Whence::Start => 0,
            Whence::Current => file.position as i64,
            Whence::End => length,
        };
        let target = base.checked_add(offset).filter(|&target| target >= 0);

        file.position = target.ok_or(Errno::INVAL)? as usize;
        Ok(file.position as u64)
    }

    fn stat(&mut self, path: &[u8], follow: bool) -> super::Result<records::FileStat> {
        let path = if follow {
            self.lookup(path)?
        } else {
            self.lookup_name(path)?
        };

        self.record(&path)
    }

    fn descriptor_stat(&mut self, fd: Fd) -> super::Result<records::FileStat> {
        // A standard stream is a terminal's character device.
        if self.standard(fd).is_some() {
            return Ok(records::FileStat {
                dev: 1,
                inode: 1,
                mode: records::S_IFCHR | 0o620,
                links: 1,
                uid: 0,
                gid: 0,
                rdev: 0,
                size: 0,
                blksize: 4096,
                blocks: 0,
                times: [(BASE_MTIME as i64, 0); 4],
            });
        }

        let path = self.path_of(fd)?;

        self.record(&path)
    }

    fn set_length(&mut self, fd: Fd, length: i64) -> super::Result<()> {
        let file = self.file(fd)?;

        // Like Linux: a descriptor that cannot be written, and a negative length, are invalid.
        if !file.writable || length < 0 {
            return Err(Errno::INVAL.into());
        }

        let path = file.path.clone();

        self.fs
            .files
            .get_mut(&path)
            .ok_or(Errno::BADF)?
            .resize(length as usize, 0);
        self.fs.changed(&path);
        Ok(())
    }

    /// Nothing is buffered below the descriptors, so a sync only has to name an open one.
    fn sync(&mut self, fd: Fd) -> super::Result<()> {
        self.file(fd).map(|_| ())
    }

    /// The program runs alone, so a lock another descriptor holds is never released during a
    /// wait: a call that would wait fails as one that does not. A lock ends with its `close`.
    fn lock(&mut self, fd: Fd, lock: Lock, _wait: bool) -> super::Result<()> {
        let path = self.path_of(fd)?;
        let exclusive = match lock {
            Lock::Shared => false,
            Lock::Exclusive => true,
            Lock::Unlock => {
                self.file(fd)?.lock = None;
                return Ok(());
            }
        };
        let held_elsewhere = self
            .open
            .iter()
            .filter(|(other, file)| **other != fd.0 && file.path == path)
            .filter_map(|(_, file)| file.lock)
            .any(|other| exclusive || other);

        if held_elsewhere {
            return Err(Errno::AGAIN.into());
        }

        self.file(fd)?.lock = Some(exclusive);
        Ok(())
    }

    fn make_directory(&mut self, path: &[u8], mode: u32) -> super::Result<()> {
        let path = self.vacant(path)?;

        self.fs.removed.remove(&path);
        self.change_mode(path.clone(), mode & 0o1777 & !UMASK);
        self.fs.dirs.insert(path);
        Ok(())
    }

    fn make_temporary_directory(&mut self, template: &[u8]) -> super::Result<[u8; 6]> {
        let stem = template.strip_suffix(b"XXXXXX").ok_or(Errno::INVAL)?;
        let digits = b"abcdefghijklmnopqrstuvwxyz0123456789";

        // Names already taken are passed over.
        for number in 0..36u64.pow(6) {
            let suffix: [u8; 6] = std::array::from_fn(|place| {
                digits[(number / 36u64.pow(place as u32) % 36) as usize]
            });
            let name = [stem, suffix.as_slice()].concat();

            match self.make_directory(&name, 0o700) {
                Err(Failure::Errno(Errno::EXIST)) => {}
                result => return result.map(|()| suffix),
            }
        }

        Err(Errno::EXIST.into())
    }

    fn remove_directory(&mut self, path: &[u8]) -> super::Result<()> {
        let path = self.lookup_name(path)?;

        if !self.fs.is_dir(&path) || self.fs.symlinks.contains_key(&path) {
            return Err(if self.taken(&path) {
                Errno::NOTDIR.into()
            } else {
                Errno::NOENT.into()
            });
        }

        if !self.fs.list(&path).is_empty() {
            return Err(Errno::NOTEMPTY.into());
        }

        self.fs.dirs.remove(&path);
        self.fs.modes.remove(&path);
        self.fs.removed.insert(path);
        Ok(())
    }

    fn unlink(&mut self, path: &[u8]) -> super::Result<()> {
        let path = self.lookup_name(path)?;

        if self.fs.symlinks.remove(&path).is_some() {
            return Ok(());
        }

        if self.fs.is_dir(&path) {
            return Err(Errno::ISDIR.into());
        }

        if !self.fs.exists_file(&path) {
            return Err(Errno::NOENT.into());
        }

        self.fs.files.remove(&path);
        self.fs.forget(&path);
        self.fs.removed.insert(path);
        Ok(())
    }

    fn rename(&mut self, from: &[u8], to: &[u8]) -> super::Result<()> {
        let from = self.lookup_name(from)?;
        let to = self.lookup_name(to)?;

        self.rename_file(&from, &to)
    }

    fn hard_link(&mut self, from: &[u8], to: &[u8]) -> super::Result<()> {
        let from = self.lookup(from)?;
        let to = self.lookup(to)?;

        if self.fs.is_dir(&from) {
            return Err(Errno::PERM.into());
        }

        if !self.fs.exists_file(&from) {
            return Err(Errno::NOENT.into());
        }

        if self.taken(&to) {
            return Err(Errno::EXIST.into());
        }

        if !self.parent_exists(&to) {
            return Err(Errno::NOENT.into());
        }

        // A second name for the same file: writes through either show in both.
        self.fs.load(&from);
        let data = self.fs.files.get(&from).cloned().unwrap_or_default();
        let inode = self.fs.inode(&from);

        self.fs.inodes.insert(from.clone(), inode);
        self.fs.inodes.insert(to.clone(), inode);

        if let Some(&stamp) = self.fs.mtimes.get(&from) {
            self.fs.mtimes.insert(to.clone(), stamp);
        }

        if let Some(&mode) = self.fs.modes.get(&from) {
            self.change_mode(to.clone(), mode);
        }

        self.fs.removed.remove(&to);
        self.fs.files.insert(to, data);
        Ok(())
    }

    fn symbolic_link(&mut self, target: &[u8], link: &[u8]) -> super::Result<()> {
        let link = self.vacant(link)?;

        self.fs
            .symlinks
            .insert(link, String::from_utf8_lossy(target).into_owned());
        Ok(())
    }

    fn read_link(&mut self, path: &[u8]) -> super::Result<Vec<u8>> {
        let path = self.lookup_name(path)?;

        match self.fs.symlinks.get(&path) {
            Some(text) => Ok(text.clone().into_bytes()),
            None if self.taken(&path) => Err(Errno::INVAL.into()),
            None => Err(Errno::NOENT.into()),
        }
    }

    fn set_mode(&mut self, path: &[u8], mode: u32) -> super::Result<()> {
        let path = self.existing(path)?;

        self.change_mode(path, mode);
        Ok(())
    }

    fn set_descriptor_mode(&mut self, fd: Fd, mode: u32) -> super::Result<()> {
        let path = self.path_of(fd)?;

        self.change_mode(path, mode);
        Ok(())
    }

    /// Only the modification time is kept.
    fn set_times(&mut self, path: &[u8], _accessed: Stamp, modified: Stamp) -> super::Result<()> {
        let path = self.existing(path)?;

        match modified {
            Stamp::Keep => {}
            Stamp::Now => self.fs.changed(&path),
            Stamp::At(seconds, nanos) => {
                self.fs.mtimes.insert(path.clone(), seconds);
                self.fs.mtime_nanos.insert(path, nanos);
            }
        }

        Ok(())
    }

    fn real_path(&mut self, path: &[u8]) -> super::Result<Vec<u8>> {
        self.existing(path).map(String::into_bytes)
    }

    fn descriptor_path(&mut self, fd: Fd) -> super::Result<Vec<u8>> {
        self.path_of(fd).map(String::into_bytes)
    }

    fn read_directory(&mut self, path: &[u8]) -> super::Result<Vec<Entry>> {
        let path = self.existing(path)?;

        if !self.fs.is_dir(&path) {
            return Err(Errno::NOTDIR.into());
        }

        let entry = |name: &str, of: &str, kind: u8| Entry {
            name: name.as_bytes().to_vec(),
            inode: self.fs.inode(of),
            kind,
        };
        let mut entries = vec![
            entry(".", &path, records::DT_DIR),
            entry("..", &absolute(&path, ".."), records::DT_DIR),
        ];

        for (name, is_dir) in self.fs.list(&path) {
            let child = join(&path, &name);
            let kind = if self.fs.symlinks.contains_key(&child) {
                records::DT_LNK
            } else if is_dir {
                records::DT_DIR
            } else {
                records::DT_REG
            };

            entries.push(entry(&name, &child, kind));
        }

        Ok(entries)
    }

    fn working_directory(&mut self) -> super::Result<Vec<u8>> {
        Ok(self.cwd().as_bytes().to_vec())
    }

    fn set_working_directory(&mut self, path: &[u8]) -> super::Result<()> {
        let path = self.existing(path)?;

        if !self.fs.is_dir(&path) {
            return Err(Errno::NOTDIR.into());
        }

        self.cwd = path;
        Ok(())
    }

    /// The sandbox's one volume of a gigabyte, less what its files use.
    fn volume(&mut self, path: &[u8]) -> super::Result<records::VolumeStat> {
        self.existing(path)?;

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

        Ok(records::VolumeStat {
            block_size: BLOCK,
            blocks: BLOCKS,
            free,
            available: free,
            files: 1 << 20,
            files_free: 1 << 19,
            name_max: 255,
        })
    }
}
