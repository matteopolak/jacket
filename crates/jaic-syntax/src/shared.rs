//! `Shared<T>`: what `Rc<RefCell<T>>` is for state a compile shares between its parts (the
//! sandbox host, the metaprogram's workspaces, an observer's record), but `Send` when `T` is, so
//! a whole compile can be built on one thread and handed to another. A compile uses its state from
//! one thread at a time, so the lock is not contended; it makes the hand-over sound. As with a
//! `RefCell`, borrowing again on the thread that holds a borrow is a bug: it panics.

use std::ops::{Deref, DerefMut};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, TryLockError};

/// A `try_borrow` that found the value borrowed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Busy;

/// A lock with `RefCell`'s API: what a `RefCell` field becomes in state that must be `Sync`. The
/// owner of `Shared`'s value, and usable alone in a struct that is itself shared by `Arc`.
pub struct Lock<T: ?Sized> {
    /// The thread holding the lock (`thread_number`), or 0.
    holder: AtomicU64,
    value: Mutex<T>,
}

/// An `Rc<RefCell<T>>` that is `Send` and `Sync` when `T` is `Send`.
pub struct Shared<T: ?Sized>(Arc<Lock<T>>);

/// A borrow of a `Lock` or `Shared` value.
pub struct Borrow<'a, T: ?Sized> {
    guard: MutexGuard<'a, T>,
    holder: &'a AtomicU64,
}

impl<T: ?Sized> Deref for Borrow<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.guard
    }
}

impl<T: ?Sized> DerefMut for Borrow<'_, T> {
    fn deref_mut(&mut self) -> &mut T {
        &mut self.guard
    }
}

impl<T: ?Sized + std::fmt::Debug> std::fmt::Debug for Borrow<'_, T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        (**self).fmt(f)
    }
}

impl<T: ?Sized> Drop for Borrow<'_, T> {
    fn drop(&mut self) {
        self.holder.store(0, Ordering::Release);
    }
}

/// A number for this thread, never 0.
fn thread_number() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);

    thread_local! {
        static NUMBER: u64 = NEXT.fetch_add(1, Ordering::Relaxed);
    }

    NUMBER.with(|n| *n)
}

impl<T> Lock<T> {
    pub const fn new(value: T) -> Self {
        Lock {
            holder: AtomicU64::new(0),
            value: Mutex::new(value),
        }
    }

    pub fn into_inner(self) -> T {
        self.value
            .into_inner()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// Replace the value, returning the old one.
    pub fn replace(&self, value: T) -> T {
        std::mem::replace(&mut *self.borrow_mut(), value)
    }

    /// Take the value, leaving the default.
    pub fn take(&self) -> T
    where
        T: Default,
    {
        std::mem::take(&mut *self.borrow_mut())
    }
}

impl<T: Copy> Lock<T> {
    /// A copy of the value (`Cell::get`).
    pub fn get(&self) -> T {
        *self.borrow()
    }

    /// Set the value (`Cell::set`).
    pub fn set(&self, value: T) {
        *self.borrow_mut() = value;
    }
}

impl<T: ?Sized> Lock<T> {
    fn held<'a>(&'a self, guard: MutexGuard<'a, T>) -> Borrow<'a, T> {
        self.holder.store(thread_number(), Ordering::Release);

        Borrow {
            guard,
            holder: &self.holder,
        }
    }

    /// The value, to read or change. Waits while another thread holds it.
    pub fn borrow_mut(&self) -> Borrow<'_, T> {
        if let Ok(borrow) = self.try_borrow_mut() {
            return borrow;
        }

        assert!(
            self.holder.load(Ordering::Acquire) != thread_number(),
            "value already borrowed on this thread"
        );
        let guard = self.value.lock().unwrap_or_else(PoisonError::into_inner);

        self.held(guard)
    }

    /// The same as `borrow_mut`: there is one kind of borrow.
    pub fn borrow(&self) -> Borrow<'_, T> {
        self.borrow_mut()
    }

    /// The value unless it is borrowed (`RefCell::try_borrow_mut`).
    pub fn try_borrow_mut(&self) -> Result<Borrow<'_, T>, Busy> {
        match self.value.try_lock() {
            Ok(guard) => Ok(self.held(guard)),
            Err(TryLockError::Poisoned(poisoned)) => Ok(self.held(poisoned.into_inner())),
            Err(TryLockError::WouldBlock) => Err(Busy),
        }
    }

    /// The same as `try_borrow_mut`.
    pub fn try_borrow(&self) -> Result<Borrow<'_, T>, Busy> {
        self.try_borrow_mut()
    }

    pub fn get_mut(&mut self) -> &mut T {
        self.value.get_mut().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<T: Default> Default for Lock<T> {
    fn default() -> Self {
        Lock::new(T::default())
    }
}

impl<T: Clone> Clone for Lock<T> {
    fn clone(&self) -> Self {
        Lock::new(self.borrow().clone())
    }
}

impl<T: ?Sized + std::fmt::Debug> std::fmt::Debug for Lock<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self.try_borrow() {
            Ok(value) => value.fmt(f),
            Err(Busy) => f.write_str("<borrowed>"),
        }
    }
}

impl<T> Shared<T> {
    pub fn new(value: T) -> Self {
        Shared(Arc::new(Lock::new(value)))
    }

    /// The value, when this is its last handle.
    pub fn try_unwrap(this: Self) -> Result<T, Self> {
        Arc::try_unwrap(this.0)
            .map(Lock::into_inner)
            .map_err(Shared)
    }
}

impl<T: ?Sized> Deref for Shared<T> {
    type Target = Lock<T>;

    fn deref(&self) -> &Lock<T> {
        &self.0
    }
}

impl<T: ?Sized> Shared<T> {
    pub fn ptr_eq(a: &Self, b: &Self) -> bool {
        Arc::ptr_eq(&a.0, &b.0)
    }

    pub fn strong_count(this: &Self) -> usize {
        Arc::strong_count(&this.0)
    }

    /// A handle that does not keep the value alive.
    pub fn downgrade(this: &Self) -> WeakShared<T> {
        WeakShared(Arc::downgrade(&this.0))
    }
}

/// A `Shared` handle that does not keep its value alive: for a back-reference to the part that
/// owns the value, so the two do not keep each other alive.
pub struct WeakShared<T: ?Sized>(std::sync::Weak<Lock<T>>);

impl<T: ?Sized> WeakShared<T> {
    /// The value, when some `Shared` handle still owns it.
    pub fn upgrade(&self) -> Option<Shared<T>> {
        self.0.upgrade().map(Shared)
    }
}

impl<T: ?Sized> Clone for WeakShared<T> {
    fn clone(&self) -> Self {
        WeakShared(self.0.clone())
    }
}

impl<T: ?Sized> std::fmt::Debug for WeakShared<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WeakShared")
    }
}

impl<T: ?Sized> Clone for Shared<T> {
    fn clone(&self) -> Self {
        Shared(Arc::clone(&self.0))
    }
}

impl<T: Default> Default for Shared<T> {
    fn default() -> Self {
        Shared::new(T::default())
    }
}

impl<T: ?Sized + std::fmt::Debug> std::fmt::Debug for Shared<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.fmt(f)
    }
}
