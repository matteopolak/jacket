//! The code generation backend as a library opened on first use.
//!
//! A release `jaic` does not link LLVM. Code generation (`jaic-llvm`) lives in `libjaic_backend`
//! beside the executable, and [`load`] opens it when a build first needs native code, so `-check`,
//! `-interp`, the language server and the linter never pay for loading LLVM.
//!
//! The two sides share an `ir::Program` by pointer, with no serialization. That is only sound when
//! both were built from the same sources by the same compiler, so the library exports a stamp
//! ([`stamp`]: crate version, `rustc` release, a hash of the IR and option sources, the sizes of
//! the shared types) and [`load`] refuses a library whose stamp differs.
//!
//! Each side frees only what its own allocator made: the release `jaic` allocates with mimalloc and
//! the library does not. The library reports object paths and errors through the driver's closure,
//! which copies them, and it changes the program only through [`FeatureCopies`], the driver's code.
#![allow(unsafe_code)]

use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::sync::OnceLock;

use jaic::ir::Program;

use crate::options::Options;

/// What the library exports. The stamp is read first; only a matching library is asked to emit.
pub const STAMP_SYMBOL: &str = "jaic_backend_stamp";

/// The exported function that writes the objects: it takes a pointer to an [`EmitRequest`] and
/// returns whether it wrote them.
pub const EMIT_SYMBOL: &str = "jaic_backend_emit";

/// The version of the LLVM the library links, read like the stamp.
pub const VERSION_SYMBOL: &str = "jaic_backend_version";

/// `unsafe extern "C" fn(len: *mut usize) -> *const u8`: the stamp's bytes.
type StampFn = unsafe extern "C" fn(*mut usize) -> *const u8;

/// `unsafe extern "C" fn(request: *mut EmitRequest) -> bool`: whether it wrote the objects.
type EmitFn = unsafe extern "C" fn(*mut c_void) -> bool;

/// `jaic::ir::add_feature_copies`, passed as a function so that the side that owns the program runs
/// its own copy of it and so allocates what it adds. Only the library knows the predicate.
pub type FeatureCopies = fn(&mut Program, &dyn Fn(&str) -> bool);

/// An emitter of `jaic-llvm` that writes one object, as [`serve`] calls it.
pub type EmitOne = fn(&mut Program, &Options, &Path, FeatureCopies) -> Result<(), String>;

/// An emitter of `jaic-llvm` that writes a build's objects, as [`serve`] calls it.
pub type EmitMany =
    fn(&mut Program, &Options, &Path, FeatureCopies) -> Result<Vec<PathBuf>, String>;

/// What the driver and the library must agree on, as one string.
pub fn stamp() -> &'static str {
    static STAMP: OnceLock<String> = OnceLock::new();
    STAMP.get_or_init(|| {
        format!(
            "{}/{}-{}-{}",
            env!("BACKEND_STAMP_AT_BUILD"),
            size_of::<Program>(),
            size_of::<Options>(),
            size_of::<EmitRequest<'_>>(),
        )
    })
}

/// One request for object files.
pub struct EmitRequest<'a> {
    /// The program to translate.
    pub program: &'a mut Program,
    /// The driver's pass over `program`.
    pub feature_copies: FeatureCopies,
    /// How to generate code.
    pub options: &'a Options,
    /// Where the object goes; with `single` unset, the first of the objects goes here and the
    /// others get paths derived from it.
    pub path: &'a Path,
    /// One object (`emit_object`) or as many as the program splits into (`emit_objects`).
    pub single: bool,
    /// The driver's thread pool size, for the library's own copy of the pool.
    pub threads: usize,
    /// Called with each object written, or once with the failure.
    pub reply: &'a mut dyn FnMut(Reply<'_>),
    /// Where the library leaves the time its stages took (`stages::take`).
    pub stages: &'a mut crate::stages::Totals,
}

/// What the library tells the driver.
pub enum Reply<'a> {
    /// An object file was written here.
    Object(&'a Path),
    /// Code generation failed, for this reason.
    Failed(&'a str),
}

/// The library's side of [`EmitFn`]: run the request with the two emitters, turning a panic into
/// a failure so it does not unwind through the driver's frames.
///
/// # Safety
/// `request` is the `EmitRequest` the driver passed to the exported entry point.
pub unsafe fn serve(request: *mut c_void, one: EmitOne, many: EmitMany) -> bool {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::Mutex;
    static PANIC: Mutex<String> = Mutex::new(String::new());
    // SAFETY: the caller passes the driver's request, alive for this call.
    let request = unsafe { &mut *request.cast::<EmitRequest<'_>>() };

    std::panic::set_hook(Box::new(|info| {
        if let Ok(mut text) = PANIC.lock() {
            *text = info.to_string();
        }
    }));
    jaic::pool::configure(request.threads);
    let outcome = catch_unwind(AssertUnwindSafe(|| {
        if request.single {
            one(
                request.program,
                request.options,
                request.path,
                request.feature_copies,
            )
            .map(|()| vec![request.path.into()])
        } else {
            many(
                request.program,
                request.options,
                request.path,
                request.feature_copies,
            )
        }
    }));

    *request.stages = crate::stages::take();
    let failure = match outcome {
        Ok(Ok(objects)) => {
            for object in &objects {
                (request.reply)(Reply::Object(object));
            }

            return true;
        }
        Ok(Err(message)) => message,
        Err(_) => {
            let text = PANIC.lock().map_or_default(|t| t.clone());
            format!("the code generation backend panicked: {text}")
        }
    };

    (request.reply)(Reply::Failed(&failure));
    false
}

/// The opened library.
pub struct Backend {
    emit: EmitFn,
    version: String,
    path: PathBuf,
    /// Keeps `emit` loaded.
    _library: libloading::Library,
}

static BACKEND: OnceLock<Result<Backend, String>> = OnceLock::new();

/// Open the library once; every later call returns the same result.
///
/// # Errors
/// When no library is found, it cannot be opened, or its stamp differs from this driver's.
pub fn load() -> Result<&'static Backend, String> {
    BACKEND.get_or_init(open).as_ref().map_err(Clone::clone)
}

/// The file name of the library on this platform.
pub fn library_name() -> &'static str {
    if cfg!(windows) {
        "jaic_backend.dll"
    } else if cfg!(target_os = "macos") {
        "libjaic_backend.dylib"
    } else {
        "libjaic_backend.so"
    }
}

/// `JAIC_BACKEND`, else the library beside the executable.
fn candidates() -> Vec<PathBuf> {
    if let Some(path) = jacket_config::env::BACKEND.non_empty() {
        return vec![PathBuf::from(path)];
    }

    let exe = std::env::current_exe().ok();
    let exe = exe
        .as_deref()
        .and_then(|e| e.canonicalize().ok().or(Some(e.to_path_buf())));

    exe.and_then(|e| e.parent().map(|d| d.join(library_name())))
        .into_iter()
        .collect()
}

fn open() -> Result<Backend, String> {
    let candidates = candidates();
    let Some(path) = candidates.iter().find(|p| p.is_file()) else {
        let looked: Vec<String> = candidates
            .iter()
            .map(|p| format!("`{}`", p.display()))
            .collect();

        return Err(format!(
            "this jaic cannot write native code: the code generation library `{}` was not found (looked at {})\nhelp: reinstall jaic, or set JAIC_BACKEND to the library's path",
            library_name(),
            looked.join(", ")
        ));
    };

    load_from(path)
}

/// Open the library at `path`, refusing one built for another jaic.
///
/// # Errors
/// When the file cannot be opened, is no code generation library, or has a different stamp.
pub fn load_from(path: &Path) -> Result<Backend, String> {
    let library = open_library(path).map_err(|e| {
        format!(
            "could not open the code generation library `{}`: {e}",
            path.display()
        )
    })?;
    let not_ours = |e: libloading::Error| {
        format!(
            "`{}` is not a jaic code generation library: {e}",
            path.display()
        )
    };
    // SAFETY: the symbols have the signatures declared above in every library built from these
    // sources; the stamp is checked before the emit function is used, and `emit` stays valid while
    // `library` is kept in the `Backend`.
    let stamp_fn = *unsafe { library.get::<StampFn>(STAMP_SYMBOL.as_bytes()) }.map_err(not_ours)?;
    // SAFETY: as above.
    let emit = *unsafe { library.get::<EmitFn>(EMIT_SYMBOL.as_bytes()) }.map_err(not_ours)?;
    // SAFETY: as above.
    let version =
        *unsafe { library.get::<StampFn>(VERSION_SYMBOL.as_bytes()) }.map_err(not_ours)?;
    let read = |f: StampFn| {
        let mut len = 0;
        // SAFETY: a stamp function only writes the length through the pointer it is given.
        let bytes = unsafe { f(&raw mut len) };
        // SAFETY: a stamp function returns `len` bytes of static data.
        let bytes = unsafe { std::slice::from_raw_parts(bytes, len) };

        String::from_utf8_lossy(bytes).into_owned()
    };
    let (theirs, version) = (read(stamp_fn), read(version));

    if theirs != stamp() {
        return Err(format!(
            "the code generation library `{}` was built for a different jaic\nhelp: it is `{theirs}`, this jaic is `{}`; install the library that came with this jaic",
            path.display(),
            stamp()
        ));
    }

    Ok(Backend {
        emit,
        version,
        path: path.to_path_buf(),
        _library: library,
    })
}

impl Backend {
    /// The version of the LLVM the library links (`23.1.0`).
    pub fn version(&self) -> &str {
        &self.version
    }

    /// The file the library was opened from.
    pub fn path(&self) -> &Path {
        &self.path
    }

    fn run(
        &self,
        program: &mut Program,
        options: &Options,
        path: &Path,
        single: bool,
    ) -> Result<Vec<PathBuf>, String> {
        let mut objects = Vec::new();
        let mut failure = None;
        let mut reply = |reply: Reply<'_>| match reply {
            Reply::Object(object) => objects.push(object.to_path_buf()),
            Reply::Failed(message) => failure = Some(message.to_owned()),
        };
        let mut stages = crate::stages::Totals::default();
        let mut request = EmitRequest {
            program,
            feature_copies: jaic::ir::add_feature_copies,
            options,
            path,
            single,
            threads: jaic::pool::threads(),
            reply: &mut reply,
            stages: &mut stages,
        };
        // SAFETY: the library passed the stamp check, so it reads the same request layout.
        let ok = unsafe { (self.emit)(std::ptr::from_mut(&mut request).cast()) };

        crate::stages::merge(&stages);

        match (ok, failure) {
            (true, _) => Ok(objects),
            (false, Some(message)) => Err(message),
            (false, None) => Err("the code generation backend failed without a message".into()),
        }
    }

    /// Write `program` as the one object file `path`.
    ///
    /// # Errors
    /// The backend's message when code generation fails.
    pub fn emit_object(
        &self,
        program: &mut Program,
        options: &Options,
        path: &Path,
    ) -> Result<(), String> {
        self.run(program, options, path, true).map(drop)
    }

    /// Write `program` as `path` and, for a program split into units, `path.1.o`, `path.2.o`...
    ///
    /// # Errors
    /// The backend's message when code generation fails.
    pub fn emit_objects(
        &self,
        program: &mut Program,
        options: &Options,
        path: &Path,
    ) -> Result<Vec<PathBuf>, String> {
        self.run(program, options, path, false)
    }
}

/// Open the library at `path` with its symbols bound now, so a missing one fails here.
#[cfg(unix)]
fn open_library(path: &Path) -> Result<libloading::Library, libloading::Error> {
    use libloading::os::unix::{Library, RTLD_NOW};

    // SAFETY: the library's initializers are our own backend's (the stamp check below refuses any
    // other library before it is used), and they only register LLVM's targets.
    unsafe { Library::open(Some(path), RTLD_NOW) }.map(Into::into)
}

/// Open the library at `path`, looking for its own dependencies beside it.
#[cfg(windows)]
fn open_library(path: &Path) -> Result<libloading::Library, libloading::Error> {
    use libloading::os::windows::{LOAD_WITH_ALTERED_SEARCH_PATH, Library};

    // SAFETY: as on Unix: the library's initializers only register LLVM's targets.
    unsafe { Library::load_with_flags(path, LOAD_WITH_ALTERED_SEARCH_PATH) }.map(Into::into)
}
