//! Output, exiting, and process-level procedures.

use super::{Errno, Host, LibcFn, SandboxHost, read_bytes};
use crate::interp::environment::Environment;
use crate::interp::spawn::SpawnCall;

/// Unset, unless the embedder handed over a reader of the real environment (read-only, so
/// asking twice gives the same answer while the variable is unchanged).
impl Environment for SandboxHost {
    fn variable(&mut self, name: &str) -> Option<Vec<u8>> {
        if let Some(value) = self.extra_environment.get(name) {
            return Some(value.clone().into_bytes());
        }

        if let Some(read) = self.environment {
            return read(name);
        }

        self.effects.environment += 1;
        None
    }
}

impl SandboxHost {
    /// Program output, exiting, and the process-level procedures a sandboxed run answers with
    /// fixed values or refuses.
    pub(super) fn process_call(
        &mut self,
        fun: LibcFn,
        arg: impl Fn(usize) -> u64,
    ) -> Option<Result<u64, String>> {
        Some(Ok(match fun {
            LibcFn::WasmWriteString => {
                let (len, ptr, to_stderr) = (arg(0) as usize, arg(1), arg(2) & 1 != 0);
                let bytes = read_bytes(ptr, len);

                self.write(&bytes, to_stderr);
                0
            }
            LibcFn::Exit | LibcFn::ImmediateExit | LibcFn::ExitProcess => {
                return Some(Err(format!("exit({})", arg(0) as i32)));
            }
            LibcFn::Abort => return Some(Err("abort()".into())),
            // Threads are scheduled by the interpreter; these only run when no thread exists.
            LibcFn::PthreadMutexattrInit
            | LibcFn::PthreadMutexattrDestroy
            | LibcFn::PthreadMutexattrSettype
            | LibcFn::PthreadAttrInit
            | LibcFn::PthreadAttrDestroy
            | LibcFn::PthreadAttrSetstacksize
            | LibcFn::PthreadMutexLock
            | LibcFn::PthreadMutexUnlock
            | LibcFn::PthreadMutexInit
            | LibcFn::PthreadMutexDestroy => 0,
            LibcFn::Isatty => 0,
            LibcFn::Getenv => self.getenv(arg(0)),
            // Whether the embedding page offers a host procedure (stdlib/Extensions/WebGPU): not here. The
            // browser playground's host (jai-wasm `host_bridge`) asks its page instead.
            LibcFn::JaiHostProvides => 0,
            LibcFn::WasmDebugBreak => return Some(Err("debug_break() was called".into())),
            LibcFn::SchedYield => 0,
            // One processor, and the page size of the sandbox's private mappings. Query numbers belong to the program's ABI,
            // including native-target metaprograms checked by the editor.
            LibcFn::Sysconf => match (self.darwin_files, arg(0) as i32) {
                (true, 57 | 58) | (false, 83 | 84) => 1,
                (true, 29) | (false, 30) => super::virtual_memory::page_size(),
                _ => self.set_errno(Errno::INVAL),
            },
            LibcFn::Getpid => 1,
            // Secure random bytes, at most 256 per call like the C function. Elsewhere (the
            // browser engine) the embedding host answers.
            #[cfg(unix)]
            LibcFn::Getentropy => match (arg(1) as usize <= ENTROPY_LIMIT)
                .then(|| host_entropy(arg(1) as usize))
                .flatten()
            {
                Some(bytes) => {
                    super::write_bytes(arg(0), &bytes);
                    0
                }
                None => self.set_errno(Errno::INVAL),
            },
            // Nothing a sandboxed program runs may start another process. It fails as a
            // refused call does, so code with a fallback (a build stamping its version from
            // `git`) carries on, and code that called it holding a lock lets go of it.
            LibcFn::Socketpair
            | LibcFn::Fork
            | LibcFn::Vfork
            | LibcFn::Execv
            | LibcFn::Execve
            | LibcFn::Execvp => {
                self.effects.process += 1;
                self.set_errno(Errno::PERM)
            }
            // Nor share memory with one (the memory debugger's visualizer channel).
            LibcFn::ShmOpen | LibcFn::ShmUnlink => self.set_errno(Errno::PERM),
            _ => return None,
        }))
    }
}

impl SandboxHost {
    /// A call that starts a process or makes the descriptors to talk to one: a trusted host
    /// starts it (`sandbox/children.rs`), any other refuses.
    pub(super) fn spawn_call(&mut self, call: SpawnCall, args: &[u64]) -> Option<u64> {
        // Only Unix starts programs for a sandbox.
        #[cfg(unix)]
        if self.run_processes {
            return crate::interp::spawn::answer(self, call, args);
        }

        #[cfg(not(unix))]
        let _ = args;

        match call {
            SpawnCall::Spawn | SpawnCall::SpawnOnPath => {
                self.effects.process += 1;
                Some(u64::from(Errno::PERM.0))
            }
            SpawnCall::Pipe | SpawnCall::PipeWith => {
                self.effects.process += 1;
                Some(self.set_errno(Errno::PERM))
            }
            _ => None,
        }
    }

    fn getenv(&mut self, name: u64) -> u64 {
        let name = super::cstr(name);
        let Some(value) = self.variable(&name) else {
            return 0;
        };
        let key = (name, value);

        if let Some(&text) = self.environment_texts.get(&key) {
            return text;
        }

        let text = self.alloc(key.1.len() + 1);

        if text != 0 {
            super::write_bytes(text, &key.1);
            self.environment_texts.insert(key, text);
        }

        text
    }
}

/// The most `getentropy` gives at once.
#[cfg(unix)]
const ENTROPY_LIMIT: usize = 256;

/// `len` bytes from the operating system's secure random source, or none when it cannot be read.
#[cfg(unix)]
pub(in crate::interp) fn host_entropy(len: usize) -> Option<Vec<u8>> {
    use std::io::Read;

    let mut bytes = vec![0; len];

    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .ok()?;
    Some(bytes)
}

/// `len` bytes from the operating system's secure random source, or none when it cannot be read.
#[cfg(windows)]
#[expect(unsafe_code, reason = "the system generator is a C call")]
pub(in crate::interp) fn host_entropy(len: usize) -> Option<Vec<u8>> {
    use windows_sys::Win32::Security::Cryptography::{
        BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom,
    };

    let mut bytes = vec![0; len];
    let count = u32::try_from(len).ok()?;
    // SAFETY: `bytes` holds the `count` bytes the call fills, and the system generator takes no
    // algorithm handle.
    let status = unsafe {
        BCryptGenRandom(
            std::ptr::null_mut(),
            bytes.as_mut_ptr(),
            count,
            BCRYPT_USE_SYSTEM_PREFERRED_RNG,
        )
    };

    (status == 0).then_some(bytes)
}

/// This host has no random source of its own to give.
#[cfg(not(any(unix, windows)))]
pub(in crate::interp) fn host_entropy(_: usize) -> Option<Vec<u8>> {
    None
}

#[cfg(not(windows))]
impl SandboxHost {
    /// Starting programs from Win32 calls is only offered on a Windows host.
    pub(super) fn win_process_call(&mut self, _: super::symbols::WinFn, _: &[u64]) -> Option<u64> {
        None
    }
}

#[cfg(not(unix))]
impl SandboxHost {
    /// Starting programs is only offered on Unix.
    pub(super) fn child_call(&mut self, _: LibcFn, _: impl Fn(usize) -> u64) -> Option<u64> {
        None
    }

    pub(super) fn environment_variable(&mut self, _: &str) -> Option<u64> {
        None
    }
}
