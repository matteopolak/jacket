//! Which file on disk holds the LLVM this process calls.
use std::path::PathBuf;

use super::Llvm;

/// The file `address`, a function of a loaded image, is in.
#[cfg(unix)]
fn file_of(address: *const std::ffi::c_void) -> Option<PathBuf> {
    use std::os::unix::ffi::OsStrExt;

    #[repr(C)]
    struct DlInfo {
        fname: *const std::ffi::c_char,
        fbase: *mut std::ffi::c_void,
        sname: *const std::ffi::c_char,
        saddr: *mut std::ffi::c_void,
    }

    unsafe extern "C" {
        fn dladdr(address: *const std::ffi::c_void, info: *mut DlInfo) -> i32;
    }

    let mut info = DlInfo {
        fname: std::ptr::null(),
        fbase: std::ptr::null_mut(),
        sname: std::ptr::null(),
        saddr: std::ptr::null_mut(),
    };

    // SAFETY: `dladdr` only reads the tables of loaded images and fills `info`.
    if unsafe { dladdr(address, &raw mut info) } == 0 || info.fname.is_null() {
        return None;
    }

    // SAFETY: a found image's name is a NUL-terminated string of the loader's, copied here.
    let name = unsafe { std::ffi::CStr::from_ptr(info.fname) };

    std::path::Path::new(std::ffi::OsStr::from_bytes(name.to_bytes()))
        .canonicalize()
        .ok()
}

/// Not asked on Windows, which links LLVM statically (`docs/targets/windows.md`).
#[cfg(not(unix))]
fn file_of(_: *const std::ffi::c_void) -> Option<PathBuf> {
    None
}

/// Where the code of LLVM is: in the file that holds this function, whose contents name the build
/// of jaic, or in a shared library, which can be replaced under the same jaic.
pub(crate) fn shared_library() -> Llvm {
    // Windows has no shared LLVM to link, with the `static` feature or without it.
    if cfg!(any(feature = "static", windows)) {
        return Llvm::InThisFile;
    }

    file_of(inkwell::llvm_sys::core::LLVMGetVersion as *const std::ffi::c_void)
        .map_or(Llvm::Unknown, Llvm::File)
}
