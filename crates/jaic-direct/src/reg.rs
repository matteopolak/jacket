//! Machine registers as the allocator and the lowering see them.
use jaic::ir::Ty;

/// The class of a register: what kind of value it holds.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RegClass {
    Int,
    Float,
}

impl RegClass {
    /// The class an IR scalar lives in.
    ///
    /// ```
    /// use jaic::ir::Ty;
    /// use jaic_direct::reg::RegClass;
    ///
    /// assert_eq!(RegClass::of(Ty::Ptr), RegClass::Int);
    /// assert_eq!(RegClass::of(Ty::F32), RegClass::Float);
    /// ```
    pub fn of(ty: Ty) -> RegClass {
        if ty.is_float() {
            RegClass::Float
        } else {
            RegClass::Int
        }
    }

    /// The index of the class in per-class tables (`RegInfo::allocatable`, `RegInfo::scratch`).
    pub fn index(self) -> usize {
        self as usize
    }
}

/// A machine register: 0..=31 general, 32..=63 float or vector; the hardware number is
/// `index() & 31`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct PReg(u8);

impl PReg {
    /// General register number `hw`.
    pub const fn int(hw: u8) -> PReg {
        assert!(hw < 32);
        PReg(hw)
    }

    /// Float or vector register number `hw`.
    pub const fn float(hw: u8) -> PReg {
        assert!(hw < 32);
        PReg(32 + hw)
    }

    /// The register's place among all 64, for tables.
    pub fn index(self) -> usize {
        self.0 as usize
    }

    /// The number the machine instruction encodes.
    pub fn hw(self) -> u8 {
        self.0 & 31
    }

    pub fn class(self) -> RegClass {
        if self.0 < 32 {
            RegClass::Int
        } else {
            RegClass::Float
        }
    }
}

/// A set of registers.
#[derive(Clone, Copy, PartialEq, Eq, Default, Debug)]
pub struct RegSet(u64);

impl RegSet {
    pub const EMPTY: RegSet = RegSet(0);

    /// The set of `regs`.
    ///
    /// ```
    /// use jaic_direct::reg::{PReg, RegSet};
    ///
    /// let set = RegSet::of(&[PReg::int(0), PReg::float(1)]);
    /// assert!(set.contains(PReg::float(1)));
    /// assert!(!set.contains(PReg::int(1)));
    /// ```
    pub fn of(regs: &[PReg]) -> RegSet {
        let mut set = RegSet::EMPTY;

        for &r in regs {
            set.insert(r);
        }

        set
    }

    pub fn insert(&mut self, r: PReg) {
        self.0 |= 1 << r.0;
    }

    pub fn remove(&mut self, r: PReg) {
        self.0 &= !(1 << r.0);
    }

    pub fn contains(self, r: PReg) -> bool {
        self.0 >> r.0 & 1 != 0
    }

    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    #[must_use]
    pub fn union(self, other: RegSet) -> RegSet {
        RegSet(self.0 | other.0)
    }

    #[must_use]
    pub fn minus(self, other: RegSet) -> RegSet {
        RegSet(self.0 & !other.0)
    }

    #[must_use]
    pub fn intersect(self, other: RegSet) -> RegSet {
        RegSet(self.0 & other.0)
    }

    /// The registers in the set, in order.
    pub fn iter(self) -> impl Iterator<Item = PReg> {
        let mut left = self.0;

        std::iter::from_fn(move || {
            (left != 0).then(|| {
                let i = left.trailing_zeros() as u8;

                left &= left - 1;
                PReg(i)
            })
        })
    }
}

/// What a target tells the allocator about its registers.
pub struct RegInfo {
    /// Registers the allocator may hand out, in preference order, by [`RegClass::index`]. All are
    /// caller-saved.
    pub allocatable: [&'static [PReg]; 2],
    /// Reserved for the lowering's own use inside one instruction; never allocated. By class.
    pub scratch: [PReg; 2],
    pub frame: PReg,
    pub stack: PReg,
}
