//! The standard library's units a server keeps in memory for the compiles it runs
//! in the module cache (`crates/jaic/src/sema/unit_cache/mod.rs`): one cache for the process,
//! which every worker's compile is given, and the log line that says what a compile did with it.

use std::sync::{Arc, OnceLock};

use jaic::sema::unit_cache::{UnitCache, UnitUses};

/// The cache every compile of this process shares.
pub(crate) fn shared() -> Arc<UnitCache> {
    static CACHE: OnceLock<Arc<UnitCache>> = OnceLock::new();

    CACHE
        .get_or_init(|| crate::region::outside(Arc::default))
        .clone()
}

/// The log line that says what a compile did with the cache, `None` when it did nothing.
pub(super) fn note(uses: UnitUses) -> Option<String> {
    if uses == UnitUses::default() {
        return None;
    }

    let stats = shared().stats();

    Some(format!(
        "jailsp: {uses} ({} kept, {} KiB)",
        stats.units,
        stats.bytes / 1024
    ))
}
