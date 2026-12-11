//! C's x87 `long double` (`Intrinsic::Wide(_, WideFloat::X87)`), on values in memory: 16 bytes,
//! the 80-bit value in the first ten. TPDE has no x87 operations, so arithmetic, comparisons and
//! the `float32`/`float64`/`s64` conversions are small machine-code helpers, and the other
//! integer conversions call the system runtime's 128-bit routines (`__floatuntixf`,
//! `__fixxfti`...) through a helper that moves the value between memory and the x87 stack. The helpers follow System V
//! (tpde-direct builds x86-64 Linux only); `Runtime_Support` does `ToF16`.
use jaic::ir::{CmpOp, Val, WideArith, WideOp};
use tpde_sys::jai::{Bin, Ty};

use super::wide_int::Pair;
use super::{Fx, R, Target};

/// `(dst, a, b)`: `fld tbyte [rsi]; fld tbyte [rdx]; f<op>p st1, st0; fstp tbyte [rdi]; ret`,
/// with `<op>p st1, st0` storing `st1 <op> st0`, that is `a <op> b`.
fn arith(kind: WideArith) -> [u8; 9] {
    let op = match kind {
        WideArith::Add => 0xc1,
        WideArith::Sub => 0xe9,
        WideArith::Mul => 0xc9,
        WideArith::Div => 0xf9,
    };

    [0xdb, 0x2e, 0xdb, 0x2a, 0xde, op, 0xdb, 0x3f, 0xc3]
}

/// `(a, b) -> I8`: `fucomip` sets the flags as an unsigned integer compare would, and all three
/// when either operand is NaN, so `a > b` is `seta` with `a` on top and `a < b` is `seta` with
/// `b` on top; both are false for NaN.
fn compare(cmp: CmpOp) -> Vec<u8> {
    const A: [u8; 2] = [0xdb, 0x2f]; // fld tbyte [rdi]
    const B: [u8; 2] = [0xdb, 0x2e]; // fld tbyte [rsi]

    let (first, top, test): (_, _, &[u8]) = match cmp {
        // sete al; setnp cl; and al, cl
        CmpOp::FEq => (B, A, &[0x0f, 0x94, 0xc0, 0x0f, 0x9b, 0xc1, 0x20, 0xc8]),
        // setne al; setp cl; or al, cl
        CmpOp::FNe => (B, A, &[0x0f, 0x95, 0xc0, 0x0f, 0x9a, 0xc1, 0x08, 0xc8]),
        CmpOp::FGt => (B, A, &[0x0f, 0x97, 0xc0]), // seta al
        CmpOp::FGe => (B, A, &[0x0f, 0x93, 0xc0]), // setae al
        CmpOp::FLt => (A, B, &[0x0f, 0x97, 0xc0]),
        _ => (A, B, &[0x0f, 0x93, 0xc0]),
    };
    let mut code = [first, top].concat();

    code.extend([0xdf, 0xe9]); // fucomip st, st1
    code.extend([0xdd, 0xd8]); // fstp st0
    code.extend(test);
    code.extend([0x0f, 0xb6, 0xc0, 0xc3]); // movzx eax, al; ret
    code
}

/// `(dst, F64 x)`, through the red zone.
const FROM_F64: [u8; 13] = [
    0xf2, 0x0f, 0x11, 0x44, 0x24, 0xf8, // movsd [rsp - 8], xmm0
    0xdd, 0x44, 0x24, 0xf8, // fld qword [rsp - 8]
    0xdb, 0x3f, // fstp tbyte [rdi]
    0xc3,
];

/// `(dst, F32 x)`.
const FROM_F32: [u8; 13] = [
    0xf3, 0x0f, 0x11, 0x44, 0x24, 0xfc, // movss [rsp - 4], xmm0
    0xd9, 0x44, 0x24, 0xfc, // fld dword [rsp - 4]
    0xdb, 0x3f, // fstp tbyte [rdi]
    0xc3,
];

/// `(a) -> F64`.
const TO_F64: [u8; 13] = [
    0xdb, 0x2f, // fld tbyte [rdi]
    0xdd, 0x5c, 0x24, 0xf8, // fstp qword [rsp - 8]
    0xf2, 0x0f, 0x10, 0x44, 0x24, 0xf8, // movsd xmm0, [rsp - 8]
    0xc3,
];

/// `(a) -> F32`.
const TO_F32: [u8; 13] = [
    0xdb, 0x2f, // fld tbyte [rdi]
    0xd9, 0x5c, 0x24, 0xfc, // fstp dword [rsp - 4]
    0xf3, 0x0f, 0x10, 0x44, 0x24, 0xfc, // movss xmm0, [rsp - 4]
    0xc3,
];

/// `(dst, I64 x)`.
const FROM_S64: [u8; 12] = [
    0x48, 0x89, 0x74, 0x24, 0xf8, // mov [rsp - 8], rsi
    0xdf, 0x6c, 0x24, 0xf8, // fild qword [rsp - 8]
    0xdb, 0x3f, // fstp tbyte [rdi]
    0xc3,
];

/// `(a) -> I64`, toward zero: `fistp` rounds as the control word says, so round toward zero
/// for it and restore the caller's control word after.
const TO_S64: [u8; 37] = [
    0xdb, 0x2f, // fld tbyte [rdi]
    0xd9, 0x7c, 0x24, 0xfe, // fnstcw [rsp - 2]
    0x0f, 0xb7, 0x44, 0x24, 0xfe, // movzx eax, word [rsp - 2]
    0x80, 0xcc, 0x0c, // or ah, 0x0c
    0x66, 0x89, 0x44, 0x24, 0xfc, // mov [rsp - 4], ax
    0xd9, 0x6c, 0x24, 0xfc, // fldcw [rsp - 4]
    0xdf, 0x7c, 0x24, 0xf0, // fistp qword [rsp - 16]
    0xd9, 0x6c, 0x24, 0xfe, // fldcw [rsp - 2]
    0x48, 0x8b, 0x44, 0x24, 0xf0, // mov rax, [rsp - 16]
    0xc3,
];

/// `(dst, lo, hi, routine)`: calls `routine(lo, hi)`, which returns a `long double` in `st0`,
/// and stores it at `dst`.
const FROM_ROUTINE: [u8; 13] = [
    0x57, // push rdi
    0x48, 0x89, 0xf7, // mov rdi, rsi
    0x48, 0x89, 0xd6, // mov rsi, rdx
    0xff, 0xd1, // call rcx
    0x5f, // pop rdi
    0xdb, 0x3f, // fstp tbyte [rdi]
    0xc3,
];

/// `(a, routine) -> rax or rdx:rax`: calls `routine` with the `long double` at `a` passed on the
/// stack, as System V passes one, and returns what it returns.
const TO_ROUTINE: [u8; 16] = [
    0x48, 0x83, 0xec, 0x18, // sub rsp, 24
    0xdb, 0x2f, // fld tbyte [rdi]
    0xdb, 0x3c, 0x24, // fstp tbyte [rsp]
    0xff, 0xd6, // call rsi
    0x48, 0x83, 0xc4, 0x18, // add rsp, 24
    0xc3,
];

/// The sign and exponent of an x87 value whose significand is `1 << 63`: `±2^(n)` for
/// `n = exponent - 16383`.
const fn power_of_two(negative: bool, n: u64) -> (u64, u64) {
    (1 << 63, ((negative as u64) << 15) | (16383 + n))
}

impl Fx<'_, '_> {
    /// `Wide(op, X87)`: the operands that are `long double`s are addresses.
    pub(super) fn x87(&mut self, op: WideOp, args: &[Val]) -> R<Vec<(u32, Ty)>> {
        Ok(match op {
            WideOp::Arith(kind) => {
                let (dst, a, b) = (
                    self.get_i64(args[0])?,
                    self.get_i64(args[1])?,
                    self.get_i64(args[2])?,
                );
                let name = format!("jaic.x87_{kind:?}").to_lowercase();

                self.call_code(&name, &arith(kind), &[dst, a, b], None);
                vec![]
            }
            WideOp::Neg => {
                // Flip the sign, bit 15 of the second word.
                let a = self.load128(args[1])?;
                let sign = self.f.konst(Ty::I64, 1 << 15);
                let hi = self.f.bin(Bin::Xor, Ty::I64, a.hi, sign);

                self.store128(
                    args[0],
                    Pair {
                        lo: a.lo,
                        hi,
                    },
                )?;
                vec![]
            }
            WideOp::Cmp(cmp) => {
                let (a, b) = (self.get_i64(args[0])?, self.get_i64(args[1])?);

                vec![(self.x87_compare(cmp, a, b), Ty::I8)]
            }
            WideOp::FromF64 | WideOp::FromF32 => {
                let (t, name, code) = if op == WideOp::FromF64 {
                    (jaic::ir::Ty::F64, "jaic.x87_from_f64", &FROM_F64)
                } else {
                    (jaic::ir::Ty::F32, "jaic.x87_from_f32", &FROM_F32)
                };
                let (dst, x) = (self.get_i64(args[0])?, self.get_as(args[1], t)?);

                self.call_code(name, code, &[dst, x], None);
                vec![]
            }
            WideOp::ToF64 | WideOp::ToF32 => {
                let (t, name, code) = if op == WideOp::ToF64 {
                    (Ty::F64, "jaic.x87_to_f64", &TO_F64)
                } else {
                    (Ty::F32, "jaic.x87_to_f32", &TO_F32)
                };
                let a = self.get_i64(args[0])?;
                let r = self.call_code(name, code, &[a], Some(t)).expect("a result");

                vec![(r, t)]
            }
            WideOp::FromS64 => {
                let (dst, x) = (self.get_i64(args[0])?, self.get_i64(args[1])?);

                self.call_code("jaic.x87_from_s64", &FROM_S64, &[dst, x], None);
                vec![]
            }
            WideOp::FromU64 | WideOp::FromS128 | WideOp::FromU128 => {
                let dst = self.get_i64(args[0])?;
                let x = if op == WideOp::FromU64 {
                    let lo = self.get_i64(args[1])?;

                    Pair {
                        lo,
                        hi: self.f.konst(Ty::I64, 0),
                    }
                } else {
                    self.load128(args[1])?
                };
                let routine = if op == WideOp::FromS128 {
                    "__floattixf"
                } else {
                    "__floatuntixf"
                };

                self.x87_from(routine, dst, x);
                vec![]
            }
            WideOp::ToS64 => {
                let a = self.get_i64(args[0])?;
                let r = self.call_code("jaic.x87_to_s64", &TO_S64, &[a], Some(Ty::I64));

                vec![(r.expect("a result"), Ty::I64)]
            }
            WideOp::ToU64 => {
                // The low half of the 128-bit conversion, which is the value whenever it fits.
                let a = self.get_i64(args[0])?;

                vec![(
                    self.x87_to("__fixunsxfti", a, &[Ty::I64, Ty::I64])[0],
                    Ty::I64,
                )]
            }
            WideOp::ToS128 | WideOp::ToU128 => {
                let a = self.get_i64(args[1])?;
                let r = self.x87_to_wide(a, op == WideOp::ToS128);

                self.store128(args[0], r)?;
                vec![]
            }
            WideOp::ToF16 => unreachable!("Runtime_Support converts a long double to float16"),
        })
    }

    fn x87_compare(&mut self, cmp: CmpOp, a: u32, b: u32) -> u32 {
        let name = format!("jaic.x87_{cmp:?}").to_lowercase();

        self.call_code(&name, &compare(cmp), &[a, b], Some(Ty::I8))
            .expect("a result")
    }

    /// The address of the system runtime's `routine`.
    fn routine(&mut self, routine: &str) -> u32 {
        let sym = self.f.syms.helper(self.f.m, routine);

        self.f.sym_addr(sym)
    }

    /// Store at `dst` what `routine` makes of the 128-bit integer `x`.
    fn x87_from(&mut self, routine: &str, dst: u32, x: Pair) {
        let routine = self.routine(routine);

        self.call_code(
            "jaic.x87_from_routine",
            &FROM_ROUTINE,
            &[dst, x.lo, x.hi, routine],
            None,
        );
    }

    /// What `routine` returns for the `long double` at `a`.
    fn x87_to(&mut self, routine: &str, a: u32, results: &[Ty]) -> Vec<u32> {
        let routine = self.routine(routine);
        let sym = self
            .f
            .syms
            .machine_code(self.f.m, "jaic.x87_to_routine", &TO_ROUTINE);

        self.f.call(Target::Sym(sym), &[a, routine], results, false)
    }

    /// The `long double` at `a` as an `s128` (`signed`) or `u128`: toward zero, saturating, NaN
    /// as 0. The routines' own results outside the range are not defined.
    fn x87_to_wide(&mut self, a: u32, signed: bool) -> Pair {
        // The smallest value that saturates downward (for `u128` anything that truncates to a
        // negative number) and the smallest that saturates upward.
        let (down, up) = if signed {
            (power_of_two(true, 127), power_of_two(false, 127))
        } else {
            (power_of_two(true, 0), power_of_two(false, 128))
        };
        let down = self.x87_constant(down);
        let up = self.x87_constant(up);
        let nan = self.x87_compare(CmpOp::FNe, a, a);
        let below = self.x87_compare(CmpOp::FLe, a, down);
        let above = self.x87_compare(CmpOp::FGe, a, up);
        let (routine, min, max) = if signed {
            (
                "__fixxfti",
                self.const128(0, 1 << 63),
                self.const128(u64::MAX, u64::MAX >> 1),
            )
        } else {
            (
                "__fixunsxfti",
                self.const128(0, 0),
                self.const128(u64::MAX, u64::MAX),
            )
        };
        let r = self.x87_to(routine, a, &[Ty::I64, Ty::I64]);
        let r = self.select128(
            above,
            max,
            Pair {
                lo: r[0],
                hi: r[1],
            },
        );
        let r = self.select128(below, min, r);
        let zero = self.const128(0, 0);

        self.select128(nan, zero, r)
    }

    /// The address of a stack slot holding the x87 value of words `(lo, hi)`.
    fn x87_constant(&mut self, (lo, hi): (u64, u64)) -> u32 {
        let slot = self.f.slot(16, 16);
        let words = self.const128(lo, hi);
        let at = self.f.offset(slot, 8);

        self.f.store(Ty::I64, slot, words.lo);
        self.f.store(Ty::I64, at, words.hi);
        slot
    }
}
