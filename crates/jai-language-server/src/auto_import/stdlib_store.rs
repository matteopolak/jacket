//! The stdlib's module list on disk, so a server that starts while the stdlib is unchanged
//! skips reading and parsing its files (`Sources::shared_stdlib`).
//!
//! One file per stdlib folder, written in the jaic cache folder. It holds the list in the form
//! `SharedStdlib` keeps it in memory (modules, the stamp of every path they were read from, the
//! options asked for), so the same check decides whether it still applies. A file made by
//! another build of the server, or one that does not decode or fails its checksum, is ignored
//! and written again after the stdlib is read.
// The file is read back by the build that wrote it, on the same machine: not target data.
#![allow(
    clippy::disallowed_methods,
    reason = "a host-only cache file, not target data"
)]

use std::collections::BTreeSet;
use std::hash::{Hash, Hasher};
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use jaic::ide::IdeCall;
use jaic::parser::ide_facts::Visibility;

use super::Module;
use super::module_index::SharedStdlib;
use crate::exports::{Decl, Target};
use crate::model::CompletionKind;

/// Changes whenever the layout below does.
const FORMAT: u32 = 2;

const MAGIC: &[u8; 8] = b"jailsp-s";

/// Bytes before the body: magic, format, build key, checksum of the body.
const HEADER: usize = 8 + 4 + 8 + 8;

/// Names the server build. The index is made by the code that scans the files, so another
/// executable (a release, or a rebuild while developing) does not trust it.
fn build_key() -> u64 {
    static KEY: OnceLock<u64> = OnceLock::new();

    *KEY.get_or_init(|| {
        let mut hasher = jaic::fxhash::FxHasher::default();

        env!("CARGO_PKG_VERSION").hash(&mut hasher);

        if let Ok(exe) = std::env::current_exe()
            && let Ok(meta) = std::fs::metadata(&exe)
        {
            exe.hash(&mut hasher);
            meta.len().hash(&mut hasher);
            meta.modified().ok().hash(&mut hasher);
        }

        hasher.finish()
    })
}

/// The file in `store` that holds the list for the stdlib folder `dir`.
fn file_for(store: &Path, dir: &Path) -> PathBuf {
    let mut hasher = jaic::fxhash::FxHasher::default();

    dir.hash(&mut hasher);
    store.join(format!("stdlib-{:016x}.index", hasher.finish()))
}

/// The list kept for `dir` in `store`, if there is one this build can read. Whether it is
/// still current is for `SharedStdlib::is_current` to say.
pub(super) fn load(store: &Path, dir: &Path) -> Option<SharedStdlib> {
    let bytes = std::fs::read(file_for(store, dir)).ok()?;

    decode(&bytes)
}

/// Keeps `shared` for `dir` in `store`. The file appears whole or not at all: other servers
/// may be reading it.
pub(super) fn save(store: &Path, dir: &Path, shared: &SharedStdlib) -> Result<(), String> {
    let bytes = encode(shared).ok_or("a path is not UTF-8")?;
    let file = file_for(store, dir);
    let temp = file.with_extension(format!("{}.tmp", std::process::id()));

    std::fs::create_dir_all(store).map_err(|e| e.to_string())?;
    std::fs::write(&temp, bytes).map_err(|e| e.to_string())?;
    std::fs::rename(&temp, &file).map_err(|e| {
        let _ = std::fs::remove_file(&temp);

        e.to_string()
    })
}

fn encode(shared: &SharedStdlib) -> Option<Vec<u8>> {
    let mut out = Writer::default();

    out.count(shared.modules.len());

    for module in shared.modules.iter() {
        out.module(module)?;
    }

    out.count(shared.stamps.len());

    for (path, stamp) in &shared.stamps {
        out.path(path)?;
        out.u64(*stamp);
    }

    out.count(shared.options.len());

    for (root, (import_paths, preload, target)) in &shared.options {
        out.path(root)?;
        out.count(import_paths.len());

        for path in import_paths {
            out.path(path)?;
        }

        out.flag(preload.is_some());

        if let Some(preload) = preload {
            out.path(preload)?;
        }

        out.str(&target.os);
        out.str(&target.cpu);
        out.str(&target.architecture);
    }

    let body = out.0;
    let mut file = Vec::with_capacity(HEADER + body.len());

    file.extend_from_slice(MAGIC);
    file.extend_from_slice(&FORMAT.to_le_bytes());
    file.extend_from_slice(&build_key().to_le_bytes());
    file.extend_from_slice(&checksum(&body).to_le_bytes());
    file.extend_from_slice(&body);
    Some(file)
}

fn decode(file: &[u8]) -> Option<SharedStdlib> {
    let (header, body) = file.split_at_checked(HEADER)?;

    if &header[..8] != MAGIC
        || header[8..12] != FORMAT.to_le_bytes()
        || header[12..20] != build_key().to_le_bytes()
        || header[20..28] != checksum(body).to_le_bytes()
    {
        return None;
    }

    let mut input = Reader(body);
    let modules = (0..input.count()?)
        .map(|_| input.module().map(Arc::new))
        .collect::<Option<Vec<_>>>()?;
    let stamps = (0..input.count()?)
        .map(|_| Some((input.path()?, input.u64()?)))
        .collect::<Option<Vec<_>>>()?;
    let options = (0..input.count()?)
        .map(|_| {
            let root = input.path()?;
            let import_paths = (0..input.count()?)
                .map(|_| input.path())
                .collect::<Option<Vec<_>>>()?;
            let preload = if input.flag()? {
                Some(input.path()?)
            } else {
                None
            };

            let target = Target {
                os: input.str()?,
                cpu: input.str()?,
                architecture: input.str()?,
            };

            Some((root, (import_paths, preload, target)))
        })
        .collect::<Option<Vec<_>>>()?;

    input.0.is_empty().then_some(())?;

    Some(SharedStdlib {
        modules: Arc::new(modules),
        paths: stamps.iter().map(|(path, _)| path.clone()).collect(),
        stamps,
        options,
    })
}

fn checksum(bytes: &[u8]) -> u64 {
    let mut hasher = jaic::fxhash::FxHasher::default();

    hasher.write(bytes);
    hasher.finish()
}

fn kind_tag(kind: CompletionKind) -> u8 {
    match kind {
        CompletionKind::Function => 0,
        CompletionKind::Variable => 1,
        CompletionKind::TypeAlias => 2,
        CompletionKind::Enum => 3,
        CompletionKind::Keyword => 4,
        CompletionKind::Constant => 5,
        CompletionKind::Struct => 6,
        CompletionKind::Module => 7,
        CompletionKind::Field => 8,
        CompletionKind::EnumMember => 9,
        CompletionKind::File => 10,
        CompletionKind::Folder => 11,
        CompletionKind::Instruction => 12,
        CompletionKind::Snippet => 13,
    }
}

fn kind_from(tag: u8) -> Option<CompletionKind> {
    Some(match tag {
        0 => CompletionKind::Function,
        1 => CompletionKind::Variable,
        2 => CompletionKind::TypeAlias,
        3 => CompletionKind::Enum,
        4 => CompletionKind::Keyword,
        5 => CompletionKind::Constant,
        6 => CompletionKind::Struct,
        7 => CompletionKind::Module,
        8 => CompletionKind::Field,
        9 => CompletionKind::EnumMember,
        10 => CompletionKind::File,
        11 => CompletionKind::Folder,
        12 => CompletionKind::Instruction,
        13 => CompletionKind::Snippet,
        _ => return None,
    })
}

fn visibility_tag(visibility: Visibility) -> u8 {
    match visibility {
        Visibility::Export => 0,
        Visibility::Module => 1,
        Visibility::File => 2,
    }
}

fn visibility_from(tag: u8) -> Option<Visibility> {
    Some(match tag {
        0 => Visibility::Export,
        1 => Visibility::Module,
        2 => Visibility::File,
        _ => return None,
    })
}

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, value: u8) {
        self.0.push(value);
    }

    fn flag(&mut self, value: bool) {
        self.u8(u8::from(value));
    }

    fn u64(&mut self, value: u64) {
        self.0.extend_from_slice(&value.to_le_bytes());
    }

    fn count(&mut self, value: usize) {
        self.0.extend_from_slice(&(value as u32).to_le_bytes());
    }

    fn str(&mut self, value: &str) {
        self.count(value.len());
        self.0.extend_from_slice(value.as_bytes());
    }

    fn path(&mut self, value: &Path) -> Option<()> {
        self.str(value.to_str()?);
        Some(())
    }

    fn strings<'a>(&mut self, values: impl ExactSizeIterator<Item = &'a String>) {
        self.count(values.len());

        for value in values {
            self.str(value);
        }
    }

    fn optional_strings(&mut self, values: Option<&Vec<String>>) {
        self.flag(values.is_some());

        if let Some(values) = values {
            self.strings(values.iter());
        }
    }

    fn module(&mut self, module: &Module) -> Option<()> {
        self.str(&module.name);
        self.optional_strings(module.only_os.as_ref());
        self.count(module.decls.len());

        for decl in &module.decls {
            self.decl(decl);
        }

        self.strings(module.imports.iter());
        self.path(&module.file)?;
        self.count(module.files.len());

        for file in &module.files {
            self.path(file)?;
        }

        self.path(&module.dir)?;
        self.str(&module.prefix);
        Some(())
    }

    fn decl(&mut self, decl: &Decl) {
        self.str(&decl.name);
        self.str(&decl.lower);
        self.u8(kind_tag(decl.kind));
        self.u8(visibility_tag(decl.visibility));
        self.str(&decl.signature);
        self.str(&decl.doc);
        self.optional_strings(decl.alias.as_ref());
        self.flag(decl.call.is_some());

        if let Some(call) = &decl.call {
            self.flag(call.parameterless);
            self.optional_strings(call.required.as_ref());
        }
    }
}

/// Reads what `Writer` wrote; `None` at the first thing that is not there.
struct Reader<'a>(&'a [u8]);

impl Reader<'_> {
    fn take(&mut self, len: usize) -> Option<&[u8]> {
        let (head, rest) = self.0.split_at_checked(len)?;

        self.0 = rest;
        Some(head)
    }

    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    fn flag(&mut self) -> Option<bool> {
        match self.u8()? {
            0 => Some(false),
            1 => Some(true),
            _ => None,
        }
    }

    fn u64(&mut self) -> Option<u64> {
        Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?))
    }

    /// A length or element count. Every element takes a byte or more, so one longer than
    /// what is left is corrupt.
    fn count(&mut self) -> Option<usize> {
        let count = u32::from_le_bytes(self.take(4)?.try_into().ok()?) as usize;

        (count <= self.0.len()).then_some(count)
    }

    fn str(&mut self) -> Option<String> {
        let len = self.count()?;

        String::from_utf8(self.take(len)?.to_vec()).ok()
    }

    fn path(&mut self) -> Option<PathBuf> {
        self.str().map(PathBuf::from)
    }

    fn strings(&mut self) -> Option<Vec<String>> {
        (0..self.count()?).map(|_| self.str()).collect()
    }

    fn optional_strings(&mut self) -> Option<Option<Vec<String>>> {
        if self.flag()? {
            self.strings().map(Some)
        } else {
            Some(None)
        }
    }

    fn module(&mut self) -> Option<Module> {
        let name = self.str()?;
        let only_os = self.optional_strings()?;
        let decls = (0..self.count()?)
            .map(|_| self.decl())
            .collect::<Option<Vec<_>>>()?;
        let imports: BTreeSet<String> = self.strings()?.into_iter().collect();
        let file = self.path()?;
        let files = (0..self.count()?)
            .map(|_| self.path())
            .collect::<Option<BTreeSet<_>>>()?;
        let dir = self.path()?;
        let prefix = self.str()?;

        Some(Module {
            name,
            only_os,
            decls,
            imports,
            file,
            files,
            dir,
            prefix,
        })
    }

    fn decl(&mut self) -> Option<Decl> {
        Some(Decl {
            name: self.str()?,
            lower: self.str()?,
            kind: kind_from(self.u8()?)?,
            visibility: visibility_from(self.u8()?)?,
            signature: self.str()?,
            doc: self.str()?,
            alias: self.optional_strings()?,
            call: if self.flag()? {
                Some(IdeCall {
                    parameterless: self.flag()?,
                    required: self.optional_strings()?,
                })
            } else {
                None
            },
        })
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::BTreeMap;
    use std::rc::Rc;

    use jaic::sema::{FileSystem, NativeFs};

    use super::*;
    use crate::auto_import::module_index::KEPT_STDLIBS;
    use crate::{DocumentUri, Environment, Limits, Position, Session};

    /// The `.jai` files read, by path.
    #[derive(Default)]
    struct Reads(RefCell<BTreeMap<PathBuf, usize>>);

    impl FileSystem for Reads {
        fn read(&self, path: &Path) -> Option<Vec<u8>> {
            *self.0.borrow_mut().entry(path.to_path_buf()).or_default() += 1;
            NativeFs.read(path)
        }

        fn is_file(&self, path: &Path) -> bool {
            NativeFs.is_file(path)
        }

        fn is_dir(&self, path: &Path) -> bool {
            NativeFs.is_dir(path)
        }

        fn canonical(&self, path: &Path) -> PathBuf {
            NativeFs.canonical(path)
        }

        fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
            NativeFs.list_dir(path)
        }

        fn stamp(&self, path: &Path) -> Option<u64> {
            NativeFs.stamp(path)
        }
    }

    struct Scratch(PathBuf);

    impl Scratch {
        fn new(name: &str) -> Self {
            let dir =
                std::env::temp_dir().join(format!("jailsp-store-{name}-{}", std::process::id()));

            let _ = std::fs::remove_dir_all(&dir);

            std::fs::create_dir_all(&dir).unwrap();
            Scratch(std::fs::canonicalize(dir).unwrap())
        }

        fn write(&self, relative: &str, text: &str) {
            let path = self.0.join(relative);

            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(path, text).unwrap();
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A session over `root/project` that has read the stdlib in `root/stdlib`, with the
    /// index kept in `root/cache`, and the files it read.
    fn warmed(root: &Path) -> (Session, Rc<Reads>) {
        let stdlib = root.join("stdlib");
        let reads = Rc::new(Reads::default());
        let mut session = Session::with_environment(
            Limits::default(),
            Environment {
                services: None,
                fs: reads.clone(),
                options: Box::new(move |_| {
                    let mut options = jaic::sema::Options::host();

                    options.import_paths = vec![stdlib.clone()];
                    options.set_stdlib(&NativeFs, &stdlib);
                    options
                }),
            },
        );
        let uri =
            DocumentUri::parse(&format!("file://{}/project/main.jai", root.display())).unwrap();

        std::fs::create_dir_all(root.join("project")).unwrap();
        session.set_index_store(Some(root.join("cache")));
        session
            .open(uri, 1, "main :: () { alp }".to_string())
            .unwrap();
        // Opening checks the program, which reads what it uses.
        reads.0.borrow_mut().clear();
        session.warm_auto_import();
        (session, reads)
    }

    fn offers(session: &Session, root: &Path, name: &str) -> bool {
        let uri =
            DocumentUri::parse(&format!("file://{}/project/main.jai", root.display())).unwrap();
        let list = session
            .completion(
                &uri,
                Position {
                    line: 0,
                    character: 16,
                },
            )
            .unwrap();

        list.items
            .iter()
            .any(|item| item.label == name && !item.additional_edits.is_empty())
    }

    fn stdlib_reads(root: &Path, reads: &Reads) -> usize {
        reads
            .0
            .borrow()
            .keys()
            .filter(|path| path.starts_with(root.join("stdlib")))
            .count()
    }

    fn forget_this_process() {
        KEPT_STDLIBS.lock().unwrap().clear();
    }

    #[test]
    fn a_later_start_reads_no_stdlib_file_while_it_is_unchanged() {
        let root = Scratch::new("restart");

        root.write("stdlib/Alpha/module.jai", "alpha_one :: 1;\n");
        root.write("stdlib/Beta/module.jai", "#load \"more.jai\";\n");
        root.write("stdlib/Beta/more.jai", "alpha_two :: 2;\n");
        forget_this_process();

        let (first, reads) = warmed(&root.0);

        assert!(stdlib_reads(&root.0, &reads) > 0);
        assert!(offers(&first, &root.0, "alpha_two"));

        forget_this_process();
        let (second, reads) = warmed(&root.0);

        assert_eq!(stdlib_reads(&root.0, &reads), 0, "{:?}", reads.0.borrow());
        assert!(offers(&second, &root.0, "alpha_one"));
        assert!(offers(&second, &root.0, "alpha_two"));
    }

    #[test]
    fn a_changed_stdlib_file_is_read_again() {
        let root = Scratch::new("changed");

        root.write("stdlib/Alpha/module.jai", "alpha_one :: 1;\n");
        forget_this_process();
        let _ = warmed(&root.0);

        root.write(
            "stdlib/Alpha/module.jai",
            "alpha_one :: 1;\nalpha_new :: 3;\n",
        );
        forget_this_process();
        let (session, reads) = warmed(&root.0);

        assert!(stdlib_reads(&root.0, &reads) > 0);
        assert!(offers(&session, &root.0, "alpha_new"));
    }

    #[test]
    fn a_damaged_file_is_ignored_and_replaced() {
        let root = Scratch::new("damaged");

        root.write("stdlib/Alpha/module.jai", "alpha_one :: 1;\n");
        forget_this_process();
        let _ = warmed(&root.0);
        let file = file_for(&root.0.join("cache"), &root.0.join("stdlib"));
        let mut bytes = std::fs::read(&file).unwrap();
        let last = bytes.len() - 1;

        bytes[last] ^= 0xff;
        std::fs::write(&file, &bytes).unwrap();
        forget_this_process();
        let (session, reads) = warmed(&root.0);

        assert!(stdlib_reads(&root.0, &reads) > 0);
        assert!(offers(&session, &root.0, "alpha_one"));
        assert!(load(&root.0.join("cache"), &root.0.join("stdlib")).is_some());
    }

    #[test]
    fn what_is_written_reads_back_the_same() {
        let root = Scratch::new("round-trip");

        root.write(
            "stdlib/Alpha/module.jai",
            "// Adds.\nadd :: (a: int, b: int) -> int { return a + b; }\nnone :: () {}\nalias :: add;\n",
        );
        forget_this_process();
        let _ = warmed(&root.0);
        let stored = load(&root.0.join("cache"), &root.0.join("stdlib")).unwrap();

        assert_eq!(
            encode(&stored).unwrap(),
            encode(&decode(&encode(&stored).unwrap()).unwrap()).unwrap()
        );
        assert!(
            stored
                .modules
                .iter()
                .flat_map(|m| m.decls.iter())
                .any(|d| d.name == "add" && d.doc.contains("Adds."))
        );
    }
}
