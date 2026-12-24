//! Skipping teardown work at exit.
use std::mem::ManuallyDrop;

use jaic::build::WorkspaceObserver;
use jaic::interp::SandboxHost;
use jaic::sema::Compiler;
use jaic::shared::Shared;

/// A value the process never tears down: it exits right after, and freeing a large compiler
/// piece by piece takes longer than the exit itself.
pub(super) struct LeakOnExit<T> {
    value: Option<T>,
    before_leak: fn(&mut T),
}

impl<T> LeakOnExit<T> {
    pub(super) fn new(value: T, before_leak: fn(&mut T)) -> Self {
        LeakOnExit {
            value: Some(value),
            before_leak,
        }
    }
}

impl<T> std::ops::Deref for LeakOnExit<T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.value.as_ref().expect("present until dropped")
    }
}

impl<T> std::ops::DerefMut for LeakOnExit<T> {
    fn deref_mut(&mut self) -> &mut T {
        self.value.as_mut().expect("present until dropped")
    }
}

impl<T> Drop for LeakOnExit<T> {
    fn drop(&mut self) {
        // Leaking skips the interpreter's `Drop`, which is what flushes `-profile` counts.
        if let Some(value) = self.value.as_mut() {
            (self.before_leak)(value);
        }

        std::mem::forget(self.value.take());
    }
}

/// Keeps the compiler of the workspace finished last until another workspace needs the memory, so
/// that a build whose workspaces are all done exits without freeing it.
#[derive(Default)]
pub(super) struct FreeWhenNeeded {
    /// Workspaces with a compiler that are not finished.
    compiling: usize,
    /// Never dropped by itself: the process exits.
    last: Option<ManuallyDrop<Box<Compiler>>>,
}

impl WorkspaceObserver for FreeWhenNeeded {
    fn created(&mut self, _compiler: &mut Compiler) {
        drop(self.last.take().map(ManuallyDrop::into_inner));
        self.compiling += 1;
    }

    fn finished(&mut self, mut compiler: Box<Compiler>, _failed: bool) {
        self.compiling = self.compiling.saturating_sub(1);

        // Threads its compile-time code started end with the workspace.
        compiler.ct.interp.shutdown();

        if self.compiling == 0 {
            let before = self.last.replace(ManuallyDrop::new(compiler));

            drop(before.map(ManuallyDrop::into_inner));
        }
    }
}

/// Print and drop what the sandbox host has buffered.
pub(super) fn flush_sandbox(host: &Shared<SandboxHost>) {
    use std::io::Write;
    let mut host = host.borrow_mut();

    if host.stdout.is_empty() && host.stderr.is_empty() {
        return;
    }

    jaic::progress::before_output();
    let _ = std::io::stdout().write_all(&std::mem::take(&mut host.stdout));
    let _ = std::io::stderr().write_all(&std::mem::take(&mut host.stderr));
}
