//! Where data that outlives the compile asking for it is allocated.
//!
//! A host that gives each compile its own memory (the language server's regions) registers a
//! function here with [`set_long_lived`]; the parser's reuse store runs what it keeps for the
//! next compiles through [`long_lived`], so those parse trees, texts and line indexes are not
//! made among the compile's own blocks. With no host registered, `long_lived` just runs its
//! argument.
use std::sync::OnceLock;

/// Runs a closure with the compile's own memory set aside.
pub type Home = fn(&mut dyn FnMut());

static HOME: OnceLock<Home> = OnceLock::new();

/// Registers the host's function (the first registration stands).
pub fn set_long_lived(home: Home) {
    let _ = HOME.set(home);
}

/// Runs `make` where long-lived data is allocated and returns what it made.
pub fn long_lived<R>(make: impl FnOnce() -> R) -> R {
    let Some(home) = HOME.get() else {
        return make();
    };
    let mut make = Some(make);
    let mut made = None;

    home(&mut || {
        if let Some(make) = make.take() {
            made = Some(make());
        }
    });

    made.expect("the host ran the closure")
}

/// A mutex that has been locked once where long-lived data is allocated. Where a mutex boxes
/// itself on its first lock (macOS), that box is made here and not among the blocks of
/// whichever compile first takes the lock, which it would otherwise keep in its chunk after the
/// compile is gone.
///
/// ```
/// let counts = jaic_syntax::placement::mutex(0u32);
///
/// *counts.lock().unwrap() += 1;
/// assert_eq!(*counts.lock().unwrap(), 1);
/// ```
pub fn mutex<T>(value: T) -> std::sync::Mutex<T> {
    let mutex = std::sync::Mutex::new(value);

    long_lived(|| drop(mutex.lock()));
    mutex
}

/// Locks `mutex`, which has no constructor to run [`mutex`] (a `static`), boxing it first where
/// long-lived data is allocated.
///
/// ```
/// static LOG: std::sync::Mutex<Vec<u32>> = std::sync::Mutex::new(Vec::new());
///
/// jaic_syntax::placement::lock(&LOG).unwrap().push(1);
/// assert_eq!(*LOG.lock().unwrap(), [1]);
/// ```
pub fn lock<T>(mutex: &std::sync::Mutex<T>) -> std::sync::LockResult<std::sync::MutexGuard<'_, T>> {
    long_lived(|| mutex.lock())
}

#[cfg(test)]
mod tests {
    use super::long_lived;

    #[test]
    fn without_a_host_the_closure_just_runs() {
        assert_eq!(long_lived(|| 7), 7);
    }
}
