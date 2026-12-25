//! What the cache keeps between runs: files of entries under a folder, one folder per compiler
//! build, target and state of the library.
//!
//! A segment starts with the files its entries were made from and what each was then (its size and
//! when it changed): a run that reads a segment checks them, and a segment of which one has
//! changed is not used and is removed, so what is kept is never read for a library it was not
//! made from. Nothing is walked that the run did not load.
//!
//! A run that made new entries writes them as one **segment** file, to a temporary name and then
//! renamed into place, so a reader never sees half a file and two compiles at once only add
//! files. A run that starts reads the manifest and the index of each segment of its folder, oldest
//! first, so a newer entry for a key wins; the entries of a segment are read when the first of
//! them is asked for, so a segment nothing asks for costs nothing. When there are many segments
//! the smallest are merged into one, so adding to a large store does not rewrite it, and when the
//! folder holds more than its bound the oldest segments are removed. A file that cannot be read or
//! does not end as a segment does is skipped, as one a concurrent merge removed. An entry whose
//! bytes do not give the sum written after them is skipped too: what is read may be linked into a
//! program.
//!
//! ```text
//! <root>/<build>-<target>/<library state>/seg-<time>-<pid>-<n>.jcs
//! segment = "JCSEG\4" files:u32 (path_len:u32 path stamp:u64)* entry* index trailer
//! entry   = kind:u8 present:u8 key_len:u32 key payload_len:u32 payload sum:u64
//! index   = (kind:u8 key_hash:u64 offset:u64 length:u32)*
//! trailer = manifest_end:u64 index_start:u64 entries:u32 "JCEND"
//! ```
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use crate::fxhash::HashMap;

const MAGIC: &[u8] = b"JCSEG\x04";
const END: &[u8] = b"JCEND";
/// The sum at the end of an entry.
const SUM: usize = 8;
/// The trailer of a segment: two offsets, the entry count and `END`.
const TRAILER: usize = 8 + 8 + 4 + 5;
/// One index record: kind, key hash, offset and length of the entry.
const RECORD: usize = 1 + 8 + 8 + 4;
const SEGMENT_EXTENSION: &str = "jcs";
/// More segments than this are merged: the smallest, down to half this many.
const MERGE_AT: usize = 12;
/// How many library states of one build keep their folders.
const STATES_KEPT: usize = 3;
/// How many builds of the compiler keep their folders.
const BUILDS_KEPT: usize = 2;

/// What an entry holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    Unit = 0,
    Body = 1,
    Run = 2,
    Modify = 3,
    /// One compiled function, by the key the code generator made for its IR.
    Code = 4,
}

impl Kind {
    fn of(byte: u8) -> Option<Kind> {
        Some(match byte {
            0 => Kind::Unit,
            1 => Kind::Body,
            2 => Kind::Run,
            3 => Kind::Modify,
            4 => Kind::Code,
            _ => return None,
        })
    }
}

/// An entry to write: its kind and key, and its bytes (`None` notes that nothing can be kept).
pub struct Written<'a> {
    pub kind: Kind,
    pub key: &'a str,
    pub payload: Option<&'a [u8]>,
}

/// Where an entry is: in which segment, and where its bytes start in it.
struct At {
    segment: usize,
    offset: usize,
}

/// A file of entries. Its bytes are read when an entry in it is first asked for (`None`: the file
/// could not be read).
struct Segment {
    path: PathBuf,
    bytes: std::sync::OnceLock<Option<Vec<u8>>>,
}

/// The entries of one folder, as the indexes of its segments name them when it was opened.
pub struct DiskStore {
    dir: PathBuf,
    limit: u64,
    segments: Vec<Segment>,
    index: HashMap<(Kind, u64), Vec<At>>,
    /// What each file the segments were made from was when the store was opened.
    stamps: HashMap<String, Option<u64>>,
}

/// Names the build of the compiler that is running by what is in its file, so a rebuilt compiler
/// does not read what another build kept. Made once per process. The file is read once: the
/// stamp is kept in `memo`, a folder of the user's that every project shares, beside the file's path, size and time, and a compiler whose file has
/// all three as before is not read again. A compiler whose file cannot be read gets a name no
/// other run has: it keeps nothing anyone reads.
pub fn build_stamp(memo: Option<&Path>) -> u64 {
    static STAMP: std::sync::OnceLock<u64> = std::sync::OnceLock::new();

    *STAMP.get_or_init(|| {
        std::env::current_exe()
            .ok()
            .and_then(|exe| match memo {
                Some(folder) => remembered_stamp(folder, &exe),
                None => content_stamp(&exe),
            })
            .unwrap_or_else(|| {
                let mut hasher = std::hash::DefaultHasher::new();

                std::process::id().hash(&mut hasher);
                std::time::SystemTime::now().hash(&mut hasher);
                hasher.finish()
            })
    })
}

/// How many compilers' stamps `root` remembers.
const STAMPS_KEPT: usize = 8;

/// [`content_stamp`] of `exe`, read from the list `root` keeps when the file is the one the list
/// names (the same path, size and time), and otherwise made and added to the list.
pub fn remembered_stamp(root: &Path, exe: &Path) -> Option<u64> {
    let meta = std::fs::metadata(exe).ok()?;
    let time = meta
        .modified()
        .ok()?
        .duration_since(std::time::UNIX_EPOCH)
        .ok()?;
    let file = format!("{}\t{}\t{}", exe.display(), meta.len(), time.as_nanos());
    let list = root.join(jacket_config::BUILD_STAMPS);
    let text = std::fs::read_to_string(&list).unwrap_or_default();
    let mut lines: Vec<&str> = text.lines().collect();

    if let Some(stamp) = lines
        .iter()
        .find_map(|l| l.strip_prefix(file.as_str())?.strip_prefix('\t'))
        .and_then(|s| u64::from_str_radix(s, 16).ok())
    {
        return Some(stamp);
    }

    let stamp = content_stamp(exe)?;
    let line = format!("{file}\t{stamp:016x}");

    lines.retain(|l| !l.starts_with(file.as_str()));
    lines.push(&line);
    let keep = lines.len().saturating_sub(STAMPS_KEPT);
    let mut out = lines[keep..].join("\n");

    out.push('\n');

    // Written whole to a name of its own and renamed: another run reads whole lists only.
    let temporary = root.join(format!(
        ".{}-{}",
        jacket_config::BUILD_STAMPS,
        std::process::id()
    ));

    if std::fs::create_dir_all(root).is_ok()
        && std::fs::write(&temporary, out).is_ok()
        && std::fs::rename(&temporary, &list).is_err()
    {
        let _ = std::fs::remove_file(&temporary);
    }

    Some(stamp)
}

/// A hash of the bytes of the file at `path` and the version of the compiler.
pub fn content_stamp(path: &Path) -> Option<u64> {
    use std::hash::BuildHasher;
    use std::io::Read;

    let mut file = std::fs::File::open(path).ok()?;
    let mut hasher = crate::fxhash::FxHasher::default();
    let mut chunk = vec![0_u8; 1 << 20];
    let mut length = 0_u64;
    let bulk = foldhash::fast::FixedState::with_seed(0x9e37_79b9_7f4a_7c15);

    env!("CARGO_PKG_VERSION").hash(&mut hasher);

    loop {
        let n = file.read(&mut chunk).ok()?;

        if n == 0 {
            break;
        }

        length += n as u64;
        hasher.write_u64(bulk.hash_one(&chunk[..n]));
    }

    length.hash(&mut hasher);
    Some(hasher.finish())
}

fn key_hash(key: &str) -> u64 {
    use std::hash::BuildHasher;

    foldhash::fast::FixedState::with_seed(0x2545_f491_4f6c_dd1d).hash_one(key)
}

impl DiskStore {
    /// The store for compiler build `build`, target `target` and library state `state` under
    /// `root`, holding at most about `limit` bytes. Folders of other states and builds beyond the
    /// newest few are removed. `None` when the folder cannot be made.
    pub fn open(
        root: &Path,
        build: u64,
        target: &str,
        state: u64,
        limit: u64,
    ) -> Option<DiskStore> {
        let build_dir = root.join(format!("{build:016x}-{target}"));
        let dir = build_dir.join(format!("{state:016x}"));

        std::fs::create_dir_all(&dir).ok()?;
        prune(root, &build_dir, &dir);

        let mut store = DiskStore {
            dir,
            limit,
            segments: Vec::new(),
            index: HashMap::default(),
            stamps: HashMap::default(),
        };

        store.read_segments();
        Some(store)
    }

    fn segment_paths(&self) -> Vec<PathBuf> {
        let mut paths: Vec<PathBuf> = std::fs::read_dir(&self.dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| e.path())
            .filter(|p| p.extension().is_some_and(|x| x == SEGMENT_EXTENSION))
            .collect();

        paths.sort();
        paths
    }

    fn read_segments(&mut self) {
        for path in self.segment_paths() {
            self.add_segment(path);
        }
    }

    /// Indexes the entries of a segment from its trailer, manifest and index; a segment that is
    /// not one adds nothing, and a segment made from library files that are not what they were
    /// is removed.
    fn add_segment(&mut self, path: PathBuf) {
        let Some((files, records)) = read_footer(&path) else {
            return;
        };

        // A library file that is not what the segment was made from: nothing in it can be used.
        // Most segments name the same files, so each is looked at once.
        let changed = files.into_iter().any(|(file, stamp)| {
            let now = if let Some(now) = self.stamps.get(&file) {
                *now
            } else {
                let now = file_stamp(Path::new(&file));

                self.stamps.insert(file, now);
                now
            };

            now != Some(stamp)
        });

        if changed {
            let _ = std::fs::remove_file(&path);

            return;
        }

        let number = self.segments.len();

        for (kind, hash, offset, _) in records {
            self.index.entry((kind, hash)).or_default().push(At {
                segment: number,
                offset,
            });
        }

        self.segments.push(Segment {
            path,
            bytes: std::sync::OnceLock::new(),
        });
    }

    /// What `file` was at some time before this call: when the store was opened, if a segment was
    /// made from it, and otherwise now.
    pub fn stamp_of(&self, file: &Path) -> Option<u64> {
        file.to_str()
            .and_then(|f| self.stamps.get(f).copied().flatten())
            .or_else(|| file_stamp(file))
    }

    /// The bytes of segment `number`, read now if they were not.
    fn segment_bytes(&self, number: usize) -> Option<&[u8]> {
        let segment = &self.segments[number];

        segment
            .bytes
            .get_or_init(|| std::fs::read(&segment.path).ok())
            .as_deref()
    }

    /// What was kept for `key`: `None` when nothing was, `Some(None)` when it cannot be kept.
    pub fn get(&self, kind: Kind, key: &str) -> Option<Option<&[u8]>> {
        let found = self.index.get(&(kind, key_hash(key)))?;

        // The newest entry with this very key (two keys may share a hash).
        found.iter().rev().find_map(|at| {
            let bytes = self.segment_bytes(at.segment)?;
            let entry = read_entry(bytes, at.offset)?;

            (&bytes[entry.key.0..entry.key.1] == key.as_bytes())
                .then(|| entry.payload.map(|(from, to)| &bytes[from..to]))
        })
    }

    /// The entries held, as (kind, key) pairs.
    pub fn len(&self) -> usize {
        self.index.values().map(Vec::len).sum()
    }

    pub fn is_empty(&self) -> bool {
        self.index.is_empty()
    }

    /// Writes `entries` as a segment, merges segments when there are many and removes the oldest
    /// when the folder is over its bound. Errors are the caller's to ignore: a cache that cannot
    /// be written is a cache that is not there.
    pub fn write(&self, entries: &[Written<'_>], manifest: &[PathBuf]) -> std::io::Result<()> {
        self.write_encoded(entries, &[], || {
            manifest
                .iter()
                .filter_map(|f| Some((f.to_string_lossy().into_owned(), file_stamp(f)?)))
                .collect()
        })
    }

    /// [`DiskStore::write`] with more entries, which [`encode_entry`] made, after `entries`.
    /// `manifest` gives each file they were made from with the stamp it had when it was read
    /// ([`file_stamp`]), and is asked only when there is something to write.
    pub fn write_encoded(
        &self,
        entries: &[Written<'_>],
        encoded: &[u8],
        manifest: impl FnOnce() -> Vec<(String, u64)>,
    ) -> std::io::Result<()> {
        if entries.is_empty() && encoded.is_empty() {
            return Ok(());
        }

        let mut files = manifest();

        files.sort_unstable();

        let mut bytes = MAGIC.to_vec();

        push_manifest(&mut bytes, &files);

        let manifest_end = bytes.len();

        for entry in entries {
            push_entry(&mut bytes, entry);
        }

        bytes.extend_from_slice(encoded);
        finish_segment(&mut bytes, manifest_end);

        let unique = unique_name();
        let temporary = self.dir.join(format!(".tmp-{unique}"));
        let finished = self.dir.join(format!("seg-{unique}.{SEGMENT_EXTENSION}"));

        std::fs::write(&temporary, &bytes)?;
        std::fs::rename(&temporary, &finished)?;
        self.tidy(&finished);
        Ok(())
    }

    /// Merges the smallest segments of the folder when there are many, and removes the oldest
    /// while the folder is over its bound; `keep` stays.
    fn tidy(&self, keep: &Path) {
        let mut paths = self.segment_paths();
        let mut sizes: Vec<u64> = paths
            .iter()
            .map(|p| std::fs::metadata(p).map_or(0, |m| m.len()))
            .collect();

        if paths.len() > MERGE_AT {
            // The small ones, which cost little to read again; a large segment stays as it is.
            let mut by_size: Vec<usize> = (0..paths.len()).collect();

            by_size.sort_by_key(|&i| sizes[i]);
            by_size.truncate(paths.len() - MERGE_AT / 2);

            let chosen: Vec<PathBuf> = {
                by_size.sort_unstable();
                by_size.iter().map(|&i| paths[i].clone()).collect()
            };

            if let Some(left) = self.merge(&chosen, keep) {
                paths = left
                    .into_iter()
                    .chain(paths.into_iter().filter(|p| !chosen.contains(p)))
                    .collect();
                paths.sort();
                paths.dedup();
                sizes = paths
                    .iter()
                    .map(|p| std::fs::metadata(p).map_or(0, |m| m.len()))
                    .collect();
            }
        }

        let mut total: u64 = sizes.iter().sum();

        while total > self.limit && paths.len() > 1 {
            let oldest = paths.remove(0);
            let size = sizes.remove(0);

            if oldest == keep {
                paths.insert(0, oldest);
                sizes.insert(0, size);

                break;
            }

            if std::fs::remove_file(&oldest).is_ok() {
                total -= size;
            }
        }
    }

    /// The newest entry of every key of `paths` as one segment, which replaces them (but not
    /// `keep`); the paths that remain of them. The segment is named just after the newest it
    /// replaces, so the segments written since still win over it.
    fn merge(&self, paths: &[PathBuf], keep: &Path) -> Option<Vec<PathBuf>> {
        let mut all = DiskStore {
            dir: self.dir.clone(),
            limit: self.limit,
            segments: Vec::new(),
            index: HashMap::default(),
            stamps: HashMap::default(),
        };

        for path in paths {
            all.add_segment(path.clone());
        }

        let mut files: Vec<(String, u64)> = Vec::new();

        for segment in &all.segments {
            for file in read_footer(&segment.path).map_or_default(|(f, _)| f) {
                if !files.iter().any(|(path, _)| *path == file.0) {
                    files.push(file);
                }
            }
        }

        let mut merged = MAGIC.to_vec();

        push_manifest(&mut merged, &files);

        let manifest_end = merged.len();

        for ((kind, _), found) in &all.index {
            // The newest entry of each distinct key under this hash.
            let mut seen: Vec<&[u8]> = Vec::new();

            for at in found.iter().rev() {
                let bytes = all.segment_bytes(at.segment)?;
                // A damaged entry is left behind.
                let Some(entry) = read_entry(bytes, at.offset) else {
                    continue;
                };
                let key = &bytes[entry.key.0..entry.key.1];

                if seen.contains(&key) {
                    continue;
                }

                seen.push(key);

                push_entry(
                    &mut merged,
                    &Written {
                        kind: *kind,
                        key: std::str::from_utf8(key).ok()?,
                        payload: entry.payload.map(|(from, to)| &bytes[from..to]),
                    },
                );
            }
        }

        finish_segment(&mut merged, manifest_end);

        let newest = all
            .segments
            .last()?
            .path
            .file_stem()?
            .to_string_lossy()
            .into_owned();
        // Named apart from what another process merges at the same time, which may end at the
        // same segment and would otherwise replace this one, and with it the entries only it holds.
        let unique = unique_name();
        let temporary = self.dir.join(format!(".tmp-{newest}-{unique}"));
        let finished = self
            .dir
            .join(format!("{newest}-m{unique}.{SEGMENT_EXTENSION}"));

        std::fs::write(&temporary, &merged).ok()?;
        std::fs::rename(&temporary, &finished).ok()?;

        let mut left = vec![finished];

        for path in paths {
            if path == keep || std::fs::remove_file(path).is_err() {
                left.push(path.clone());
            }
        }

        left.sort();
        Some(left)
    }
}

/// A name no other write of any process makes: the time, the process and a count.
fn unique_name() -> String {
    static COUNTER: AtomicU64 = AtomicU64::new(0);

    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());

    format!(
        "{nanos:032x}-{:08x}-{:04x}",
        std::process::id(),
        COUNTER.fetch_add(1, Ordering::Relaxed)
    )
}

/// Ends a segment whose manifest ends at `manifest_end` with the index of its entries and the
/// trailer that says where they are.
fn finish_segment(bytes: &mut Vec<u8>, manifest_end: usize) {
    let mut records = Vec::new();
    let mut at = manifest_end;
    let mut count = 0_u32;

    while let Some(entry) = read_entry(bytes, at) {
        let key = std::str::from_utf8(&bytes[entry.key.0..entry.key.1]).unwrap_or_default();

        records.push((
            entry.kind as u8,
            key_hash(key),
            at as u64,
            (entry.end - at) as u32,
        ));
        at = entry.end;
        count += 1;
    }

    let index_start = bytes.len() as u64;

    bytes.reserve(records.len() * 21);

    for (kind, hash, offset, length) in records {
        bytes.push(kind);
        jaic_codec::Encode::encode(&hash, bytes);
        jaic_codec::Encode::encode(&offset, bytes);
        jaic_codec::Encode::encode(&length, bytes);
    }

    jaic_codec::Encode::encode(&(manifest_end as u64), bytes);
    jaic_codec::Encode::encode(&index_start, bytes);
    jaic_codec::Encode::encode(&count, bytes);
    bytes.extend_from_slice(END);
}

/// What a segment's two ends hold: its files, and its index records as (kind, key hash, offset,
/// length).
type Footer = (Vec<(String, u64)>, Vec<(Kind, u64, usize, usize)>);

/// The files and the index records (kind, key hash, offset, length) of the segment at `path`,
/// read from its two ends; `None` when it is not a whole segment.
fn read_footer(path: &Path) -> Option<Footer> {
    let file = std::fs::File::open(path).ok()?;
    let length = file.metadata().ok()?.len();
    let trailer_at = length.checked_sub(TRAILER as u64)?;
    let mut trailer = [0_u8; TRAILER];

    read_at(&file, &mut trailer, trailer_at)?;

    if &trailer[TRAILER - END.len()..] != END {
        return None;
    }

    let number = |from: usize| jaic_codec::from_bytes::<u64>(&trailer[from..from + 8]);
    let (manifest_end, index_start) = (number(0)?, number(8)?);
    let count = jaic_codec::from_bytes::<u32>(&trailer[16..20])? as usize;

    if manifest_end < MAGIC.len() as u64
        || manifest_end > index_start
        || index_start.checked_add((count * RECORD) as u64)? != trailer_at
    {
        return None;
    }

    let mut head = vec![0_u8; manifest_end as usize];
    let mut index = vec![0_u8; count * RECORD];

    read_at(&file, &mut head, 0)?;
    read_at(&file, &mut index, index_start)?;

    let (files, _) = read_manifest(&head)?;
    let mut records = Vec::with_capacity(count);

    for record in index.as_chunks::<RECORD>().0 {
        let offset = jaic_codec::from_bytes::<u64>(&record[9..17])?;
        let size = jaic_codec::from_bytes::<u32>(&record[17..21])?;

        if offset < manifest_end || offset + u64::from(size) > index_start {
            return None;
        }

        records.push((
            Kind::of(record[0])?,
            jaic_codec::from_bytes::<u64>(&record[1..9])?,
            offset as usize,
            size as usize,
        ));
    }

    Some((files, records))
}

/// Fills `buffer` from `file` at `offset`.
fn read_at(file: &std::fs::File, buffer: &mut [u8], offset: u64) -> Option<()> {
    #[cfg(unix)]
    {
        std::os::unix::fs::FileExt::read_exact_at(file, buffer, offset).ok()
    }

    #[cfg(windows)]
    {
        let mut done = 0;

        while done < buffer.len() {
            let n = std::os::windows::fs::FileExt::seek_read(
                file,
                &mut buffer[done..],
                offset + done as u64,
            )
            .ok()?;

            if n == 0 {
                return None;
            }

            done += n;
        }

        Some(())
    }

    #[cfg(not(any(unix, windows)))]
    {
        use std::io::{Read, Seek, SeekFrom};

        let mut file = file;

        file.seek(SeekFrom::Start(offset)).ok()?;
        file.read_exact(buffer).ok()
    }
}

/// Appends the entry `kind`, `key` and `payload` to `out` as a segment holds it, for
/// [`DiskStore::write_encoded`].
pub fn encode_entry(out: &mut Vec<u8>, kind: Kind, key: &str, payload: &[u8]) {
    push_entry(
        out,
        &Written {
            kind,
            key,
            payload: Some(payload),
        },
    );
}

/// How a key is told apart from others in the index of a store.
pub fn key_hash_of(key: &str) -> u64 {
    key_hash(key)
}

fn entry_sum(entry: &[u8]) -> u64 {
    use std::hash::BuildHasher;

    foldhash::fast::FixedState::with_seed(0x8f1b_cc8d_72a5_46e3).hash_one(entry)
}

fn push_entry(out: &mut Vec<u8>, entry: &Written<'_>) {
    let start = out.len();

    out.push(entry.kind as u8);
    out.push(u8::from(entry.payload.is_some()));
    jaic_codec::Encode::encode(&(entry.key.len() as u32), out);
    out.extend_from_slice(entry.key.as_bytes());

    let payload = entry.payload.unwrap_or(&[]);

    jaic_codec::Encode::encode(&(payload.len() as u32), out);
    out.extend_from_slice(payload);
    jaic_codec::Encode::encode(&entry_sum(&out[start..]), out);
}

fn read_u32(bytes: &[u8], at: usize) -> Option<usize> {
    jaic_codec::from_bytes::<u32>(bytes.get(at..at + 4)?).map(|n| n as usize)
}

struct Read {
    kind: Kind,
    key: (usize, usize),
    payload: Option<(usize, usize)>,
    end: usize,
}

fn read_entry(bytes: &[u8], at: usize) -> Option<Read> {
    let kind = Kind::of(*bytes.get(at)?)?;
    let present = *bytes.get(at + 1)? == 1;
    let key_len = read_u32(bytes, at + 2)?;
    let key_from = at + 6;
    let key_to = key_from.checked_add(key_len)?;
    let payload_len = read_u32(bytes, key_to)?;
    let payload_from = key_to + 4;
    let payload_to = payload_from.checked_add(payload_len)?;

    let end = payload_to.checked_add(SUM)?;
    let sum = jaic_codec::from_bytes::<u64>(bytes.get(payload_to..end)?)?;

    (sum == entry_sum(&bytes[at..payload_to])).then_some(Read {
        kind,
        key: (key_from, key_to),
        payload: present.then_some((payload_from, payload_to)),
        end,
    })
}

/// Removes the folders of builds and library states that are no longer in use: all but the
/// newest few of the builds under `root`, and of the states under `build_dir`.
fn prune(root: &Path, build_dir: &Path, current: &Path) {
    keep_newest(root, BUILDS_KEPT, build_dir);
    keep_newest(build_dir, STATES_KEPT, current);
}

/// Whether `folder` is named as [`DiskStore::open`] names one: it starts with a 64-bit number in
/// hexadecimal, and what follows starts with `-`. Another folder beside them, such as the one a
/// code generator keeps its objects in, is not this store's to count or remove.
fn is_store_folder(folder: &Path) -> bool {
    let Some(name) = folder.file_name().and_then(|n| n.to_str()) else {
        return false;
    };

    name.split_at_checked(16).is_some_and(|(number, rest)| {
        number.bytes().all(|b| b.is_ascii_hexdigit()) && (rest.is_empty() || rest.starts_with('-'))
    })
}

fn keep_newest(parent: &Path, kept: usize, current: &Path) {
    let mut folders: Vec<(std::time::SystemTime, PathBuf)> = std::fs::read_dir(parent)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir() && is_store_folder(&e.path()))
        .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
        .collect();

    folders.sort_by(|a, b| b.cmp(a));

    for (_, path) in folders.into_iter().skip(kept) {
        if path != current {
            let _ = std::fs::remove_dir_all(path);
        }
    }
}

/// Names the library under `root` (not its contents, which each segment checks).
pub fn library_key(root: &Path) -> u64 {
    let mut hasher = std::hash::DefaultHasher::new();

    root.hash(&mut hasher);
    hasher.finish()
}

/// What a file is now: its size and when it changed.
pub fn file_stamp(path: &Path) -> Option<u64> {
    let meta = std::fs::metadata(path).ok()?;
    let mut hasher = std::hash::DefaultHasher::new();

    meta.len().hash(&mut hasher);
    meta.modified().ok()?.hash(&mut hasher);
    Some(hasher.finish())
}

fn push_manifest(out: &mut Vec<u8>, files: &[(String, u64)]) {
    out.extend_from_slice(&jaic_codec::to_bytes(&(files.len() as u32)));

    for (path, stamp) in files {
        out.extend_from_slice(&jaic_codec::to_bytes(&(path.len() as u32)));
        out.extend_from_slice(path.as_bytes());
        out.extend_from_slice(&jaic_codec::to_bytes(stamp));
    }
}

/// The files at the start of a segment, and where its entries begin.
fn read_manifest(bytes: &[u8]) -> Option<(Vec<(String, u64)>, usize)> {
    if !bytes.starts_with(MAGIC) {
        return None;
    }

    let mut at = MAGIC.len();
    let count = read_u32(bytes, at)?;

    at += 4;

    let mut files = Vec::new();

    for _ in 0..count {
        let len = read_u32(bytes, at)?;
        let path = std::str::from_utf8(bytes.get(at + 4..at + 4 + len)?).ok()?;

        at += 4 + len;
        files.push((
            path.to_owned(),
            jaic_codec::from_bytes::<u64>(bytes.get(at..at + 8)?)?,
        ));
        at += 8;
    }

    Some((files, at))
}

/// Removes everything kept under `root`.
pub fn clear(root: &Path) -> std::io::Result<()> {
    match std::fs::remove_dir_all(root) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}
