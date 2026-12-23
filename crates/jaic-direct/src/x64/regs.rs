//! The registers the allocator hands out under each x86-64 calling convention.

use crate::reg::PReg;
use crate::reg::RegInfo;

const fn p(hw: u8) -> PReg {
    PReg::int(hw)
}

/// System V: every allocatable register is caller-saved there.
pub(super) static REGS: RegInfo = RegInfo {
    allocatable: [
        &[p(0), p(1), p(2), p(6), p(7), p(8), p(9), p(10)],
        &[
            PReg::float(0),
            PReg::float(1),
            PReg::float(2),
            PReg::float(3),
            PReg::float(4),
            PReg::float(5),
            PReg::float(6),
            PReg::float(7),
        ],
    ],
    scratch: [p(11), PReg::float(15)],
    frame: p(5),
    stack: p(4),
};

/// Microsoft x64: `rsi`, `rdi` and `xmm6` to `xmm15` are callee-saved, so the allocator and the
/// scratch registers stay below them.
pub(super) static WIN_REGS: RegInfo = RegInfo {
    allocatable: [
        &[p(0), p(1), p(2), p(8), p(9), p(10)],
        &[
            PReg::float(0),
            PReg::float(1),
            PReg::float(2),
            PReg::float(3),
            PReg::float(4),
        ],
    ],
    scratch: [p(11), PReg::float(5)],
    frame: p(5),
    stack: p(4),
};
