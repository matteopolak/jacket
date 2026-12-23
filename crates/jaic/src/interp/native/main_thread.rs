//! `AppKit` only works on the process's main thread, but the interpreter runs on a worker
//! with a big stack. The driver parks the main thread in `main_thread::serve`. The
//! primary thread forwards calls according to their owning native image, including the
//! first call into an unfamiliar library. The worker waits for each forwarded call.
//! Thread-safe system-library calls retain their existing direct fast path.

use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Mutex, OnceLock};

use super::{Plan, Rets, Sig, call_with, callbacks};

type Job = Box<dyn FnOnce() + Send>;

struct Route {
    /// Calls for the main thread to make; `None` (from `serve`) means the worker is done.
    jobs: Mutex<Sender<Option<Job>>>,
    worker: std::thread::ThreadId,
}

static ROUTE: OnceLock<Route> = OnceLock::new();

static DISABLED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Stop forwarding for good (a forked child has no main thread serving jobs).
pub fn disable() {
    DISABLED.store(true, std::sync::atomic::Ordering::SeqCst);
}

thread_local! {
    static DIRECT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Run `f` with foreign calls made on the calling thread. `fork` needs this: the child
/// only has the forking thread, so the call must come from the interpreter's own thread.
pub fn direct<T>(f: impl FnOnce() -> T) -> T {
    let before = DIRECT.with(|d| d.replace(true));
    let result = f();

    DIRECT.with(|d| d.set(before));
    result
}

/// Run `body` on a new thread (`stack` bytes) while this thread serves its foreign calls. For a
/// process that exits next: the thread stays, since one that ends has its heap swept first.
/// `None` when `body` panicked or there is no such thread.
pub fn serve<T: Send + 'static>(
    stack: usize,
    body: impl FnOnce() -> T + Send + 'static,
) -> Option<T> {
    let (tx, rx): (Sender<Option<Job>>, Receiver<Option<Job>>) = channel();

    // Ends the loop below once `body` returns or unwinds: `ROUTE` keeps its sender alive
    // for good, so the channel never disconnects on its own.
    struct Finished(Sender<Option<Job>>);

    impl Drop for Finished {
        fn drop(&mut self) {
            let _ = self.0.send(None);
        }
    }

    let finished = Finished(tx.clone());
    let (result, made) = channel();
    let worker = std::thread::Builder::new()
        .stack_size(stack)
        .spawn(move || {
            let finished = finished;
            let _ = ROUTE.set(Route {
                jobs: Mutex::new(tx),
                worker: std::thread::current().id(),
            });

            let _ = result.send(body());

            drop(finished);

            loop {
                std::thread::park();
            }
        });

    worker.ok()?;

    while let Ok(Some(job)) = rx.recv() {
        job();
    }

    made.try_recv().ok()
}

/// Whether calls into the image loaded at `base` must be made on the main thread: the image is a
/// system framework or the Objective-C runtime (which the standard library's window code calls
/// directly), or it links one that draws windows or takes input (a windowing library such as SDL
/// or GLFW, which call into Cocoa). A library without such a link (the TLS library the standard
/// library ships, a codec, a database client) is thread-safe, and it is called on the worker: a
/// callback from it may park the calling fiber, which only works on the worker's own stacks.
fn image_needs_main_thread(path: &str, base: *const std::ffi::c_void) -> bool {
    if path.starts_with("/System/Library/") || path.contains(".framework/") || is_objc_runtime(path)
    {
        return true;
    }

    links_ui_framework(base)
}

fn is_objc_runtime(path: &str) -> bool {
    path.starts_with("/usr/lib/libobjc.") || path.starts_with("/usr/lib/objc/")
}

/// The frameworks whose calls belong on the main thread.
const UI_FRAMEWORKS: [&str; 6] = [
    "/AppKit.framework/",
    "/Cocoa.framework/",
    "/UIKit.framework/",
    "/Carbon.framework/",
    "/WebKit.framework/",
    "/MetalKit.framework/",
];

/// Whether the Mach-O image at `base` lists the Objective-C runtime or one of the
/// [`UI_FRAMEWORKS`] among the libraries it loads.
fn links_ui_framework(base: *const std::ffi::c_void) -> bool {
    const MAGIC_64: u32 = 0xfeed_facf;
    // LC_LOAD_DYLIB, LC_LOAD_WEAK_DYLIB, LC_REEXPORT_DYLIB and LC_LOAD_UPWARD_DYLIB.
    const LOADS: [u32; 4] = [0xc, 0x8000_0018, 0x8000_001f, 0x8000_0023];
    const HEADER: usize = 32;

    let word = |at: usize| -> u32 {
        // SAFETY: `base` is the start of an image the loader mapped, and every offset read
        // below lies inside its header and load commands, which `sizeofcmds` bounds.
        unsafe { base.cast::<u8>().add(at).cast::<u32>().read_unaligned() }
    };

    if base.is_null() || word(0) != MAGIC_64 {
        return false;
    }

    let (count, size) = (word(16), word(20) as usize);
    let mut at = HEADER;

    for _ in 0..count {
        let (command, length) = (word(at), word(at + 4) as usize);

        if length < 8 || at + length > HEADER + size {
            return false;
        }

        if LOADS.contains(&command) {
            let name = at + word(at + 8) as usize;
            // SAFETY: a dylib command's name is NUL-terminated inside the command.
            let name = unsafe {
                std::ffi::CStr::from_ptr(base.cast::<u8>().add(name).cast::<std::ffi::c_char>())
            };
            let name = name.to_string_lossy();

            if UI_FRAMEWORKS
                .iter()
                .any(|framework| name.contains(framework))
            {
                return true;
            }
        }

        at += length;
    }

    false
}

/// libSystem (libc, libm, pthreads, libdispatch...) and libc++ are thread-safe and never
/// touch `AppKit`: calling them directly avoids a thread handoff per call. So is the
/// allocator this executable carries (`malloc` and friends), which foreign code reaches
/// through the same names. Frameworks and the libraries that link a UI framework (see
/// [`image_needs_main_thread`]) are forwarded, and so is anything the loader cannot place.
fn needs_main_thread(addr: u64) -> bool {
    use crate::fxhash::HashMap;
    thread_local! {
        static CACHE: std::cell::RefCell<HashMap<u64, bool>> = std::cell::RefCell::new(HashMap::default());
    }

    if let Some(known) = CACHE.with(|c| c.borrow().get(&addr).copied()) {
        return known;
    }

    #[repr(C)]
    struct DlInfo {
        fname: *const std::ffi::c_char,
        fbase: *mut std::ffi::c_void,
        sname: *const std::ffi::c_char,
        saddr: *mut std::ffi::c_void,
    }

    unsafe extern "C" {
        fn dladdr(addr: *const std::ffi::c_void, info: *mut DlInfo) -> i32;
    }

    let mut info = DlInfo {
        fname: std::ptr::null(),
        fbase: std::ptr::null_mut(),
        sname: std::ptr::null(),
        saddr: std::ptr::null_mut(),
    };
    // SAFETY: dladdr only reads the loaded-image tables and fills `info`.
    let found = unsafe { dladdr(addr as *const std::ffi::c_void, &raw mut info) } != 0;
    let mut own = DlInfo {
        fname: std::ptr::null(),
        fbase: std::ptr::null_mut(),
        sname: std::ptr::null(),
        saddr: std::ptr::null_mut(),
    };
    let own_found =
        // SAFETY: as above, for an address in this executable.
        unsafe { dladdr(needs_main_thread as *const std::ffi::c_void, &raw mut own) } != 0;
    let main = if !found || info.fname.is_null() {
        true
    } else if own_found && info.fbase == own.fbase {
        false
    } else {
        // SAFETY: dladdr returns a NUL-terminated path owned by the loader.
        let path = unsafe { std::ffi::CStr::from_ptr(info.fname) }.to_string_lossy();

        !(path.starts_with("/usr/lib/system/")
            || path.starts_with("/usr/lib/libSystem")
            || path.starts_with("/usr/lib/libc++"))
            && image_needs_main_thread(&path, info.fbase)
    };

    CACHE.with(|c| c.borrow_mut().insert(addr, main));
    main
}

struct Carry<T>(T);

// SAFETY: the sending thread blocks until the job finishes, so the pointers are never
// used from two threads at once.
unsafe impl<T> Send for Carry<T> {
}

pub(super) fn forward(
    addr: u64,
    args: &[u64],
    sig: &Sig,
    plan: &Plan,
) -> Option<Result<Rets, String>> {
    forward_inner(addr, args, sig, plan, false)
}

pub(super) fn forward_loader(
    addr: u64,
    args: &[u64],
    sig: &Sig,
    plan: &Plan,
) -> Option<Result<Rets, String>> {
    forward_inner(addr, args, sig, plan, true)
}

fn forward_inner(
    addr: u64,
    args: &[u64],
    sig: &Sig,
    plan: &Plan,
    initializing_library: bool,
) -> Option<Result<Rets, String>> {
    // A callee known to be thread-safe needs no route, thread or flag lookups at all.
    if !initializing_library && plan.main_thread.get() == Some(&false) {
        return None;
    }

    let route = ROUTE.get()?;

    if DISABLED.load(std::sync::atomic::Ordering::SeqCst) || DIRECT.with(std::cell::Cell::get) {
        return None;
    }

    if std::thread::current().id() != route.worker {
        return None;
    }

    if !initializing_library && !*plan.main_thread.get_or_init(|| needs_main_thread(addr)) {
        return None;
    }

    let (done_tx, done_rx) = channel();
    // Callbacks made during the job belong to the waiting worker's call.
    let caller = callbacks::caller();
    let carried = Carry((
        std::ptr::from_ref::<[u64]>(args),
        std::ptr::from_ref::<Sig>(sig),
        std::ptr::from_ref::<Plan>(plan),
    ));
    let attribution = Carry(crate::interp::crash::Attribution::of_this_thread());
    let job: Job = Box::new(move || {
        let carried = carried;
        let (args, sig, plan) = carried.0;
        // SAFETY: see `Carry`; the caller's borrows outlive this job.
        let (args, sig, plan) = unsafe { (&*args, &*sig, &*plan) };
        // A crash here is in the worker's foreign call, made on this thread for it.
        let attribution = attribution;
        let _crash_report = attribution.0.enter();
        let result = callbacks::calling_out(caller, || call_with(addr, args, sig, plan));
        let _ = done_tx.send(Carry(result));
    });

    route.jobs.lock().ok()?.send(Some(job)).ok()?;
    done_rx.recv().ok().map(|c| c.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    unsafe extern "C" {
        fn dlopen(path: *const std::ffi::c_char, mode: i32) -> *mut std::ffi::c_void;

        fn dlsym(
            handle: *mut std::ffi::c_void,
            name: *const std::ffi::c_char,
        ) -> *mut std::ffi::c_void;
    }

    fn address_in(library: &std::ffi::CStr, symbol: &std::ffi::CStr) -> u64 {
        // SAFETY: both strings are NUL-terminated; the handle is only used to look up a symbol.
        let address = unsafe {
            let handle = dlopen(library.as_ptr(), 1);

            assert!(!handle.is_null(), "{library:?} did not load");
            dlsym(handle, symbol.as_ptr())
        };

        assert!(!address.is_null(), "{symbol:?} not found");

        address as u64
    }

    #[test]
    fn a_framework_that_draws_windows_is_called_on_the_main_thread() {
        let address = address_in(
            c"/System/Library/Frameworks/AppKit.framework/AppKit",
            c"NSApplicationMain",
        );

        assert!(needs_main_thread(address));
    }

    #[test]
    fn the_objective_c_runtime_is_called_on_the_main_thread() {
        let address = address_in(c"/usr/lib/libobjc.A.dylib", c"objc_msgSend");

        assert!(needs_main_thread(address));
    }

    #[test]
    fn the_system_library_is_called_where_it_is() {
        let address = address_in(c"/usr/lib/libSystem.B.dylib", c"strlen");

        assert!(!needs_main_thread(address));
    }

    #[test]
    fn a_library_that_links_no_ui_framework_is_called_where_it_is() {
        // libz links libSystem only; a copy outside /usr/lib/system has to be judged by its links.
        let address = address_in(c"/usr/lib/libz.1.dylib", c"zlibVersion");

        assert!(!needs_main_thread(address));
    }

    #[test]
    fn the_load_commands_of_an_image_tell_whether_it_links_a_ui_framework() {
        // Cocoa re-exports AppKit; libz links nothing but libSystem.
        let cocoa = address_in(
            c"/System/Library/Frameworks/Cocoa.framework/Cocoa",
            c"NSBeep",
        );
        let libz = address_in(c"/usr/lib/libz.1.dylib", c"zlibVersion");

        assert!(links_ui_framework(image_base(cocoa)));
        assert!(!links_ui_framework(image_base(libz)));
    }

    fn image_base(address: u64) -> *const std::ffi::c_void {
        #[repr(C)]
        struct DlInfo {
            fname: *const std::ffi::c_char,
            fbase: *mut std::ffi::c_void,
            sname: *const std::ffi::c_char,
            saddr: *mut std::ffi::c_void,
        }

        unsafe extern "C" {
            fn dladdr(addr: *const std::ffi::c_void, info: *mut DlInfo) -> i32;
        }

        let mut info = DlInfo {
            fname: std::ptr::null(),
            fbase: std::ptr::null_mut(),
            sname: std::ptr::null(),
            saddr: std::ptr::null_mut(),
        };

        // SAFETY: dladdr only reads the loaded-image tables and fills `info`.
        assert!(unsafe { dladdr(address as *const std::ffi::c_void, &raw mut info) } != 0);

        info.fbase
    }
}
