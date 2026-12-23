//! Which accesses of a function the direct backend null-checks.
//!
//! Every load, store, copy and fill through an address is checked unless the address is real
//! whatever happens at run time (the address of a slot, global, function or foreign symbol, a
//! value the frontend vouches for (`Func::trusted`), or an offset from one of those), or it is a
//! small constant offset from a value read from a local variable that only holds such addresses
//! (`locals.rs`), or the pointer was already accessed earlier in the same block at the same or a
//! smaller offset. This backend looks no further across blocks or through variables (the other
//! native backends do, with `jaic::ir::NullChecks`): a redundant check never fails, so the
//! program behaves the same, and leaving them in costs less compile time than finding them. A
//! debug build runs `NullChecks` beside it and asserts, at every access, that an access left
//! unchecked here is one `NullChecks` proves safe: every debug test of this backend checks that.

use jaic::ir::{Inst, Val};

use super::analysis::Lazy;
use super::cx::FuncCx;
use super::locals::Locals;

/// How many offsets from an address are followed back to it.
const MAX_CHAIN: usize = 8;

/// Offsets below this from a real address stay out of the never-mapped first page.
const FIRST_PAGE: u64 = 4096;

/// The null-check state of one function; its memory is kept for the next.
#[derive(Default)]
pub struct Nulls {
    /// The function checks its accesses at all.
    enabled: bool,
    /// One bit per value the frontend vouches for.
    trusted: Vec<u64>,
    /// One bit per value that is read from a variable that only holds real addresses.
    from_locals: Vec<u64>,
    /// Those of them whose load has been lowered. Such a value is real at small constant
    /// offsets only, and only from its load on in the order the blocks are lowered, as
    /// `NullChecks` has it.
    held: Vec<u64>,
    locals: Locals,
    /// Counts the blocks entered; a pointer's entry in `accessed` holds in the block whose count
    /// it carries.
    epoch: u32,
    /// Per value used as a root (see [`Nulls::root`]): the block count when an access through it
    /// was made, and the smallest offset from it accessed since. Past that access, the pointer
    /// plus that offset or more is outside the first page.
    accessed: Vec<(u32, u32)>,
    /// In a debug build, the analysis the other backends use, told what the lowering does as it
    /// used to be: an access this backend leaves unchecked must be one it proves safe.
    #[cfg(debug_assertions)]
    reference: Option<jaic::ir::NullChecks>,
    /// In a debug build: which blocks the entry reaches, and the block being lowered. Code the
    /// entry cannot reach never runs, and `NullChecks` proves nothing about it.
    #[cfg(debug_assertions)]
    reachable: Vec<bool>,
    #[cfg(debug_assertions)]
    block: usize,
}

impl Nulls {
    /// The state for the function of `cx`.
    pub fn renew(&mut self, cx: &FuncCx<'_>) {
        let func = cx.func();

        #[cfg(debug_assertions)]
        {
            match &mut self.reference {
                Some(n) => n.renew(func),
                None => self.reference = Some(jaic::ir::NullChecks::new(func)),
            }

            self.reachable.clear();
            self.reachable.resize(func.blocks.len(), false);

            let mut stack = vec![0usize];

            while let Some(b) = stack.pop() {
                if func.blocks.is_empty() || self.reachable[b] {
                    continue;
                }

                self.reachable[b] = true;
                stack.extend(
                    (0..)
                        .map_while(|i| func.blocks[b].term.successor(i))
                        .map(|s| s.0 as usize),
                );
            }
        }

        self.enabled = func.null_checks;
        self.trusted.clear();
        self.from_locals.clear();
        self.held.clear();
        self.accessed.clear();
        self.epoch = 1;

        if !self.enabled {
            return;
        }

        self.accessed.resize(func.vals.len(), (0, 0));

        if !func.trusted.is_empty() {
            self.trusted.resize(func.vals.len().div_ceil(64), 0);

            for v in &func.trusted {
                set(&mut self.trusted, *v);
            }
        }

        let trusted = &mut self.trusted;
        let found = self.locals.loads(cx, &|v| is_set(trusted, v));

        if !found.is_empty() {
            self.from_locals.resize(func.vals.len().div_ceil(64), 0);
            self.held.resize(self.from_locals.len(), 0);

            for &v in found {
                set(&mut self.from_locals, v);
            }
        }
    }

    /// Whether an access through `addr` needs a check.
    pub fn needed(&mut self, cx: &FuncCx<'_>, addr: Val) -> bool {
        let needed = self.enabled
            && self
                .root(cx, addr)
                .is_some_and(|(root, at)| !self.passed(root, at));

        #[cfg(debug_assertions)]
        if let Some(n) = &mut self.reference {
            let proved = !n.check(addr);
            let runs = self.reachable.get(self.block).copied().unwrap_or(true);

            if self.enabled && runs {
                counts::note(needed, proved);
            }

            assert!(
                needed || proved || !runs,
                "'{}' leaves the access through value {} unchecked, which NullChecks does not prove \
                 safe",
                cx.func().display_name(),
                addr.0
            );
        }

        needed
    }

    /// The lowering starts `block`: what earlier accesses proved holds no more (in a debug build,
    /// the reference analysis is told too).
    pub fn enter_block(&mut self, block: jaic::ir::BlockId) {
        self.epoch += 1;

        #[cfg(debug_assertions)]
        {
            if let Some(n) = &mut self.reference {
                n.enter_block(block, false);
            }

            self.block = block.0 as usize;
        }

        let _ = block;
    }

    /// `dst` is loaded as `ty` from `addr` (in a debug build, the reference analysis is told too).
    pub fn load(&mut self, dst: Val, ty: jaic::ir::Ty, addr: Val) {
        #[cfg(debug_assertions)]
        if let Some(n) = &mut self.reference {
            n.load(dst, ty, addr);
        }

        if is_set(&self.from_locals, dst) {
            set(&mut self.held, dst);
        }

        let _ = (ty, addr);
    }

    /// `value` is stored as `ty` to `addr` (in a debug build, the reference analysis is told).
    pub fn store(&mut self, ty: jaic::ir::Ty, addr: Val, value: Val) {
        #[cfg(debug_assertions)]
        if let Some(n) = &mut self.reference {
            n.store(ty, addr, value);
        }

        let _ = (ty, addr, value);
    }

    /// An access through `root` plus `at` or less in this block made earlier proves this one
    /// outside the first page. Records this access as well.
    fn passed(&mut self, root: Val, at: u32) -> bool {
        let Some(entry) = self.accessed.get_mut(root.0 as usize) else {
            return false;
        };

        if entry.0 == self.epoch {
            let passed = entry.1 <= at;

            entry.1 = entry.1.min(at);
            passed
        } else {
            *entry = (self.epoch, at);
            false
        }
    }

    /// `None` when `v` is a real address whatever happens at run time: the address of a slot,
    /// global, function or foreign symbol, a value the frontend vouches for, or an offset from
    /// one. Otherwise the pointer `v` is a small constant offset from and the offset, as
    /// `NullChecks` finds them: offsets below the first page's size are followed back. One walk
    /// down the chain of offsets answers both.
    fn root(&self, cx: &FuncCx<'_>, mut v: Val) -> Option<(Val, u32)> {
        // The root, once an offset that is not small ends the run of small ones.
        let mut root = None;
        let mut at = 0u32;

        for _ in 0..MAX_CHAIN {
            // A slot's or symbol's address the analysis made lazy says so without its definition.
            if matches!(cx.info(v).lazy, Lazy::Frame | Lazy::Sym)
                || self.trusted(v)
                || (root.is_none() && is_set(&self.held, v))
            {
                return None;
            }

            match cx.def(v) {
                Some(
                    Inst::SlotAddr {
                        ..
                    }
                    | Inst::GlobalAddr {
                        ..
                    }
                    | Inst::FuncAddr {
                        ..
                    }
                    | Inst::ForeignAddr {
                        ..
                    },
                ) => return None,
                Some(Inst::PtrAdd {
                    base,
                    offset,
                    ..
                }) => {
                    if root.is_none() {
                        match cx.def(*offset) {
                            Some(Inst::IConst {
                                value, ..
                            }) if *value < FIRST_PAGE => {
                                at = at.saturating_add(*value as u32);
                            }
                            _ => root = Some(v),
                        }
                    }

                    v = *base;
                }
                _ => break,
            }
        }

        Some((root.unwrap_or(v), at))
    }

    fn trusted(&self, v: Val) -> bool {
        is_set(&self.trusted, v)
    }
}

fn set(bits: &mut [u64], v: Val) {
    bits[v.0 as usize / 64] |= 1 << (v.0 % 64);
}

fn is_set(bits: &[u64], v: Val) -> bool {
    bits.get(v.0 as usize / 64)
        .is_some_and(|w| w & (1 << (v.0 % 64)) != 0)
}

/// In a debug build: how many accesses in reachable code each of this backend and `NullChecks`
/// would check, over everything lowered so far in this process, for tests that report the
/// difference.
#[cfg(debug_assertions)]
pub mod counts {
    use std::sync::atomic::{AtomicU64, Ordering};

    static ACCESSES: AtomicU64 = AtomicU64::new(0);
    static DIRECT: AtomicU64 = AtomicU64::new(0);
    static REFERENCE: AtomicU64 = AtomicU64::new(0);
    static EXTRA: AtomicU64 = AtomicU64::new(0);

    /// The counts so far.
    #[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
    pub struct Counts {
        /// Accesses through an address in functions that check theirs.
        pub accesses: u64,
        /// Of those, the ones this backend checks.
        pub direct: u64,
        /// The ones `NullChecks` would check.
        pub reference: u64,
        /// The ones this backend checks and `NullChecks` proves safe.
        pub extra: u64,
    }

    pub(super) fn note(needed: bool, proved: bool) {
        ACCESSES.fetch_add(1, Ordering::Relaxed);
        DIRECT.fetch_add(u64::from(needed), Ordering::Relaxed);
        REFERENCE.fetch_add(u64::from(!proved), Ordering::Relaxed);
        EXTRA.fetch_add(u64::from(needed && proved), Ordering::Relaxed);
    }

    /// The counts so far.
    pub fn get() -> Counts {
        Counts {
            accesses: ACCESSES.load(Ordering::Relaxed),
            direct: DIRECT.load(Ordering::Relaxed),
            reference: REFERENCE.load(Ordering::Relaxed),
            extra: EXTRA.load(Ordering::Relaxed),
        }
    }
}
