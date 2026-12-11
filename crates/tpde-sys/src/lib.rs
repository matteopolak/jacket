//! [TPDE](https://tpde.org)'s LLVM back end, built from `vendor/` (see `build.rs`).
//!
//! [`compile`] turns an LLVM module into an ELF object file for x86-64 or `AArch64` Linux, much
//! faster than LLVM's own `-O0` code generator. It handles a subset of LLVM IR; for anything else
//! it returns TPDE's message. [`compile_with_sections`] also adds sections built from where the
//! code landed, such as debug information. `docs/native/tpde-backend.md` describes how jaic uses
//! it.
#![allow(unsafe_code)]

pub mod jai;
mod sections;

use std::ffi::{CStr, c_char, c_void};

// The LLVM that TPDE's objects call into; build.rs builds TPDE against its headers.
use llvm_sys as _;
pub use sections::{DebugReloc, DebugSection, RelocTarget};
use sections::{JtDebugSection, RawSections};

/// Where the code of a debug location starts in its function: the offset from the function's
/// start, and the location's line and column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(C)]
pub struct CodeLine {
    pub offset: u32,
    pub line: u32,
    pub col: u32,
}

/// A function TPDE compiled, for [`compile_with_sections`].
#[derive(Clone, Copy, Debug)]
pub struct CodeFunc<'a> {
    /// Its `LLVMValueRef`.
    pub function: *mut c_void,
    pub size: u32,
    /// In address order.
    pub lines: &'a [CodeLine],
}

#[repr(C)]
struct JaicCodeFunc {
    function: *mut c_void,
    lines: *const CodeLine,
    nlines: usize,
    size: u32,
    pad: u32,
}

type MakeSections = unsafe extern "C" fn(
    context: *mut c_void,
    funcs: *const JaicCodeFunc,
    count: usize,
    sections: *mut *const JtDebugSection,
    nsections: *mut usize,
) -> bool;

unsafe extern "C" {
    fn jaic_tpde_compile(
        module: *mut c_void,
        make: Option<MakeSections>,
        context: *mut c_void,
        object: *mut *mut u8,
        size: *mut usize,
        error: *mut *mut c_char,
    ) -> bool;

    fn jaic_tpde_free(pointer: *mut c_void);
}

/// Compile `module` for the target triple it names, returning the object file's bytes.
///
/// TPDE rewrites parts of the module while compiling it (constant expressions inside functions
/// become instructions), so the module should not be used for anything else afterwards.
///
/// # Errors
/// TPDE's messages: a triple it has no writer for (anything but ELF on x86-64 and `AArch64`), or
/// the function and instruction it could not compile.
///
/// # Safety
/// `module` is an `LLVMModuleRef` of the LLVM this crate was built against, not used by another
/// thread during the call.
///
/// # Examples
/// ```no_run
/// # let module: *mut std::ffi::c_void = std::ptr::null_mut();
/// // `module` comes from `inkwell::module::Module::as_mut_ptr`.
/// let object = unsafe { tpde_sys::compile(module) }?;
/// std::fs::write("out.o", object).unwrap();
/// # Ok::<(), String>(())
/// ```
pub unsafe fn compile(module: *mut c_void) -> Result<Vec<u8>, String> {
    // SAFETY: the caller's contract.
    unsafe { run(module, None, std::ptr::null_mut()) }
}

/// Builds the sections to add from the compiled functions, or says why it could not.
pub type SectionBuilder<'a> = dyn FnMut(&[CodeFunc]) -> Result<Vec<DebugSection>, String> + 'a;

/// What [`compile_with_sections`] keeps while TPDE calls back: the builder, and the sections it
/// made (alive until the object is written) or its message.
struct Sections<'f> {
    make: &'f mut SectionBuilder<'f>,
    made: Vec<DebugSection>,
    raw: Option<RawSections>,
    error: Option<String>,
}

/// TPDE's call back into [`compile_with_sections`].
///
/// # Safety
/// `context` is the [`Sections`] of the running compile; `funcs` holds `count` functions whose
/// `lines` arrays are live; the out-pointers are valid.
unsafe extern "C" fn make_sections(
    context: *mut c_void,
    funcs: *const JaicCodeFunc,
    count: usize,
    sections: *mut *const JtDebugSection,
    nsections: *mut usize,
) -> bool {
    // SAFETY: the caller's contract.
    let state = unsafe { &mut *context.cast::<Sections>() };
    let raw = if count == 0 {
        &[][..]
    } else {
        // SAFETY: as above.
        unsafe { std::slice::from_raw_parts(funcs, count) }
    };
    let funcs: Vec<CodeFunc> = raw
        .iter()
        .map(|f| CodeFunc {
            function: f.function,
            size: f.size,
            lines: if f.nlines == 0 {
                &[]
            } else {
                // SAFETY: as above.
                unsafe { std::slice::from_raw_parts(f.lines, f.nlines) }
            },
        })
        .collect();
    let made = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| (state.make)(&funcs)))
        .unwrap_or_else(|_| Err("building the added sections panicked".into()));

    match made {
        Ok(made) => {
            state.made = made;
            let raw = state.raw.insert(RawSections::new(&state.made));

            // SAFETY: valid out-pointers; the sections live in `state` until the compile returns.
            unsafe {
                *sections = raw.as_ptr();
                *nsections = raw.len();
            }
            true
        }
        Err(e) => {
            state.error = Some(e);
            false
        }
    }
}

/// Compile `module` like [`compile`], and add to the object the sections `make` builds from the
/// compiled functions; a [`RelocTarget::Symbol`] numbers the functions as given to `make`.
///
/// # Errors
/// As [`compile`], `make`'s message, or a relocation out of its section or naming nothing.
///
/// # Safety
/// As [`compile`].
pub unsafe fn compile_with_sections(
    module: *mut c_void,
    make: &mut SectionBuilder<'_>,
) -> Result<Vec<u8>, String> {
    let mut state = Sections {
        make,
        made: Vec::new(),
        raw: None,
        error: None,
    };
    // SAFETY: the caller's contract; `state` outlives the call.
    let result = unsafe { run(module, Some(make_sections), (&raw mut state).cast()) };

    match state.error {
        Some(e) => Err(e),
        None => result,
    }
}

/// # Safety
/// As [`compile`]; `context` is what `make` expects, or anything when `make` is `None`.
unsafe fn run(
    module: *mut c_void,
    make: Option<MakeSections>,
    context: *mut c_void,
) -> Result<Vec<u8>, String> {
    let mut object = std::ptr::null_mut();
    let mut size = 0;
    let mut error = std::ptr::null_mut();
    // SAFETY: the caller passes a live module; the out-pointers are valid locals.
    let ok = unsafe {
        jaic_tpde_compile(
            module,
            make,
            context,
            &raw mut object,
            &raw mut size,
            &raw mut error,
        )
    };

    if ok {
        // SAFETY: on success `object` holds `size` bytes allocated by the shim.
        let bytes = unsafe { std::slice::from_raw_parts(object, size) }.to_vec();

        // SAFETY: allocated by the shim's `malloc`, released once.
        unsafe { jaic_tpde_free(object.cast()) };

        return Ok(bytes);
    }

    if error.is_null() {
        return Err("TPDE could not compile the module".into());
    }

    // SAFETY: on failure `error` is a NUL-terminated string allocated by the shim.
    let message = unsafe { CStr::from_ptr(error) }
        .to_string_lossy()
        .into_owned();

    // SAFETY: allocated by the shim's `malloc`, released once.
    unsafe { jaic_tpde_free(error.cast()) };
    Err(message)
}
