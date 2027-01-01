//! Lexes and parses the files a compile will load on worker threads, ahead of sema.
//!
//! Sema stays single-threaded and asks `ParseAhead::claim` for each file it loads. Workers crawl
//! the import graph from the files the compile starts with: each parses its file, reads the
//! `#load`s and `#import`s the tree declares, resolves them as sema does, and queues any file not
//! yet seen. A claim returns the finished parse (waiting for a worker that is mid-file), or
//! `None` when nothing was predicted or the file has not been started: sema then parses it
//! itself, which is also the path for every failure, so diagnostics come from one place.
//!
//! A worker cannot know the file id the compile will give its file. It parses with a placeholder,
//! and `Prepared::finish` (on the main thread, at claim time) rewrites it (see `ast::relocate`).
//! Symbols and `AstId`s need nothing: both are numbered for the whole process. The crawl is only a
//! guess at sema's order: a wrong guess costs a wasted parse, never a different result.
//!
//! When the compile runs lints, a worker lexes a file the lints cover (one outside the standard
//! library) with its comments and keeps both beside the tree, so the rules never lex it again.
//!
//! `-serial_parse` (`[experimental] serial_parse`) turns the crawl off and `-parse_threads N` sets the
//! worker count (`crate::knobs`).
pub use imp::{ParseAhead, Prepared, PreparedOutline, PreparedTree};

#[cfg(target_arch = "wasm32")]
mod imp {
    use std::path::{Path, PathBuf};
    use std::sync::Arc;

    use crate::ast;
    use crate::ide::marks::Lexed;
    use crate::lexer::{Names, Outline};
    use crate::sema::Options;
    use crate::source::FileId;

    pub struct ParseAhead;
    pub struct Prepared;
    pub struct PreparedTree;

    pub struct PreparedOutline {
        pub outline: Outline,
        pub names: Names,
        pub library_stamp: Option<u64>,
    }

    impl ParseAhead {
        pub fn start(_: &Options, _: Vec<PathBuf>, _: bool) -> Option<ParseAhead> {
            None
        }

        pub fn claim(&self, _: &Path) -> Option<Prepared> {
            None
        }

        pub fn outline(&self, _: &Path) -> Option<PreparedOutline> {
            None
        }

        pub fn discover(&self, _: &ast::File, _: &Path) {
        }
    }

    impl Prepared {
        pub fn library_stamp(&self) -> Option<u64> {
            unreachable!()
        }

        pub fn into_parts(self) -> (Arc<str>, PreparedTree) {
            unreachable!()
        }
    }

    impl PreparedTree {
        pub fn finish(self, _: FileId) -> (ast::File, Option<Lexed>) {
            unreachable!()
        }
    }
}

#[cfg(not(target_arch = "wasm32"))]
mod imp {
    use std::collections::VecDeque;
    use std::path::{Path, PathBuf};
    use std::sync::{Arc, Condvar, Mutex};

    use crate::ast::{self, StmtKind, relocate};
    use crate::fxhash::HashMap;
    use crate::ide::marks::Lexed;
    use crate::lexer::{Names, Outline};
    use crate::sema::{
        BootstrapModule, DeadCode, FileSystem, Libraries, NativeFs, Options, find_module_in,
    };
    use crate::source::FileId;
    use crate::target::{TargetCpu, TargetOs};

    /// A file's finished parse, its spans still naming the placeholder file.
    pub struct Prepared {
        text: Arc<str>,
        tree: PreparedTree,
        /// What a library file was before it was read (`UnitCache::library_stamp`).
        library_stamp: Option<u64>,
    }

    /// The tree of a `Prepared`, before it is placed in a compile.
    pub struct PreparedTree {
        file: ast::File,
        /// The tokens and comments of a file the lints cover, when the compile runs them.
        lexed: Option<Lexed>,
    }

    /// What a library file declares and does when it is loaded, which says whether it is.
    pub struct PreparedOutline {
        pub outline: Outline,
        pub names: Names,
        /// What the file was before it was read (`UnitCache::library_stamp`).
        pub library_stamp: Option<u64>,
    }

    impl Prepared {
        /// What the file was before it was read (`UnitCache::library_stamp`), for a file of the
        /// library that is read for a compile whose module cache is written to files.
        pub fn library_stamp(&self) -> Option<u64> {
            self.library_stamp
        }

        /// The file's text and its tree.
        pub fn into_parts(self) -> (Arc<str>, PreparedTree) {
            (self.text, self.tree)
        }
    }

    impl PreparedTree {
        /// The tree, and the kept lexing, for a compile that gave the file `file`.
        pub fn finish(self, file: FileId) -> (ast::File, Option<Lexed>) {
            let mut tree = self.file;
            let mut lexed = self.lexed;

            relocate::relocate(&mut tree, file);

            if let Some(lexed) = &mut lexed {
                for token in lexed.tokens.iter_mut() {
                    token.span.file = file;
                }

                for comment in &mut lexed.comments {
                    comment.span.file = file;
                }
            }

            (tree, lexed)
        }
    }

    enum Entry {
        Queued,
        Running,
        Done(Option<Box<Prepared>>),
        /// Claimed, or taken by sema before a worker started it.
        Taken,
    }

    struct State {
        queue: VecDeque<PathBuf>,
        entries: HashMap<PathBuf, Entry>,
        shutdown: bool,
    }

    impl State {
        /// The next queued file that no one has taken, marked as running.
        fn next_queued(&mut self) -> Option<PathBuf> {
            while let Some(path) = self.queue.pop_front() {
                if let Some(entry @ Entry::Queued) = self.entries.get_mut(&path) {
                    *entry = Entry::Running;
                    return Some(path);
                }
            }

            None
        }
    }

    struct Shared {
        state: Mutex<State>,
        /// The outlines of the library files that workers read and sema has not asked for, or
        /// `None` for a compile that has no use for them.
        outlines: Option<Mutex<HashMap<PathBuf, PreparedOutline>>>,
        /// Workers wait here for queued files.
        work: Condvar,
        /// `claim` waits here for a running file.
        done: Condvar,
        import_paths: Vec<PathBuf>,
        package_imports: Vec<crate::sema::PackageImports>,
        preload: Option<PathBuf>,
        /// The canonical folders of the library (`Compiler::library_roots`).
        library: Vec<PathBuf>,
        /// What finds a library jacket builds: its builds, the standard library and the target.
        bindings: jacket_config::bindings::Roots,
        stdlib: Option<PathBuf>,
        target: crate::target::Target,
        os: TargetOs,
        cpu: TargetCpu,
        /// The `Architecture` member of the target, which `ARCHITECTURE` names.
        architecture: &'static str,
        /// The compile runs lints, so the lexing of each file they cover is kept.
        keep_lexed: bool,
        /// The compile's module cache, which is tied to what each library file was when read.
        cache: Option<Arc<crate::sema::unit_cache::UnitCache>>,
    }

    /// Handle to the parse workers, started with `start`; dropping it shuts them down.
    pub struct ParseAhead {
        shared: Arc<Shared>,
    }

    impl Drop for ParseAhead {
        fn drop(&mut self) {
            self.shared.state.lock().unwrap().shutdown = true;
            self.shared.work.notify_all();
        }
    }

    /// Worker stacks: the parser recurses to `MAX_NESTING`.
    const WORKER_STACK: usize = 256 << 20;

    impl ParseAhead {
        /// Starts the workers on `roots` (the files the compile loads first), or `None` when the
        /// compile should parse serially. `keep_lexed` keeps the tokens and comments of the files
        /// lints cover.
        pub fn start(
            options: &Options,
            roots: Vec<PathBuf>,
            keep_lexed: bool,
        ) -> Option<ParseAhead> {
            let knobs = crate::knobs::get();

            if knobs.serial_parse {
                return None;
            }

            let workers = knobs
                .parse_threads
                .unwrap_or_else(|| crate::pool::threads().saturating_sub(1).min(4));

            if workers == 0 {
                return None;
            }

            let shared = Arc::new(Shared {
                state: Mutex::new(State {
                    queue: VecDeque::new(),
                    entries: HashMap::default(),
                    shutdown: false,
                }),
                outlines: (options.dead_code() != DeadCode::None).then(Mutex::default),
                work: Condvar::new(),
                done: Condvar::new(),
                import_paths: options.import_paths().clone(),
                package_imports: options.package_imports().clone(),
                preload: options.preload().clone(),
                library: options
                    .stdlib_root()
                    .map(Path::to_path_buf)
                    .into_iter()
                    .chain(Libraries::new(options).folders())
                    .map(|root| NativeFs.canonical(&root))
                    .collect(),
                bindings: options.bindings().clone(),
                stdlib: options.stdlib_root().map(Path::to_path_buf),
                target: options.target(),
                os: options.os(),
                cpu: options.cpu(),
                architecture: crate::target::architecture_member(
                    options.cpu(),
                    options.layout().ptr_bytes() as u32,
                ),
                keep_lexed,
                cache: options.unit_cache.clone(),
            });
            let ahead = ParseAhead {
                shared,
            };
            let canonical: Vec<PathBuf> = roots.iter().map(|p| NativeFs.canonical(p)).collect();

            ahead.shared.enqueue(canonical);

            for _ in 0..workers {
                let shared = ahead.shared.clone();
                let spawned = std::thread::Builder::new()
                    .name("jaic-parse".into())
                    .stack_size(WORKER_STACK)
                    .spawn(move || {
                        crate::priority::started();
                        shared.work_loop();
                    });

                if spawned.is_err() {
                    break;
                }
            }

            Some(ahead)
        }

        /// The outline of the library file `path` (canonical), if a worker has read the file. Sema
        /// makes it otherwise, which takes less time than waiting.
        pub fn outline(&self, path: &Path) -> Option<PreparedOutline> {
            self.shared.outlines.as_ref()?.lock().unwrap().remove(path)
        }

        /// The parse of `path` (canonical), if the crawl reached it and it parsed cleanly. Waits
        /// for a worker that is parsing it; a file no worker has started is left to the caller.
        pub fn claim(&self, path: &Path) -> Option<Prepared> {
            let mut state = self.shared.state.lock().unwrap();

            loop {
                match state.entries.get_mut(path)? {
                    entry @ Entry::Queued => {
                        // Left in the queue: a worker that pops it finds it taken and moves on.
                        *entry = Entry::Taken;
                        return None;
                    }
                    Entry::Running => {
                        state = self.shared.done.wait(state).unwrap();
                    }
                    entry @ Entry::Done(_) => {
                        let Entry::Done(prepared) = std::mem::replace(entry, Entry::Taken) else {
                            unreachable!()
                        };
                        return prepared.map(|p| *p);
                    }
                    Entry::Taken => return None,
                }
            }
        }

        /// Queues what `file` (parsed by the caller, at `path`) loads and imports.
        pub fn discover(&self, file: &ast::File, path: &Path) {
            self.shared.discover(file, path);
        }
    }

    /// A `Shared` for a test, targeting Linux on x86-64.
    #[cfg(test)]
    fn shared_for_test() -> Shared {
        Shared {
            state: Mutex::new(State {
                queue: VecDeque::new(),
                entries: HashMap::default(),
                shutdown: false,
            }),
            outlines: None,
            work: Condvar::new(),
            done: Condvar::new(),
            import_paths: Vec::new(),
            package_imports: Vec::new(),
            preload: None,
            library: Vec::new(),
            bindings: jacket_config::bindings::Roots::default(),
            stdlib: None,
            target: crate::target::Target::host(),
            os: TargetOs::Linux,
            cpu: TargetCpu::X64,
            architecture: "X64",
            keep_lexed: true,
            cache: None,
        }
    }

    /// `Shared::parse` for a test, with a crawl that has nothing to find.
    #[cfg(test)]
    pub(super) fn prepare_for_test(path: &Path) -> Option<Prepared> {
        shared_for_test().parse(path)
    }

    /// The files the crawl follows from `source`, which sits in `/lib`, for a Linux x86-64 target.
    #[cfg(test)]
    pub(super) fn crawled_for_test(source: &str) -> Vec<PathBuf> {
        let file = crate::parser::parse_file(relocate::PLACEHOLDER_FILE, source).unwrap();
        let mut found = Vec::new();

        shared_for_test().collect(
            &file.stmts,
            &known_flags(&file.stmts),
            Path::new("/lib"),
            &mut found,
        );
        found
    }

    /// The module parameters and constants of a file that are `true` or `false`, by name: what
    /// a `#if` on one of them is decided by.
    fn known_flags(stmts: &[ast::Stmt]) -> Vec<(crate::intern::Sym, bool)> {
        let flag = |expr: Option<&ast::Expr>| match expr.map(|e| &e.kind) {
            Some(ast::ExprKind::Bool(value)) => Some(*value),
            _ => None,
        };
        let mut flags = Vec::new();

        for stmt in stmts {
            match &stmt.kind {
                StmtKind::ModuleParameters(header) => {
                    for param in &header.params {
                        if let (Some(name), Some(value)) =
                            (&param.name, flag(param.default.as_ref()))
                        {
                            flags.push((name.name, value));
                        }
                    }
                }
                StmtKind::Decl(decl)
                    if decl.kind == ast::DeclKind::Const
                        && decl.ty.is_none()
                        && let [name] = decl.names.as_slice()
                        && let Some(value) = flag(decl.value.get_parsed()) =>
                {
                    flags.push((name.name, value));
                }
                _ => {}
            }
        }

        flags
    }

    impl Shared {
        fn enqueue(&self, paths: Vec<PathBuf>) {
            let mut state = self.state.lock().unwrap();
            let mut added = 0;

            for path in paths {
                if !state.entries.contains_key(&path) {
                    state.entries.insert(path.clone(), Entry::Queued);
                    state.queue.push_back(path);
                    added += 1;
                }
            }

            drop(state);

            for _ in 0..added {
                self.work.notify_one();
            }
        }

        fn work_loop(&self) {
            loop {
                let path = {
                    let mut state = self.state.lock().unwrap();

                    loop {
                        if state.shutdown {
                            return;
                        }

                        if let Some(path) = state.next_queued() {
                            break path;
                        }

                        state = self.work.wait(state).unwrap();
                    }
                };
                let prepared =
                    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| self.parse(&path)))
                        .ok()
                        .flatten();
                let mut state = self.state.lock().unwrap();

                if let Some(entry) = state.entries.get_mut(&path) {
                    *entry = Entry::Done(prepared.map(Box::new));
                }

                drop(state);
                self.done.notify_all();
            }
        }

        fn parse(&self, path: &Path) -> Option<Prepared> {
            let platform = self.library_platform(path);
            let library_stamp = self
                .cache
                .as_ref()
                .filter(|_| platform.is_some())
                .and_then(|cache| cache.library_stamp(path));
            let bytes = std::fs::read(path).ok()?;
            let text: Arc<str> = String::from_utf8(bytes)
                .unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned())
                .into();
            let (file, lexed) = match platform {
                Some(target) => {
                    if let Some(outlines) = &self.outlines {
                        let (outline, names) = Outline::of(text.as_bytes(), target);

                        outlines.lock().unwrap().insert(
                            path.to_path_buf(),
                            PreparedOutline {
                                outline,
                                names,
                                library_stamp,
                            },
                        );
                    }

                    let parsed = crate::parser::parse_file_for_target(
                        relocate::PLACEHOLDER_FILE,
                        &text,
                        target,
                    );

                    (parsed.ok()?, None)
                }
                // The files outside the standard library are the ones lints cover.
                None if self.keep_lexed => {
                    let (file, lexed) = Lexed::parse(relocate::PLACEHOLDER_FILE, &text)?;

                    (file.ok()?, Some(lexed))
                }
                None => {
                    let parsed = crate::parser::parse_file(relocate::PLACEHOLDER_FILE, &text);

                    (parsed.ok()?, None)
                }
            };

            self.discover(&file, path);

            Some(Prepared {
                text,
                tree: PreparedTree {
                    file,
                    lexed,
                },
                library_stamp,
            })
        }

        /// The platform to read `path` for when it is of the library, as
        /// `Compiler::library_platform` decides.
        fn library_platform(&self, path: &Path) -> Option<crate::parser::PlatformTarget> {
            if !self.library.iter().any(|root| path.starts_with(root)) {
                return None;
            }

            Some(crate::parser::PlatformTarget {
                os: crate::target::os_member(self.os),
                cpu: crate::target::cpu_member(self.cpu),
                architecture: self.architecture,
            })
        }

        fn discover(&self, file: &ast::File, path: &Path) {
            let dir = path.parent().unwrap_or(Path::new(""));
            let mut found = Vec::new();

            self.collect(&file.stmts, &known_flags(&file.stmts), dir, &mut found);

            if !found.is_empty() {
                self.enqueue(found);
            }
        }

        /// The files the top-level statements `stmts` load and import, as sema resolves them.
        /// A `#if` whose condition is known follows only the branch that holds: a test of `OS`,
        /// `CPU` or `ARCHITECTURE`, and a module parameter or constant of the file that is
        /// `true` or `false` (`flags`; an importer may pass another value, which costs the
        /// file a serial parse). Any other condition follows both.
        fn collect(
            &self,
            stmts: &[ast::Stmt],
            flags: &[(crate::intern::Sym, bool)],
            dir: &Path,
            out: &mut Vec<PathBuf>,
        ) {
            for stmt in stmts {
                match &stmt.kind {
                    StmtKind::Load {
                        path, ..
                    } => out.push(NativeFs.canonical(&dir.join(&**path))),
                    StmtKind::Import(import) => {
                        let entry = match &import.source {
                            ast::ImportSource::Module(name)
                                if BootstrapModule::named(name)
                                    == Some(BootstrapModule::Preload)
                                    && self.preload.is_some() =>
                            {
                                self.preload.clone()
                            }
                            ast::ImportSource::Module(name) => find_module_in(
                                &NativeFs,
                                &self.import_paths,
                                &self.package_imports,
                                name,
                                dir,
                            )
                            .or_else(|| {
                                Libraries {
                                    bindings: &self.bindings,
                                    stdlib: self.stdlib.as_deref(),
                                    target: self.target,
                                }
                                .find(&NativeFs, name, dir)
                            }),
                            ast::ImportSource::File(path) => Some(dir.join(&**path)),
                            ast::ImportSource::Dir(path) => {
                                Some(crate::paths::module_entry(&dir.join(&**path)))
                            }
                            ast::ImportSource::String(_) => None,
                        };

                        if let Some(entry) = entry {
                            out.push(NativeFs.canonical(&entry));
                        }
                    }
                    StmtKind::StaticIf(branch) => match self.target_test(&branch.cond, flags) {
                        Some(true) => self.collect(&branch.then_branch, flags, dir, out),
                        Some(false) => self.collect(&branch.else_branch, flags, dir, out),
                        None => {
                            self.collect(&branch.then_branch, flags, dir, out);
                            self.collect(&branch.else_branch, flags, dir, out);
                        }
                    },
                    _ => {}
                }
            }
        }

        /// Whether `cond` holds for the target, when it only compares `OS` or `CPU` with a
        /// member or names one of `flags` (combined with `&&`, `||`, `!`). A library file's
        /// parser has already folded the tests of the target into `true` and `false`.
        fn target_test(
            &self,
            cond: &ast::Expr,
            flags: &[(crate::intern::Sym, bool)],
        ) -> Option<bool> {
            match &cond.kind {
                ast::ExprKind::Bool(value) => Some(*value),
                ast::ExprKind::Ident(name, _) => flags
                    .iter()
                    .find(|(flag, _)| flag == name)
                    .map(|&(_, value)| value),
                ast::ExprKind::Unary(ast::UnOp::Not, inner) => {
                    self.target_test(inner, flags).map(|b| !b)
                }
                ast::ExprKind::Binary(ast::BinOp::Or, lhs, rhs) => {
                    match (self.target_test(lhs, flags), self.target_test(rhs, flags)) {
                        (Some(true), _) | (_, Some(true)) => Some(true),
                        (Some(false), Some(false)) => Some(false),
                        _ => None,
                    }
                }
                ast::ExprKind::Binary(ast::BinOp::And, lhs, rhs) => {
                    match (self.target_test(lhs, flags), self.target_test(rhs, flags)) {
                        (Some(false), _) | (_, Some(false)) => Some(false),
                        (Some(true), Some(true)) => Some(true),
                        _ => None,
                    }
                }
                ast::ExprKind::Binary(op @ (ast::BinOp::Eq | ast::BinOp::Ne), lhs, rhs) => {
                    let (ast::ExprKind::Ident(name, _), ast::ExprKind::InferredMember(member)) =
                        (&lhs.kind, &rhs.kind)
                    else {
                        return None;
                    };
                    let (current, known): (&str, &[&str]) = match name.as_str() {
                        "OS" => (
                            match self.os {
                                TargetOs::Windows => "WINDOWS",
                                TargetOs::Linux => "LINUX",
                                TargetOs::MacOS => "MACOS",
                                TargetOs::IOS => "IOS",
                                TargetOs::Wasm => "WASM",
                                TargetOs::Android => "ANDROID",
                                TargetOs::None => "NONE",
                            },
                            &[
                                "WINDOWS", "LINUX", "MACOS", "WASM", "NONE", "ANDROID", "IOS",
                                "PS5",
                            ],
                        ),
                        "CPU" => (
                            match self.cpu {
                                TargetCpu::X64 => "X64",
                                TargetCpu::Arm64 => "ARM64",
                                TargetCpu::X86 => "X86",
                                TargetCpu::S390x => "S390X",
                                TargetCpu::PowerPc64 => "POWERPC64",
                                TargetCpu::Arm => "ARM",
                                TargetCpu::Avr => "AVR",
                                TargetCpu::Wasm => "WASM",
                            },
                            &["X64", "ARM64", "X86", "S390X", "ARM", "AVR", "WASM"],
                        ),
                        "ARCHITECTURE" => (
                            self.architecture,
                            &[
                                "X64",
                                "ARM64",
                                "X86",
                                "ARM",
                                "S390X",
                                "POWERPC64",
                                "WASM32",
                                "WASM64",
                                "AVR",
                            ],
                        ),
                        _ => return None,
                    };
                    let wanted = member.name.as_str();

                    if !known.contains(&wanted) {
                        return None;
                    }

                    Some((current == wanted) == (*op == ast::BinOp::Eq))
                }
                _ => None,
            }
        }
    }
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    use std::path::Path;

    use super::imp::*;
    use crate::source::FileId;

    /// A `#load` under a test of `ARCHITECTURE` is followed only when the target is that
    /// architecture, as it is for `OS` and `CPU`; any other condition follows both branches.
    #[test]
    fn the_crawl_decides_architecture_tests() {
        let loads = "#if OS == .LINUX && ARCHITECTURE == .X86 { #load \"x86.jai\"; }\n\
                     #if OS == .LINUX && ARCHITECTURE == .X64 { #load \"x64.jai\"; }\n\
                     #if ARCHITECTURE != .ARM { #load \"not_arm.jai\"; }\n\
                     #if SOMETHING { #load \"maybe.jai\"; }\n";
        let names: Vec<String> = crawled_for_test(loads)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();

        assert_eq!(names, ["x64.jai", "not_arm.jai", "maybe.jai"]);
    }

    /// A `#if` on a module parameter or a constant of the file, which is `true` or `false`,
    /// follows one branch.
    #[test]
    fn the_crawl_decides_flags_of_the_file() {
        let loads = "#module_parameters(DEBUG := false);\n\
                     FAST :: true;\n\
                     LIMIT :: 4;\n\
                     #if DEBUG { #load \"debug.jai\"; }\n\
                     #if !FAST { #load \"slow.jai\"; } else { #load \"fast.jai\"; }\n\
                     #if DEBUG || FAST { #load \"either.jai\"; }\n\
                     #if LIMIT { #load \"limit.jai\"; }\n\
                     #if SOMETHING { #load \"maybe.jai\"; }\n";
        let names: Vec<String> = crawled_for_test(loads)
            .iter()
            .map(|p| p.file_name().unwrap().to_string_lossy().into_owned())
            .collect();

        assert_eq!(names, ["fast.jai", "either.jai", "limit.jai", "maybe.jai"]);
    }

    /// A tree parsed by a worker and relocated is the tree a serial parse builds: same spans,
    /// file ids and symbols, for the library, the examples and the test sources. `AstId`s differ
    /// (every parse takes fresh ones), so they are left out of the comparison.
    #[test]
    fn relocated_parse_equals_serial_parse() {
        std::thread::Builder::new()
            .stack_size(256 << 20)
            .spawn(relocated_parse_equals_serial_parse_body)
            .unwrap()
            .join()
            .unwrap();
    }

    /// `tree`, a tree's debug text, with every `AstId(n)` written `AstId(_)`.
    fn without_ids(tree: &str) -> String {
        let mut out = String::with_capacity(tree.len());
        let mut rest = tree;

        while let Some(at) = rest.find("AstId(") {
            out.push_str(&rest[..at + "AstId(".len()]);
            rest = rest[at + "AstId(".len()..].trim_start_matches(|c: char| c.is_ascii_digit());
            out.push('_');
        }

        out.push_str(rest);
        out
    }

    fn relocated_parse_equals_serial_parse_body() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();

        for dir in ["stdlib", "examples", "tests"] {
            files.extend(crate::paths::jai_files_under(&root.join(dir), &mut |_| {
                false
            }));
        }

        assert!(files.len() > 50);
        let mut compared = 0;

        for path in files {
            let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
            let Ok(serial) = crate::parser::parse_file(FileId(7), &text) else {
                continue;
            };
            let expected = without_ids(&format!("{serial:?}"));
            let prepared = {
                let path = path.clone();

                std::thread::Builder::new()
                    .stack_size(64 << 20)
                    .spawn(move || prepare_for_test(&path))
                    .unwrap()
                    .join()
                    .unwrap()
            };
            let (_, tree) = prepared.expect("worker parse").into_parts();
            let (relocated, lexed) = tree.finish(FileId(7));
            let lexed = lexed.expect("a program file's lexing is kept");
            let (tokens, comments, _) = crate::lexer::lex_with_trivia(FileId(7), &text);
            let (_, tokens) = crate::parser::parse_tokens(FileId(7), &text, tokens);

            assert_eq!(comments, lexed.comments, "{}", path.display());
            assert_eq!(
                format!("{tokens:?}"),
                format!("{:?}", lexed.tokens),
                "{}",
                path.display()
            );
            assert_eq!(
                expected,
                without_ids(&format!("{relocated:?}")),
                "{}",
                path.display()
            );
            compared += 1;
        }

        assert!(compared > 50);
    }
}
