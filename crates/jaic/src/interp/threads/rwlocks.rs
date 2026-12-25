//! Read-write locks: of a program built for another POSIX C library, and Win32 SRW locks.
use crate::fxhash::HashMap;

/// A read-write lock's holders.
#[derive(Clone, Copy, Default)]
struct RwLock {
    readers: u32,
    writer: bool,
}

/// The read-write locks a program has used, keyed by their address. Which threads hold one is
/// not kept: a thread that holds it exclusively cannot take it again.
#[derive(Default)]
pub(super) struct RwLocks(HashMap<u64, RwLock>);

impl RwLocks {
    pub(super) fn init(&mut self, addr: u64) {
        self.0.remove(&addr);
    }

    /// Take the lock, alone (`write`) or among readers, if that can be done now.
    pub(super) fn try_lock(&mut self, addr: u64, write: bool) -> bool {
        let lock = self.0.entry(addr).or_default();
        let free = !lock.writer && (!write || lock.readers == 0);

        if free && write {
            lock.writer = true;
        } else if free {
            lock.readers += 1;
        }

        free
    }

    /// Give back the writer's hold, or one reader's.
    pub(super) fn unlock(&mut self, addr: u64) {
        let Some(lock) = self.0.get_mut(&addr) else {
            return;
        };

        if lock.writer {
            lock.writer = false;
        } else {
            lock.readers = lock.readers.saturating_sub(1);
        }

        if lock.readers == 0 {
            self.0.remove(&addr);
        }
    }
}
