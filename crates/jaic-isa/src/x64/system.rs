//! The fences, hints, string and system instructions, and the bit and crypto extensions, that the
//! code generator emits. The `#asm` rows of these take their encodings from here.
use super::float::with;
use super::int::base;
use super::row::Layout::{Rmv, Vm, Zo};
use super::row::Map::{M0F, M3A, M38, One};
use super::row::Pp::{F2, F3, Np, P66};
use super::row::Space::{Legacy, Vex};
use super::row::{Enc, Map, Pp};
use super::sem::Fence;

const fn of(feature: &'static str, pp: Pp, map: Map, op: u8) -> Enc {
    Enc::new(Legacy, feature, pp, map, op)
}

const fn vex(feature: &'static str, pp: Pp, map: Map, op: u8) -> Enc {
    Enc::new(Vex, feature, pp, map, op)
}

/// `movsb` and `stosb`, which `rep` (`F3`) repeats.
pub const MOVS: Enc = base(One, 0xa5).b();
pub const STOS: Enc = base(One, 0xab).b();
pub const PAUSE: Enc = of("SSE2", F3, One, 0x90).lay(Zo);
pub const CPUID: Enc = base(M0F, 0xa2).lay(Zo);
pub const SYSCALL: Enc = of("SYSCALL_SYSRET", Np, M0F, 0x05).lay(Zo);
pub const RDTSC: Enc = of("TSC", Np, M0F, 0x31).lay(Zo);
/// A group opcode followed by a whole `ModRM` byte.
pub const RDTSCP: Enc = of("RDTSCP", Np, M0F, 0x01).ext(0xf9).lay(Zo);
pub const XGETBV: Enc = of("XSAVE", Np, M0F, 0x01).ext(0xd0).lay(Zo);
pub const RDRAND: Enc = of("RDRAND", Np, M0F, 0xc7).ext(6);
pub const RDSEED: Enc = of("RDSEED", Np, M0F, 0xc7).ext(7);

impl Fence {
    /// `lfence`, `sfence` or `mfence`: the `ModRM` byte is in `ext`.
    #[must_use]
    pub const fn enc(self) -> Enc {
        let (feature, modrm) = match self {
            Self::Load => ("SSE2", 0xe8),
            Self::Store => ("SSE", 0xf8),
            Self::Full => ("SSE2", 0xf0),
        };

        of(feature, Np, M0F, 0xae).ext(modrm).lay(Zo)
    }
}

/// A prefetch hint.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Prefetch {
    T0,
    T1,
    T2,
    Nta,
}

impl Prefetch {
    /// `prefetch* m8`, the hint in `/digit`.
    #[must_use]
    pub const fn enc(self) -> Enc {
        let digit = match self {
            Self::Nta => 0,
            Self::T0 => 1,
            Self::T1 => 2,
            Self::T2 => 3,
        };

        of("SSE", Np, M0F, 0x18).ext(digit)
    }
}

/// An extension instruction with register operands, for `Emit::ext` of `jaic-asm`. Next to each is what its
/// `dst`, `a` and `b` are; `size` is the operand size (of the data for `Crc32`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ExtOp {
    /// `dst = op(a)`; `B2`, `B4` or `B8`, as `Lzcnt` and `Tzcnt`.
    Popcnt,
    Lzcnt,
    Tzcnt,
    /// `dst = op(a)`; `B4` or `B8`, as every operation below up to `Adox`.
    Blsr,
    Blsi,
    Blsmsk,
    /// `dst = !a & b`.
    Andn,
    /// `dst = op(a, b)`: the source, then the control word, index, mask or count.
    Bextr,
    Bzhi,
    Pdep,
    Pext,
    Shlx,
    Shrx,
    Sarx,
    /// `dst = a` rotated right by the immediate.
    Rorx(u8),
    /// `dst:a = rdx * b`, the high half in `dst`.
    Mulx,
    /// `dst` (32 bits, or 64 with `B8` data) accumulates the CRC-32C of `a`, of any size.
    Crc32,
    /// `dst = dst + a + CF` (`Adcx`) or `+ OF` (`Adox`).
    Adcx,
    Adox,
    /// `dst` = the bytes reversed of the memory at the address in `a`; `B2`, `B4` or `B8`.
    MovbeLoad,
    /// The memory at the address in `a` = `dst` with its bytes reversed.
    MovbeStore,
    /// The rest are on `xmm` registers, `size` unused: `dst = op(dst, a)`, one AES round.
    Aesenc,
    Aesenclast,
    Aesdec,
    Aesdeclast,
    /// `dst = op(a)`.
    Aesimc,
    Aeskeygenassist(u8),
    /// `dst` times `a`, the quadwords the immediate picks, without carries.
    Pclmulqdq(u8),
}

impl ExtOp {
    /// The instruction's row, without its operands. For `Crc32` it is the one of a wider source;
    /// the byte form is one below.
    #[must_use]
    pub const fn enc(self) -> Enc {
        match self {
            Self::Popcnt => of("POPCNT", F3, M0F, 0xb8),
            Self::Tzcnt => of("BMI1", F3, M0F, 0xbc),
            Self::Lzcnt => of("LZCNT", F3, M0F, 0xbd),
            Self::Blsr => vex("BMI1", Np, M38, 0xf3).ext(1).lay(Vm),
            Self::Blsmsk => vex("BMI1", Np, M38, 0xf3).ext(2).lay(Vm),
            Self::Blsi => vex("BMI1", Np, M38, 0xf3).ext(3).lay(Vm),
            Self::Andn => vex("BMI1", Np, M38, 0xf2),
            Self::Bextr => vex("BMI1", Np, M38, 0xf7).lay(Rmv),
            Self::Bzhi => vex("BMI2", Np, M38, 0xf5).lay(Rmv),
            Self::Pdep => vex("BMI2", F2, M38, 0xf5),
            Self::Pext => vex("BMI2", F3, M38, 0xf5),
            Self::Shlx => vex("BMI2", P66, M38, 0xf7).lay(Rmv),
            Self::Shrx => vex("BMI2", F2, M38, 0xf7).lay(Rmv),
            Self::Sarx => vex("BMI2", F3, M38, 0xf7).lay(Rmv),
            Self::Rorx(_) => vex("BMI2", F2, M3A, 0xf0).imm(1),
            Self::Mulx => vex("BMI2", F2, M38, 0xf6),
            Self::Crc32 => of("SSE4_2", F2, M38, 0xf1).b(),
            Self::Adcx => of("ADX", P66, M38, 0xf6),
            Self::Adox => of("ADX", F3, M38, 0xf6),
            Self::MovbeLoad => of("MOVBE", Np, M38, 0xf0),
            Self::MovbeStore => of("MOVBE", Np, M38, 0xf1),
            Self::Aesenc => with(P66, base(M38, 0xdc)),
            Self::Aesenclast => with(P66, base(M38, 0xdd)),
            Self::Aesdec => with(P66, base(M38, 0xde)),
            Self::Aesdeclast => with(P66, base(M38, 0xdf)),
            Self::Aesimc => with(P66, base(M38, 0xdb)),
            Self::Aeskeygenassist(_) => with(P66, base(M3A, 0xdf)).imm(1),
            Self::Pclmulqdq(_) => with(P66, base(M3A, 0x44)).imm(1),
        }
    }
}
