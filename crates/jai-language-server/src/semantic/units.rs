//! The standard library's units a server keeps in memory for the compiles it runs
//! ([module cache](../../../../docs/compiler/module-cache.md)): one cache for the process, which
//! every worker's compile is given, and the log lines that say what it did.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use jaic::sema::unit_cache::{UnitCache, UnitFill, UnitUses};

/// The cache every compile of this process shares.
pub(crate) fn shared() -> Arc<UnitCache> {
    static CACHE: OnceLock<Arc<UnitCache>> = OnceLock::new();

    CACHE.get_or_init(Arc::default).clone()
}

fn pending() -> &'static Mutex<Vec<String>> {
    static LOGS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

    LOGS.get_or_init(Mutex::default)
}

/// Says what a compile did with the cache and makes the units it found missing, on a thread of
/// its own: one such thread at a time, and the next compile that finds units missing makes them.
pub(super) fn note_and_fill(uses: UnitUses, fill: UnitFill) {
    static MAKING: AtomicBool = AtomicBool::new(false);

    if fill.is_empty() {
        note(uses);
        return;
    }

    if MAKING.swap(true, Ordering::AcqRel) {
        note(uses);
        return;
    }

    let spawned = std::thread::Builder::new()
        .name("jailsp-units".into())
        .stack_size(64 << 20)
        .spawn(move || {
            let made = fill.run();

            MAKING.store(false, Ordering::Release);
            note(UnitUses {
                built: made.built,
                refused: made.refused,
                ..uses
            });
        });

    if spawned.is_err() {
        MAKING.store(false, Ordering::Release);
        note(uses);
    }
}

fn note(uses: UnitUses) {
    if uses == UnitUses::default() {
        return;
    }

    let stats = shared().stats();
    let line = format!(
        "jailsp: {uses} ({} kept, {} KiB)",
        stats.units,
        stats.bytes / 1024
    );

    if let Ok(mut logs) = pending().lock() {
        logs.push(line);
    }
}

/// The lines noted since the last call, once.
pub(crate) fn take_logs() -> Vec<String> {
    pending()
        .lock()
        .map(|mut l| std::mem::take(&mut *l))
        .unwrap_or_default()
}
