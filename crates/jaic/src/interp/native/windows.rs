//! Native foreign calls on Windows: DLL loading (x64 and arm64) and the Microsoft x64
//! convention. Windows on arm64 calls through the AAPCS64 path in `native.rs`.
//!
//! x64 arguments occupy positional 8-byte slots: the first four in RCX/RDX/R8/R9 or, for
//! floating-point ones, XMM0-XMM3; the rest on the stack. Calls go through a C-variadic
//! prototype whose variadic doubles the caller places in both the XMM and the integer
//! register of their slot, so the callee finds each of the first four arguments wherever its
//! own signature reads it. Only the first slot is a fixed parameter: two prototypes cover it
//! (integer or float). Aggregates follow `abi::classify_arg(Arch::Win64)`: 1, 2, 4 or 8 bytes
//! in one slot, anything else as a pointer to a copy; non-register results come back through
//! a hidden pointer in the first slot.
use std::ffi::c_void;
use std::sync::Mutex;

#[cfg(target_arch = "x86_64")]
use super::{read_bytes, write_bytes};
#[cfg(target_arch = "x86_64")]
use crate::abi::{self, Arch, Passing};
#[cfg(target_arch = "x86_64")]
use crate::interp::Rets;
#[cfg(target_arch = "x86_64")]
use crate::interp::word_or_zero;
#[cfg(target_arch = "x86_64")]
use crate::ir::{Sig, Ty};
#[cfg(target_arch = "x86_64")]
use crate::layout::DataLayout;
use crate::toolchain::{RuntimeDlls, Toolchain};

#[link(name = "kernel32")]
unsafe extern "system" {
    fn LoadLibraryW(name: *const u16) -> *mut c_void;
    fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
    fn GetLastError() -> u32;
    fn SetLastError(code: u32);
}

std::thread_local! {
    /// The Win32 last-error value the program's foreign calls left on this thread.
    static LAST_ERROR: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// Publish an error from an emulated Win32 call to the native foreign-call path too.
pub(in crate::interp) fn set_last_error(code: u32) {
    LAST_ERROR.set(code);
    // SAFETY: this only writes the calling thread's last-error value.
    unsafe { SetLastError(code) };
}

/// Run one foreign call so that `GetLastError` reads what the previous foreign call left.
///
/// The thread's last-error value belongs to the interpreted program, but the interpreter's own
/// work between two foreign calls (loading the library of the next one, for instance) sets it
/// too. It is put back before the call and kept after it.
pub(super) fn keeping_last_error<R>(call: impl FnOnce() -> R) -> R {
    // SAFETY: this only writes the calling thread's last-error value.
    unsafe { SetLastError(LAST_ERROR.get()) };
    let result = call();

    // SAFETY: this only reads the calling thread's last-error value.
    LAST_ERROR.set(unsafe { GetLastError() });
    result
}

/// Every module opened so far, searched (after the defaults) for symbols that name no
/// library, like `dlsym(RTLD_DEFAULT)`.
static OPENED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// The C runtime DLLs the interpreter calls into (see [`Toolchain::interpreter`]).
fn runtime_dlls() -> RuntimeDlls {
    Toolchain::interpreter()
        .runtime
        .dlls
        .expect("a Windows toolchain names its runtime DLLs")
}

/// The C runtime and Win32 core: where library-less foreign symbols and the stdlib's `libc`
/// names resolve.
fn default_modules() -> [&'static str; 5] {
    let dlls = runtime_dlls();

    [
        dlls.c,
        dlls.stdio,
        "kernel32.dll",
        // Windows 10 1607 / Server 2016 expose thread descriptions only here.
        "kernelbase.dll",
        "ntdll.dll",
    ]
}

fn load_checked(path: &str) -> Result<usize, std::io::Error> {
    let wide: Vec<u16> = path.encode_utf16().chain(Some(0)).collect();
    // SAFETY: `wide` is NUL-terminated.
    let handle = unsafe { LoadLibraryW(wide.as_ptr()) };

    if handle.is_null() {
        // Capture the Win32 error before dropping the UTF16 allocation or doing other work.
        return Err(std::io::Error::last_os_error());
    }

    let handle = handle as usize;

    if let Ok(mut opened) = OPENED.lock()
        && !opened.contains(&handle)
    {
        opened.push(handle);
    }

    Ok(handle)
}

fn load(path: &str) -> Option<usize> {
    load_checked(path).ok()
}

#[derive(Clone)]
pub(super) enum Library {
    Module(usize),
    Imports {
        path: std::path::PathBuf,
        archive: super::windows_imports::Archive,
        modules: Vec<(String, usize)>,
    },
}

/// What [`open`] reports when no DLL or import archive of the library exists.
pub(super) const NO_MATCH: &str = "no matching DLL or import archive found";

/// Resolve real provider metadata using the same SDK LIB directories as linking.
pub(super) fn open(name: &str, system: bool, base_dir: &str) -> Result<Library, String> {
    use super::windows_imports::{Candidate, archive, candidates};
    let lower = name.to_ascii_lowercase();

    if system && let Some(dll) = Toolchain::interpreter().interpreter_dll(&lower) {
        return load_checked(dll)
            .map(Library::Module)
            .map_err(|error| error.to_string());
    }

    let (arch, machine) = match crate::sema::Options::host().cpu {
        crate::target::TargetCpu::Arm64 => (
            crate::toolchain::discover::arch_dir(crate::target::TargetCpu::Arm64),
            0xaa64,
        ),
        cpu => (crate::toolchain::discover::arch_dir(cpu), 0x8664),
    };
    let mut dirs = super::library_dirs();

    for dir in crate::toolchain::discover::library_dirs(arch) {
        if !dirs.contains(&dir) {
            dirs.push(dir);
        }
    }

    if cfg!(target_env = "gnu")
        && let Some(value) = jacket_config::env::LIBRARY_PATH.os()
    {
        for dir in std::env::split_paths(&value) {
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
    }

    let mut failure = String::from(NO_MATCH);

    'candidates: for candidate in
        candidates(name, system, base_dir, &dirs, cfg!(target_env = "gnu"))?
    {
        match candidate {
            Candidate::Dll(path) => match load_checked(&path.to_string_lossy()) {
                Ok(handle) => return Ok(Library::Module(handle)),
                // A DLL that is nowhere (`ERROR_MOD_NOT_FOUND` for a file that does not exist)
                // is a library that is absent, as on other hosts; one that is there and fails
                // to load names why.
                Err(error) if error.raw_os_error() == Some(126) && !path.is_file() => {}
                Err(error) => failure = format!("{}: {error}", path.display()),
            },
            Candidate::Archive(path) => {
                let data = match std::fs::read(&path) {
                    Ok(data) => data,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
                    Err(error) => return Err(format!("{}: {error}", path.display())),
                };
                let archive = archive(&data, machine)
                    .map_err(|error| format!("{}: {error}", path.display()))?;

                if archive.providers.is_empty() {
                    // A static archive sits beside its DLL in a built library directory; the
                    // candidates after it name that DLL.
                    failure = format!(
                        "{} contains no supported DLL import provider (static archives cannot be dynamically loaded)",
                        path.display()
                    );
                    continue;
                }

                // Long COFF descriptors alone carry no per-symbol mapping.
                // Retain the existing single-provider behavior for those;
                // never guess a provider for an unsupported multi-provider map.
                if archive.imports.is_empty() && archive.providers.len() != 1 {
                    return Err(format!(
                        "{} has multiple long-COFF DLL providers without supported per-symbol records: {}",
                        path.display(),
                        archive.providers.join(", ")
                    ));
                }

                let mut modules = Vec::new();

                for provider in &archive.providers {
                    let mut locations = vec![
                        path.parent()
                            .unwrap_or(std::path::Path::new(""))
                            .join(provider),
                    ];

                    locations.extend(dirs.iter().map(|dir| dir.join(provider)));
                    locations.push(provider.into());
                    let mut loaded = None;

                    for location in locations {
                        match load_checked(&location.to_string_lossy()) {
                            Ok(handle) => {
                                loaded = Some(handle);
                                break;
                            }
                            Err(error) => failure = format!("{}: {error}", location.display()),
                        }
                    }

                    // A static archive of a DLL's own dependencies (wgpu_native.lib) names DLLs
                    // that are not shipped beside it; the DLL candidate after it is the library.
                    let Some(handle) = loaded else {
                        failure = format!(
                            "{} selects {provider}, which could not be loaded: {failure}",
                            path.display()
                        );
                        continue 'candidates;
                    };

                    modules.push((provider.clone(), handle));
                }

                // Loading all named providers retains required-library startup
                // side effects. Keep metadata so each later lookup selects its
                // own provider/export without falling through to another DLL.
                if archive.imports.is_empty() {
                    return Ok(Library::Module(modules[0].1));
                }

                return Ok(Library::Imports {
                    path,
                    archive,
                    modules,
                });
            }
        }
    }

    Err(failure)
}

pub(super) fn lookup_library(lib: Option<&Library>, symbol: &str) -> Result<Option<u64>, String> {
    use super::windows_imports::ImportTarget;

    match lib {
        Some(Library::Imports {
            path,
            archive,
            modules,
        }) => {
            let Some(import) = archive
                .select(symbol)
                .map_err(|error| format!("{}: {error}", path.display()))?
            else {
                return Err(format!(
                    "{} has no compatible import record for symbol `{symbol}`",
                    path.display()
                ));
            };
            let module = modules
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(&import.provider))
                .ok_or_else(|| {
                    format!(
                        "{}: selected provider {} is not loaded",
                        path.display(),
                        import.provider
                    )
                })?
                .1;
            let name;
            let pointer = match &import.target {
                ImportTarget::Name(export) => {
                    name = export.bytes().chain(Some(0)).collect::<Vec<u8>>();
                    name.as_ptr()
                }
                // GetProcAddress documents ordinal lookup via a low-word value
                // with the high word zero, not a pointer to a decimal string.
                ImportTarget::Ordinal(ordinal) => usize::from(*ordinal) as *const u8,
            };
            // SAFETY: module is loaded; pointer is a terminated validated export
            // name or the documented integer-ordinal encoding.
            let address = unsafe { GetProcAddress(module as *mut c_void, pointer) };

            if address.is_null() {
                return Err(format!(
                    "{} selects {} export {:?} for `{symbol}`, which could not be resolved: {}",
                    path.display(),
                    import.provider,
                    import.target,
                    std::io::Error::last_os_error()
                ));
            }

            Ok(Some(address as u64))
        }
        Some(Library::Module(handle)) => Ok(lookup(Some(*handle), symbol)),
        None => Ok(lookup(None, symbol)),
    }
}

/// Resolve `symbol` in `lib`, then in the default modules and everything opened so far.
pub(super) fn lookup(lib: Option<usize>, symbol: &str) -> Option<u64> {
    let name: Vec<u8> = symbol.bytes().chain(Some(0)).collect();
    let find = |module: usize| {
        // SAFETY: `module` is a loaded module handle and `name` is NUL-terminated.
        let p = unsafe { GetProcAddress(module as *mut c_void, name.as_ptr()) };
        (!p.is_null()).then_some(p as u64)
    };

    if let Some(found) = lib.and_then(find) {
        return Some(found);
    }

    let defaults: Vec<usize> = default_modules().iter().filter_map(|m| load(m)).collect();
    let opened = OPENED.lock().map(|o| o.clone()).unwrap_or_default();

    if let Some(found) = defaults.iter().copied().chain(opened).find_map(find) {
        return Some(found);
    }

    if let Some(found) = stdio::inline_only(symbol) {
        return Some(found);
    }

    // The runtime may export a function under another name (`Toolchain::renames`).
    lookup(lib, Toolchain::interpreter().rename(symbol)?)
}

/// The UCRT's printf family. Its DLLs export only the `__stdio_common_*` workers; `snprintf`,
/// `vsnprintf` and the rest are inline functions of `<stdio.h>` that call them with an options
/// word and the argument list. A program that names them through `#foreign` finds them in no
/// DLL (msvcrt.dll exports the older ones, but not `snprintf`), so these stand in, doing what
/// the header inlines do.
///
/// A variadic call puts its arguments in positional 8-byte slots on both CPUs (Win64: the
/// first four in registers, floats duplicated in the integer ones; arm64: x0-x7, then the
/// stack), and `va_list` is a pointer to such slots. So each stand-in takes the slots as plain
/// integer parameters, copies the variadic ones into an array, and passes its address as the
/// `va_list`.
mod stdio {
    use std::ffi::c_void;

    /// Argument slots a stand-in reads: as many as the interpreter's call passes on either CPU.
    const SLOTS: usize = 24;

    /// `_CRT_INTERNAL_PRINTF_STANDARD_SNPRINTF_BEHAVIOR`: C99 truncation and result for the
    /// counted forms. The header's default options word is otherwise zero.
    const STANDARD_SNPRINTF: u64 = 1 << 1;

    /// `_CRT_INTERNAL_PRINTF_LEGACY_VSPRINTF_NULL_TERMINATION`, which the uncounted forms set.
    const LEGACY_NULL_TERMINATION: u64 = 1;

    type VSprintf =
        unsafe extern "C" fn(u64, *mut u8, usize, *const u8, *mut c_void, *const u64) -> i32;

    type VFprintf =
        unsafe extern "C" fn(u64, *mut c_void, *const u8, *mut c_void, *const u64) -> i32;

    type IobFunc = unsafe extern "C" fn(u32) -> *mut c_void;

    /// A function of the universal runtime DLL by name.
    fn runtime_export(name: &str) -> Option<u64> {
        let module = super::load(super::runtime_dlls().stdio)?;
        let name: Vec<u8> = name.bytes().chain(Some(0)).collect();
        // SAFETY: `module` is a loaded module handle and `name` is NUL-terminated.
        let p = unsafe { super::GetProcAddress(module as *mut c_void, name.as_ptr()) };

        (!p.is_null()).then_some(p as u64)
    }

    fn vsprintf_fn() -> VSprintf {
        let addr = runtime_export("__stdio_common_vsprintf")
            .expect("the runtime exports __stdio_common_vsprintf");
        // SAFETY: the UCRT's documented signature of this export.
        unsafe { std::mem::transmute::<usize, VSprintf>(addr as usize) }
    }

    fn vfprintf_fn() -> VFprintf {
        let addr = runtime_export("__stdio_common_vfprintf")
            .expect("the runtime exports __stdio_common_vfprintf");
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, VFprintf>(addr as usize) }
    }

    /// The UCRT's `stdout`.
    fn stdout() -> *mut c_void {
        let addr = runtime_export("__acrt_iob_func").expect("the runtime exports __acrt_iob_func");
        // SAFETY: as above; 1 is standard output.
        unsafe { std::mem::transmute::<usize, IobFunc>(addr as usize)(1) }
    }

    /// Counted formatting: negative results (an encoding error) become -1, as in the header.
    fn counted(buffer: u64, count: u64, format: u64, list: *const u64) -> i32 {
        // SAFETY: the caller passed a buffer of `count` bytes, a format and matching arguments.
        let n = unsafe {
            vsprintf_fn()(
                STANDARD_SNPRINTF,
                buffer as *mut u8,
                count as usize,
                format as *const u8,
                std::ptr::null_mut(),
                list,
            )
        };
        n.max(-1)
    }

    /// Unbounded formatting into a buffer (`sprintf`): the count is "no limit".
    fn unbounded(buffer: u64, format: u64, list: *const u64) -> i32 {
        // SAFETY: as in `counted`; the caller's buffer is large enough by contract.
        let n = unsafe {
            vsprintf_fn()(
                LEGACY_NULL_TERMINATION,
                buffer as *mut u8,
                usize::MAX,
                format as *const u8,
                std::ptr::null_mut(),
                list,
            )
        };
        n.max(-1)
    }

    fn to_stream(stream: *mut c_void, format: u64, list: *const u64) -> i32 {
        // SAFETY: a UCRT stream, a format and matching arguments.
        unsafe { vfprintf_fn()(0, stream, format as *const u8, std::ptr::null_mut(), list) }
    }

    fn snprintf(s: &[u64; SLOTS]) -> i32 {
        counted(s[0], s[1], s[2], s[3..].as_ptr())
    }

    fn vsnprintf(s: &[u64; SLOTS]) -> i32 {
        counted(s[0], s[1], s[2], s[3] as *const u64)
    }

    fn sprintf(s: &[u64; SLOTS]) -> i32 {
        unbounded(s[0], s[1], s[2..].as_ptr())
    }

    fn vsprintf(s: &[u64; SLOTS]) -> i32 {
        unbounded(s[0], s[1], s[2] as *const u64)
    }

    fn printf(s: &[u64; SLOTS]) -> i32 {
        to_stream(stdout(), s[0], s[1..].as_ptr())
    }

    fn vprintf(s: &[u64; SLOTS]) -> i32 {
        to_stream(stdout(), s[0], s[1] as *const u64)
    }

    fn fprintf(s: &[u64; SLOTS]) -> i32 {
        to_stream(s[0] as *mut c_void, s[1], s[2..].as_ptr())
    }

    fn vfprintf(s: &[u64; SLOTS]) -> i32 {
        to_stream(s[0] as *mut c_void, s[1], s[2] as *const u64)
    }

    /// A C entry point taking `SLOTS` integer slots that hands them to `$body` as an array.
    macro_rules! entry {
        ($name:ident => $body:ident) => {
            unsafe extern "C" fn $name(
                s0: u64,
                s1: u64,
                s2: u64,
                s3: u64,
                s4: u64,
                s5: u64,
                s6: u64,
                s7: u64,
                s8: u64,
                s9: u64,
                s10: u64,
                s11: u64,
                s12: u64,
                s13: u64,
                s14: u64,
                s15: u64,
                s16: u64,
                s17: u64,
                s18: u64,
                s19: u64,
                s20: u64,
                s21: u64,
                s22: u64,
                s23: u64,
            ) -> i32 {
                $body(&[
                    s0, s1, s2, s3, s4, s5, s6, s7, s8, s9, s10, s11, s12, s13, s14, s15, s16, s17,
                    s18, s19, s20, s21, s22, s23,
                ])
            }
        };
    }

    entry!(snprintf_entry => snprintf);
    entry!(vsnprintf_entry => vsnprintf);
    entry!(sprintf_entry => sprintf);
    entry!(vsprintf_entry => vsprintf);
    entry!(printf_entry => printf);
    entry!(vprintf_entry => vprintf);
    entry!(fprintf_entry => fprintf);
    entry!(vfprintf_entry => vfprintf);

    /// The stand-in for `symbol`, when it is one of the inline-only printf functions.
    pub(super) fn inline_only(symbol: &str) -> Option<u64> {
        type Entry = unsafe extern "C" fn(
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
            u64,
        ) -> i32;

        let entry: Entry = match symbol {
            "snprintf" => snprintf_entry,
            "vsnprintf" => vsnprintf_entry,
            "sprintf" => sprintf_entry,
            "vsprintf" => vsprintf_entry,
            "printf" => printf_entry,
            "vprintf" => vprintf_entry,
            "fprintf" => fprintf_entry,
            "vfprintf" => vfprintf_entry,
            _ => return None,
        };

        // The UCRT must be there for the stand-in to call.
        runtime_export("__stdio_common_vsprintf")?;
        Some(entry as usize as u64)
    }
}

/// Positional argument slots the prototype passes: four register slots and 20 stack slots.
#[cfg(target_arch = "x86_64")]
const SLOTS: usize = 24;

/// Call `addr` with `slots`, reading the result as `R` (`u64` from RAX, `f64` from XMM0).
///
/// SAFETY: `addr` is a C function whose parameters fit `slots` positionally.
#[cfg(target_arch = "x86_64")]
unsafe fn call_slots<R>(addr: u64, slots: &[u64; SLOTS], first_float: bool) -> R {
    let f = |i: usize| f64::from_bits(slots[i]);
    let [
        _,
        _,
        _,
        _,
        s4,
        s5,
        s6,
        s7,
        s8,
        s9,
        s10,
        s11,
        s12,
        s13,
        s14,
        s15,
        s16,
        s17,
        s18,
        s19,
        s20,
        s21,
        s22,
        s23,
    ] = *slots;

    if first_float {
        type Proto<R> = unsafe extern "C" fn(f64, ...) -> R;
        // SAFETY: `addr` is a function with this variadic prototype; the callee's declared C
        // signature matches the slots.
        let p: Proto<R> = unsafe { std::mem::transmute::<usize, Proto<R>>(addr as usize) };

        // SAFETY: the callee's declared C signature matches these slots.
        unsafe {
            p(
                f(0),
                f(1),
                f(2),
                f(3),
                s4,
                s5,
                s6,
                s7,
                s8,
                s9,
                s10,
                s11,
                s12,
                s13,
                s14,
                s15,
                s16,
                s17,
                s18,
                s19,
                s20,
                s21,
                s22,
                s23,
            )
        }
    } else {
        type Proto<R> = unsafe extern "C" fn(u64, ...) -> R;
        // SAFETY: `addr` is a function with this variadic prototype; the callee's declared C
        // signature matches the slots.
        let p: Proto<R> = unsafe { std::mem::transmute::<usize, Proto<R>>(addr as usize) };

        // SAFETY: the callee's declared C signature matches these slots.
        unsafe {
            p(
                slots[0],
                f(1),
                f(2),
                f(3),
                s4,
                s5,
                s6,
                s7,
                s8,
                s9,
                s10,
                s11,
                s12,
                s13,
                s14,
                s15,
                s16,
                s17,
                s18,
                s19,
                s20,
                s21,
                s22,
                s23,
            )
        }
    }
}

/// `super::call_with` for the Microsoft x64 convention.
#[cfg(target_arch = "x86_64")]
pub(super) fn call(addr: u64, args: &[u64], sig: &Sig) -> Result<Rets, String> {
    let cabi = sig.c_abi.as_deref();
    let ret_layout = cabi.and_then(|c| c.ret.as_ref());
    let forced_sret = cabi.is_some_and(|c| c.ret_indirect);
    let ret_pieces = ret_layout
        .filter(|_| !forced_sret)
        .and_then(|l| abi::classify_ret(Arch::Win64, l, &DataLayout::host()));
    let out_index = ret_layout.map(|_| sig.out_index());
    let out_ptr = out_index.map_or(0, |i| word_or_zero(args, i));
    let mut slots: Vec<u64> = Vec::new();
    let mut first_float = false;
    // The hidden result pointer is the first argument, or the second for a C++ member
    // function (after its object).
    let after_this = cabi.is_some_and(|c| c.ret_after_this);

    if ret_layout.is_some() && ret_pieces.is_none() && !after_this {
        slots.push(out_ptr);
    }

    // Copies of aggregates passed by reference; alive until the call returns.
    let mut copies: Vec<Vec<u64>> = Vec::new();

    for (i, &a) in args.iter().enumerate() {
        if Some(i) == out_index {
            continue;
        }

        let layout = cabi.and_then(|c| c.params.get(i)).and_then(Option::as_ref);
        let Some(layout) = layout else {
            let ty = sig.params.get(i).copied().unwrap_or(Ty::I64);

            if slots.is_empty() && ty.is_float() {
                first_float = true;
            }

            slots.push(a);

            continue;
        };

        match abi::classify_arg(Arch::Win64, layout, &DataLayout::host()) {
            Passing::Registers(pieces) if pieces.is_empty() => {}
            // SAFETY: `a` points at the aggregate, `layout.size` (<= 8) bytes long.
            Passing::Registers(_) => slots.push(unsafe { read_bytes(a, layout.size) }),
            Passing::Indirect | Passing::ByVal => {
                let mut copy = vec![0u64; layout.size.div_ceil(8) as usize];

                // SAFETY: `a` points at the aggregate; the copy is at least as long.
                unsafe {
                    std::ptr::copy_nonoverlapping(
                        a as *const u8,
                        copy.as_mut_ptr().cast::<u8>(),
                        layout.size as usize,
                    );
                };
                slots.push(copy.as_ptr() as u64);
                copies.push(copy);
            }
        }
    }

    if after_this && ret_layout.is_some() {
        slots.insert(slots.len().min(1), out_ptr);
    }

    if slots.len() > SLOTS {
        return Err(format!(
            "foreign call has too many arguments: the interpreter passes at most {SLOTS}"
        ));
    }

    let mut padded = [0u64; SLOTS];

    padded[..slots.len()].copy_from_slice(&slots);
    let result = match (ret_layout, ret_pieces) {
        (Some(_), None) => {
            // SAFETY: the callee's declared C signature matches these slots.
            unsafe { call_slots::<u64>(addr, &padded, first_float) };
            Rets::default()
        }
        (Some(layout), Some(pieces)) => {
            // SAFETY: the callee's declared C signature matches these slots.
            let value = unsafe { call_slots::<u64>(addr, &padded, first_float) };

            if !pieces.is_empty() {
                // SAFETY: the out-pointer addresses `layout.size` writable bytes.
                unsafe { write_bytes(out_ptr, value, layout.size) };
            }

            Rets::default()
        }
        (None, _) => match sig.returns.first().copied() {
            Some(t) if t.is_float() => {
                // SAFETY: the callee's declared C signature matches these slots.
                let bits = unsafe { call_slots::<f64>(addr, &padded, first_float) }.to_bits();

                Rets::one(if t == Ty::F32 {
                    bits & 0xffff_ffff
                } else {
                    bits
                })
            }
            Some(t) => {
                // SAFETY: the callee's declared C signature matches these slots.
                let r = unsafe { call_slots::<u64>(addr, &padded, first_float) };

                Rets::one(match t {
                    Ty::I8 => r & 0xff,
                    Ty::I16 => r & 0xffff,
                    Ty::I32 => r & 0xffff_ffff,
                    _ => r,
                })
            }
            None => {
                // SAFETY: the callee's declared C signature matches these slots.
                unsafe { call_slots::<u64>(addr, &padded, first_float) };
                Rets::default()
            }
        },
    };

    drop(copies);
    Ok(result)
}
