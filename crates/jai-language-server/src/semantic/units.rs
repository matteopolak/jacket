//! The standard library's units a server keeps in memory for the compiles it runs
//! ([module cache](../../../../docs/compiler/module-cache.md)): one cache for the process, which
//! every worker's compile is given, and the log lines that say what it did.

use std::sync::{Arc, Mutex, OnceLock};

use jaic::sema::unit_cache::{UnitCache, UnitUses};

/// The cache every compile of this process shares.
pub(crate) fn shared() -> Arc<UnitCache> {
    static CACHE: OnceLock<Arc<UnitCache>> = OnceLock::new();

    CACHE
        .get_or_init(|| crate::region::outside(Arc::default))
        .clone()
}

fn pending() -> &'static Mutex<Vec<String>> {
    static LOGS: OnceLock<Mutex<Vec<String>>> = OnceLock::new();

    LOGS.get_or_init(Mutex::default)
}

/// Says what a compile did with the cache.
pub(super) fn note(uses: UnitUses) {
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
        .map_or_default(|mut l| std::mem::take(&mut *l))
}
