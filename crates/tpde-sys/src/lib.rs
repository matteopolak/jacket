//! [TPDE](https://tpde.org)'s LLVM back end, built from `vendor/` (see `build.rs`).
//!
//! [`compile`] turns an LLVM module into an ELF object file for x86-64 or `AArch64` Linux, much
//! faster than LLVM's own `-O0` code generator. It handles a subset of LLVM IR; for anything else
//! it returns TPDE's message. `docs/native/tpde-backend.md` describes how jaic uses it.
#![allow(unsafe_code)]

pub mod jai;

use std::ffi::{CStr, c_char, c_void};

// The LLVM that TPDE's objects call into; build.rs builds TPDE against its headers.
use llvm_sys as _;

unsafe extern "C" {
    fn jaic_tpde_compile(
        module: *mut c_void,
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
    let mut object = std::ptr::null_mut();
    let mut size = 0;
    let mut error = std::ptr::null_mut();
    // SAFETY: the caller passes a live module; the out-pointers are valid locals.
    let ok = unsafe { jaic_tpde_compile(module, &raw mut object, &raw mut size, &raw mut error) };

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
