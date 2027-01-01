//! Compiling a program held in memory and exporting what a metaprogram is told about it, and
//! running it in the sandbox.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use jai_wasm::play::{PlayOptions, run_with};
use jaic::build::{BuildEnv, Workspaces};
use jaic::interp::{SandboxHost, SharedHost};
use jaic::records::{RecordTag, Records};
use jaic::sema::{Compiler, FileSystem, NativeFs, Options, SharedFs};
use jaic::shared::Shared;

use super::tree::{child, refs, text};

/// Where the program's files appear to be.
const ROOT: &str = "/introspect";

/// A program: file names below its root, and their text. `main.jai` is the entry.
pub type Files = BTreeMap<String, String>;

/// The program's own files in memory, and everything else (the stdlib) from disk.
struct Overlay {
    files: BTreeMap<PathBuf, Vec<u8>>,
}

impl Overlay {
    fn new(files: &Files) -> Self {
        Overlay {
            files: files
                .iter()
                .map(|(name, text)| (Path::new(ROOT).join(name), text.clone().into_bytes()))
                .collect(),
        }
    }

    fn ours(path: &Path) -> bool {
        path.starts_with(ROOT)
    }
}

impl FileSystem for Overlay {
    fn read(&self, path: &Path) -> Option<Vec<u8>> {
        if Self::ours(path) {
            self.files.get(path).cloned()
        } else {
            NativeFs.read(path)
        }
    }

    fn is_file(&self, path: &Path) -> bool {
        if Self::ours(path) {
            self.files.contains_key(path)
        } else {
            NativeFs.is_file(path)
        }
    }

    fn is_dir(&self, path: &Path) -> bool {
        if Self::ours(path) {
            self.files.keys().any(|f| f != path && f.starts_with(path))
        } else {
            NativeFs.is_dir(path)
        }
    }

    fn list_dir(&self, path: &Path) -> Vec<(String, bool)> {
        if !Self::ours(path) {
            return NativeFs.list_dir(path);
        }

        let mut names = BTreeMap::new();

        for file in self.files.keys() {
            if let Ok(rest) = file.strip_prefix(path) {
                let mut parts = rest.components();

                if let Some(first) = parts.next() {
                    let name = first.as_os_str().to_string_lossy().into_owned();

                    *names.entry(name).or_insert(false) |= parts.next().is_some();
                }
            }
        }

        names.into_iter().collect()
    }

    fn canonical(&self, path: &Path) -> PathBuf {
        if Self::ours(path) {
            path.components()
                .filter(|c| !matches!(c, std::path::Component::CurDir))
                .collect()
        } else {
            NativeFs.canonical(path)
        }
    }
}

fn stdlib() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../stdlib")
}

fn options(fs: &dyn FileSystem) -> Options {
    let mut options = Options::host();

    options.keep_expression_types = true;
    options.import_paths = vec![Path::new(ROOT).join("modules"), stdlib()];
    options.set_stdlib(fs, &stdlib());
    options
}

/// The records of a compiled program and its `Message_Typechecked`s.
pub struct Export {
    pub records: Records,
    pub messages: Vec<i64>,
}

impl Export {
    /// The file a node record was read from, relative to the program's root; `None` for the
    /// library's nodes and nodes without a place.
    pub fn file_of(&self, node: i64) -> Option<&str> {
        let load = child(&self.records, node, "enclosing_load");
        let path = text(&self.records, load, "fully_pathed_filename");

        path.strip_prefix(ROOT)?.strip_prefix('/')
    }

    /// The top-level items of `list` (`declarations`, `procedure_bodies`, ...) that are in the
    /// program's own files.
    pub fn own(&self, list: &str) -> Vec<i64> {
        self.messages
            .iter()
            .flat_map(|&m| refs(&self.records, m, list))
            .map(|item| child(&self.records, item, "expression"))
            .filter(|&node| self.file_of(node).is_some())
            .collect()
    }

    /// Every record with `tag` in the program's own files.
    pub fn all_own(&self, tag: RecordTag) -> Vec<i64> {
        self.records
            .iter()
            .filter(|(id, record)| record.tag == tag && self.file_of(*id).is_some())
            .map(|(id, _)| id)
            .collect()
    }
}

/// Compile `files` and collect its typed messages.
pub fn export(files: &Files) -> Result<Export, String> {
    crate::on_compiler_stack(|| export_here(files)).map(|(records, messages)| Export {
        records: records.0,
        messages,
    })
}

/// `Records` made on the compiler's thread, read after it is done with them.
struct Made(Records);

// SAFETY: the compiler that made the records is dropped on its own thread before they are
// returned, and only one thread reads them afterwards.
unsafe impl Send for Made {
}

fn export_here(files: &Files) -> Result<(Made, Vec<i64>), String> {
    let fs: SharedFs = Arc::new(Overlay::new(files));
    let host = Shared::new(SandboxHost::default());
    let mut compiler = Compiler::new(options(&*fs), fs.clone());

    compiler
        .ct
        .interp
        .set_host(Box::new(SharedHost(host.clone())));
    compiler.ct.interp.step_budget = Some(50 * crate::STEP_BUDGET);

    let workspaces = Workspaces::new(BuildEnv {
        unwritten_output_hint: None,
        fs: fs.clone(),
        options: options(&*fs),
        backend: None,
        command_line: Vec::new(),
        make_host: Box::new(move |_, _| Box::new(SharedHost(host.clone()))),
        report: Box::new(|_, _| {}),
        observer: None,
    });

    compiler.attach_workspaces(&workspaces);

    if let Err(diag) = compiler.compile_program(&Path::new(ROOT).join("main.jai")) {
        return Err(compiler.render(&diag));
    }

    let mut records = Records::default();
    let mut messages = Vec::new();

    for _ in 0..32 {
        let Some(message) = compiler.export_typechecked(&mut records) else {
            break;
        };

        messages.push(message);
    }

    Ok((Made(records), messages))
}

/// How a run ended.
pub struct Ran {
    pub stdout: String,
    pub errors: String,
}

impl Ran {
    pub fn ok(&self) -> bool {
        self.errors.is_empty()
    }
}

/// Compile and run `files` in the playground's sandbox.
pub fn run(files: &Files) -> Ran {
    let files = files
        .iter()
        .map(|(name, text)| (name.clone(), text.clone().into_bytes()))
        .collect();
    let options = PlayOptions {
        budget: Some(50 * crate::STEP_BUDGET),
        compile_only: false,
        diagnostics: jaic::render::Style::PLAIN,
    };
    let result = crate::on_compiler_stack(|| run_with(&files, "main.jai", options));
    let mut errors = result
        .diagnostics
        .iter()
        .filter(|d| d.severity == "error")
        .map(|d| format!("{}:{}:{}: {}", d.file, d.line, d.column, d.message))
        .collect::<Vec<_>>()
        .join("\n");

    if errors.is_empty() && result.exit_code != Some(0) {
        errors = format!("exit code {:?}: {}", result.exit_code, result.stderr);
    }

    Ran {
        stdout: result.stdout,
        errors,
    }
}
